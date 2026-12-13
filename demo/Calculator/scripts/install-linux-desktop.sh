#!/usr/bin/env bash
set -euo pipefail

# Installs or removes the CALC-01 PRO Freedesktop .desktop entry and hicolor icons
# on Linux so application launchers, taskbars, docks, and Wayland/X11 window switchers
# resolve the `calc01-pro` app icon cleanly.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd -- "${SCRIPT_DIR}/.." && pwd)"

APP_ID="calc01-pro"
ICON_NAME="calc01-pro"
DATA_DIR="${XDG_DATA_HOME:-${HOME}/.local/share}"
EXEC_PATH=""
UNINSTALL=0

usage() {
    cat <<EOF
Usage: $(basename "$0") [OPTIONS]

Install or uninstall CALC-01 PRO desktop entry and hicolor icons on Linux.

Options:
  --data-dir DIR   Target XDG data directory (default: \${XDG_DATA_HOME:-\$HOME/.local/share})
  --exec PATH      Binary path or command for Exec= in the .desktop file
                   (default: target/release/calculator if built, else 'calculator')
  --uninstall      Remove the installed .desktop entry and hicolor icon files
  -h, --help       Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --data-dir)
            [[ $# -ge 2 ]] || { echo "Error: --data-dir requires an argument" >&2; exit 2; }
            DATA_DIR="$2"
            shift 2
            ;;
        --exec)
            [[ $# -ge 2 ]] || { echo "Error: --exec requires an argument" >&2; exit 2; }
            EXEC_PATH="$2"
            shift 2
            ;;
        --uninstall)
            UNINSTALL=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Error: unknown option '$1'" >&2
            usage >&2
            exit 2
            ;;
    esac
done

APPS_DIR="${DATA_DIR}/applications"
HICOLOR_DIR="${DATA_DIR}/icons/hicolor"
SCALABLE_DIR="${HICOLOR_DIR}/scalable/apps"
PNG_256_DIR="${HICOLOR_DIR}/256x256/apps"

DESKTOP_DEST="${APPS_DIR}/${APP_ID}.desktop"
SVG_DEST="${SCALABLE_DIR}/${ICON_NAME}.svg"
PNG_DEST="${PNG_256_DIR}/${ICON_NAME}.png"

refresh_desktop_caches() {
    if command -v gtk-update-icon-cache >/dev/null 2>&1 && [[ -f "${HICOLOR_DIR}/index.theme" ]]; then
        gtk-update-icon-cache -f -t "${HICOLOR_DIR}" >/dev/null 2>&1 || true
    fi
    if command -v update-desktop-database >/dev/null 2>&1 && [[ -d "${APPS_DIR}" ]]; then
        update-desktop-database "${APPS_DIR}" >/dev/null 2>&1 || true
    fi
    if command -v kbuildsycoca6 >/dev/null 2>&1; then
        kbuildsycoca6 >/dev/null 2>&1 || true
    elif command -v kbuildsycoca5 >/dev/null 2>&1; then
        kbuildsycoca5 >/dev/null 2>&1 || true
    fi
}

if [[ "${UNINSTALL}" -eq 1 ]]; then
    rm -f "${DESKTOP_DEST}" "${SVG_DEST}" "${PNG_DEST}"
    refresh_desktop_caches
    echo "Removed CALC-01 PRO desktop entry and icons from ${DATA_DIR}"
    exit 0
fi

if [[ -z "${EXEC_PATH}" ]]; then
    if [[ -x "${PROJECT_DIR}/target/release/calculator" ]]; then
        EXEC_PATH="${PROJECT_DIR}/target/release/calculator"
    else
        EXEC_PATH="calculator"
    fi
fi

mkdir -p "${APPS_DIR}" "${SCALABLE_DIR}" "${PNG_256_DIR}"

install -m 644 "${PROJECT_DIR}/assets/icons/calc01-pro.svg" "${SVG_DEST}"
install -m 644 "${PROJECT_DIR}/assets/icons/calc01-pro.png" "${PNG_DEST}"

ESCAPED_EXEC="$(printf '%s\n' "${EXEC_PATH}" | sed 's/[&|\\]/\\&/g')"
sed "s|^Exec=.*|Exec=${ESCAPED_EXEC}|" \
    "${PROJECT_DIR}/assets/linux/${APP_ID}.desktop" > "${DESKTOP_DEST}"
chmod 644 "${DESKTOP_DEST}"

refresh_desktop_caches

echo "Installed CALC-01 PRO Linux desktop integration into ${DATA_DIR}:"
echo "  Desktop entry: ${DESKTOP_DEST} (Exec=${EXEC_PATH})"
echo "  Scalable icon: ${SVG_DEST}"
echo "  256x256 icon:  ${PNG_DEST}"
