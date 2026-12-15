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

## Desktop options

Open **Plugins → Show Options** on the machine. The optional features below use the interactive Windows session. They need Python 3, KDialog and the matching `plasma_files` helper compiled by the build script. That helper uses fixed PowerShell commands in the signed-in account for colors, links, opening documents and ending an application. A terminal window can briefly appear. Keep this in mind when deciding whether to install the plugin.

- **Share Plasma appearance with Windows** follows light or dark mode and the accent in `kdeglobals`. It respects high contrast and keeps the previous values in the Windows user profile. Turn sharing off while signed in to restore them. Some applications refresh on their next launch. **Use the Plasma cursor** changes the host pointer independently.
- **Open files from Dolphin in Windows** registers local file actions and application handlers by supported MIME type. The Linux desktop owns file preferences. The plugin withdraws its handlers at sign-out and republishes the same IDs at sign-in so the preferred available Linux program can take over in between. An offline open is never queued. A shared file opens in place. Other local documents require permission to send a temporary copy. Use Save As to keep changes. Installed desktop apps come from the Start catalogue, with additional entries for inbox applications and the Windows chooser.
- **Manage shared folders** pairs XDG directories with Windows known folders by role, including Downloads. One checklist covers all available roles. The usual choice gives Windows read, write and delete access inside dedicated shared subfolders. Sharing existing content requires explicitly choosing one entire folder. Guesthouse supports one share per machine. A preexisting share is preserved. Keep the plugin enabled through a full shutdown and start for the drive to connect. Open the same control to cancel a pending change, refresh links or unlink. Unlink while signed in and leave the plugin enabled until shutdown to disconnect the drive. Removing access keeps the files. A native drive setting can outlive an uninstalled plugin.
- **Windows apps in Plasma System Monitor** publishes a separate page. It groups non-popup windows by Windows PID and omits Guesthouse helpers. The regular Linux process list is unchanged. Closing the main window allows save prompts. Force quit can discard changes across all windows of a process. The page needs Plasma 6, its workspace D-Bus QML module and Python GObject. Reopen System Monitor if it was already running.
- **Ctrl+Meta+Esc ends the selected app** temporarily replaces the default KWin Kill Window binding for the session. Only one machine can own this shortcut. Selecting an ordinary Windows app terminates its process inside that machine. The viewer, the VM, shell components and ambiguous targets are protected. Selecting an ordinary Linux app terminates its verified Wayland process or disconnects its matching X11 client. This is immediate and can lose unsaved work. Requires Python D-Bus, GObject, pidfd support and optionally Python Xlib. Disable the toggle to return the default binding. After an interrupted session the plugin attempts to restore the saved assignment at startup. Custom bindings are left alone.

The first popup commit includes both backing and menu content. The viewer waits for a fresh crop with a bounded retry for idle desktops. A resize or maximize can wait briefly for Windows to deliver the new layout.
