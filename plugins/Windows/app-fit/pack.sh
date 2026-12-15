#!/usr/bin/env bash
# Build the optional viewer from a clean snapshot, never in the host checkout.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
out=${1:-"$root/target/plugins"}
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
mkdir "$temp/source"
git -C "$root" archive HEAD | tar -x -C "$temp/source"
(
    cd "$temp/source"
    grep -qF 'pub const PROTOCOL_VERSION: u64 = 1;' shared/window-cells/src/message.rs
    grep -qF 'The helper in the guest speaks version {found} of the messages, which this program does not.' linux/app-core/src/app_windows/link.rs
    git apply --no-index --check --whitespace=error "$here/viewer.patch"
    git apply --no-index "$here/viewer.patch"
    export CARGO_TARGET_DIR="${APP_FIT_TARGET_DIR:-$root/target/app-fit-build}"
    cargo test --locked -p guesthouse-screen app_windows
    cargo build --locked --release -p guesthouse-screen
    install -Dm755 "$CARGO_TARGET_DIR/release/guesthouse-screen" "$temp/app-fit/bin/guesthouse-screen"
)
install -m755 "$here/bin/host" "$temp/app-fit/bin/"
install -m644 "$here/plugin.toml" "$here/LICENSE" "$temp/app-fit/"
mkdir -p "$out"
if [[ -e "$out/app-fit" ]]; then echo "Choose a fresh output folder." >&2; exit 1; fi
mv -T "$temp/app-fit" "$out/app-fit"
printf '%s\n' "$out/app-fit"
