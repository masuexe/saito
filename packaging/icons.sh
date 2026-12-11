#!/usr/bin/env bash
# The app's icons, made from docs/logo/saito-icon.svg (or docs/logo/saito-canary-icon.png with --canary):
#
#   <out>/png/<n>x<n>.png   full bleed, 16 to 512 pixels (Linux's hicolor sizes, and the iPhone's and iPad's: 120,
#                           152, 167, 180)
#   <out>/saito.ico         full bleed, 16 to 256 pixels (the Windows program and its installer)
#   <out>/saito.iconset/    macOS's set for iconutil: the rounded square on Apple's grid (824 of 1024, centered,
#                           a transparent margin around it), so that it is no larger than other apps in the Dock
#
# Needs rsvg-convert (librsvg, for SVG sources) and ImageMagick (`magick`, or version 6's `convert`).
#
#   packaging/icons.sh [--canary] [--source <path>] <out>
set -euo pipefail

canary=${SAITO_CANARY:-0}
source_override=${SAITO_ICON_SOURCE:-}
while [ $# -gt 0 ]; do
    case "$1" in
        --canary) canary=1; shift ;;
        --source) source_override=${2:?--source requires a path}; shift 2 ;;
        --) shift; break ;;
        -*) echo "unknown option: $1" >&2; exit 2 ;;
        *) break ;;
    esac
done

out=${1:?usage: packaging/icons.sh [--canary] [--source <path>] <out-dir>}
root=$(cd "$(dirname "$0")/.." && pwd)
if [ -n "$source_override" ]; then
    src=$source_override
elif [ "$canary" = "1" ] || [ "$canary" = "true" ]; then
    src=$root/docs/logo/saito-canary-icon.png
else
    src=$root/docs/logo/saito-icon.svg
fi
[ -f "$src" ] || { echo "icon source not found: $src" >&2; exit 1; }

if command -v magick >/dev/null; then im=(magick); else im=(convert); fi
command -v "${im[0]}" >/dev/null || { echo "ImageMagick is needed" >&2; exit 1; }
is_svg=0
case "$src" in
    *.svg|*.SVG) is_svg=1 ;;
esac
if [ "$is_svg" = "1" ]; then
    command -v rsvg-convert >/dev/null || { echo "rsvg-convert is needed (librsvg)" >&2; exit 1; }
fi

mkdir -p "$out/png" "$out/saito.iconset"

render() { # <size> <file>
    if [ "$is_svg" = "1" ]; then
        rsvg-convert --width "$1" --height "$1" --keep-aspect-ratio "$src" --output "$2"
    else
        "${im[@]}" "$src" -background none -gravity center -resize "${1}x${1}" -extent "${1}x${1}" "PNG32:$2"
    fi
}

for size in 16 24 32 48 64 120 128 152 167 180 256 512; do
    render "$size" "$out/png/${size}x${size}.png"
done

ico_files=()
for size in 16 24 32 48 64 128 256; do ico_files+=("$out/png/${size}x${size}.png"); done
"${im[@]}" "${ico_files[@]}" "$out/saito.ico"

# macOS: each size of the set, the artwork at 824/1024 of it, centered on a transparent canvas.
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        px=$((size * scale))
        art=$(( (px * 824 + 512) / 1024 ))
        name=icon_${size}x${size}
        [ "$scale" = 2 ] && name=${name}@2x
        render "$art" "$out/saito.iconset/art.png"
        "${im[@]}" "$out/saito.iconset/art.png" -background none -gravity center -extent "${px}x${px}" "PNG32:$out/saito.iconset/$name.png"
    done
done
rm "$out/saito.iconset/art.png"

echo "icons written to $out"
