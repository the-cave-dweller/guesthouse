#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Build a helper for each FUSE 3 ABI. Only the newer library ships as a fallback.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
src=$(realpath "${1:?Specify the staged app-fit-v1 folder}")
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
cd "$tmp"

build_helper() {
    local version=$1 digest=$2 abi=$3 dest=$4
    shift 4
    local dir="fuse-$version"
    curl -fsSL --retry 3 "https://github.com/libfuse/libfuse/releases/download/$dir/$dir.tar.gz" -o "$dir.tar.gz"
    echo "$digest  $dir.tar.gz" | sha256sum -c -
    tar -xzf "$dir.tar.gz" --no-same-owner
    meson setup --prefix=/usr --libdir=lib --wrap-mode=nodownload --buildtype=release \
        -Dutils=false -Dexamples=false -Dtests=false "$@" "build$abi" "$dir"
    meson compile -C "build$abi" fuse3
    ln -s "$tmp/$dir/include" "build$abi/fuse3"
    cc -std=c11 -O2 -Wl,-z,now "-Ibuild$abi" "$here/../Windows/app-fit/personal.c" \
        "-Lbuild$abi/lib" -lfuse3 -pthread -o "personal$abi"
    readelf -d "personal$abi" | grep -F "Shared library: [libfuse3.so.$abi]"
    install -Dm755 "personal$abi" "$dest"
}

primary="$src/components/personal/bin/personal"
if ! readelf -d "$primary" | grep -Fq 'Shared library: [libfuse3.so.3]'; then
    build_helper 3.16.2 f797055d9296b275e981f5f62d4e32e089614fc253d1ef2985851025b8a0ce87 3 "$primary"
fi
extra="$src/components/personal4"
build_helper 3.18.3 bcd19582c5e30f7fe45dd86a5540e998590aa01903afc7ebcbeea6c8ac5421ee 4 \
    "$extra/bin/personal4" -Denable-io-uring=false
cp "$src/components/personal/VERSION" "$extra/VERSION"
echo personal4 >> "$src/components/required.txt"
install -Dm644 build4/lib/libfuse3.so.4 "$extra/lib/libfuse3.so.4"
install -m644 fuse-3.18.3/LGPL2.txt "$extra/lib/libfuse3.so.4.LICENSE"
# Include the complete library sources and Meson files, without unrelated utilities.
tar -czf "$extra/libfuse-3.18.3-source.tar.gz" fuse-3.18.3/{AUTHORS,LICENSE,LGPL2.txt,GPL2.txt,meson.build,meson_options.txt,include,lib}
cat >> "$src/NOTICE" <<'NOTICE'

The personal folder helper can use a private build of libfuse 3.18.3 (LGPL 2.1).
Upstream https://github.com/libfuse/libfuse/releases/tag/fuse-3.18.3
See components/personal4 for the library source, notices and license.
Extract libfuse-3.18.3-source.tar.gz in a fresh directory and run
  meson setup --prefix=/usr --libdir=lib --wrap-mode=nodownload --buildtype=release -Dutils=false -Dexamples=false -Dtests=false -Denable-io-uring=false build fuse-3.18.3
  meson compile -C build fuse3
The fallback library is build/lib/libfuse3.so.4. It is loaded only for the folder helper.
NOTICE
