# Building the Guesthouse plugin fork

[Installation and usage](GUIDE.md) · [Plugin API](../docs/plugins.md) · [Release downloads](https://github.com/the-cave-dweller/guesthouse/releases/tag/plugins-preview-0.20.1-2)

These instructions target the **Linux x86-64 host** with **Windows and macOS guests** in Plugins preview 2. Pick the smallest build that fits your goal.

| Goal | What to build |
|---|---|
| Run the preview on your PC | Use the Linux archive and individual ZIPs from Releases. No compiler is needed. |
| Test the plugin API or change the UI | Build the Linux host from the checkout. |
| Package the nine Windows plugin ZIPs | Run the plugin packer in a Git checkout. This step needs no VM, GPU or QEMU build. |
| Package both macOS guest ZIPs | Use Git, Bash and Python 3.11 or newer on Linux. No VM or compiler is needed. |
| Distribute a Linux build with optional camera and microphone sharing | Build the base payload, pair the second QEMU and then package the release. |

## Which build to test

Use `main` for the full catalog and [modular packaging](README.md#bundle-private-dependencies). The [API guide](../docs/plugins.md#choosing-a-host) lists the interfaces in each review branch. For a local packaging check, run `python3 -B plugins/tests/test_components.py`. On Linux with a C compiler it also loads two different private libraries with the same filename. The [paired QEMU test](../qemu/README.md#pair-a-virtual-usb-zip-with-a-release) requires the matching release directory and ZIP. It runs without booting a guest.

## Get the matching source

Use Bash on Linux and a fresh directory. For the current catalog, private components and diagnostics, clone `main`.

```sh
git clone --branch main --single-branch https://github.com/the-cave-dweller/guesthouse.git
cd guesthouse
git rev-parse HEAD
```

To reproduce Preview 2, use the following commands in a separate directory. The catalog and release packers read committed files. Commit your own changes locally before packaging.

```sh
git clone --branch plugins-preview-0.20.1-2 --single-branch \
  https://github.com/the-cave-dweller/guesthouse.git
cd guesthouse
git rev-parse HEAD
git status --short
```

The release also includes `guesthouse-0.20.1-plugins.2-source.tar.xz` with Rust crates, the base QEMU tree, the optional patches and virglrenderer. See `PLUGIN-PREVIEW-BUILD.md` in that archive for the preview's build flags. The separate `guesthouse-0.20.1-bundled-source.tar` contains library and firmware sources. Use a Git checkout for the commands below.

## Prepare the Linux build environment

The workspace requires Rust 1.100 or later. Use rustup and the toolchain pinned in the window build image. On Ubuntu 24.04, install the host and plugin build dependencies first.

```sh
sudo apt-get update
sudo apt-get install -y build-essential git pkg-config python3 unzip xz-utils \
  libfuse3-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev \
  libfreetype-dev libfontconfig-dev libwayland-dev libdbus-1-dev libssl-dev
toolchain=$(sed -n 's/^ARG RUST_TOOLCHAIN=//p' packaging/Containerfile.window)
rustup toolchain install "$toolchain" --profile minimal
export RUSTUP_TOOLCHAIN="$toolchain"
rustc --version
python3 --version
```

Python 3.11 or newer is required for packaging. Use an ordinary desktop account for Cargo and the packers. Other distributions need the equivalent development libraries. The [test workflow](../.github/workflows/checks.yml) lists the extra tools used by the full test suite.

## Build and test the Linux host

Run these commands from the repository root. The app-core package provides `guesthouse-vm` and `guesthouse-plugin-host`. Keep the helpers in the same build directory as the application.

```sh
cargo build --locked -p guesthouse-app-core -p guesthouse-daemon \
  -p guesthouse-clock-helper -p guesthouse-screen -p guesthouse-app
cargo test --locked -p guesthouse-plugins-core
cargo test --locked -p guesthouse-app-core --test guest_files
cargo test --locked --workspace
```

To open the development UI, run `cargo run --locked -p guesthouse-app`. This uses your user account and can see existing machines. Running a VM also needs Guesthouse's QEMU and guest payload. Use the packaged installation for regular use. Tests that require a particular binary or device can be marked ignored.

## Build the plugin ZIPs

From a clean Git checkout, choose a fresh output directory. The public package list is explicit in `plugins/Windows/pack-all.sh`. A new manifest alone does not publish a plugin. The packer builds the viewer and helper binaries, prepares both PC Workspace variants, checks the archives and writes checksums.

```sh
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_PROFILE_RELEASE_STRIP=symbols
export CARGO_PROFILE_TEST_DEBUG=0
out=$(mktemp -d /var/tmp/guesthouse-plugins.XXXXXXXX)
bash plugins/Windows/pack-all.sh "$out/windows"
(cd "$out/windows" && sha256sum -c SHA256SUMS && cat COMMIT)
```

The Plasma viewer builds in an `app-fit-overlay` subdirectory of the configured build cache. It patches the window metadata types in a temporary checkout. Keeping those artifacts separate lets the stock host and the other plugins build in any order.

The same job runs under [Windows plugin ZIPs](https://github.com/the-cave-dweller/guesthouse/actions/workflows/windows-plugins.yml). Extract the outer artifact once. Install the individual ZIPs in Guesthouse. Choose one PC Workspace variant. The generated `virtual-usb.zip` contains only the plugin and works with a host that already has the capture models. The paired release ZIP also contains the optional QEMU binary.

## Package plugins for macOS guests

From the Git checkout, run the companion tests and build the two ZIPs from the same commit.

```sh
out=$(mktemp -d /var/tmp/guesthouse-macos.XXXXXXXX)
bash plugins/Apple/pack-all.sh "$out/mac"
(cd "$out/mac" && sha256sum -c SHA256SUMS && cat COMMIT)
```

The [macOS guest plugin ZIPs workflow](https://github.com/the-cave-dweller/guesthouse/actions/workflows/macos-plugins.yml) produces the same two packages. Both require the Linux host with `host_controls.macos` at version 1. A real Mac guest also needs the [macOS support component](../docs/macos.md). Packaging and unit tests work without it.

## Build the Linux payload

This section uses the repository's build images. Install Podman or Docker and use a fresh output path without spaces. The first build downloads toolchains, sources and Windows dependencies. Set `BUILD_JOBS` to limit parallel work. Keep the checkout clean throughout.

For the full Windows display driver, use a trusted build from the [Windows display driver instructions](../guest/drivers/windows-display/BUILDING.md) or the `display-driver` directory from the verified Linux preview archive. In this example, extract that archive alongside the Git checkout first. The driver directory must contain a built DLL and a processed INF.

```sh
build=$(mktemp -d /var/tmp/guesthouse-build.XXXXXXXX)
driver=$(realpath ../guesthouse-0.20.1-plugins.2-x86_64/display-driver)
export BUILD_JOBS=4
sh packaging/build-release.sh --out "$build/base" --display-driver "$driver" check-driver
GUESTHOUSE_USB_CAPTURE=0 sh packaging/build-in-images.sh \
  --out "$build/base" --display-driver "$driver" qemu app window
```

For a normal build, continue directly to **Package and verify**. For a paired build, complete the following section first. Both use the same base QEMU. Neither requires camera or microphone hardware to compile.

## Add optional Virtual USB support

Use the same checkout and a second output tree. The extra USB video and audio models are compiled only into the media variant. The Linux host selects that variant at VM startup for a machine with an approved, enabled Virtual USB plugin.

```sh
GUESTHOUSE_USB_CAPTURE=1 sh packaging/build-in-images.sh --out "$build/media" qemu
base="$build/base/stage/qemu/build/qemu-system-x86_64"
media="$build/media/stage/qemu/build/qemu-system-x86_64"
strip --strip-unneeded "$base" "$media"
sh packaging/pair-virtual-usb.sh "$build/base/stage" "$media" "$build/virtual-usb.zip"
GUESTHOUSE_TEST_PROGRAM="$build/base/stage" \
GUESTHOUSE_TEST_USB_ZIP="$build/virtual-usb.zip" \
cargo test --locked --lib -p guesthouse-app-core virtual_media_release_install -- --ignored
```

Pair only trusted outputs. The script checks which devices each executable offers and writes `qemu/build/virtual-media.sha256` into the base stage. It requires a new ZIP path. Changing either binary invalidates the pair. Running the QEMU stage again clears the pairing file. Repeat pairing before archiving if you rebuild. See the [USB test instructions](../qemu/README.md#usb-capture-on-a-linux-host) for synthetic xHCI transfers and hotplug tests.

## Package and verify

Run the remaining stages with the **base** output directory. The payload stage creates the program archive, including the pairing file when present. The source stage produces the source archive and checksums. Guesthouse Tools are unsigned unless a matching signed set is supplied through `--tools`.

```sh
GUESTHOUSE_USB_CAPTURE=0 sh packaging/build-in-images.sh \
  --out "$build/base" --display-driver "$driver" installer-libs bundled payload source
(cd "$build/base" && sha256sum -c SHA256SUMS)
tar -tf "$build/base/guesthouse-0.20.1-x86_64.tar.xz" | grep -E '/(RELEASE|guesthouse-plugin-host|virtual-media.sha256)$'
```

The local packer uses the workspace version. The public preview adds `-plugins.1` to its archive and extracted directory names. For the paired build, check the archive contains `virtual-media.sha256` and distribute **only** the paired `$build/virtual-usb.zip` in place of the plugin-only ZIP. Include checksums for every file you distribute, along with the matching sources and licenses.

Extract the result into a new directory and try the installer plan before making any changes.

```sh
mkdir "$build/check"
tar -xf "$build/base/guesthouse-0.20.1-x86_64.tar.xz" -C "$build/check"
(cd "$build/check/guesthouse-0.20.1-x86_64" && sh ./install.sh --linux --dry-run --payload="$PWD")
```

For installation, approval, a real capture test and removal, follow the [user guide](GUIDE.md). A passing USB test verifies the model and host selection. It cannot establish whether a particular physical camera, driver or application permits concurrent capture.
