# CPU Sharing for macOS

> Historical preview host notes. For current packages and supported features see the [catalog](../../../README.md).

Use this optional companion on an installed macOS machine. Choose **Startup** and **Follow Linux** to let Linux place the Mac's virtual CPUs and give interactive work more room during sustained contention. A Mac with 16 vCPUs still sees 16, even when the host can schedule them across 32 hardware threads. Linux keeps access to those threads.

## Sharing with Linux

- **Follow Linux** checks the active scheduler and CPU pressure once per second. With the standard scheduler, three consecutive readings of at least 8% CPU waiting time request Linux batch scheduling for this Mac's eligible vCPUs. Fifteen readings below 2% restore normal scheduling. The gap avoids switching back and forth during short bursts.
- **Normal** releases this plugin's scheduling request and leaves scheduling to the host.
- **Background** explicitly requests batch scheduling while connected. It changes how Linux treats wakeups. CPU time remains shared, with no fixed percentage or speed guarantee.

The automatic mode reads the ten-second average on the CPU pressure `some` line. One busy vCPU during startup is insufficient on its own. If pressure data is missing, the scheduler is unknown or `sched_ext` takes over, the plugin releases its batch request. It checks again while the machine runs. It never changes the system scheduler.

## CPU placement

**Startup** preserves current placement when the companion connects. Selecting it after a manual change asks Guesthouse to restore the original startup placement. With core pinning off, Linux can then select any allowed CPU.

**Physical cores** offers one allowed hardware thread per physical core. It requires enough distinct cores for the configured vCPU count. **Cache only** and **Other cores** request Guesthouse's existing V-Cache groups on supported hosts. Guesthouse may share the group when a separate core for each vCPU is unavailable. These manual choices can also affect QEMU service threads. Avoid running a second placement controller on this machine.

Select **Startup** before disabling the plugin if you changed placement manually. Otherwise that placement can last until shutdown. On disconnect Guesthouse tries to restore the scheduling policy of each thread still under its control. Saved hardware settings are unchanged.

## Installation and testing

The companion needs Python 3 on Linux, the [macOS extension](https://github.com/the-cave-dweller/guesthouse-plugins/blob/723d05502a182a37d01156195412f622e302dfdc/docs/plugins.md#macos-plugins-on-linux) and approval for session events, placement and CPU scheduling on this Mac. It requires neither a guest program nor a network connection. It works independently of Plasma and the display plugin.

From the repository root, build with Python 3.11 or newer and run the tests.

```sh
python3 plugins/pack.py plugins/Apple/mac-cores mac-cores.zip
python3 -B -m unittest discover -s plugins/Apple/tests
```

Install the ZIP in **Plugins** for the intended Mac. The status row reports the scheduler, requested policy changes acknowledged by Guesthouse and the selected placement. A declined request leaves the previous setting in effect.
