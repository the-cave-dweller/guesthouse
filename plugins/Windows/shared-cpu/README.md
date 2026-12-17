# PC Workspace for Windows

> Historical preview host notes. For current packages and supported features see the [catalog](../../../README.md).

Use this plugin to balance Windows CPU work with Linux activity, check host resources and label devices locally. It works independently of desktop integration. The Linux companion asks for `events` to follow the machine and `move-vcpus` to request a CPU placement. USB actions remain individual Guesthouse controls.

This Linux companion uses the existing Guesthouse CPU placement API. The standard package leaves the vCPU count, memory and saved pinning policy unchanged. It reads the configured count at machine start. A placement change can affect both the guest processors and QEMU's service threads.

- **Startup** keeps the current placement on first enable. Choosing it after another mode restores the machine's boot policy. Disable Core Pinning in Hardware if the guest should share all available host CPUs.
- **Physical cores** offers one Linux hardware thread per distinct core to Guesthouse. On a single-thread-per-core guest with enough free cores, each vCPU gets a different physical core. Linux can still use every core. The host may share the selected set when other machines occupy cores or the guest booted with paired threads. If the configured count is unknown or exceeds the available physical cores, the plugin warns and leaves placement unchanged. Select Startup to reset. The Windows processor count and virtualization status stay the same.
- **Prefer 3D V-Cache** is experimental. On a host with two L3 sizes, it asks for the larger-cache group after eight light samples. Two busy samples request the startup policy again. The guest processor count stays constant. Linux still runs on both groups.
- **Cache only** and **Other cores** request the corresponding group. Only use them on CPUs with distinct cache groups. Choose Startup before disabling if you want to undo a live move immediately.

The preference samples aggregate Linux load every second, including VM work. Thresholds are relative to the physical cores in the larger L3 group. This is a load heuristic, not a game detector or a performance guarantee. It makes no automatic move when it cannot find two different cache sizes. A host with Core Pinning enabled may restrict the startup policy. The standard package reports available memory for information.

Run `python3 plugins/pack.py plugins/Windows/shared-cpu shared-cpu.zip` from the repository root for the standard package. Python 3 is required on Linux. No Windows service or new guest driver is needed.

## Devices and aliases

**Check work setup** opens a KDialog report with the configured display, CPU count, RAM, sound and host availability. A device node alone cannot verify camera capture. **Show manual USB controls** uses Guesthouse's own device list. Each transfer requires a user action. Return borrowed devices before removal.

The GPU and monitor labels appear in the plugin status. Clear the fields to reset them. Labels never identify the capture target and never change Windows device names, drivers or registry entries. A guest update can change reported device details independently of these aliases.

The package retains the original `shared-cpu` identifier and `placement` setting. To migrate from older separate packages, copy any custom labels from Display Labels, return any borrowed devices and remove Display Labels and Work Devices once you have verified the new settings. A new package requires approval.

## Balanced

With core pinning off, this policy requests a hardware thread on each physical core when possible. After three seconds of sustained Linux work or CPU scheduling pressure it returns placement to the boot policy so Linux can migrate the VM's threads. It waits for fifteen quiet samples before narrowing again. Guests too large for distinct physical cores use startup placement. CPU placement leaves the guest processor count and RAM alone. Memory control is a separate opt-in.

To favor selected Windows games, enter their executable names separated by commas. Balanced reads the Guesthouse App Windows list once per second and matches the focused, visible main window by exact filename. It stores no window titles. An empty list turns off these queries. After two matching samples, the guest favors the larger cache only if every vCPU fits on a distinct physical core in that group. When the topology is unknown or demand exceeds the group's capacity, the original affinity lets Linux schedule the threads. Three misses return to desktop behavior. Cores remain available to Linux throughout. This mode does not require a display plugin. Use **Startup** before disabling to restore the original affinity while Windows is running.

## Dynamic RAM Handler

Use this experimental variant when you want Linux to reuse idle guest pages. The standard PC Workspace package keeps its existing permissions. Build the variant from the repository root with `python3 -B plugins/Windows/pack-memory.py shared-cpu-memory.zip`. It replaces PC Workspace under the same ID. Each machine needs the matching Linux host, a local Windows GPU boot, the Hyper-V memory device in QEMU and a working Windows Dynamic Memory driver.

### Set a starting size and a limit

> **For light work, we recommend at least 16 GiB of physical RAM shared by Linux and Windows.** Games and large projects can need more. On an 8 GiB host, the GPU and desktop allowances leave too little for a safe Windows start. Guesthouse refuses the start, even with swap available.

