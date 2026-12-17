# SpatialHub game and video profiles

Install this companion in **Guesthouse on Linux**. Follow fullscreen Windows apps with the Linux game and video settings. This optional companion is independent of PC Workspace and the Plasma integration.

## External software

**SpatialHub is a separate Linux application.** The plugin never downloads, builds or installs it. Use a checkout with Guesthouse support at version 3.6.22 or later. A 3.5.x checkout is too old even if built from source.

To build separately, obtain a compatible [SpatialHub checkout](https://github.com/the-cave-dweller/SpatialHub), check its `VERSION` file and follow the project's [build instructions](https://github.com/the-cave-dweller/SpatialHub/blob/main/docs/MANUAL.md#building-and-installing). Run its installer from that checkout only if you want to install the application and its dependencies. Automatic Show Screen tracking also requires VirtualHub 3.5.8 inside Windows.

## Requirements and access

Use a local Windows machine with **App Windows** or **Show Screen**, Python 3 on Linux, SpatialHub 3.6.22 on Linux and VirtualHub 3.5.8 in Windows. The Linux viewer and the plugin must run as the same user. The only requested capability is `events`. The plugin uses the sign-in state to lock a private marker for each selection under the user's runtime directory. Each marker can carry the configured render card PCI address so the viewer can distinguish it from a processing card. It never opens the frame, input or memory interfaces.

## Guesthouse preview 0.2.1

The December 17, 2026 preview shortens four settings labels to fit the Guesthouse API. The host program and permissions are unchanged from 0.2.0. The ZIP includes the full Python source.

## Try it

1. Download `spatial-game-depth.zip` from the [plugin catalog](../../../README.md#compatibility).
2. In [Guesthouse on Linux](https://github.com/ruxnlabs/guesthouse), select the machine, choose **Plugins → Choose ZIP** and review the access request. Click **Install and Turn On**, then sign in to Windows.
3. In **Show Options**, enable **Follow fullscreen in KWin (needs share)**. Leave both executable lists empty. This switch overrides **Game effects for all of Show Screen** and is off until you opt in.
4. Give Windows write access to the dedicated folder shown by the plugin and select it in VirtualHub as described below. Do not share its parent. The depth switch is independent and can stay off.
5. Focus Show Screen or the corresponding app window. Enter fullscreen inside Windows. On exit, Linux restores a window it expanded. A window you had already made fullscreen stays fullscreen. Leaving fullscreen manually takes precedence until the next guest session.

## Automatic profiles

VirtualHub uses the native Windows window watcher. It identifies a Steam library game from its manifest or a live launch chain through Steam. Linux uses **Games** in either case, and **Videos** for other foreground fullscreen content, including a browser. The desktop, minimized windows, tool windows and excluded captures are ignored. If a launcher exits before it can be identified and there is no manifest, a non-library game may use Videos. Enter its executable in the optional game field to override that decision.

The Linux viewer selects the monitor, capture, video model, effects and parallax. The Linux camera supplies the pose for both axes on supported 3D displays. A numeric Steam ID also selects saved relief and effects. Without that ID, Games uses its general defaults. Weft uses a unique matching executable preset when available, otherwise the display defaults. No game is started in Linux. The Windows process stays on its assigned GPU. This companion does not install hooks.

**Optional overrides** accept comma-separated executable names such as `Racing.exe, ExampleGame.exe`. A name in both fields falls back to automatic classification without map permission. A browser in fullscreen follows Videos even if the page is not playing media. Without the Windows provider, the lists still work for individual App Windows that KWin reports as fullscreen. The legacy all-screen option applies game effects to the entire desktop and cannot distinguish its contents.

### Session transport

Only the private map directory crosses the VM boundary. The plugin publishes a random session token and normalized override names in `@watch`. VirtualHub replaces `@fullscreen` with the token, a changing counter, Steam origin or numeric ID and normalized executable name. It sends no window title, file path, screenshot or cursor position. Linux requires two distinct signals for the same source and expires a stalled source after 1.5 seconds. A signed-out or stopped plugin loses its locks. The guest cannot grant itself a host depth permission through this directory. The viewer can send its current palette through the same folder.

### VirtualHub folder and optional game depth

The status displays the dedicated directory after Windows sign-in. The first two steps enable automatic profiles. The last two add optional depth from games that already supply it.

1. Grant the VM write access to **only** the displayed directory, `/run/user/<uid>/spatialhub-vm.<machine-id>.@maps`, through an existing share mechanism that supports file replacement. It is private to the user (0700). Never share the parent or the session markers. For a static mount, create this directory as the Linux user before VM startup. The runtime directory may be recreated on login. The plugin cannot mount or grant shares and makes no network changes.
2. From the Windows Start menu, open **SpatialHub - Startup mode**, choose the provider and select that same folder as seen by Windows. Alternatively, run `spatialhub.exe configure provider "Z:\Maps"` with the actual mapped path, then `spatialhub.exe service restart`.
3. For shared depth, enable **Depth provider for listed games**, add the game executable to the game field and start a permitted game that already supplies the SpatialHub DirectX depth channel. Re-enter fullscreen. The guest replaces one normalized 480 × 270 map per executable and a foreground marker. The viewer requires both session locks and two successive frames. A screen without a listed foreground game cannot opt itself in.
4. Check for `[depth] Windows provider stream active` in the Linux viewer log. Without a fresh stream (200 ms), the viewer uses its local depth path. Maps aid relief and are independent of the picture clock. Do not rely on exact frame alignment. Protected games remain viewer-only.

To stop consuming maps, switch off the provider or the plugin. To stop publication, change the Windows startup mode back to Viewer or run `spatialhub.exe service stop`. Remove the dedicated share separately if it is no longer needed. A last map can remain in the folder, but a single stale packet cannot activate a stream.

### Automatic GPU placement

With viewer 3.6.16 or later, leave Weft on **Automatic** in the left panel. The companion first checks the running machine’s GPU selection for this session, including temporary NVIDIA overrides. Older hosts use the configured card. Only the PCI address reaches the viewer. The host processes the selected games and keeps the Windows renderer on its original card. This does not enable a second frame generator when Weft is off. The viewer keeps presentation and ShaderBeam on the connected display card. If the game already renders elsewhere, the viewer avoids another round trip. Otherwise, it can try motion analysis on a spare card before moving a whole batch. Missing measurements, insufficient free video memory or repeated late frames move the work back to the display card. Manual Weft choices remain available. Reopen the viewer after moving a display cable.

Turn off automatic tracking, clear both lists and turn off the screen option, or disable the plugin, to release its markers. Restart the Windows provider when returning to legacy depth-only mode. An interrupted process loses its locks automatically.

## Packaging and tests

The [package script and tests](../) run on Linux. Run `python3 -B -m unittest discover -s guesthouse/tests` from the repository root to exercise the session markers without a GPU or a Windows machine. The integration and tests retain [GPL-2.0-or-later](LICENSE).
