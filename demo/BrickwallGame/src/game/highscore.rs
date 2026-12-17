//! Cross-platform desktop high-score persistence (Linux, Windows, macOS).
//!
//! Uses only Rust `std` (zero external crate dependencies) to resolve OS-standard user
//! data directories, serialize/parse a versioned human-readable record, and write updates
//! safely via temporary-file replacement.

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::game::scoring::ScoreState;

/// Current high-score save file schema version.
pub const HIGH_SCORE_FILE_VERSION: u32 = 1;
/// Filename stored inside the OS-specific Brickwall Game user data directory.
pub const HIGH_SCORE_FILENAME: &str = "high_score.dat";
/// Application directory name on Linux (XDG convention).
pub const LINUX_APP_DIR: &str = "brickwall-game";
/// Application directory name on Windows and macOS.
pub const DESKTOP_APP_DIR: &str = "BrickwallGame";

static TEMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Supported desktop operating systems for user-data directory resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesktopPlatform {
    Linux,
    MacOs,
    Windows,
}

impl DesktopPlatform {
    /// Returns the desktop platform this binary was compiled for.
    pub const fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Self::Linux
        }
    }
}

/// Errors produced when loading, parsing, or saving the persisted high score.
#[derive(Debug)]
pub enum HighScoreError {
    Io(io::Error),
    Parse(String),
}

impl fmt::Display for HighScoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "high-score I/O error: {err}"),
            Self::Parse(msg) => write!(f, "high-score parse error: {msg}"),
        }
    }
}

impl std::error::Error for HighScoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Parse(_) => None,
        }
    }
}

impl From<io::Error> for HighScoreError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

fn non_empty_env<F>(env_lookup: &F, key: &str) -> Option<OsString>
where
    F: Fn(&str) -> Option<OsString>,
{
    env_lookup(key).filter(|v| !v.is_empty())
}

fn is_unix_absolute(val: &OsString) -> bool {
    val.to_string_lossy().starts_with('/')
}

/// Resolves the OS-appropriate user data file path for persisting the high score,
/// parameterized by [`DesktopPlatform`] and an environment lookup closure for
/// deterministic cross-platform testing.
///
/// Platform conventions:
/// - **Linux**: `$XDG_DATA_HOME/brickwall-game/high_score.dat` (when absolute),
///   otherwise `$HOME/.local/share/brickwall-game/high_score.dat`.
/// - **macOS**: `$HOME/Library/Application Support/BrickwallGame/high_score.dat`.
/// - **Windows**: `%LOCALAPPDATA%\BrickwallGame\high_score.dat`, falling back to
///   `%APPDATA%\BrickwallGame\high_score.dat` or `%USERPROFILE%\AppData\Local\BrickwallGame\high_score.dat`.
pub fn resolve_high_score_path_for<F>(
    platform: DesktopPlatform,
    env_lookup: F,
) -> Option<PathBuf>
where
    F: Fn(&str) -> Option<OsString>,
{
    match platform {
        DesktopPlatform::Linux => {
            if let Some(xdg) = non_empty_env(&env_lookup, "XDG_DATA_HOME")
                && is_unix_absolute(&xdg)
            {
                let mut p = PathBuf::from(xdg);
                p.push(LINUX_APP_DIR);
                p.push(HIGH_SCORE_FILENAME);
                return Some(p);
            }
            let home = non_empty_env(&env_lookup, "HOME")?;
            let mut p = PathBuf::from(home);
            p.push(".local");
            p.push("share");
            p.push(LINUX_APP_DIR);
            p.push(HIGH_SCORE_FILENAME);
            Some(p)
        }
        DesktopPlatform::MacOs => {
            let home = non_empty_env(&env_lookup, "HOME")?;
            let mut p = PathBuf::from(home);
            p.push("Library");
            p.push("Application Support");
            p.push(DESKTOP_APP_DIR);
            p.push(HIGH_SCORE_FILENAME);
            Some(p)
        }
        DesktopPlatform::Windows => {
            if let Some(local) = non_empty_env(&env_lookup, "LOCALAPPDATA") {
                let mut p = PathBuf::from(local);
                p.push(DESKTOP_APP_DIR);
                p.push(HIGH_SCORE_FILENAME);
                return Some(p);
            }
            if let Some(roaming) = non_empty_env(&env_lookup, "APPDATA") {
                let mut p = PathBuf::from(roaming);
                p.push(DESKTOP_APP_DIR);
                p.push(HIGH_SCORE_FILENAME);
                return Some(p);
            }
            let profile = non_empty_env(&env_lookup, "USERPROFILE")?;
            let mut p = PathBuf::from(profile);
            p.push("AppData");
            p.push("Local");
            p.push(DESKTOP_APP_DIR);
            p.push(HIGH_SCORE_FILENAME);
            Some(p)
        }
    }
}

/// Resolves the default high-score persistence path for the current desktop OS.
pub fn default_high_score_path() -> Option<PathBuf> {
    resolve_high_score_path_for(DesktopPlatform::current(), |k| std::env::var_os(k))
}

/// Serializes `high_score` into the versioned plain-text save format.
pub fn serialize_high_score(high_score: u32) -> String {
    format!("version={HIGH_SCORE_FILE_VERSION}\nhigh_score={high_score}\n")
}

