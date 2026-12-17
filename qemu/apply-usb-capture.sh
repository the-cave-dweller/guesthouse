#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Add the two capture devices to the Linux QEMU tree, leaving its xHCI
# controller and the Mac build unchanged. The source archive and a reused
# build directory may already contain the complete patch.
set -eu
patches=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
tree=$(CDPATH='' cd -- "${1:?expected a QEMU source tree}" && pwd)
adapter=$patches/qemu-usb-capture.patch

# Extracted source bundles have no .git directory. If built inside another
# checkout, git apply must still resolve paths from the QEMU tree.
export GIT_CEILING_DIRECTORIES=${tree%/*}
if [ -f "$tree/hw/usb/guesthouse-capture.h" ] &&
   git -C "$tree" apply --reverse --check "$adapter" 2>/dev/null; then
    exit 0
fi

if [ ! -f "$tree/hw/usb/dev-guesthouse-mic.c" ]; then
    git -C "$tree" apply --include='hw/usb/dev-guesthouse-*.c' \
        "$patches/mac/patches/0016-guesthouse-usb-mic.patch" \
        "$patches/mac/patches/0017-guesthouse-usb-camera.patch"
fi
git -C "$tree" apply "$adapter"
test -f "$tree/hw/usb/guesthouse-capture.h"
