#!/usr/bin/env bash
# Rootless installer for the Devvisor AppImage.
#
#   curl -fsSL https://raw.githubusercontent.com/ek7be/devvisor/main/scripts/install-linux.sh -o install-linux.sh
#   bash install-linux.sh
#
# Override DEVVISOR_REPO to install from a fork. Set DEVVISOR_BIN_DIR and
# DEVVISOR_DATA_DIR to change the install locations (both default to $HOME).
set -euo pipefail

REPO="${DEVVISOR_REPO:-ek7be/devvisor}"
BIN_DIR="${DEVVISOR_BIN_DIR:-$HOME/.local/bin}"
DATA_DIR="${DEVVISOR_DATA_DIR:-$HOME/.local/share}"
DESKTOP_DIR="$DATA_DIR/applications"
ICON_DIR="$DATA_DIR/icons/hicolor/128x128/apps"

if ! command -v curl >/dev/null 2>&1; then
  echo "error: curl is required" >&2
  exit 1
fi
if ! command -v python3 >/dev/null 2>&1; then
  echo "error: python3 is required to parse the GitHub release" >&2
  exit 1
fi

if [[ "${1:-}" == "--uninstall" ]]; then
  rm -f "$BIN_DIR/devvisor" "$DESKTOP_DIR/devvisor.desktop" "$ICON_DIR/devvisor.png"
  echo "Devvisor removed. Your settings in \$XDG_CONFIG_HOME/devvisor (or ~/.config/devvisor) were left untouched."
  exit 0
fi

if [[ "$(uname -m)" != "x86_64" ]]; then
  echo "warning: releases currently ship an x86_64 AppImage only; this machine is $(uname -m)." >&2
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "Fetching the latest Devvisor release from $REPO ..."
curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" -o "$tmp/release.json"

mapfile -t urls < <(python3 - "$tmp/release.json" <<'PY'
import json, sys
release = json.load(open(sys.argv[1]))
wanted = ["checksums.txt"]
for asset in release.get("assets", []):
    name = asset["name"]
    if name.endswith(".AppImage") or name in wanted:
        print(f'{name}\t{asset["browser_download_url"]}')
PY
)

appimage_url=""
checksums_url=""
for entry in "${urls[@]}"; do
  name="${entry%%$'\t'*}"
  url="${entry#*$'\t'}"
  case "$name" in
    *.AppImage) appimage_url="$url" ;;
    checksums.txt) checksums_url="$url" ;;
  esac
done

if [[ -z "$appimage_url" ]]; then
  echo "error: no AppImage asset found in the latest release" >&2
  exit 1
fi

appimage_name="${appimage_url##*/}"
echo "Downloading $appimage_name ..."
curl -fL "$appimage_url" -o "$tmp/$appimage_name"

if [[ -n "$checksums_url" ]]; then
  echo "Verifying checksum ..."
  curl -fsSL "$checksums_url" -o "$tmp/checksums.txt"
  expected="$(awk -v f="$appimage_name" '$2 == f || $2 == "./" f { print $1; exit }' "$tmp/checksums.txt")"
  if [[ -z "$expected" ]]; then
    echo "error: $appimage_name is missing from checksums.txt" >&2
    exit 1
  fi
  actual="$(sha256sum "$tmp/$appimage_name" | awk '{ print $1 }')"
  if [[ "$actual" != "$expected" ]]; then
    echo "error: checksum mismatch (expected $expected, got $actual)" >&2
    exit 1
  fi
else
  echo "warning: release has no checksums.txt; download was not verified" >&2
fi

tag="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["tag_name"])' "$tmp/release.json")"

install -Dm755 "$tmp/$appimage_name" "$BIN_DIR/devvisor"
curl -fsSL "https://raw.githubusercontent.com/$REPO/$tag/src-tauri/icons/128x128.png" \
  -o "$tmp/icon.png" && install -Dm644 "$tmp/icon.png" "$ICON_DIR/devvisor.png" || true

mkdir -p "$DESKTOP_DIR"
cat > "$DESKTOP_DIR/devvisor.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Devvisor
Comment=See and manage local dev servers and containers
Exec=$BIN_DIR/devvisor
Icon=devvisor
Categories=Development;Utility;
Terminal=false
NoDisplay=false
EOF
command -v update-desktop-database >/dev/null 2>&1 \
  && update-desktop-database "$DESKTOP_DIR" >/dev/null 2>&1 || true

echo
echo "Devvisor installed to $BIN_DIR/devvisor"
echo "It also needs WebKitGTK 4.1 and an AppIndicator library on the host:"
echo "  Debian/Ubuntu: sudo apt install libwebkit2gtk-4.1-0 libayatana-appindicator3-1"
echo "  Fedora:        sudo dnf install webkit2gtk4.1 libappindicator-gtk3"
echo "  Arch:          sudo pacman -S webkit2gtk-4.1 libappindicator-gtk3"
echo "GNOME needs the AppIndicator extension for the tray icon to appear."
echo "If FUSE is unavailable, run: $BIN_DIR/devvisor --appimage-extract-and-run"
echo "Add $BIN_DIR to your PATH, then launch Devvisor from your app menu."
