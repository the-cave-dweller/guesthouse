#!/bin/sh
# Run as the release builder before archiving the Linux payload.
# Arguments are trusted build outputs. Never run this on a downloaded plugin.
set -eu
[ "$#" = 3 ] || { echo "usage: $0 BASE_STAGE MEDIA_QEMU OUTPUT_ZIP" >&2; exit 2; }
repo=$(CDPATH='' cd -- "$(dirname "$0")/.." && pwd)
dir=$1/qemu/build
base=$dir/qemu-system-x86_64
[ -x "$base" ] && [ -x "$2" ] && [ ! -e "$3" ] || {
    echo "Expected a base payload, a second QEMU and a new output filename." >&2
    exit 1
}
scratch=$(mktemp -d "$dir/.pair.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$scratch/virtual-usb/runtime"
cp -R "$repo/plugins/Windows/virtual-usb/." "$scratch/virtual-usb/"
image=$scratch/virtual-usb/runtime/virtual-media.bin
cp "$2" "$image"
chmod 700 "$image"
ln -s ../lib "$scratch/lib"
# Test against the libraries the installed sibling will actually load.
cp "$image" "$scratch/qemu"
original=$("$base" -no-user-config -nodefaults -device help)
extended=$("$scratch/qemu" -no-user-config -nodefaults -device help)
for model in guesthouse-usb-mic guesthouse-usb-camera; do
    case "$original" in *"name \"$model\","*) echo "Expected a base QEMU without $model." >&2; exit 1 ;; esac
    case "$extended" in *"name \"$model\","*) ;; *) echo "Missing $model." >&2; exit 1 ;; esac
done
[ "$(wc -c <"$image")" -le 134217728 ] && [ "$(wc -c <"$base")" -le 134217728 ] || {
    echo "Strip the QEMU binaries before pairing (128 MiB limit)." >&2
    exit 1
}
chmod 600 "$image"
printf '%s %s\n' "$(sha256sum <"$base" | cut -d' ' -f1)" "$(sha256sum <"$image" | cut -d' ' -f1)" >"$scratch/virtual-media.sha256"
python3 -B "$repo/plugins/pack.py" "$scratch/virtual-usb" "$3"
mv "$scratch/virtual-media.sha256" "$dir/virtual-media.sha256"
