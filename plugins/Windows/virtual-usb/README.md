# Virtual USB · Camera and microphone

> Historical preview host notes. For current packages and supported features see the [catalog](../../../README.md).

Use a Linux microphone or camera in a Windows VM while the host keeps the physical device. The guest sees standard USB audio and video devices. Their names follow the source. Their serial numbers are derived identifiers. No physical USB device is detached and hardware identifiers are not cloned.

## Install the paired ZIP

Use the Linux program and `virtual-usb.zip` from the same fork release. Install
the ZIP from **Plugins**, review the permission and enable it before starting
the machine. Guesthouse selects the matching QEMU only at VM startup.
Disabling the plugin immediately revokes the streams and returns the next
cold boot to the base executable. The host keeps all physical devices.
See [verification and troubleshooting](https://github.com/the-cave-dweller/guesthouse-plugins/blob/723d05502a182a37d01156195412f622e302dfdc/qemu/README.md#pair-a-virtual-usb-zip-with-a-release).

A plugin-only ZIP built from this directory also works with an independently
built, capture-enabled QEMU. The release ZIP contains a Linux x86-64 QEMU
binary under `runtime/`. Its GPL source is in the same release's source
archive, including the base tree, patches and build scripts.

## Requirements

- Guesthouse for Linux with API 1, the `virtual-media` capability, a Windows machine with USB ports and the two capture models in [the matching QEMU build](https://github.com/the-cave-dweller/guesthouse-plugins/blob/723d05502a182a37d01156195412f622e302dfdc/qemu/README.md). This plugin requests only `virtual-media`. It cannot ask Guesthouse to detach a physical USB device. An older host without this capability requires a matching host and QEMU build.
- Python 3.10 or later, PySide6, a graphical session, local PipeWire with `pw-dump` and a system-installed session manager. The plugin runs as the desktop user. Linux session permissions still apply.
- GStreamer with `gst-launch-1.0`, `pipewiresrc` supporting `target-object`, `use-bufferpool` and `on-disconnect=error`, raw audio and video conversion, scaling and rate support. MJPEG also needs `gst-inspect-1.0` and `jpegdec`.

## Which sources appear

Selection uses the current PipeWire graph and Linux device metadata. There is no manufacturer allowlist. A valid source must identify its physical endpoint and a session manager the plugin can verify. Supported routes include

- ALSA microphone inputs on USB, PCI or firmware-enumerated platform devices.
- USB Video Class and built-in V4L2 cameras offering raw video or MJPEG. A libcamera source also works when its device numbers identify one verified camera interface.
- A direct BlueZ SCO microphone already in a headset profile, with a verifiable USB Bluetooth adapter. Profile-switching proxies, hidden nodes, A2DP and ambiguous Bluetooth routes are excluded.

The picker excludes all functions and descendants of tracking devices, display controllers and identified protected hubs. An independent camera or microphone on the same upstream hub can still qualify. The plugin never operates a USB hub or opens HID, ALSA or video device nodes.

Game controllers, ambiguous HID functions, virtual sources, loopbacks, unknown routes and exclusive links are excluded. A webcam button or headset controls can qualify when Linux reports only media controls or a dedicated driver without input nodes and verified microphone terminals. For an unnamed USB capture route the picker checks the kernel's cached USB audio descriptors and requires microphone input terminals. A working device may be hidden when Linux cannot verify the route.

## Use

1. Enable the plugin for a Windows machine. Select **Choose camera and microphone** in Plugins.
2. Pick a source and click **Share** for each device. The tray shows waiting and streaming states. Windows applications can now use that device subject to Windows permissions.
3. Use **Disconnect** in the panel or tray to revoke sharing. Closing the panel keeps the selection until disconnection or the plugin session ends. Each new session starts empty.

Capture starts on a Windows USB stream request, including Windows previews. Windows permissions determine which applications may use the shared device. Once the guest stops streaming, the plugin closes its capture pipeline. Another Windows application can keep that stream active. **Disconnect** ends sharing even when Windows still requests data.

The plugin never changes Linux defaults or selects a new profile. It requests nonexclusive capture and discards old converted buffers behind a slow guest. Simultaneous use depends on PipeWire, the driver and the other application. A program that opens hardware directly can still prevent sharing. Windows receives 48 kHz mono PCM and 640 × 480 YUY2 at 30 fps over high-speed USB. Incoming MJPEG is decoded on Linux.

The plugin rechecks selected endpoints in the background, including idle selections, and before every start. Source removal, loss of verification, an exclusive link, a stalled stream or a session change interrupts sharing. Select the source again to resume. Lost host connections release both streams. The Linux capture process also exits if the plugin is killed.

## Check the plugin

From this directory run `python3 -B -m unittest discover -s tests`. The tests use simulated sources, private sockets and GStreamer test data. The full conversion tests use `jpegenc` and `jpegdec` as well. Package plugin.toml, LICENSE, README.md and all files in bin/ including capture_guard.py under a single virtual-usb/ directory. Preserve the executable bit on bin/host.
