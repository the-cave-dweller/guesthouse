# The QEMU patch

The base Linux build applies `qemu-gpupv.patch` and `qemu-host-loopback.patch`
to QEMU 11.1.3 (commit `005c61c0ef6f`). The optional second build adds
`apply-usb-capture.sh` for the Virtual USB plugin.

For a Windows guest, QEMU knows nothing about any GPU. It offers the guest the devices and VMBus channels it expects on Hyper-V, and passes every packet to a separate daemon over a socket.

For a Linux guest the patch adds a device, `nvfwd`, in `hw/misc/nvfwd`. It forwards the calls of NVIDIA's Linux driver to the host's. `guest/linux/README.md` says how that works.

Two more changes are for a Linux guest on an AMD card. QEMU's D-Bus display reads the guest's GL frames back into shared memory for a viewer that takes no dmabufs, which the app's viewer doesn't, and `-vga virtio` makes the GL device on a GL display, in the VGA's place on the bus.

An Android guest needs one more on the GL device: `resource_uuid=on` makes it answer the guest's requests for a buffer's UUID. Android's allocator asks for one for every buffer it shares, and the guest's kernel refuses those buffers on a GPU that can't answer.

For an AMD card, QEMU shows the guest a virtio GPU on the host's card, through virglrenderer. The distros' virglrenderer has no AMD native context, so it's built from upstream's source first, with native context for AMD and Venus. It needs libdrm 2.4.121 or newer, libepoxy and Mesa's GBM.

An Intel card on the xe driver goes the same way, as an experiment. Upstream's virglrenderer has no renderer for xe, so `virglrenderer-xe.patch` adds one before the build, and its first lines say where it comes from. It needs the kernel's `drm/xe_drm.h`, which Linux 6.8's headers have. [`guest/linux/README.md`](../guest/linux/README.md#an-intel-card-on-xe) says what the guest needs.

```sh
git clone --depth 1 --branch virglrenderer-1.3.0 https://gitlab.freedesktop.org/virgl/virglrenderer.git
git -C virglrenderer apply /path/to/virglrenderer-xe.patch
meson setup virgl-build virglrenderer --prefix="$PWD/virgl" --libdir=lib -Dplatforms=egl -Dvenus=true \
  -Ddrm-renderers=amdgpu-experimental,xe-experimental -Dvideo=false -Dtests=false -Dbuildtype=release
ninja -C virgl-build install

git clone --depth 1 --branch v11.1.3 https://gitlab.com/qemu-project/qemu.git
cd qemu
git am /path/to/qemu-gpupv.patch /path/to/qemu-host-loopback.patch
# Only for the optional media variant
# sh /path/to/apply-usb-capture.sh "$PWD"
mkdir build && cd build
PKG_CONFIG_PATH="$PWD/../../virgl/lib/pkgconfig" ../configure --target-list=x86_64-softmmu --enable-kvm \
  --enable-slirp --enable-dbus-display --enable-pipewire --audio-drv-list=pipewire --enable-libusb \
  --disable-docs --disable-guest-agent --disable-tools --disable-werror --disable-gtk \
  --disable-sdl --enable-opengl --enable-virglrenderer --disable-spice --disable-curses \
  --disable-modules
ninja qemu-system-x86_64 hw/misc/nvfwd/nvfwd-sensord
cp hw/misc/nvfwd/nvfwd-sensord ../../virgl/libexec/virgl_render_server .
```

You'll need QEMU's usual build dependencies. A release comes with QEMU built, so this is only for building it yourself.

To run this QEMU yourself, with the daemon beside it, see [standalone](../docs/standalone.md).

## Pair a Virtual USB ZIP with a release

Build the base and media variants from the same clean checkout on Linux
x86-64 with separate build directories. With a source archive, use two
fresh copies of the source directory because each carries its own QEMU
tree. The default build uses the base variant. A build with
`GUESTHOUSE_USB_CAPTURE=1` can also be used on its own with a plugin-only ZIP.

```sh
sh packaging/build-in-images.sh --out "$PWD/build/base" qemu
GUESTHOUSE_USB_CAPTURE=1 sh packaging/build-in-images.sh --out "$PWD/build/media" qemu
sh packaging/pair-virtual-usb.sh build/base/stage \
    build/media/stage/qemu/build/qemu-system-x86_64 virtual-usb.zip
```

Pair **after** any stripping and the final QEMU build, **before** archiving
the base payload. Use a new ZIP filename. Run the pairing script only on
trusted build outputs. It checks both device lists with the bundled libraries,
packages the media binary as data and records the two SHA-256 values in
`qemu/build/virtual-media.sha256` in the base program. Publish both packages,
their checksums and corresponding sources together. Regenerate the pair
after rebuilding either executable.

Guesthouse selects the sibling only for a Windows machine that has enabled
and approved a package with the `virtual-media` grant. It verifies the base
and the supplied `runtime/virtual-media.bin` against the installed pair,
then atomically caches the verified copy with mode 0700 next to the base
executable as `qemu-system-x86_64-media`. This keeps the same library search
path, firmware and sandbox. The ZIP cannot select an arbitrary executable.
No physical device is attached by the boot process.

