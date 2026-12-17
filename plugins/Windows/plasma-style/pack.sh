#!/usr/bin/env bash
# Build the session bridge against a clean Guesthouse checkout.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
out=${1:-"$root/target/plugins"}
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
mkdir "$temp/source"
git -C "$root" archive HEAD | tar -x -C "$temp/source"
mkdir -p "$temp/source/linux/app-core/examples"
cp "$here"/{plasma_style.rs,bridge.ps1,preview.ps1} "$temp/source/linux/app-core/examples/"
(
    cd "$temp/source"
    export CARGO_TARGET_DIR="${PLASMA_STYLE_TARGET_DIR:-$root/target/plasma-style-build}"
    cargo build --locked --release -p guesthouse-app-core --example plasma_style
    install -Dm755 "$CARGO_TARGET_DIR/release/examples/plasma_style" "$temp/plasma-style/bin/plasma_style"
)
install -m755 "$here/bin/host" "$temp/plasma-style/bin/"
install -m644 "$here/../app-fit/bin/adaptive_style.py" "$temp/plasma-style/bin/"
install -m644 "$here/plugin.toml" "$here/LICENSE" "$temp/plasma-style/"
mkdir -p "$out"
if [[ -e "$out/plasma-style" ]]; then echo "Choose a fresh output folder." >&2; exit 1; fi
mv -T "$temp/plasma-style" "$out/plasma-style"
