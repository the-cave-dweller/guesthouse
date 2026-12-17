# guesthouse-plugins

Optional plugins for [Guesthouse](https://github.com/ruxnlabs/guesthouse) on **Linux x86-64**. Choose a Windows or macOS guest in the library, open **Plugins → Choose ZIP**, then select one of the downloads below. Keep the ZIP compressed.

[All downloads](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest) · [Install and update](plugins/GUIDE.md) · [Build locally](plugins/BUILD.md) · [Write a plugin](plugins/README.md)

## Compatibility

🟢 **Available** — packaged for API 1 and checked with simulated sessions.<br>
🟡 **Partial** — a feature is missing or a live check is pending.<br>
🔴 **Pending** — needs support from Guesthouse before a working ZIP can ship.

| Status | Plugin | Guest | What works today | Download |
|:---:|---|---|---|---|
| 🟢 | [Windows to Plasma](plugins/api1/sources/app-fit-v1/) | Windows | Use Windows apps in Plasma through App Windows on Wayland. [Choose your FUSE version](#windows-to-plasma). | [FUSE .3](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/app-fit-v1.zip) · [FUSE .4](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/app-fit-v1-fuse4.zip) |
| 🟢 | [Plasma Icons](plugins/api1/sources/plasma-icons-v1/) | Windows | Sync supported folder and desktop icons for the signed-in user. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/plasma-icons-v1.zip) |
| 🟢 | [Startup Apps](plugins/api1/sources/work-apps-v1/) | Windows | Choose startup apps and launch them on demand or at sign-in. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/work-apps-v1.zip) |
| 🟢 | [Windows Session Status](plugins/api1/sources/session-status-v1/) | Windows | Check whether a user is signed in. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/session-status-v1.zip) |
| 🟢 | [RTX Frame Generation](plugins/api1/sources/rtx-frame-generation-v1/) | Windows | Check, request or restore a multiplier. Verify the actual result in the game. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/rtx-frame-generation-v1.zip) |
| 🟢 | [CPU Sharing for Windows](plugins/api1/sources/shared-cpu-v1/) | Windows | Choose vCPU placement, prefer V-Cache cores and check memory headroom. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/shared-cpu-v1.zip) |
| 🟡 | [CPU Sharing + Dynamic RAM](plugins/Windows/shared-cpu/) | Windows | The same CPU ZIP keeps placement and memory reporting. Live RAM resizing is unavailable. | [CPU ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/shared-cpu-v1.zip) |
| 🟡 | [CPU Sharing for macOS](plugins/api1/sources/mac-cores-v1/) | macOS | Choose vCPU placement. Automatic background priority needs host scheduling support. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/mac-cores-v1.zip) |
| 🟡 | [SpatialHub game and video profiles](plugins/Windows/spatial-game-depth/) | Windows | Installation checked. Live depth sharing still needs verification with SpatialHub and VirtualHub. | [ZIP](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/spatial-game-depth.zip) |
| 🔴 | [Display Resolution](plugins/Apple/display-resolution/) | macOS | Guesthouse would need to apply the selected resolution before startup. | — |
| 🔴 | [NVIDIA API](plugins/Windows/nvidia-api/) | Windows | Adapter and NVAPI overrides need host support at GPU initialization. | — |
| 🔴 | [Virtual USB](plugins/Windows/virtual-usb/) | Windows | Sharing a PipeWire camera or microphone requires virtual capture devices. Physical USB passthrough already exists. | — |

### Windows to Plasma

Install **one** variant. Both use the same plugin ID. Run `ldconfig -p | grep libfuse3` on Linux to check the library used by the personal folder helper.

| Library on the host | Choose |
|---|---|
| `libfuse3.so.3` · Ubuntu 24.04 | [app-fit-v1.zip](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/app-fit-v1.zip) |
| `libfuse3.so.4` · newer CachyOS installations | [app-fit-v1-fuse4.zip](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/app-fit-v1-fuse4.zip) |

### Builds and verification

[GitHub Actions](https://github.com/the-cave-dweller/guesthouse-plugins/actions/workflows/plugin-zips.yml) rebuilds the catalog when plugin sources change on `main`. Every release includes individual ZIPs, [checksums](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/SHA256SUMS) and the [source commit](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/COMMIT). The links above follow the latest successful release.

Use a Linux build with the [API 1 Plugins tab](https://github.com/ruxnlabs/guesthouse/blob/6023f7613e50ec57df156c3d44357cf42ac8b499/docs/plugins.md). Review each plugin’s permissions and license before enabling it. The [Windows](plugins/Windows/) and [macOS](plugins/Apple/) directories also contain earlier experiments for reference. See [LICENSE](LICENSE) and the notices in each package.
