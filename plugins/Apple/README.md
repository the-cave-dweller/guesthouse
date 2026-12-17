# macOS guest plugins on Linux

[Download the preview](https://github.com/the-cave-dweller/guesthouse/releases/tag/plugins-preview-0.20.1-2) · [Install and update](../GUIDE.md) · [Build both ZIPs](../BUILD.md#package-plugins-for-macos-guests)

Finish [installing the macOS guest](../../docs/macos.md) first. Select it in the Linux library and open **Plugins → Choose ZIP**. Each package works independently. Neither installs software inside the guest.

| Package | What it changes | Start with |
| --- | --- | --- |
| [Display Resolution](display-resolution/) | The virtual display size at the next full start | **Match desktop** on a scaled desktop, or **Guesthouse setting** to use the saved resolution |
| [CPU Sharing](mac-cores/) | How Linux schedules the virtual CPUs when the host is busy | **Startup** and **Follow Linux**. Requires Python 3 on Linux |

If you use both, keep the resolution fixed when comparing CPU settings. Check Linux responsiveness and the time it takes to complete the same workload in the VM. Giving Linux more CPU time can slow a busy guest.
