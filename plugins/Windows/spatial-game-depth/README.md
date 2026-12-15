# SpatialHub game depth

Select which fullscreen Windows games can use the Games profile for estimated depth, effects and head parallax on a Linux 3D display. This optional companion is independent of PC Workspace and the Plasma integration.

## Requirements and access

Use a local Windows machine with **App Windows**, Python 3 on Linux and the compatible SpatialHub 3.6.14 viewer. The Linux viewer and the plugin must run as the same user. The only requested capability is `events`. The plugin uses the sign-in state to lock a private marker for each selection under the user's runtime directory. Each marker can carry the configured render card PCI address so the viewer can distinguish it from a processing card. It never opens the frame, input or memory interfaces.

## Try it

1. Run `python3 plugins/pack.py plugins/Windows/spatial-game-depth spatial-game-depth.zip` from the repository root.
2. Install the archive under **Plugins**, enable it for the intended machine and sign in to Windows.
3. Under **Show Options**, enter the executable names separated by commas, for example `ExampleGame.exe, Racing.exe`. Start with an empty list to leave all games unchanged. Use the game executable without its path. Common launchers and shell processes are excluded.
4. For **Show Screen**, opt in separately with **Game effects for all of Show Screen**. This includes the entire Windows desktop because a single screen does not identify the foreground executable. The option defaults to off.
5. Leave fullscreen and enter it again. The status confirms the number of selected names. Check the effect in the viewer separately.

Names are matched against normalized window IDs. Some names can map to the same ID. Linux estimates depth from the displayed image. Use the left panel in SpatialHub to set Weft, ShaderBeam and the processing GPU for the general Games profile, shared with local games. Supported Weft controls update live. Re-enter fullscreen after changing the selection or moving the viewer. The game still renders on the GPU assigned to the machine. Offloading effects to a second card depends on the viewer and compatible graphics devices. The plugin supplies neither native Windows depth nor motion vectors. Regular Plasma windows remain usable without a 3D viewer.

Clear the list and turn off the screen option, or disable the plugin, to release its markers. Exit and re-enter fullscreen to refresh a running game. An interrupted process loses its locks automatically.
