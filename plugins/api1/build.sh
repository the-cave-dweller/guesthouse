#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-2.0-or-later
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
revision=$(git -C "$root" rev-parse HEAD)
case "${1:-}" in
    windows) ids=(session-status shared-cpu app-fit plasma-icons rtx-frame-generation work-apps) ;;
    macos) ids=(mac-cores) ;;
    *) echo 'Usage: build.sh windows|macos [new output directory]' >&2; exit 2 ;;
esac
out=${2:-"$root/target/$1-plugins/${revision:0:12}"}
if [[ -e "$out" || -L "$out" ]]; then
    echo "Choose a fresh output directory: $out" >&2
    exit 1
fi
mkdir -p -- "$(dirname "$out")"
stage=$(mktemp -d "$(dirname "$out")/.plugins.XXXXXXXX")
trap 'rm -r -- "$stage"' EXIT
stage=$(realpath "$stage")
mkdir "$stage/packages"
cp -a "$here/sources" "$stage/"
# Keep the patched viewer build isolated from the other helpers.
cache="$root/target/native"
export PLASMA_ICONS_TARGET_DIR=${PLASMA_ICONS_TARGET_DIR:-$cache}
export RTX_FRAME_GENERATION_TARGET_DIR=${RTX_FRAME_GENERATION_TARGET_DIR:-$cache}
export WORK_APPS_TARGET_DIR=${WORK_APPS_TARGET_DIR:-$cache}
for id in "${ids[@]}"; do
    src="$stage/sources/$id-v1"
    if [[ -f "$src/components/required.txt" ]]; then
        bash "$root/plugins/Windows/$id/pack.sh" "$stage/ready"
        while IFS= read -r name; do
            [[ "$name" =~ ^[a-zA-Z0-9_-]+$ ]] || exit 1
            install -Dm755 "$stage/ready/$id/bin/$name" "$src/components/$name/bin/$name"
        done <"$src/components/required.txt"
    fi
    if [[ $id == app-fit && ${SYSTEM_FUSE_ONLY:-0} != 1 ]]; then
        bash "$here/fuse4.sh" "$src"
        python3 -B "$here/pack.py" "$src" "$stage/packages/$id-v1.zip"
    else
        python3 -B "$here/pack.py" "$src" "$stage/packages/$id-v1.zip" --sistema
    fi
done
if [[ "$1" == windows ]]; then
    python3 -B "$here/../pack.py" "$here/../Windows/spatial-game-depth" "$stage/packages/spatial-game-depth.zip"
else
    # Keep preview-only macOS controls distinct from the standard API 1 package.
    for id in display-resolution mac-cores macos-plasma; do
        python3 -B "$here/../pack.py" "$here/../Apple/$id" "$stage/packages/$id-legacy.zip"
    done
fi
(
    cd "$stage/packages"
    for f in *.zip; do unzip -tq "$f"; done
    printf '%s\n' "$revision" >COMMIT
    sha256sum -- *.zip >SHA256SUMS
)
mv -T -- "$stage/packages" "$out"
echo "$out"
