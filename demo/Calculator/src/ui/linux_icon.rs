//! Linux desktop and Wayland window icon integration for CALC-01 PRO.
//!
//! Linux desktop environments resolve application icons through three complementary paths:
//! 1. **X11 `_NET_WM_ICON`**: populated by Slint/winit from `MainWindow.icon`
//!    (`assets/icons/calc01-pro.png`).
//! 2. **XDG Application ID + `.desktop` / hicolor icon theme**: populated via
//!    `slint::set_xdg_app_id(LINUX_APP_ID)` (Wayland `xdg_toplevel.set_app_id` and
//!    X11 `WM_CLASS`) paired with `assets/linux/calc01-pro.desktop` and the hicolor icon assets.
//! 3. **Wayland `xdg-toplevel-icon-v1` protocol**: because `winit` 0.30 ignores
//!    `Window::set_window_icon` on Wayland, this module attaches the embedded CALC-01 PRO
//!    icon directly to the realized `xdg_toplevel` via `xdg_toplevel_icon_manager_v1`
//!    (setting both the icon theme name and multi-size `wl_shm` ARGB8888 pixel buffers).
//!    This ensures the app icon appears immediately on Wayland compositors such as KDE Plasma 6
//!    and GNOME 48+ even when running directly via `cargo run` before installation.

/// Default icon edge sizes (px) attached via `xdg-toplevel-icon-v1` when the Wayland
/// compositor does not advertise preferred `icon_size` hints.
pub const DEFAULT_WAYLAND_ICON_SIZES: &[u32] = &[32, 48, 64, 128, 256];

/// Converts straight (non-premultiplied) RGBA8 pixel bytes into Wayland
/// `WL_SHM_FORMAT_ARGB8888` bytes (`0xAARRGGBB` in little-endian `[B, G, R, A]` order
/// with premultiplied alpha).
pub fn rgba8_to_premultiplied_argb8888(rgba: &[u8]) -> Vec<u8> {
    assert_eq!(
        rgba.len() % 4,
        0,
        "RGBA8 pixel slice length must be a multiple of 4"
    );

    let mut out = Vec::with_capacity(rgba.len());
    for px in rgba.as_chunks::<4>().0 {
        let a = u32::from(px[3]);
        let r = (u32::from(px[0]) * a + 127) / 255;
        let g = (u32::from(px[1]) * a + 127) / 255;
        let b = (u32::from(px[2]) * a + 127) / 255;
        let argb = (a << 24) | (r << 16) | (g << 8) | b;
        out.extend_from_slice(&argb.to_le_bytes());
    }
    out
}

/// Downsamples a square straight-RGBA8 image of edge `src_size` to `dst_size` using
/// premultiplied box/area averaging so transparent rounded icon corners stay halo-free.
///
/// If `dst_size >= src_size`, returns a direct copy of `src` (only downsampling is supported).
pub fn downsample_rgba8_square(src: &[u8], src_size: u32, dst_size: u32) -> Vec<u8> {
    let src_len = (src_size as usize)
        .checked_mul(src_size as usize)
        .and_then(|n| n.checked_mul(4))
        .expect("icon buffer dimensions overflow");
    assert_eq!(src.len(), src_len, "source RGBA8 buffer size mismatch");
    assert!(src_size > 0 && dst_size > 0, "icon dimensions must be > 0");

    if dst_size >= src_size {
        return src.to_vec();
    }

    let mut dst = vec![0u8; (dst_size as usize) * (dst_size as usize) * 4];
    let src_s = src_size as usize;
    let dst_s = dst_size as usize;

    for dy in 0..dst_s {
        let sy0 = (dy * src_s) / dst_s;
        let sy1 = (((dy + 1) * src_s).div_ceil(dst_s)).max(sy0 + 1).min(src_s);

        for dx in 0..dst_s {
            let sx0 = (dx * src_s) / dst_s;
            let sx1 = (((dx + 1) * src_s).div_ceil(dst_s)).max(sx0 + 1).min(src_s);

            let mut sum_a: u64 = 0;
            let mut sum_r_pre: u64 = 0;
            let mut sum_g_pre: u64 = 0;
            let mut sum_b_pre: u64 = 0;
            let mut count: u64 = 0;

            for sy in sy0..sy1 {
                let row_off = sy * src_s * 4;
                for sx in sx0..sx1 {
                    let off = row_off + sx * 4;
                    let a = u64::from(src[off + 3]);
                    sum_a += a;
                    sum_r_pre += u64::from(src[off]) * a;
                    sum_g_pre += u64::from(src[off + 1]) * a;
                    sum_b_pre += u64::from(src[off + 2]) * a;
                    count += 1;
                }
            }

            let out_off = (dy * dst_s + dx) * 4;
            let avg_a = (sum_a + count / 2) / count;
            if sum_a == 0 || avg_a == 0 {
                dst[out_off..out_off + 4].copy_from_slice(&[0, 0, 0, 0]);
            } else {
                let r = ((sum_r_pre + sum_a / 2) / sum_a).min(255) as u8;
                let g = ((sum_g_pre + sum_a / 2) / sum_a).min(255) as u8;
                let b = ((sum_b_pre + sum_a / 2) / sum_a).min(255) as u8;
                dst[out_off] = r;
                dst[out_off + 1] = g;
                dst[out_off + 2] = b;
                dst[out_off + 3] = avg_a.min(255) as u8;
            }
        }
    }

    dst
}

