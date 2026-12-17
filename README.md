# guesthouse-plugins

Optional plugins for [Guesthouse](https://github.com/ruxnlabs/guesthouse) on **Linux x86-64**. Choose a Windows or macOS guest in the library, open **Plugins → Choose ZIP**, then select one of the downloads below. Keep the ZIP compressed.

[macOS downloads](#macos-guest-downloads) · [All downloads](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest) · [Install and update](plugins/GUIDE.md) · [Build locally](plugins/BUILD.md) · [Write a plugin](plugins/README.md)

## Compatibility

🟢 **Available** — packaged for API 1 and checked with simulated sessions.<br>
🟡 **Partial** — the ZIP works with the limitations listed below.<br>
🔴 **Pending** — requires host support outside standard API 1.

| Status | Plugin | Guest | What works today | Download |
|:---:|---|---|---|---|
| 🟢 | [Windows to Plasma](plugins/api1/sources/app-fit-v1/) | Windows | Use Windows apps in Plasma through App Windows on Wayland. [Personal folders](#windows-to-plasma) work with the same ZIP. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/app-fit-v1.zip) |
| 🟢 | [Plasma Icons](plugins/api1/sources/plasma-icons-v1/) | Windows | Sync supported folder and desktop icons for the signed-in user. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/plasma-icons-v1.zip) |
| 🟢 | [Startup Apps](plugins/api1/sources/work-apps-v1/) | Windows | Choose startup apps and launch them on demand or at sign-in. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/work-apps-v1.zip) |
| 🟢 | [Windows Session Status](plugins/api1/sources/session-status-v1/) | Windows | Check whether a user is signed in. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/session-status-v1.zip) |
| 🟢 | [RTX Frame Generation](plugins/api1/sources/rtx-frame-generation-v1/) | Windows | Check, request or restore a multiplier. Verify the actual result in the game. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/rtx-frame-generation-v1.zip) |
| 🟢 | [CPU Sharing for Windows](plugins/api1/sources/shared-cpu-v1/) | Windows | Choose vCPU placement, prefer V-Cache cores and check memory headroom. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/shared-cpu-v1.zip) |
| 🟢 | [SpatialHub game and video profiles](plugins/Windows/spatial-game-depth/) | Windows | Select Games or Videos for Windows apps. **[External software required](#spatialhub)** · SpatialHub 3.6.22 on Linux and VirtualHub 3.5.8 for Show Screen tracking. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/spatial-game-depth.zip) |
| 🟡 | [CPU Sharing + Dynamic RAM](plugins/Windows/shared-cpu/) | Windows | CPU placement and memory reporting work. **Live RAM resizing is missing** because API 1 cannot change guest memory or prepare a memory device at boot. | [CPU ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/shared-cpu-v1.zip) |
| 🟡 | [CPU Sharing for macOS](plugins/api1/sources/mac-cores-v1/) | macOS | CPU placement works. **Automatic background priority is missing** because API 1 can move vCPUs but cannot change their scheduling policy. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/mac-cores-v1.zip) |
| 🔴 | [Display Resolution](plugins/Apple/display-resolution/) | macOS | The old plugin set the guest size at startup. API 1 has no pre-start display control. | [Preview only](#macos-guest-downloads) |
| 🔴 | [NVIDIA API](plugins/Windows/nvidia-api/) | Windows | Adapter and NVAPI overrides need host support at GPU initialization. | — |
| 🔴 | [Virtual USB](plugins/Windows/virtual-usb/) | Windows | Sharing a PipeWire camera or microphone requires virtual capture devices. Physical USB passthrough already exists. | — |
| 🔴 | [Plasma for macOS](plugins/Apple/macos-plasma/) | macOS | Per-machine tasks, controls and live resizing require a viewer that understands the preview settings. | [Preview only](#macos-guest-downloads) |

### Windows to Plasma

Use **app-fit-v1.zip** on all supported distributions. When you share personal folders, the helper tries the installed FUSE 3 library first and uses a private copy if necessary. Linux still needs `fusermount3` and access to `/dev/fuse` for that option. Other plugins do not need FUSE.

### SpatialHub

The ZIP supplies the Guesthouse plugin. [SpatialHub](https://github.com/the-cave-dweller/SpatialHub) is a separate dependency. Use a Linux build with Guesthouse support (3.6.22 or later). For automatic Show Screen tracking, use VirtualHub 3.5.8 in Windows. [Check the version and build separately](plugins/Windows/spatial-game-depth/#external-software). The plugin was tested with simulated profile changes. Live depth rendering requires the external viewer.

### macOS guest downloads

**Standard Guesthouse on Linux** · [CPU Placement for macOS](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/mac-cores-v1.zip). Use this ZIP to choose which cores can run the guest.

**Archived preview packages** require the matching experimental Linux host. Standard Guesthouse rejects these ZIPs because it lacks the macOS preview extension. Choose only one CPU plugin per machine.

| Preview feature | Download |
|---|---|
| Resolution at the next full start | [display-resolution-legacy.zip](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/display-resolution-legacy.zip) |
| CPU placement and background priority | [mac-cores-legacy.zip](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/mac-cores-legacy.zip) |
| Plasma task, viewer controls and live resizing | [macos-plasma-legacy.zip](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/macos-plasma-legacy.zip) |

### Builds and verification

[GitHub Actions](https://github.com/the-cave-dweller/guesthouse-plugins/actions/workflows/plugin-zips.yml) rebuilds the catalog when plugin sources change on `main`. Every release includes individual ZIPs, [checksums](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/SHA256SUMS) and the [source commit](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/COMMIT). The links above follow the latest successful release.

Use a Linux build with the [API 1 Plugins tab](https://github.com/ruxnlabs/guesthouse/blob/6023f7613e50ec57df156c3d44357cf42ac8b499/docs/plugins.md). Review each plugin’s permissions and license before enabling it. The [Windows](plugins/Windows/) and [macOS](plugins/Apple/) directories also contain earlier experiments for reference. See [LICENSE](LICENSE) and the notices in each package.
