# Windows guests on Linux

[Installation, settings and removal](../GUIDE.md) · [Build a plugin](../README.md#make-your-first-plugin)

## Download or build the catalog

[Download the release](https://github.com/the-cave-dweller/guesthouse/releases/tag/plugins-preview-0.20.1-2) · [Build the host and plugin ZIPs](../BUILD.md)

On the `main` or `plugins` branch, open **Actions → Windows plugin ZIPs** and download the **windows-plugins-linux-x86_64** artifact from a successful run. Extract the outer archive once. Run `sha256sum -c SHA256SUMS` in the extracted folder and install individual ZIPs in Guesthouse. `COMMIT` identifies the source revision. Choose either `shared-cpu.zip` or `shared-cpu-memory.zip` for PC Workspace. Both variants use the same plugin ID. The workflow produces a portable, plugin-only [Virtual USB](virtual-usb/) ZIP for hosts that already include capture support. For the paired Linux preview use **virtual-usb.zip from Releases**, which also carries its matching QEMU image. [Build a paired ZIP](../../qemu/README.md#pair-a-virtual-usb-zip-with-a-release).

To build locally on Linux, install the Guesthouse build dependencies, the FUSE 3 development headers, Python 3.11 or later and unzip. From the repository root run `bash plugins/Windows/pack-all.sh target/my-zips` with a new output directory. The script uses a clean snapshot of HEAD and leaves local edits out of the packages.

## Individual plugins

| Plugin | What it does | How to package |
|---|---|---|
| [Windows to Plasma Translation Layer](app-fit/) | Wayland windows, optional SDR transparency, color and pointer sharing, Dolphin, Plasma default apps in Windows, folder links, System Monitor and selected app termination | Build the viewer first with its script |
| [Plasma Icons for Windows](plasma-icons/) | Map supported folder and desktop icons for the signed-in user | Build with the plugin’s packaging script |
| [Virtual USB](virtual-usb/) | Share a selected Linux microphone or camera on demand with Windows | Package the plugin directory. Requires a host with virtual media support and the matching QEMU build |
| [PC Workspace for Windows](shared-cpu/) | CPU placement, resource checks, manual USB and local display aliases | ZIP the folder directly |
| [Dynamic RAM Handler](shared-cpu/README.md#dynamic-ram-handler) | Optional PC Workspace variant with an additional per-machine memory grant | Run `python3 -B plugins/Windows/pack-memory.py shared-cpu-memory.zip` from the repository root |
| [Native NVIDIA API for Windows](nvidia-api/) | Select the shared GPU, show its model, report its physical board IDs or use native 64-bit NVAPI. Requires NVIDIA GPU-PV controls v2. Native NVAPI may disable DLSS | ZIP the folder directly |
| [RTX 50 Multi Frame Generation](rtx-frame-generation/) | Request or restore the Cyberpunk 2077 DLSS 6× multiplier per Windows user. Leaves native Odyssey 3D unchanged | Build the settings helper with its script |
| [Startup Apps for Windows](work-apps/) | Choose Start menu apps to open at sign-in | Build the reader first with its script |
| [Windows Session Status](session-status/) | Small example that shows sign-in state | ZIP the folder directly |

The Linux host runs the companions and applies settings-only controls. The Plasma viewer uses Guesthouse's Windows helper. [Window transparency](app-fit/TRANSPARENCY.md) requires the updated helper. Older helpers keep the ordinary view. None installs an extra Windows service. The [two-sided example](../example/) illustrates the Windows payload contract.

The [plugin API](../../docs/plugins.md#versions) and the NVIDIA GPU-PV extension
have separate version numbers. The standard PC Workspace package requests
`events` and `move-vcpus`. The [scheduling permissions](../../docs/plugins.md#linux-scheduling)
require an explicit request from a plugin that uses them.

The plugins in this directory are licensed under **GPL-2.0-or-later**. Each packaged plugin includes its own copy of the license.