/// Computes the sorted, deduplicated list of square icon sizes (in pixels, `<= source_size`)
/// to attach to `xdg_toplevel_icon_v1` given compositor-advertised `preferred_sizes`.
pub fn select_icon_sizes(preferred_sizes: &[u32], source_size: u32) -> Vec<u32> {
    if source_size == 0 {
        return Vec::new();
    }

    let mut sizes: Vec<u32> = preferred_sizes
        .iter()
        .copied()
        .filter(|&s| s >= 16 && s <= source_size)
        .collect();

    if sizes.is_empty() {
        sizes.extend(
            DEFAULT_WAYLAND_ICON_SIZES
                .iter()
                .copied()
                .filter(|&s| s <= source_size),
        );
    }

    if !sizes.contains(&source_size) {
        sizes.push(source_size);
    }

    sizes.sort_unstable();
    sizes.dedup();
    sizes
}

/// Schedules runtime Wayland `xdg-toplevel-icon-v1` attachment for `window` on Linux.
///
/// On non-Linux targets, X11 sessions, headless test platforms, or Wayland compositors that
/// do not advertise `xdg_toplevel_icon_manager_v1`, this is a safe no-op.
#[cfg(target_os = "linux")]
pub fn install_wayland_toplevel_icon(window: &crate::ui::MainWindow, icon_name: &'static str) {
    use slint::ComponentHandle;
    use slint::winit_030::WinitWindowAccessor;

    let window_weak = window.as_weak();
    let _ = slint::spawn_local(async move {
        let Some(window) = window_weak.upgrade() else {
            return;
        };

        let Ok(winit_window) = window.window().winit_window().await else {
            return;
        };

        let icon = window.get_window_icon();
        if let Some(rgba) = icon.to_rgba8()
            && rgba.width() == rgba.height()
            && rgba.width() > 0
            && wayland::apply_toplevel_icon(
                &winit_window,
                icon_name,
                rgba.as_bytes(),
                rgba.width(),
            )
            .is_ok()
        {
            winit_window.request_redraw();
        }

        // Release our temporary Arc<winit::window::Window> immediately so hiding/closing
        // the Slint window is never blocked by an external reference.
        drop(winit_window);
    });
}

