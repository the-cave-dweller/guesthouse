#!/usr/bin/env bash
# Build installable Windows guest plugins from one commit, without picking
# up local config, test output or partial edits in the developer's checkout.
set -euo pipefail
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
revision=$(git -C "$root" rev-parse --verify HEAD)
out=${1:-"$root/target/windows-plugins/${revision:0:12}"}
mkdir -p -- "$(dirname "$out")"
out=$(realpath -m -- "$out")
if [[ -e "$out" || -L "$out" ]]; then
    echo "Choose a new output directory: $out" >&2
    exit 1
fi
temp=$(mktemp -d "$(dirname "$out")/.windows-plugins.XXXXXXXX")
cleanup() {
    git -C "$root" worktree remove --force "$temp/source" 2>/dev/null || true
    rm -rf -- "$temp"
}
trap cleanup EXIT
git -C "$root" worktree add -q --detach "$temp/source" "$revision"
mkdir "$temp/ready" "$temp/packages"
windows="$temp/source/plugins/Windows"
cache=${CARGO_TARGET_DIR:-"$root/target/windows-plugin-build"}
cache=$(realpath -m -- "$cache")
# Only public packages belong in release artifacts. New experiments stay
# local until they are added to the catalog. PC Workspace also has a RAM build.
catalog=(app-fit nvidia-api plasma-icons rtx-frame-generation session-status shared-cpu virtual-usb work-apps)
for name in "${catalog[@]}"; do
    folder="$windows/$name"
    if [[ -f "$folder/pack.sh" ]]; then
        key=${name^^}
        env "${key//-/_}_TARGET_DIR=$cache" bash "$folder/pack.sh" "$temp/ready"
        folder="$temp/ready/$name"
    fi
    python3 -B "$windows/../pack.py" "$folder" "$temp/packages/$name.zip"
done
python3 -B "$windows/pack-memory.py" "$temp/packages/shared-cpu-memory.zip"
(
    cd "$temp/packages"
    for file in *.zip; do unzip -tq "$file"; done
    sha256sum -- *.zip >SHA256SUMS
    printf '%s\n' "$revision" >COMMIT
)
mv -T -- "$temp/packages" "$out"
printf 'Windows plugin packages: %s\n' "$out"
