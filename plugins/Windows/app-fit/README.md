# Plasma Desktop Integration for Windows

For Linux Wayland desktops with App Windows enabled. This experimental viewer follows a signed-in Windows session and yields to Show Screen. A caption click reaches Windows on release. Dragging six logical pixels hands a move to the window manager. Drag the upper strip to free a tiled window.

**Window fit** offers equivalent proportions or stretch. **Desktop resolution** follows the largest active Linux output by pixel area or uses adaptive packing. Changes apply when the viewer starts again. Logical window units and the actual guest display resolution may differ. During a move the viewer holds the last complete picture while Windows repacks the desktop. Large moves may briefly show a scaled image.

Restored windows fit within the logical work area reported by the compositor. On some Windows builds, Task Manager refuses resize requests and the Windows helper may return a stale crop. The plugin resizes the main Task Manager window on the host and maps the pointer to the full guest image. Its dialogs and other applications keep native resizing. In equivalent mode a free window settles to the original aspect ratio. A maximized or tiled window can show margins when the aspect ratios differ. In stretch mode the picture fills the window.

From the repository root, with the [Linux build dependencies](../../../CONTRIBUTING.md) and Python 3 installed, run

```bash
bash plugins/Windows/app-fit/pack.sh
python3 plugins/pack.py target/plugins/app-fit app-fit.zip
```

The build uses an isolated Git snapshot and a separate Cargo target. The base viewer stays untouched. The patch and protocol checks must pass for each host update. If an incompatible Windows helper rejects the link twice, the optional viewer exits and the companion tries the installed Guesthouse viewer once. A failed fallback leaves the machine running. Keep the source revision and build instructions alongside any distributed binaries.

On Wayland desktops with presentation feedback, the plugin waits for a fresh picture of the same window before showing the host pointer after a software cursor. The delay is capped at 32 ms for idle windows. Input continues immediately. Windows can still draw software pointers inside the picture.
