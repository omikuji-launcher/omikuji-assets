#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PORT="${PORT:-8377}"
OUT="$ROOT/modules/target/assets"
OMIKUJI=""
COMPANIONS=""

for repo in "$@"; do
    if [[ -d "$repo/crates/omikuji-module" ]]; then
        OMIKUJI="$repo"
    elif [[ -d "$repo/companions/Rust" ]]; then
        COMPANIONS="$repo"
    else
        echo "$repo is neither the omikuji repo nor the companions one" >&2
        exit 1
    fi
done

build_modules() {
    (cd "$ROOT/modules" && cargo build --release --target wasm32-unknown-unknown "$@")
}

build_with_local_contract() {
    local contract lock saved_lock
    contract="$(realpath -e "$OMIKUJI/crates/omikuji-module")"
    lock="$ROOT/modules/Cargo.lock"
    saved_lock="$(mktemp)"
    cp "$lock" "$saved_lock"
    trap "mv '$saved_lock' '$lock'" EXIT
    build_modules --config "patch.'https://github.com/omikuji-launcher/omikuji'.omikuji-module.path='$contract'"
    mv "$saved_lock" "$lock"
    trap - EXIT
}

if [[ -n "$OMIKUJI" ]]; then
    build_with_local_contract
else
    build_modules
fi

rm -rf "$OUT"
mkdir -p "$OUT/modules"
cp -r "$ROOT/gacha" "$ROOT/runtime" "$OUT/"
cp "$ROOT"/modules/target/wasm32-unknown-unknown/release/*.wasm "$OUT/modules/"

LOCAL="fetch_url = \"http://127.0.0.1:$PORT\""
SETTINGS="${OMIKUJI_ROOT:-${XDG_CONFIG_HOME:-$HOME/.config}/omikuji}/settings.toml"
if [[ -z "${OMIKUJI_ROOT:-}" && ! -f "$SETTINGS" ]]; then
    SETTINGS="${XDG_DATA_HOME:-$HOME/.local/share}/omikuji/settings.toml"
fi

in_assets() {
    LOCAL="$LOCAL" ORIGINAL="${ORIGINAL:-}" awk '
        BEGIN { local = ENVIRON["LOCAL"]; original = ENVIRON["ORIGINAL"] }
        /^\[/ { inside = $0 == "[assets]" }
        '"$1" "$SETTINGS"
}

edit_assets() {
    local edited
    edited="$(in_assets "$1 { print }")"
    printf '%s\n' "$edited" > "$SETTINGS"
}

use_local() {
    edit_assets 'inside && $0 == original { print "#" original; print local; next }'
}

tools_dir() {
    python3 - "$SETTINGS" "${XDG_DATA_HOME:-$HOME/.local/share}/omikuji/components" <<'PY'
import os, sys, tomllib

settings, components = sys.argv[1:]
paths = {}
if os.path.exists(settings):
    with open(settings, "rb") as file:
        paths = tomllib.load(file).get("paths", {})
tools = paths.get("tools_dir") or os.path.join(paths.get("components_dir") or components, "tools")
print(os.path.expandvars(os.path.expanduser(tools)))
PY
}

REVISIONS=()

install_companions() {
    local tag tools exe name
    tag="$(git -C "$COMPANIONS" describe --tags --abbrev=0)"
    tools="$(tools_dir)"
    (cd "$COMPANIONS/companions/Rust" && cargo build --release --workspace)
    for exe in "$COMPANIONS"/companions/Rust/target/x86_64-pc-windows-gnu/release/*.exe; do
        name="$(basename "$exe" .exe)"
        install -D "$exe" "$tools/$name/$name.exe"
        printf '%s' "$tag" > "$tools/$name/revision"
        REVISIONS+=("$tools/$name/revision")
        echo "installed the local $name"
    done
}

restore() {
    edit_assets 'inside && $0 == "#" original { next } inside && $0 == local { print original; next }'
    echo
    echo "restored $SETTINGS, restart omikuji"
}

clean_up() {
    if (( ${#REVISIONS[@]} )); then
        rm -f "${REVISIONS[@]}"
    fi
    if [[ -n "$ORIGINAL" ]]; then
        restore
    fi
    if (( ${#REVISIONS[@]} )); then
        echo "the released companions come back on the next launch"
    fi
}

ORIGINAL=""
if [[ -f "$SETTINGS" ]]; then
    ORIGINAL="$(in_assets 'inside && /^fetch_url/ { print; exit }')"
    if [[ "$ORIGINAL" == "$LOCAL" ]]; then
        ORIGINAL="$(in_assets 'inside && /^#fetch_url/ && $0 != "#" local { print substr($0, 2); exit }')"
    fi
fi

trap clean_up EXIT

if [[ -n "$COMPANIONS" ]]; then
    install_companions
fi

echo
if [[ -n "$ORIGINAL" ]]; then
    use_local
    echo "$SETTINGS uses the local assets until this stops, restart omikuji"
else
    echo "set this in settings.toml and restart omikuji:"
    echo
    echo "[assets]"
    echo "$LOCAL"
fi
echo
python3 -m http.server "$PORT" --bind 127.0.0.1 --directory "$OUT"
