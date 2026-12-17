#!/bin/sh
# Makes the example plugin as a user adds it: a folder with its manifest, its program, and its Windows
# service built for Windows, with the SHA-256 of each file of the payload written into the manifest's
# copy. Add the folder it prints with the Plugins card or `guesthouse-vm plugins install FOLDER`.
#
# Usage: plugins/example/pack.sh [OUT]   (the plugin is OUT/example; OUT is target/plugins by default)
# The service is built with cargo for x86_64-pc-windows-gnu, which needs that Rust target and MinGW.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
out=${1:-$repo/target/plugins}
target=x86_64-pc-windows-gnu
plugin=$out/example
payload=$plugin/guest/windows

die() {
    echo "pack.sh: $*" >&2
    exit 1
}

export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$repo/target"}
cargo build --release --locked --manifest-path "$here/echo-service/Cargo.toml" --target "$target" -p guesthouse-example-echo ||
    die "The service didn't build."
built=${CARGO_TARGET_DIR:-$repo/target}/$target/release/example-echo.exe
[ -f "$built" ] || die "cargo built no $built."

[ ! -e "$plugin" ] || die "Choose a new output folder."
mkdir -p "$plugin/bin" "$payload/bin"
cp "$here/bin/example" "$plugin/bin/example"
cp "$built" "$payload/bin/example-echo.exe"
cp "$here/plugin.toml" "$plugin/plugin.toml"
cp "$here/LICENSE" "$plugin/LICENSE"

# Each file of the payload has a line of its own in [guest.windows.sha256], which gets its hash.
file=bin/example-echo.exe
hash=$(sha256sum "$payload/$file" | cut -d ' ' -f 1)
sed "s|^\"$file\" = \"[0-9a-f]*\"\$|\"$file\" = \"$hash\"|" "$plugin/plugin.toml" >"$plugin/plugin.toml.new"
mv "$plugin/plugin.toml.new" "$plugin/plugin.toml"
grep -q "^\"$file\" = \"$hash\"\$" "$plugin/plugin.toml" || die "plugin.toml has no line for $file."
echo "$plugin"
