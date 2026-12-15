# CPU Sharing for Windows

This Linux companion uses the existing Guesthouse CPU placement API. It never changes the user's vCPU count, RAM or saved pinning policy. It reads the configured count at machine start. A placement change can affect both the guest processors and QEMU's service threads.

- **Startup** keeps the current placement on first enable. Choosing it after another mode restores the machine's boot policy. Disable Core Pinning in Hardware if the guest should share all available host CPUs.
- **Physical cores** offers one Linux hardware thread per distinct core to Guesthouse. On a single-thread-per-core guest with enough free cores, each vCPU gets a different physical core. Linux can still use every core. The host may share the selected set when other machines occupy cores or the guest booted with paired threads. If the configured count is unknown or exceeds the available physical cores, the plugin warns and leaves placement unchanged. Select Startup to reset. The Windows processor count and virtualization status stay the same.
- **Prefer 3D V-Cache** is experimental. On a host with two L3 sizes, it asks for the larger-cache group after eight light samples. Two busy samples request the startup policy again. The guest processor count stays constant. Linux still runs on both groups.
- **Cache only** and **Other cores** request the corresponding group. Only use them on CPUs with distinct cache groups. Choose Startup before disabling if you want to undo a live move immediately.

The preference samples aggregate Linux load every second, including VM work. Thresholds are relative to the physical cores in the larger L3 group. This is a load heuristic, not a game detector or a performance guarantee. It makes no automatic move when it cannot find two different cache sizes. A host with Core Pinning enabled may restrict the startup policy. Memory availability is informational.

Package the directory as a ZIP. Python 3 is required on Linux. No Windows service or new guest driver is needed.
