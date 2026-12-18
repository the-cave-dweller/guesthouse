# Advanced Controllers for Windows guests

Could we keep basic gamepad support in Guesthouse and offer controller-specific features through an optional plugin? A player could use the same controller on Linux and in a Windows VM. In the default mode, when the game has focus, the controller would send input to Windows. Switching back to Linux would release held buttons and stop feedback.

This proposal covers gamepads only. It targets Linux hosts and Windows guests using [Guesthouse plugin API 1](https://github.com/ruxnlabs/guesthouse/blob/0271697660992074bd92ddb3e9612773e478dabb/docs/plugins.md). It can be evaluated independently of [the generic gamepad input in #1180](https://github.com/ruxnlabs/guesthouse/pull/1180).

[One-page UI preview](Advanced-Controllers.pdf)

## What the player sees

Enable **Advanced Controllers** under **Plugins** for one VM. The plugin would ask the player to confirm one controller in a small Linux picker. Show its name with the hardware ID underneath in the plugin picker. Keep the main USB list unchanged. The preview combines the picker summary and the two settings for clarity.

| Setting | Default | Behavior |
| --- | --- | --- |
| Send input | When focused | Send input while the VM or one of its app windows is active. Choose **Always** to keep sending while this VM is running. |
| Controller feedback | Off | Allow supported vibration, lights and trigger effects from Windows while input is active. |

In **When focused** mode, pause if focus cannot be verified. Keep the Guide or PS button available to Linux. Linux retains access to the controller, so local games can still receive input.

## First implementation

Start with one gamepad, a standard Xbox-compatible layout and optional rumble. Detect buttons and axes from Linux. Pick a tested profile automatically when available. If no profile matches or Windows rejects it, remove the failed virtual device before trying the generic layout. Report a failed connection if the generic device also fails.

| Profile | Features to verify on real hardware |
| --- | --- |
| Generic gamepad | Sticks, triggers, buttons, directional pad and rumble when the Linux driver supports it |
| Xbox One / Series | Native profile recognition and vibration, with generic fallback |
| DualShock 4 / DualSense | Motion sensors, touchpad and light bar in compatible games |
| DualSense | Adaptive trigger effects in compatible games |

Use a single route for each controller. Stop **Stream to VM** or release physical **Attach** before activating the plugin for that pad. API 1 does not guarantee cross-route arbitration. If the plugin cannot establish which device the user selected, pause and ask for a fresh selection.

## Integration for review

- **Linux.** Adapt the existing controller bridge to the plugin lifecycle. Read only the selected controller using the user's existing device permissions. Keep device-specific mappings and output rules in the plugin.
- **Connection.** Use `events`, a dedicated serial `guest-port` and a `guest-install` Windows service. Adapt the standalone bridge's TCP transport to the serial channel and use Guesthouse's per-start key for authentication. No new core permission or manual port forward is proposed.
- **Windows.** The proposed service runs as SYSTEM for serial access. It would create one virtual controller through the guest's local USB/IP stack. The first build would require a separately installed, signed [usbip-win2 driver](https://github.com/vadimgrn/usbip-win2). Show a clear prerequisite message if it is missing. Disabling the plugin should remove the replica and its managed service. The separate driver stays installed.
- **Feedback.** Accept only supported effects for the active controller. Reject arbitrary device commands. Release buttons, center axes and stop effects on loss of the active route, unplug, shutdown or disconnect. A replacement controller needs new confirmation.

## Evidence and remaining checks

A local build of the standalone controller bridge passed all eight Linux test suites. Guesthouse at `02716976` also parsed a sample API 1 manifest with the two settings and the three permissions above. That check used a placeholder file digest and verified the manifest structure only.

The plugin and its Windows package still need implementation. In a Windows VM, verify driver binding, one visible controller, generic fallback, real rumble in both feedback settings, focus changes with a button held, cable removal, reconnection, VM restart and plugin removal. Test each advanced profile with its physical controller before advertising support.


### Reproduce the manifest check

Use a clean Guesthouse checkout at `02716976`. Copy [the test](controller_proposal.rs) and [the manifest template](plugin.toml.in) into `shared/plugins/tests/`. Run the following command from the checkout root.

```sh
cargo test --locked -p guesthouse-plugins-core --test controller_proposal
```

This checks the serial port name, settings defaults and permission count. It uses a synthetic digest. A distributable ZIP would require the actual Windows binary, its SHA-256 digest, the host program and licensing files.
