# Using Guesthouse plugins on Linux

Use the **Plugins** tab in this fork to add features to an existing machine. Choose a plugin from the [Windows catalog](Windows/), or try [Windows Session Status](Windows/session-status/) first. It displays sign-in status and requires Python 3 on Linux.

[Install a ZIP](#install-a-zip) · [Plasma](#use-windows-apps-in-plasma) · [Memory](#share-memory-with-linux) · [Storage](#track-disk-space) · [Remove a plugin](#update-or-remove-a-plugin)

## Install a ZIP

1. Select the machine and open **Plugins → Choose ZIP**.
2. Check the package name, permissions, license and any files it will install in Windows. A host program runs with your Linux account's access. Only install packages you trust.
3. Choose **Install and Turn On**. Open **Show Options** to configure the plugin. Opening another panel collapses the previous one. Permission and device prompts stay visible.
4. Check the status under the plugin name. Open **Log** if a feature is waiting for a session, a device or a restart.

The Linux program can start while the machine is running. If the ZIP includes a Windows component, the guest agent installs it on the next full machine start. Save your work before shutting down. A driver warning is based on filenames. An installer may also contain a driver. Check its publisher and signature before proceeding.

## Use Windows apps in Plasma

Enable **App Windows**, sign in to Windows and open **Plasma Desktop Integration for Windows → Show Options**. Close **Show Screen** to see individual windows. The [Plasma plugin](Windows/app-fit/) works on its own.

| To do this | Choose this option |
|---|---|
| Follow Plasma's light or dark mode and accent color | **Share Plasma appearance with Windows**. Turn it off while signed in to restore the previous colors. **Use the Plasma cursor** is a separate switch. |
| Restore pinned shortcuts at sign-in | **Show pinned apps only while signed in**. Requires Plasma 6 and `qdbus6`. To keep the pins permanently, wait for them to reappear before turning this off. |
| Open a file from Dolphin | **Open files from Dolphin in Windows**. Right-click a supported file and choose an app. Dolphin keeps the preference and can use the available Linux handler while Windows is offline. |
| Switch between apps with KWin | In **App Windows**, use **Alt+Tab** or **Alt+Shift+Tab** to switch between Linux and Windows apps in the same list. In **Show Screen**, the focused viewer follows Guesthouse’s keyboard shortcut preference and Windows switches its own apps by default. |
| Keep the pointer inside a game | **Capture hidden cursor on click (Wayland)**. In **Show Screen**, click inside the active picture when the game hides the pointer. Focus loss or a visible cursor releases automatic capture. **Ctrl+Alt+M** toggles manual capture. |
| Inspect applications by process | **Windows apps in Plasma System Monitor**. Reopen System Monitor to see the Windows page. **Close window** lets the app prompt you to save. **Force quit** can discard changes in every window of that process. |
| Terminate the application under the pointer | **Ctrl+Meta+Esc ends the selected app** temporarily replaces KWin's shortcut. This can immediately end a Linux app or a process in Windows. Turn the option off to restore the binding. |

The plugin uses Python 3, KDialog and the signed-in Windows account. A PowerShell window may briefly appear. See the [requirements for System Monitor, Wayland and X11](Windows/app-fit/) before enabling those options.

### Share folders and save changes

Open **Manage shared folders**. The plugin pairs Linux XDG directories with Windows known folders by role, so their names and languages can differ. Select the locations in one checklist and confirm once.

- The usual selection creates a shared subfolder in each chosen location. Windows can read, change and delete files inside those subfolders.
- To give Windows access to existing files, explicitly choose **one** entire folder. Guesthouse keeps any existing share.
- Leave the plugin on through a full shutdown and start. After the drive connects, open a shared file in place to edit the original. For other files, approve a temporary copy and use **Save As** to keep edits.

To undo sharing, open the same control while signed in. Cancel a pending request or select **Unlink**, then leave the plugin on through shutdown so the drive disconnects. The files stay on disk.

## Choose startup apps and CPU settings

[Startup Apps for Windows](Windows/work-apps/) requires App Windows and a signed-in guest. Use **Choose Windows apps** to select up to 16 programs. Try **Open selected apps now** before enabling **Open selected apps at Windows sign-in**. All accounts on the machine share the selection. A reconnect can launch the apps again. Use **Clear selection** before removal.

[PC Workspace for Windows](Windows/shared-cpu/) manages CPU placement, local GPU and display labels, and device checks. **Balanced** can adjust placement as Linux load changes. Enter Windows game executable names separated by commas. Keep your keyboard, mouse and tracking devices on Linux. Unmount disks before lending them over USB and return borrowed devices when finished.

## Share memory with Linux

Install Windows normally first. The experimental **Dynamic RAM Handler** is an optional build of PC Workspace. It replaces the standard package under the same ID and requests the additional `adjust-memory` permission. The standard package keeps its original permissions.

> We recommend at least **16 GiB of physical RAM for the entire PC** for light work. Games may need more. With only 8 GiB, the desktop and GPU reserves can prevent a safe start. Swap does not increase the budget.

1. From the repository root, run `python3 -B plugins/Windows/pack-memory.py shared-cpu-memory.zip` with Python 3.11 or later. Review and install the ZIP.
2. Enable **Dynamic RAM Handler (cold start)**. It starts off. Guesthouse keeps the manual Hardware setting for later.
3. Leave **Windows startup RAM (incremental growth)** on **Automatic** to request half of physical RAM, bounded to 4–16 GiB. You can also request 8 or 16 GiB. Available Linux memory and hardware limits can lower the starting amount.
4. Set **Dynamic RAM ceiling at next start**. **Automatic** uses the smaller of the host capacity and 48 GiB. **Host budget** uses the detected capacity rounded up to a whole GiB as the address range. Fixed 32 and 48 GiB options are also available. All modes respect the live budget.
5. Shut down Windows completely and start it again. Incremental growth disables S4 hibernation for that boot.

For example, a 16 GiB host reserves 4 GiB for Linux and the GPU. With no competing guest requests, the automatic starting sizes are as follows.

| Linux memory available before startup | Windows startup request |
|---|---|
| 12 GiB | 8 GiB |
| 10 GiB | 6 GiB |
| 8 GiB | 4 GiB |
| Below 8 GiB | Free some memory and try again. |

The status shows the current driver budget and its ceiling. Applications see the memory Windows has accepted. Firmware inventory can keep showing the startup size, and the commit limit can include the page file. Linux can reuse returned pages. The controller counts outstanding requests from other guests and checks paging and free memory before shrinking.

If a program checks memory on launch, wait for sign-in and choose **Prepare up to 8 GiB more for launch**. The controller requests 1 GiB at a time and checks the driver after each step. It usually keeps the extra room for 90 seconds after the last step. If the driver cannot add memory, check the [Full ceiling trade-offs](Windows/shared-cpu/README.md#dynamic-ram-handler) before changing the startup mode.

To go back to manual allocation, turn the switch off, shut down Windows and start it again. Network and shared folder permissions are independent.

## Track disk space

Enable [Dynamic Storage for Windows](Windows/dynamic-storage/) for a machine with a standalone qcow2 system disk. With Windows running, compare **Disk** (virtual capacity), **Image** (allocated file space) and **Linux free** (on the image volume). Choose the size of changes to highlight. The setting only controls the display.

Windows reports unused blocks through the existing discard path. After a large deletion, **Open Optimize Drives in Windows** lets you review the volume in the signed-in session if App Windows is enabled. Snapshots and shared extents can retain data. No step requires reducing the Windows partition or deleting a snapshot.

## Update or remove a plugin

Keep the machine library and configuration directory when updating Guesthouse. Keep a copy of the previous ZIP. A changed package needs fresh approval. If a host update makes a plugin incompatible, turn it off and use the regular viewer until a compatible version is ready.

Before removal, unlink shared folders, restore appearance and pins, and return USB devices as applicable. **Turn Off** affects the selected machine. **Remove** asks for confirmation and removes the user copy from all machines. Guesthouse removes managed Windows components when the agent becomes reachable or on the next start. Firewall changes take effect at startup. External installers may require their own uninstallers. Bundled plugins can be turned off.

To build your own plugin, follow the [first plugin tutorial](README.md#make-your-first-plugin) and the [API reference](../docs/plugins.md).
