#!/usr/bin/env bash
set -euo pipefail

SCRIPTS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GACHA="$SCRIPTS/../gacha"
ICONS="$SCRIPTS/icons.json"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fetch() {
    curl -sSfL --retry 3 --connect-timeout 10 --max-time 60 "$@"
}

icon_url() {
    local store="$1" id="$2" country="$3"
    case "$store" in
        apple)
            fetch "https://itunes.apple.com/lookup?id=$id&country=$country" |
                jq -er '.results[0].artworkUrl512 | strings | sub("\\.jpg$"; ".png")'
            ;;
        biligame)
            fetch "https://line1-h5-pc-api.biligame.com/game/detail/gameinfo?game_base_id=$id" |
                jq -er '.data.icon | strings | "https:" + ltrimstr("https:")'
            ;;
        *)
            echo "unknown store $store" >&2
            return 1
            ;;
    esac
}

is_square() {
    local width height
    read -r width height < <(magick identify -format '%w %h\n' "$1[0]") || return 1
    [[ "$width" -eq "$height" && "$width" -ge 256 ]]
}

remember() {
    jq --arg file "$1" --arg current "$2" '.[$file].current = $current' "$ICONS" > "$TMP/icons.json" &&
        cp "$TMP/icons.json" "$ICONS"
}

update() {
    local file="$1" store="$2" id="$3" country="$4" current="$5"
    local url path raw
    url="$(icon_url "$store" "$id" "$country")" || return 1
    path="/${url#https://*/}"
    if [[ "$path" == "$current" && -f "$GACHA/$file" ]]; then
        return 0
    fi

    raw="$TMP/$file"
    mkdir -p "$raw"
    fetch -o "$raw/icon.png" "$url" || return 1
    if ! is_square "$raw/icon.png"; then
        echo "not a square image: $url" >&2
        return 1
    fi
    "$SCRIPTS/squircle.sh" "$raw" "$raw/out" > /dev/null || return 1
    cp "$raw/out/icon.png" "$GACHA/$file" || return 1
    remember "$file" "$path" || return 1
    echo "updated $file"
}

failed=0
while IFS=$'\t' read -r file store id country current; do
    if ! update "$file" "$store" "$id" "$country" "$current"; then
        echo "kept the old $file" >&2
        failed=1
    fi
done < <(jq -r 'to_entries[] | [.key, .value.store, .value.id, .value.country // "us", .value.current // ""] | @tsv' "$ICONS")
exit "$failed"
