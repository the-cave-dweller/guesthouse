# PC Workspace for Windows

This Linux companion uses the existing Guesthouse CPU placement API. It never changes the user's vCPU count, RAM or saved pinning policy. It reads the configured count at machine start. A placement change can affect both the guest processors and QEMU's service threads.

- **Startup** keeps the current placement on first enable. Choosing it after another mode restores the machine's boot policy. Disable Core Pinning in Hardware if the guest should share all available host CPUs.
- **Physical cores** offers one Linux hardware thread per distinct core to Guesthouse. On a single-thread-per-core guest with enough free cores, each vCPU gets a different physical core. Linux can still use every core. The host may share the selected set when other machines occupy cores or the guest booted with paired threads. If the configured count is unknown or exceeds the available physical cores, the plugin warns and leaves placement unchanged. Select Startup to reset. The Windows processor count and virtualization status stay the same.
- **Prefer 3D V-Cache** is experimental. On a host with two L3 sizes, it asks for the larger-cache group after eight light samples. Two busy samples request the startup policy again. The guest processor count stays constant. Linux still runs on both groups.
- **Cache only** and **Other cores** request the corresponding group. Only use them on CPUs with distinct cache groups. Choose Startup before disabling if you want to undo a live move immediately.

The preference samples aggregate Linux load every second, including VM work. Thresholds are relative to the physical cores in the larger L3 group. This is a load heuristic, not a game detector or a performance guarantee. It makes no automatic move when it cannot find two different cache sizes. A host with Core Pinning enabled may restrict the startup policy. Memory availability is informational.

Package the directory as a ZIP. Python 3 is required on Linux. No Windows service or new guest driver is needed.

## Devices and aliases

**Check work setup** opens a KDialog report with the configured display, CPU count, RAM, sound and host availability. A device node alone cannot verify camera capture. **Show manual USB controls** uses Guesthouse's own device list. Each transfer requires a user action. Return borrowed devices before removal.

The GPU and monitor labels appear in the plugin status. Clear the fields to reset them. Labels never identify the capture target and never change Windows device names, drivers or registry entries. A guest update can change reported device details independently of these aliases.

The package retains the original `shared-cpu` identifier and `placement` setting. To migrate from older separate packages, copy any custom labels from Display Labels, return any borrowed devices and remove Display Labels and Work Devices once you have verified the new settings. A new package requires approval.

## Balanced

With core pinning off, this policy requests a hardware thread on each physical core when possible. After three seconds of sustained Linux work or CPU scheduling pressure it returns placement to the boot policy so Linux can migrate the VM's threads. It waits for fifteen quiet samples before narrowing again. Guests too large for distinct physical cores use startup placement. The guest processor count and memory allocation never change.

To favor selected Windows games, enter their executable names separated by commas. On a processor with two L3 sizes, Balanced reads the Guesthouse App Windows list once per second and matches the focused, visible main window by exact filename. It stores no window titles. An empty list turns off these queries. Two matching samples favor the larger cache. Three misses or sustained CPU demand above the cache group's capacity return to shared placement. Cores remain available to Linux throughout. This mode does not require a display plugin. Use **Startup** before disabling to restore the original affinity while Windows is running.
