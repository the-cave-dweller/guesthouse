# Plasma Desktop Integration for macOS

> Archived preview. This package requires the Linux viewer with the macOS Plasma controls. Standard Guesthouse API 1 cannot apply these settings. See the [macOS downloads](../README.md).

Give an installed Mac its own task in KDE Plasma. The task is the whole virtual display. Individual Mac apps still share that display. This plugin needs no guest installation, network access, shared folders or background service.

## Install

Use a preview build that recognizes the `macos_plasma_*` settings. Earlier previews with only the display resolution extension cannot use this package. Package the directory from the repository root with Python 3.11 or newer.

```sh
python3 plugins/pack.py plugins/Apple/macos-plasma macos-plasma-legacy.zip
```

In **Plugins**, select the Mac, choose the ZIP and review **Install and Turn On**. Close and reopen the screen viewer. The VM can stay on.

- **Separate task for this Mac** gives the viewer a stable per-machine identity on Wayland and X11. Plasma can group and switch to the Mac separately from other VM screens. A hidden desktop entry supplies the machine name and a computer icon while the viewer runs.
- **Keep shortcuts in Plasma until capture** lets KWin handle desktop shortcuts such as Alt+Tab. Use Ctrl+Alt+M to capture input for the guest and press it again to release it. The compositor decides which shortcuts may be captured.
- **Mac display while viewing** follows the logical window size by default. In a 2048 × 1152 window at 150%, **Follow window points** asks for 2048 × 1152 and **Follow window pixels** asks for 3072 × 1728. Choose **Keep guest resolution** to scale the existing picture locally. Only the console build supports a live request. The guest decides when to apply a new mode. A locked or preboot display can keep its current size.
- **Viewer window buttons** uses a native KWin title bar with **Follow Plasma** on Wayland. Rest the pointer at the top edge for the viewer tools. **Mac left** and **Mac right** put colored window controls on the selected side of the viewer strip. **Left** and **Right** use ordinary glyphs. These options affect only the Linux viewer. They leave the Mac menu and the global Plasma button layout alone.
- **Follow Plasma accent in viewer controls** uses the desktop portal and follows color changes while the viewer is open.
- **Use the Plasma pointer** uses the desktop arrow when available. A captured mouse and a guest hiding its active pointer still take priority. Disable this to see the original guest cursor shapes.
- **Window corners on Wayland** rounds the outer display with a configurable radius in logical pixels. Maximized and fullscreen windows use square corners. Select **Square** to use the regular presentation path.

Each control applies to this machine. Reopen the viewer after changing a setting. After disabling or removing the plugin, reopen the viewer to use the shared Guesthouse screen identity and keyboard preference. No global KWin rule or keyboard preference is changed.

## Compatibility

The package declares API 1 and macOS extension 1. The viewer ignores them on other desktops, during installation and in other guest systems. The optional Display Resolution plugin selects the display mode separately at a full start. No application inside macOS is installed or changed by this plugin.
