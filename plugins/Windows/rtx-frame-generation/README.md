# RTX 50 Multi Frame Generation

> Historical preview host notes. For current packages and supported features see the [catalog](../../../README.md).

This optional Linux companion requests a 6× multiplier for Cyberpunk 2077 in
an installed Windows GPU-PV guest. It edits the signed-in player's existing
settings. It needs Guesthouse Tools, Python 3 on Linux, one active GeForce
RTX 50 Series adapter in Windows, and a game build that supports 6×.

## Use

1. Select the compatible GPU before starting Windows. In Cyberpunk enable
   NVIDIA DLSS Frame Generation, save the settings and quit the game.
2. Install the ZIP in Plugins. Enable it for this machine and open Show Options.
3. Choose **Check GPU and Cyberpunk settings**. Select **Request 6x for
   Cyberpunk 2077** and start the game again. The optional sign-in action
   starts off. It makes one request per sign-in while the companion runs.
4. Verify the multiplier during gameplay with the game in the foreground.
   The check reads the saved request. Menus, focus changes, the game's
   rendering rate and the display path can all affect the result on screen.

The [native Odyssey 3D mode](https://support.cdprojektred.com/es/cyberpunk%20/pc/gameplay/issue/3018/compatibilidad-con-samsung-odyssey-3d-como-funciona)
excludes frame generation. The companion leaves stereo on and skips 6× if
the player chose that mode. A loaded 3D SDK alone is normal in 2D too.

## Restore and remove

Turn off automatic requests, quit Cyberpunk and choose **Restore previous
multiplier** before removing the plugin. Restore also works after switching
GPUs. Only the multiplier and its index are restored. Other game settings
remain as the player left them.

The first change saves a local copy of
`%LOCALAPPDATA%\CD Projekt Red\Cyberpunk 2077\UserSettings.json` with
`.rtx-frame-generation.previous` appended. If you select another multiplier
in the game, that choice takes priority. The companion keeps the backup
and refuses to overwrite it. To accept your manual change permanently,
move that backup to a safe location while the game is closed. Disabling
the plugin stops future requests and leaves the game's saved settings intact.

## Scope and build

The companion subscribes to session events and runs a fixed settings
helper for its own machine. It never changes driver files, GPU identity,
network access or other graphics settings. A running game, conflicting
adapters, a redirected settings path or an unfamiliar file shape can
prevent an update. A high multiplier cannot compensate for slow base
frames or exhausted video memory.

From the repository root, use a fresh output directory.

```sh
dir=plugins/Windows/rtx-frame-generation
pwsh -NoProfile -File "$dir/tests/settings.ps1"
python3 -B "$dir/tests/host.py"
out=$(mktemp -d)
bash "$dir/pack.sh" "$out"
python3 -B plugins/pack.py "$out/rtx-frame-generation" "$out/rtx-frame-generation.zip"
```

The settings tests use a temporary local profile and simulated adapter and
process lists. The host tests simulate the event socket. Validate the
actual in-game rate separately on each target GPU.
