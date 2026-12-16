#!/usr/bin/env bash
# Build against the same fork revision as the host, outside its checkout.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
out=${1:-"$root/target/plugins"}
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
mkdir "$temp/source"
git -C "$root" archive HEAD | tar -x -C "$temp/source"
install -Dm644 "$here/storage_info.rs" "$temp/source/linux/app-core/examples/storage_info.rs"
(
    cd "$temp/source"
    export CARGO_TARGET_DIR="${STORAGE_TARGET_DIR:-$root/target/storage-build}"
    cargo test --locked -p guesthouse-app-core --example storage_info
    cargo build --locked --release -p guesthouse-app-core --example storage_info
    install -Dm755 "$CARGO_TARGET_DIR/release/examples/storage_info" "$temp/dynamic-storage/bin/storage_info"
)
install -m755 "$here/bin/host" "$temp/dynamic-storage/bin/"
install -m644 "$here/plugin.toml" "$here/LICENSE" "$temp/dynamic-storage/"
mkdir -p "$out"
if [[ -e "$out/dynamic-storage" ]]; then echo "Choose a fresh output folder." >&2; exit 1; fi
mv -T "$temp/dynamic-storage" "$out/dynamic-storage"