#[cfg(not(target_os = "linux"))]
pub fn install_wayland_toplevel_icon(_window: &crate::ui::MainWindow, _icon_name: &'static str) {}

#[cfg(target_os = "linux")]
mod wayland {
    use std::fs::{File, OpenOptions};
    use std::io::Write;
    use std::os::fd::AsFd;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use raw_window_handle::{
        HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
    };
    use slint::winit_030::winit::platform::wayland::WindowExtWayland;
    use slint::winit_030::winit::window::Window as WinitWindow;
    use wayland_client::backend::{Backend, ObjectId};
    use wayland_client::protocol::wl_buffer::WlBuffer;
    use wayland_client::protocol::wl_registry::{self, WlRegistry};
    use wayland_client::protocol::wl_shm::{self, WlShm};
    use wayland_client::protocol::wl_shm_pool::WlShmPool;
    use wayland_client::protocol::wl_surface::WlSurface;
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
    use wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel;
    use wayland_protocols::xdg::toplevel_icon::v1::client::xdg_toplevel_icon_manager_v1::{
        self, XdgToplevelIconManagerV1,
    };
    use wayland_protocols::xdg::toplevel_icon::v1::client::xdg_toplevel_icon_v1::XdgToplevelIconV1;

    use super::{downsample_rgba8_square, rgba8_to_premultiplied_argb8888, select_icon_sizes};

    #[derive(Default)]
    struct IconProtocolState {
        shm: Option<WlShm>,
        icon_manager: Option<XdgToplevelIconManagerV1>,
        preferred_sizes: Vec<u32>,
    }

    impl Dispatch<WlRegistry, ()> for IconProtocolState {
        fn event(
            state: &mut Self,
            registry: &WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
            {
                if interface == WlShm::interface().name && state.shm.is_none() {
                    state.shm = Some(registry.bind::<WlShm, _, _>(name, version.min(1), qh, ()));
                } else if interface == XdgToplevelIconManagerV1::interface().name
                    && state.icon_manager.is_none()
                {
                    state.icon_manager = Some(registry.bind::<XdgToplevelIconManagerV1, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    ));
                }
            }
        }
    }

    impl Dispatch<WlShm, ()> for IconProtocolState {
        fn event(
            _: &mut Self,
            _: &WlShm,
            _: wl_shm::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<WlShmPool, ()> for IconProtocolState {
        fn event(
            _: &mut Self,
            _: &WlShmPool,
            _: <WlShmPool as Proxy>::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<WlBuffer, ()> for IconProtocolState {
        fn event(
            _: &mut Self,
            _: &WlBuffer,
            _: <WlBuffer as Proxy>::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<XdgToplevelIconManagerV1, ()> for IconProtocolState {
        fn event(
            state: &mut Self,
            _: &XdgToplevelIconManagerV1,
            event: xdg_toplevel_icon_manager_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let xdg_toplevel_icon_manager_v1::Event::IconSize { size } = event
                && size > 0
            {
                state.preferred_sizes.push(size as u32);
            }
        }
    }

    impl Dispatch<XdgToplevelIconV1, ()> for IconProtocolState {
        fn event(
            _: &mut Self,
            _: &XdgToplevelIconV1,
            _: <XdgToplevelIconV1 as Proxy>::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    fn create_unlinked_shm_file(bytes: &[u8]) -> std::io::Result<File> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);

        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);

        let pid = std::process::id();
        for _ in 0..32 {
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = dir.join(format!("calc01-pro-wl-icon-{pid}-{seq}.shm"));
            match OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    let _ = std::fs::remove_file(&path);
                    file.write_all(bytes)?;
                    file.flush()?;
                    return Ok(file);
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }

        Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "failed to allocate unique Wayland shm file",
        ))
    }

    /// Attaches the embedded CALC-01 PRO icon to a Wayland `winit::window::Window` using
    /// the standard `xdg-toplevel-icon-v1` protocol.
    pub fn apply_toplevel_icon(
        winit_window: &WinitWindow,
        icon_name: &str,
        rgba_pixels: &[u8],
        source_size: u32,
    ) -> Result<(), String> {
        let display_handle = winit_window
            .display_handle()
            .map_err(|e| format!("display handle unavailable: {e}"))?;
        let window_handle = winit_window
            .window_handle()
            .map_err(|e| format!("window handle unavailable: {e}"))?;

        let RawDisplayHandle::Wayland(wl_display) = display_handle.as_raw() else {
            return Err("not a Wayland display".into());
        };
        let RawWindowHandle::Wayland(wl_window) = window_handle.as_raw() else {
            return Err("not a Wayland window".into());
        };
        let Some(toplevel_ptr) = winit_window.xdg_toplevel() else {
            return Err("xdg_toplevel handle unavailable".into());
        };

        // SAFETY: `winit_window` is alive for the entire duration of this function, so its
        // Wayland `wl_display`, `wl_surface`, and `xdg_toplevel` C pointers are valid.
        // `from_foreign_display` borrows the display without taking ownership and creates
        // a private Wayland event queue so winit's own event queue is untouched.
        let backend = unsafe { Backend::from_foreign_display(wl_display.display.as_ptr().cast()) };
        let conn = Connection::from_backend(backend);

        let toplevel_id = unsafe {
            ObjectId::from_ptr(XdgToplevel::interface(), toplevel_ptr.as_ptr().cast())
                .map_err(|e| format!("invalid xdg_toplevel proxy: {e}"))?
        };
        let toplevel = XdgToplevel::from_id(&conn, toplevel_id)
            .map_err(|e| format!("failed to wrap xdg_toplevel proxy: {e}"))?;

        let surface_id = unsafe {
            ObjectId::from_ptr(WlSurface::interface(), wl_window.surface.as_ptr().cast())
                .map_err(|e| format!("invalid wl_surface proxy: {e}"))?
        };
        let surface = WlSurface::from_id(&conn, surface_id)
            .map_err(|e| format!("failed to wrap wl_surface proxy: {e}"))?;

        let mut event_queue = conn.new_event_queue::<IconProtocolState>();
        let qh = event_queue.handle();
        let mut state = IconProtocolState::default();

        let _registry = conn.display().get_registry(&qh, ());
        event_queue
            .roundtrip(&mut state)
            .map_err(|e| format!("Wayland registry roundtrip failed: {e}"))?;

        let (Some(shm), Some(icon_manager)) = (state.shm.clone(), state.icon_manager.clone()) else {
            return Err("compositor does not advertise xdg_toplevel_icon_manager_v1".into());
        };

        // Receive preferred `icon_size` events + `done` from `xdg_toplevel_icon_manager_v1`.
        event_queue
            .roundtrip(&mut state)
            .map_err(|e| format!("Wayland icon_manager roundtrip failed: {e}"))?;

        let target_sizes = select_icon_sizes(&state.preferred_sizes, source_size);
        if target_sizes.is_empty() {
            return Err("no valid icon sizes selected".into());
        }

        // Pack all target square sizes into one anonymous wl_shm_pool.
        let mut shm_bytes = Vec::new();
        let mut layout: Vec<(i32, i32)> = Vec::with_capacity(target_sizes.len());
        for size in target_sizes {
            let offset = i32::try_from(shm_bytes.len())
                .map_err(|_| "icon shm pool offset overflow".to_string())?;
            let resized = downsample_rgba8_square(rgba_pixels, source_size, size);
            let argb = rgba8_to_premultiplied_argb8888(&resized);
            shm_bytes.extend_from_slice(&argb);
            layout.push((offset, size as i32));
        }

        let pool_size =
            i32::try_from(shm_bytes.len()).map_err(|_| "icon shm pool size overflow".to_string())?;
        let shm_file = create_unlinked_shm_file(&shm_bytes)
            .map_err(|e| format!("failed to create Wayland shm file: {e}"))?;

        let pool = shm.create_pool(shm_file.as_fd(), pool_size, &qh, ());
        let mut buffers = Vec::with_capacity(layout.len());
        for (offset, size) in layout {
            let stride = size * 4;
            let buffer = pool.create_buffer(offset, size, size, stride, wl_shm::Format::Argb8888, &qh, ());
            buffers.push(buffer);
        }

        let icon = icon_manager.create_icon(&qh, ());
        icon.set_name(icon_name.to_string());
        for buffer in &buffers {
            icon.add_buffer(buffer, 1);
        }

        icon_manager.set_icon(&toplevel, Some(&icon));
        surface.commit();
        event_queue
            .roundtrip(&mut state)
            .map_err(|e| format!("Wayland set_icon commit roundtrip failed: {e}"))?;

        // Per xdg-toplevel-icon-v1 spec: after `set_icon` and commit, the icon object may be
        // destroyed without clearing the toplevel's icon, and buffers may be destroyed once
        // the icon object is destroyed.
        icon.destroy();
        for buffer in buffers {
            buffer.destroy();
        }
        pool.destroy();
        icon_manager.destroy();
        let _ = event_queue.roundtrip(&mut state);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{APP_ICON_SIZE_PX, LINUX_APP_ID, LINUX_DESKTOP_ENTRY_PATH, LINUX_ICON_NAME};
    use std::fs;
    use std::path::Path;

    #[test]
    fn rgba8_to_premultiplied_argb8888_handles_opaque_transparent_and_semi_transparent_pixels() {
        // Pixels:
        // 1. Fully opaque orange (#F57C1F, a=255) -> LE bytes [0x1F, 0x7C, 0xF5, 0xFF]
        // 2. Fully transparent white (#FFFFFF, a=0) -> LE bytes [0x00, 0x00, 0x00, 0x00]
        // 3. Half-transparent cyan (#64C8FF, a=128) -> premultiplied [b=128, g=100, r=50, a=128]
        let rgba = [
            0xF5, 0x7C, 0x1F, 0xFF, // opaque
            0xFF, 0xFF, 0xFF, 0x00, // transparent
            100, 200, 255, 128, // semi-transparent
        ];
        let argb = rgba8_to_premultiplied_argb8888(&rgba);
        assert_eq!(
            argb,
            vec![
                0x1F, 0x7C, 0xF5, 0xFF, //
                0x00, 0x00, 0x00, 0x00, //
                128, 100, 50, 128,
            ]
        );
    }

    #[test]
    fn downsample_rgba8_square_preserves_transparent_corners_and_averages_opaque_blocks() {
        // 4x4 image: top-left 2x2 is transparent, top-right 2x2 is solid orange,
        // bottom-left 2x2 is solid teal, bottom-right 2x2 is half transparent / half white.
        let mut src = vec![0u8; 4 * 4 * 4];
        let mut set_px = |x: usize, y: usize, px: [u8; 4]| {
            let off = (y * 4 + x) * 4;
            src[off..off + 4].copy_from_slice(&px);
        };

        for y in 0..2 {
            for x in 2..4 {
                set_px(x, y, [0xF5, 0x7C, 0x1F, 0xFF]);
            }
        }
        for y in 2..4 {
            for x in 0..2 {
                set_px(x, y, [0x16, 0xB5, 0xC0, 0xFF]);
            }
        }
        set_px(2, 2, [0xFF, 0xFF, 0xFF, 0xFF]);
        set_px(3, 3, [0xFF, 0xFF, 0xFF, 0xFF]);

        let dst = downsample_rgba8_square(&src, 4, 2);
        assert_eq!(dst.len(), 2 * 2 * 4);

        // Top-left: transparent
        assert_eq!(&dst[0..4], &[0, 0, 0, 0]);
        // Top-right: solid orange
        assert_eq!(&dst[4..8], &[0xF5, 0x7C, 0x1F, 0xFF]);
        // Bottom-left: solid teal
        assert_eq!(&dst[8..12], &[0x16, 0xB5, 0xC0, 0xFF]);
        // Bottom-right: premultiplied average keeps pure white RGB with ~50% alpha (no dark halo)
        assert_eq!(&dst[12..15], &[0xFF, 0xFF, 0xFF]);
        assert!((i16::from(dst[15]) - 128).abs() <= 1);

        // Same size returns exact copy
        assert_eq!(downsample_rgba8_square(&src, 4, 4), src);
    }

    #[test]
    fn select_icon_sizes_handles_empty_preferred_and_out_of_range_hints() {
        assert_eq!(
            select_icon_sizes(&[], APP_ICON_SIZE_PX),
            vec![32, 48, 64, 128, 256]
        );
        assert_eq!(
            select_icon_sizes(&[64, 32, 64, 512, 8], APP_ICON_SIZE_PX),
            vec![32, 64, 256]
        );
        assert_eq!(
            select_icon_sizes(&[16, 24, 32, 48, 64, 128, 256], APP_ICON_SIZE_PX),
            vec![16, 24, 32, 48, 64, 128, 256]
        );
        assert!(select_icon_sizes(&[32, 64], 0).is_empty());
    }

    #[test]
    fn linux_desktop_entry_matches_xdg_app_id_and_icon_name() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let desktop_path = manifest_dir.join(LINUX_DESKTOP_ENTRY_PATH);
        let content = fs::read_to_string(&desktop_path)
            .expect("Linux .desktop entry file must exist");

        assert!(content.contains("[Desktop Entry]"));
        assert!(content.contains("Type=Application"));
        assert!(content.contains("Name=CALC-01 PRO"));
        assert!(content.contains("Exec=calculator"));
        assert!(content.contains(&format!("Icon={LINUX_ICON_NAME}")));
        assert!(content.contains(&format!("StartupWMClass={LINUX_APP_ID}")));
        assert!(content.contains("Categories=Utility;Calculator;"));
        assert!(
            desktop_path
                .file_name()
                .and_then(|f| f.to_str())
                == Some(&format!("{LINUX_APP_ID}.desktop")),
            "desktop entry filename must match LINUX_APP_ID for Wayland/XDG lookup"
        );
    }
}
