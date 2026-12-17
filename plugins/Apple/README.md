# macOS guests on Linux

[Install](../GUIDE.md) · [Build](../BUILD.md) · [Compatibility](../../README.md#compatibility)

**Standard Guesthouse on Linux** · [CPU Placement for macOS](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/mac-cores-v1.zip). Use this ZIP to choose which cores can run the guest.

**Archived preview packages** require the matching experimental Linux host. Standard Guesthouse rejects these ZIPs because it lacks the macOS preview extension. Choose only one CPU plugin per machine.

| Preview feature | Download |
|---|---|
| Resolution at the next full start | [display-resolution-legacy.zip](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/display-resolution-legacy.zip) |
| CPU placement and background priority | [mac-cores-legacy.zip](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/mac-cores-legacy.zip) |
| Plasma task, viewer controls and live resizing | [macos-plasma-legacy.zip](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/macos-plasma-legacy.zip) |

## Source and requirements

- [CPU Placement](../api1/sources/mac-cores-v1/) uses the standard Linux host's `move-vcpus` capability.
- [CPU Sharing](mac-cores/) additionally needs the preview's `schedule-vcpus` capability.
- [Display Resolution](display-resolution/) needs the launcher to read the selection before creating the virtual display.
- [Plasma Desktop Integration](macos-plasma/) needs a viewer that implements the macOS Plasma settings. It presents the entire guest as a task.
