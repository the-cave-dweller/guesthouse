#!/usr/bin/env bash
# Build the optional viewer from a clean snapshot, never in the host checkout.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

# The guest agent uses a shared serial port. Compress only at build time,
# and don't carry the menu implementation on each background refresh.
pack_tray() {
    local destination=$1
    gzip -n -9 -c < "$here/tray.ps1" > "$destination/tray.ps1.gz"
    sed '/^# Begin tray actions$/,/^# End tray actions$/d' "$here/tray.ps1" |
        gzip -n -9 -c > "$destination/tray-list.ps1.gz"
}
if [[ ${1:-} == --tray-sources ]]; then
    pack_tray "${2:?Specify the app-core examples directory}"
    exit
fi

root=$(git -C "$here" rev-parse --show-toplevel)
out=${1:-"$root/target/plugins"}
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
mkdir "$temp/source"
bash "$root/plugins/api1/extract-sdk.sh" "$temp/source"
(
    cd "$temp/source"
    grep -qF 'pub const PROTOCOL_VERSION: u64 = 1;' shared/window-cells/src/message.rs
    grep -qF 'The helper in the guest speaks version {found} of the messages, which this program does not.' linux/app-core/src/app_windows/link.rs
    git apply --no-index --check --whitespace=error "$here/viewer.patch"
    git apply --no-index "$here/viewer.patch"
    # This viewer patches window-cells and its consumers. Even when the caller
    # shares a build cache with the host, their crate layouts must stay separate.
    export CARGO_TARGET_DIR="${APP_FIT_TARGET_DIR:-$root/target/app-fit-build}/app-fit-overlay"
    # Preserve the version 1 wire format and check both readers before
    # packaging the optional viewer against a new Guesthouse checkout.
    cargo test --locked -p guesthouse-window-cells-core --lib
    cargo test --locked -p guesthouse-app-core --test app_windows_lines
    cargo test --locked -p guesthouse-screen app_windows
    mkdir -p linux/app-core/examples
    cp "$here"/{plasma_files.rs,OpenInPlasma.cs,prefer.ps1,gpu.ps1,theme.ps1,defaults.ps1,links.ps1,personal.ps1,drag.ps1,open.ps1,large.ps1,volume.ps1,drive.ps1,player.ps1,end.ps1} linux/app-core/examples/
    pack_tray linux/app-core/examples
    cargo build --locked --release -p guesthouse-screen
    cargo build --locked --release -p guesthouse-app-core --example plasma_files
    install -Dm755 "$CARGO_TARGET_DIR/release/examples/plasma_files" "$temp/app-fit/bin/plasma_files"
    install -Dm755 "$CARGO_TARGET_DIR/release/guesthouse-screen" "$temp/app-fit/bin/guesthouse-screen"
)
fuse_flags=$(pkg-config --cflags --libs fuse3)
read -r -a fuse_options <<< "$fuse_flags"
cc -std=c11 -O2 "$here/personal.c" -o "$temp/app-fit/bin/personal" "${fuse_options[@]}"
install -m644 "$here/bin/"{plasma.py,plasma_host.py,plasma_handlers.py,defaults.py,picker.py,file_types.py} \
    "$here/bin/"{visibility.py,controls.py,notices.py,panel.py,monitor.py,selection.py,folders.py} \
    "$here/bin/"{icons.py,places.py,drag.py,Windows.qml} "$temp/app-fit/bin/"
install -m755 "$here/bin/host" "$temp/app-fit/bin/"
install -m644 "$here/plugin.toml" "$here/requirements.toml" "$here/LICENSE" "$temp/app-fit/"
mkdir -p "$out"
if [[ -e "$out/app-fit" ]]; then echo "Choose a fresh output folder." >&2; exit 1; fi
mv -T "$temp/app-fit" "$out/app-fit"
printf '%s\n' "$out/app-fit"
