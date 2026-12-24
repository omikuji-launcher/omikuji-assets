#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
    echo "usage: $0 <folder with images> <output folder>" >&2
    exit 1
fi

IN="$1"
OUT="$2"
MASK="$(dirname "${BASH_SOURCE[0]}")/squircle.png"
SIZE="$(magick identify -format '%wx%h' "$MASK")"

if [[ "$(realpath -m "$IN")" == "$(realpath -m "$OUT")" ]]; then
    echo "the output folder has to be a different one" >&2
    exit 1
fi

mkdir -p "$OUT"
shopt -s nullglob nocaseglob
for image in "$IN"/*.{png,jpg,jpeg,webp,ico}; do
    name="$(basename "${image%.*}").png"
    magick "${image}[0]" -auto-orient -background none \
        -resize "$SIZE^" -gravity center -extent "$SIZE" \
        "$MASK" -compose DstIn -composite -strip "PNG32:$OUT/$name"
    echo "$name (from $(magick identify -format '%wx%h' "${image}[0]"))"
done
