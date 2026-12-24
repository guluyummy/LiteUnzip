#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
[ "$(uname -s)" = Darwin ] || { printf '%s\n' '需要在 macOS 上构建应用包' >&2; exit 1; }
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release -p zip-gui -p zip-list
app="$CARGO_TARGET_DIR/release/轻解压.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers"
install -m 755 "$CARGO_TARGET_DIR/release/zip-list" "$app/Contents/Helpers/zip-list"
install -m 755 "$CARGO_TARGET_DIR/release/zip-gui" "$app/Contents/MacOS/zip-gui"
install -m 644 crates/gui/Info.plist "$app/Contents/Info.plist"
sh crates/gui/icon-macos.sh "$app/Contents/Resources"
if [ -d crates/gui/assets/fonts ]; then
  mkdir -p "$app/Contents/Resources/fonts"
  cp -R crates/gui/assets/fonts/. "$app/Contents/Resources/fonts/"
fi
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app/Contents/Helpers/zip-list"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
printf '%s\n' "$app"
