#!/usr/bin/env bash
# Build the optional catalogue reader without changing the host checkout.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
out=${1:-"$root/target/plugins"}
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
mkdir "$temp/source"
bash "$root/plugins/api1/extract-sdk.sh" "$temp/source"
install -Dm644 "$here/work_catalog.rs" "$temp/source/linux/app-core/examples/work_catalog.rs"
(
    cd "$temp/source"
    export CARGO_TARGET_DIR="${WORK_APPS_TARGET_DIR:-$root/target/work-apps-build}"
    cargo build --locked --release -p guesthouse-app-core --example work_catalog
    install -Dm755 "$CARGO_TARGET_DIR/release/examples/work_catalog" "$temp/work-apps/bin/work_catalog"
)
install -m755 "$here/bin/host" "$temp/work-apps/bin/"
install -m644 "$here/plugin.toml" "$here/LICENSE" "$temp/work-apps/"
mkdir -p "$out"
mv -T "$temp/work-apps" "$out/work-apps"
