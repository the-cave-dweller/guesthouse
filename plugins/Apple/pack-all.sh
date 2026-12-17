#!/usr/bin/env bash
# Publish only named macOS guest packages from the same revision as the host.
set -euo pipefail
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
revision=$(git -C "$root" rev-parse --verify HEAD)
out=${1:-"$root/target/macos-plugins/${revision:0:12}"}
mkdir -p -- "$(dirname "$out")"
out=$(realpath -m -- "$out")
if [[ -e "$out" || -L "$out" ]]; then
    echo "Choose a new output directory: $out" >&2
    exit 1
fi
temp=$(mktemp -d "$(dirname "$out")/.macos-plugins.XXXXXXXX")
trap 'rm -rf -- "$temp"' EXIT
git -C "$root" archive "$revision" plugins/pack.py plugins/Apple | tar -xC "$temp"
cd "$temp"
python3 -B -m unittest discover -s plugins/Apple/tests
mkdir packages
for name in display-resolution mac-cores; do
    python3 -B plugins/pack.py "plugins/Apple/$name" "packages/$name.zip"
    python3 -m zipfile --test "packages/$name.zip"
done
(cd packages && sha256sum -- *.zip >SHA256SUMS && printf '%s\n' "$revision" >COMMIT)
mv -T -- packages "$out"
printf 'macOS guest plugin packages: %s\n' "$out"
