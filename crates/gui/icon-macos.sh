#!/bin/sh
# Regenerate the checked-in master with VITRO=/path/to/vitro sh crates/gui/icon-macos.sh --render
set -eu
cd "$(dirname "$0")"
if [ "${1:-}" = --render ]; then
    exec "${VITRO:-/Applications/Vitro.app/Contents/Resources/vitro}" render AppIcon.icon --platform macos --generation 26 --plain -o AppIcon.png
fi
resources=${1:?Supply the bundle Resources directory}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
setdir="$tmp/AppIcon.iconset"
mkdir -p "$setdir" "$resources"
# Fit the Vitro canvas into the standard macOS icon grid.
sips -z 824 824 AppIcon.png --out "$tmp/art.png" >/dev/null
sips -p 1024 1024 "$tmp/art.png" --out "$resources/AppIcon.png" >/dev/null
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        suffix=
        if [ "$scale" = 2 ]; then suffix=@2x; fi
        pixels=$((size * scale))
        sips -z "$pixels" "$pixels" "$resources/AppIcon.png" \
            --out "$setdir/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$setdir" -o "$resources/AppIcon.icns"
