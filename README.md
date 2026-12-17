# Plugins for Guesthouse on Linux

This catalog ships optional plugins for Windows and macOS guests. Get the Linux app from [Guesthouse](https://github.com/ruxnlabs/guesthouse). Choose a build that includes the [Plugins tab and API 1](https://github.com/ruxnlabs/guesthouse/blob/6023f7613e50ec57df156c3d44357cf42ac8b499/docs/plugins.md).

[Get and install a ZIP](plugins/GUIDE.md) · [Build from source](plugins/BUILD.md) · [Write a plugin](plugins/README.md)

## Packages

| Guest | ZIP | Purpose |
|---|---|---|
| Windows | [app-fit-v1](plugins/api1/sources/app-fit-v1/) | Use Windows apps in Plasma with the App Windows viewer. |
| Windows | [plasma-icons-v1](plugins/api1/sources/plasma-icons-v1/) | Synchronize supported icons for the signed-in account. |
| Windows | [work-apps-v1](plugins/api1/sources/work-apps-v1/) | Choose and launch startup apps. |
| Windows | [session-status-v1](plugins/api1/sources/session-status-v1/) | Check session status. |
| Windows | [rtx-frame-generation-v1](plugins/api1/sources/rtx-frame-generation-v1/) | Request or restore a frame generation setting. Check the result in the game. |
| Windows | [shared-cpu-v1](plugins/api1/sources/shared-cpu-v1/) | Place vCPUs and check memory headroom. Both earlier CPU packages use this ZIP. |
| Windows | [spatial-game-depth](plugins/Windows/spatial-game-depth/) | Apply game and video profiles with SpatialHub. See its separate runtime requirements. |
| macOS | [mac-cores-v1](plugins/api1/sources/mac-cores-v1/) | Choose a CPU placement policy. |

The seven adapted packages have been checked with isolated profiles and simulated events. The spatial profile package has a separate installation check. These checks do not cover every desktop, game or device.

## Earlier experiments

The catalog retains the [Windows](plugins/Windows/) and [macOS](plugins/Apple/) sources for reference and native helper builds. The API 1 packages omit dynamic memory changes, automatic scheduling priority, virtual camera and microphone devices, a macOS boot resolution override and the NVIDIA adapter overrides. Repacking the old manifests cannot add those host features.

See [LICENSE](LICENSE) and each plugin’s own license and notices.
