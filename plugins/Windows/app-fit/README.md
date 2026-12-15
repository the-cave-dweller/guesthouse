# Plasma Desktop Integration for Windows

For Linux Wayland desktops with App Windows enabled. This experimental viewer follows a signed-in Windows session and yields to Show Screen. A caption click reaches Windows on release. Dragging six logical pixels hands a move to the window manager. Drag the upper strip to free a tiled window.

**Window fit** offers equivalent proportions or stretch. **Desktop resolution** follows the largest active Linux output by pixel area or uses adaptive packing. Changes apply when the viewer starts again. Logical window units and the actual guest display resolution may differ. During a move the viewer holds the last complete picture while Windows repacks the desktop. Large moves may briefly show a scaled image.

Restored windows fit within the logical work area reported by the compositor. On some Windows builds, Task Manager refuses ordinary resize requests. Enable **Resize Task Manager via guest pointer** before the next viewer start to let the viewer briefly drag a Windows corner while the main Task Manager window has focus on both desktops. The viewer checks the foreground window and avoids starting a drag during other input. Restoring and maximizing request the final size directly. If the drag is unavailable, equivalent fit can leave margins. Stretch fills the window.

Rounded corners use the radius supplied by the Windows helper. On supported shared-memory SDR frames the viewer blends the edges with the desktop. Square windows, unsupported formats and frames without reliable corner information keep the normal rectangular presentation. The viewer uses the compositor's cursor shapes when available. No additional compositor extension is required.

From the repository root, with the [Linux build dependencies](../../../CONTRIBUTING.md) and Python 3 installed, run

```bash
bash plugins/Windows/app-fit/pack.sh
python3 plugins/pack.py target/plugins/app-fit app-fit.zip
```

The build uses an isolated Git snapshot and a separate Cargo target. The base viewer stays untouched. The patch and protocol checks must pass for each host update. If an incompatible Windows helper rejects the link twice, the optional viewer exits and the companion tries the installed Guesthouse viewer once. A failed fallback leaves the machine running. Keep the source revision and build instructions alongside any distributed binaries.

On Wayland desktops with presentation feedback, the plugin waits for a fresh picture of the same window before showing the host pointer after a software cursor. The delay is capped at 32 ms for idle windows. Input continues immediately. Windows can still draw software pointers inside the picture.
