#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Link just the personal folder helper against the new FUSE 3 ABI.
# The installed library and the original ZIP are left alone.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${1:?Specify the path of the staged personal helper}
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
cd "$tmp"
archive=fuse-3.18.3.tar.gz
curl -fsSL --retry 3 "https://github.com/libfuse/libfuse/releases/download/fuse-3.18.3/$archive" -o "$archive"
echo "bcd19582c5e30f7fe45dd86a5540e998590aa01903afc7ebcbeea6c8ac5421ee  $archive" | sha256sum -c -
tar -xzf "$archive" --no-same-owner
meson setup --prefix=/usr --libdir=lib --wrap-mode=nodownload -Dutils=false \
    -Dexamples=false -Dtests=false -Denable-io-uring=false build fuse-3.18.3
meson compile -C build fuse3
ln -s fuse-3.18.3/include fuse3
cc -std=c11 -O2 -I. -Ibuild "$here/../Windows/app-fit/personal.c" \
    -Lbuild/lib -lfuse3 -pthread -o personal
readelf -d personal | grep -F 'Shared library: [libfuse3.so.4]'
install -m755 personal "$out"