/// Parses a persisted high-score file's contents.
///
/// Accepts the versioned `key=value` format (`version=1`, `high_score=<u32>`), ignores
/// blank lines, `#` comments, UTF-8 BOM, and unknown forward-compatible keys, and also
/// tolerates a single bare unsigned integer line.
pub fn parse_high_score(content: &str) -> Result<u32, HighScoreError> {
    let stripped = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut found_kv = false;
    let mut parsed_score: Option<u32> = None;
    let mut bare_lines: Vec<&str> = Vec::new();

    for (line_idx, raw_line) in stripped.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some((raw_key, raw_val)) = line.split_once('=') {
            found_kv = true;
            let key = raw_key.trim();
            let val = raw_val.trim();
            match key {
                "version" => {
                    let version = val.parse::<u32>().map_err(|_| {
                        HighScoreError::Parse(format!(
                            "line {}: invalid version '{}'",
                            line_idx + 1,
                            val
                        ))
                    })?;
                    if version != HIGH_SCORE_FILE_VERSION {
                        return Err(HighScoreError::Parse(format!(
                            "unsupported high-score file version {version}"
                        )));
                    }
                }
                "high_score" => {
                    let value = val.parse::<u32>().map_err(|_| {
                        HighScoreError::Parse(format!(
                            "line {}: invalid high_score '{}'",
                            line_idx + 1,
                            val
                        ))
                    })?;
                    parsed_score = Some(value);
                }
                _ => {
                    // Ignore unknown keys for forward compatibility.
                }
            }
        } else {
            bare_lines.push(line);
        }
    }

    if let Some(score) = parsed_score {
        if !bare_lines.is_empty() {
            return Err(HighScoreError::Parse(
                "unexpected non key=value line in high-score record".to_owned(),
            ));
        }
        return Ok(score);
    }

    if !found_kv && bare_lines.len() == 1 {
        return bare_lines[0].parse::<u32>().map_err(|_| {
            HighScoreError::Parse(format!("invalid bare high score '{}'", bare_lines[0]))
        });
    }

    Err(HighScoreError::Parse(
        "missing 'high_score' entry in high-score file".to_owned(),
    ))
}

fn build_temp_path(target: &Path) -> PathBuf {
    let seq = TEMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(HIGH_SCORE_FILENAME);
    target.with_file_name(format!(".{file_name}.tmp.{pid}.{seq}"))
}

fn write_file_atomically(path: &Path, contents: &str) -> Result<(), HighScoreError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let temp_path = build_temp_path(path);
    let write_res = (|| -> io::Result<()> {
        let mut file = File::create(&temp_path)?;
        file.write_all(contents.as_bytes())?;
        file.flush()?;
        let _ = file.sync_all();
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&temp_path);
        return Err(HighScoreError::Io(err));
    }

    if let Err(rename_err) = fs::rename(&temp_path, path) {
        // On Windows, `fs::rename` does not overwrite an existing destination file.
        // Fall back to removing the old file and retrying the rename.
        if path.exists() {
            let _ = fs::remove_file(path);
            if let Err(retry_err) = fs::rename(&temp_path, path) {
                let _ = fs::remove_file(&temp_path);
                return Err(HighScoreError::Io(retry_err));
            }
        } else {
            let _ = fs::remove_file(&temp_path);
            return Err(HighScoreError::Io(rename_err));
        }
    }

    Ok(())
}

/// Persistent cross-platform high-score storage backed by a single file in the user's
/// OS-standard application data directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighScoreStore {
    path: Option<PathBuf>,
}

impl HighScoreStore {
    /// Creates a store targeting the current OS's standard desktop user-data directory.
    ///
    /// If no home/data environment variable is available, degrades gracefully to a no-op store.
    pub fn default_desktop() -> Self {
        Self {
            path: default_high_score_path(),
        }
    }

    /// Creates a store targeting an explicit file path (useful for tests or custom portable paths).
    pub fn at_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
        }
    }

    /// Creates a disabled no-op store that always loads `0` and ignores save requests.
    pub fn disabled() -> Self {
        Self { path: None }
    }

    /// Returns the target persistence path, if enabled.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Loads the persisted high score, returning `Ok(0)` when the file does not yet exist
    /// or the store is disabled.
    pub fn load(&self) -> Result<u32, HighScoreError> {
        let Some(path) = self.path.as_deref() else {
            return Ok(0);
        };
        match fs::read_to_string(path) {
            Ok(content) => parse_high_score(&content),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(0),
            Err(err) => Err(HighScoreError::Io(err)),
        }
    }

    /// Loads the persisted high score, falling back safely to `0` on missing, unreadable,
    /// or corrupted files so startup never fails.
    pub fn load_or_default(&self) -> u32 {
        self.load().unwrap_or(0)
    }

    /// Atomically writes `high_score` to disk (creating parent directories as needed).
    pub fn save(&self, high_score: u32) -> Result<(), HighScoreError> {
        let Some(path) = self.path.as_deref() else {
            return Ok(());
        };
        let payload = serialize_high_score(high_score);
        write_file_atomically(path, &payload)
    }

    /// Persists `candidate` only if it exceeds any valid score already saved on disk,
    /// returning the resulting highest persisted score.
    pub fn save_if_higher(&self, candidate: u32) -> Result<u32, HighScoreError> {
        let existing = self.load().unwrap_or(0);
        if candidate > existing {
            self.save(candidate)?;
            Ok(candidate)
        } else {
            Ok(existing)
        }
    }

    /// Persists any unsaved high-score update tracked in `score_state` without ever
    /// overwriting a higher score already on disk.
    ///
    /// Returns `Ok(true)` if a new high score was written to disk, or `Ok(false)` if no
    /// write was needed.
    pub fn sync_score(&self, score_state: &mut ScoreState) -> Result<bool, HighScoreError> {
        let Some(candidate) = score_state.take_unsaved_high_score() else {
            return Ok(false);
        };
        let existing = self.load().unwrap_or(0);
        if candidate > existing {
            self.save(candidate)?;
            score_state.high_score = score_state.high_score.max(candidate);
            Ok(true)
        } else {
            score_state.high_score = score_state.high_score.max(existing);
            Ok(false)
        }
    }
}