1. Install Windows normally. After installation, review the extra **adjust-memory** permission and enable **Dynamic RAM Handler (cold start)**. This switch starts off. The manual Hardware value stays saved for a future manual boot. It has no bearing on automatic sizing.
2. Leave **Windows startup RAM** on **Automatic** for half the detected host RAM, bounded to 4–16 GiB. **8 GiB** and **16 GiB** request a particular size. Host load, other guests and hardware limits can reduce it. Startup stops below a safe budget of 4 GiB.
3. Leave **Dynamic RAM ceiling** on **Automatic** for the smaller of host capacity and 48 GiB, or choose **32 GiB**, **48 GiB** or **Host budget**. An incremental boot offers a sparse address range and omits ACPI S4 (hibernation) for the duration of the boot. Linux memory and GPU allowances still limit each loan. Windows applications see the memory accepted by the driver. A larger address range alone cannot increase that figure.
4. Shut down Windows completely and start it. Check the status in **Plugins**. An incremental guest gets a single 512 MiB growth probe after at least a minute and several quiet samples, provided both systems have room. If the guest does not acknowledge new memory, the host withdraws that option for this boot. It can still reclaim and return pages within the confirmed size.

For an application that checks available RAM at launch, click **Prepare up to 8 GiB more for launch** after Windows settles. Each 1 GiB step checks Linux headroom and the previous Windows response. Preparation may stop early under pressure or if another guest is waiting. A quiet period of 90 seconds after the last step normally gives you time to open the application. Reclaim can start sooner if Linux is under pressure.

**Host budget** uses the detected physical total rounded up to a whole GiB for the address range. Only the smaller live budget is available to borrow. Firmware inventory can still show the original boot size after a successful increase. Use the Windows physical memory API to check what applications can use. The commit limit can also include a page file.

**Full ceiling** uses the explicit ceiling as the requested boot size, limited by the safe budget. With an automatic ceiling it uses the normal automatic boot size. It is the compatibility choice for a driver that cannot install additional memory after boot. Windows sees the boot size less hardware reservations. Even with sparse backing, Windows may touch almost every page during startup. Choose this mode only when the whole starting size fits comfortably. Neither mode promises applications more memory than Windows has actually accepted.

### How the controller decides

- **Linux** supplies MemTotal and MemAvailable. The live margin includes 2 GiB for GPU I/O and extra desktop room calculated as one quarter of total RAM minus 2 GiB, clamped to 2–16 GiB. Swap never increases the lending budget. The independent hardware check counts other slots. On a 16 GiB PC with 10 GiB available, the live margin leaves up to 6 GiB for a new guest.
- **Other Windows guests** in the same user runtime publish short-lived requests under a lock. A pending advance reduces what another slot may request. The remaining surplus is split among guests that need RAM. Idle guests keep their own safety checks. A machine without the permission never receives commands from another machine. Its actual host consumption still affects MemAvailable.
- **Sparse memory** matters after a successful increase. Windows can accept a block before touching its pages. Linux still counts those pages as available. The host checks allocated blocks in the machine's RAM file and deducts the unbacked portion from the next loan, including loans to other slots. This also covers startup memory returned to Windows after an earlier reduction. If the file cannot be identified, the entire extension counts against the surplus. A failed request expires independently of these reports.
- **Windows** reports its budget and available memory. Before reclaiming, the host independently checks visible RAM, free RAM, page output and commit usage. Missing performance counters pause reclamation. At 64 pages written per second or 85% commit usage (80% for boots up to 8 GiB) the host pauses cuts for 30 seconds. These thresholds are conservative policy choices. The plugin can request a small recovery block if Linux has room.
- **Feedback** normally runs every five seconds. After quiet samples, ordinary reductions are 256 or 512 MiB at least 20 seconds apart. A guest can operate below its startup size. Incremental boots with a larger extension have a hard floor of 4 GiB. A fixed range keeps at least 75% of the baseline and at least 4 GiB. Both retain additional free space based on the current workload. A drop in Linux memory, Linux pressure stalls, a guest allocation burst or a selected foreground game can change the pace. The incremental path requests at most 2 GiB of new memory per step.
- **During a game** the controller protects extra free memory for scene changes. After six stable intervals it may reclaim 256 MiB at a time, at least 30 seconds apart. It leaves a further gap above the refill threshold to avoid repeated reversals. Linux direct reclaim and swap writes are sampled as deltas. Old totals or routine background cache scans do not trigger a reaction.

When Windows stops reporting its visible RAM, the host pauses adjustments and restores the guest budget. To resume, the driver must confirm the restored target and Windows must report the same visible total twice, at least five seconds apart, with no commit pressure. A conflicting total stops adjustments for the rest of the boot.

The status distinguishes the driver's acknowledged budget from its effective limit. Neither number measures physical host use. For testing, compare Windows' visible total and available memory with the allocated blocks of the guest RAM file and Linux MemAvailable. A growth request accepted by QEMU can still be declined by Windows.

### Stop sharing

Turn the switch off to release the controller. The host asks for the last confirmed size only as Linux headroom permits. A stalled controller loses its lease after 25 seconds while the host is running. If the host exits, the driver stops responding or Linux is busy, recovery can be delayed. Leave the switch off and fully shut down and start Windows to return to normal allocation. Network and file permissions remain independent.
