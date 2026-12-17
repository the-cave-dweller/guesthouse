# Display Resolution for macOS

> Historical preview host notes. For current packages and supported features see the [catalog](../../../README.md).

Choose a screen size for an installed macOS guest on the Linux version of Guesthouse Plugin Fork. Each VM keeps its own choice. The plugin contains settings only. It starts no program and installs nothing inside macOS.

## Install

From the root of this fork, run the following with Python 3.11 or newer.

```sh
python3 plugins/pack.py plugins/Apple/display-resolution display-resolution.zip
```

Pick the macOS machine in **Plugins**, choose the ZIP, then select **Install and Turn On**. Under **Resolution at next full start**, choose a mode. Shut down macOS normally and start the machine again. A restart inside macOS keeps the existing virtual display.

| Choice | Result at the next full start |
| --- | --- |
| Guesthouse setting | Keep the machine's saved resolution. This is the default. |
| Match monitor | Read the primary Plasma output's current physical pixel dimensions. |
| Match desktop | Use the desktop dimensions after scaling. A 3840 × 2160 monitor at 150% gives 2560 × 1440. |
| Fixed size | Use that size even if the Linux display changes. The list includes 16:9, 16:10, 4:3 and ultrawide modes. |

On Plasma, automatic matching uses KScreen and the Linux `timeout` utility. If that probe is unavailable, Guesthouse tries the desktop geometry reported by its own viewer, starting with the output at the desktop origin. Without a usable result it keeps the saved size. Fixed choices work without a display probe.

## Restore the original display

Choose **Guesthouse setting**, turn off the plugin or remove it, then fully stop and start the machine. The plugin never overwrites the saved resolution. It leaves installation, Windows machines, monitor refresh rates and Linux display settings alone.

The Linux launcher requests this display size from Reims. macOS may apply its own scaling. Changing a choice while the VM is running takes effect at the next full start.