A different QEMU path, missing or incompatible data, or an unwritable program
directory without a valid cache leaves the configured QEMU in use. Check
`guesthouse-vm plugins list --json` for the [host controls](../docs/plugins.md#virtual-media-on-linux).
Use the release ZIP and the matching program, approve updates, then shut
down and start the machine. Removing the plugin leaves the inactive cache
until the installation is replaced. After all machines have stopped it is
safe to delete just that cached sibling.

Run the installation test on a trusted pair with no actual guest devices.

```sh
GUESTHOUSE_TEST_PROGRAM="$PWD/build/base/stage" \
GUESTHOUSE_TEST_USB_ZIP="$PWD/virtual-usb.zip" \
cargo test --locked -p guesthouse-app-core --lib virtual_media_release_install -- --ignored
```

## USB capture on a Linux host

`apply-usb-capture.sh` reuses the USB device sources in the Mac host's patches
`0016` and `0017`. The Linux patch adds demand reporting and per-device USB
labels. Keep the script with its sibling patches when building manually.
Neither model opens a host device. Each uses its own full-duplex socket
`chardev`, an optional UTF-8 `product-name` (1 to 126 UTF-16 code units) and
the usual USB `serial` property. Use a stable ASCII serial per virtual input.

| Model | Bytes the producer sends |
| --- | --- |
| `guesthouse-usb-mic` | 48 kHz mono signed 16-bit little-endian PCM |
| `guesthouse-usb-camera` | 640 × 480 packed YUY2 at 30 fps, 614400 bytes per frame |

On a high-speed port the camera offers 640 × 480 at 30 fps. Each
microframe carries up to three 1024-byte transactions, including a
two-byte UVC header per payload. A full-speed hub selects 160 × 120 at
10 fps. The producer always sends complete 640 × 480 frames and QEMU
handles downsampling.

QEMU sends one ASCII byte when a producer connects and whenever USB streaming
changes. `1` requests media and `0` stops it. Treat EOF as a stop. The producer
must also check the user's permission. The media stream has no headers.
On a stop, finish any partial sample or frame with padding or close the
socket. Reconnecting starts a new sample or frame boundary.

The Linux release build checks for both models in the staged binary. To
check a local build, run `./qemu-system-x86_64 -no-user-config -nodefaults -device help | grep guesthouse-usb`.
Both model names must appear. This command enumerates models without
starting a guest or opening a camera or microphone.

Run the synthetic USB tests from the QEMU build directory with
`ninja tests/qtest/usb-hcd-xhci-test` followed by
`QTEST_QEMU_BINARY="$PWD/qemu-system-x86_64" tests/qtest/usb-hcd-xhci-test -p /x86_64/xhci/pci/capture`.

To exercise the permission, hotplug and revocation paths together, run
this test from the Guesthouse checkout. Use a QEMU build with the qtest
accelerator. It uses a private machine with no guest OS or capture devices
on the host.

```sh
GUESTHOUSE_QTEST_QEMU=/path/to/build/qemu-system-x86_64 \
GUESTHOUSE_QTEST_BIOS=/path/to/qemu/pc-bios \
cargo test --locked --lib -p guesthouse-app-core virtual_media_qemu_roundtrip -- --ignored
```

## The host's loopback

`qemu-host-loopback.patch` gives QEMU's user network a setting, `host-loopback=off`, and the app gives it to every machine on that network. With it, 10.0.2.2 and the IPv6 prefix lead to no service on the host's loopback, the guest's packets to a loopback or unspecified address are dropped, and the rest works as usual: the internet, DNS through 10.0.2.3, forwards from the host, which arrive from 10.0.2.2, and the shared folder on 10.0.2.4. One thing doesn't: libslirp refuses the guest's UDP to 10.0.2.2, answers to a UDP forward included, so a UDP forward works only for a sender that isn't on loopback. The remote view sends from this PC's network address for that reason. A restricted network (`restrict=on`) drops all of the guest's UDP, answers too. It sets libslirp's own `disable_host_loopback`. passt has the same rule, with its loopback mapping off. A release's QEMU has the patch, and so do the macOS part's QEMU, which `packaging/build-macos-part.sh` builds from reims-vgpu's tree, the Mac host's (`mac/patches/0007`) and the Proxmox package. At each start the app asks the machine's QEMU whether it knows the setting, and a QEMU that doesn't isn't started: the app says to use the QEMU that comes with Guesthouse or to turn passt on.

## The frame viewer patch

`qemu-gh-frames.patch` sits on top of this one (`git am` it after), and adds a device, `gh-frames`, in `hw/display/gh-frames.c`. It connects to the daemon's frame socket and shows the GPU's picture as a QEMU graphic console, so a libvirt-run machine has a display: the firmware's boot output (the device registers `etc/ramfb`), the Windows boot manager, and then the desktop, all on one channel. It builds with the flags above, `--disable-spice` included - the device talks to QEMU's console layer, not to spice. See [standalone-spicedisplay](../docs/standalone-spicedisplay.md) for a setup that runs it under libvirt, with systemd units, a hook, and what the display costs.

The patch is GPL-2.0-or-later, apart from the tables in `hw/misc/nvfwd`, which come from NVIDIA's open modules and keep NVIDIA's MIT notice.
