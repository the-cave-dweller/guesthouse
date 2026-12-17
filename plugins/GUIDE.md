# Using Guesthouse plugins on Linux

Use the **Plugins** tab in this fork to add features to an existing machine. Choose a plugin from the [Windows catalog](Windows/), or try [Windows Session Status](Windows/session-status/) first. It displays sign-in status and requires Python 3 on Linux.

[Install a ZIP](#install-a-zip) · [Plasma](#use-windows-apps-in-plasma) · [Memory](#share-memory-with-linux) · [Remove a plugin](#update-or-remove-a-plugin)

## Install the Linux preview

Use the Linux x86-64 archive and the plugin ZIPs from the **same fork release**.
The separate upstream installer downloads upstream builds. This preview uses
the same per-user installation and machine folders as Guesthouse. Close active
VMs normally and back up important machine data before changing builds.

Download the archive and `SHA256SUMS` to an empty directory. Add the individual
ZIPs you want. Check that each downloaded file is listed and passes verification.
Run the installer as your desktop user. Inspect the dry run before continuing.

```sh
sha256sum --ignore-missing -c SHA256SUMS
tar -xf guesthouse-0.20.1-plugins.1-x86_64.tar.xz
cd guesthouse-0.20.1-plugins.1-x86_64
sh ./install.sh --linux --dry-run --payload="$PWD"
sh ./install.sh --linux --payload="$PWD"
```

The installer checks host libraries and can request system dependencies
and optional helpers. Keep the archive for reinstalls. Upstream updates
can replace the fork's plugin support. Windows guest tools in this preview
are unsigned. Verify their origin before installing them in your VM.

## Find a plugin for your machine

Switch machines with **Plugins** open. The system name and count change with
the selection. A package for all systems can appear on both machines with
different switches and machine settings. A new machine starts with no grants.

- **Choose ZIP** checks the system before asking for approval. Confirm to install
  the package on Linux and turn it on for the selected machine.
- **Choose Folder** adds a package to the shared library. Select a matching
  machine to turn it on. Existing packages need no reinstall.
- **Turn off** affects the current machine. **Remove** deletes the user copy
  for all machines. Updating a shared package can require approval again.

For the complete library, run `guesthouse-vm plugins list --json`.
The `target` field identifies the guest system. A plugin author can
[declare a target](../docs/plugins.md#guest-system-selection).

## Understand plugin permissions

Guesthouse remembers approval for each machine and installed package. Review
all requested permissions together before accepting. A settings-only plugin
can apply a supported host preference without starting a companion. A plugin
with a Linux program runs with your account's access.

A plugin may request separate permissions for CPU placement (`move-vcpus`),
background CPU scheduling (`schedule-vcpus`) and disk worker priority
(`schedule-io`). Granting one does not grant the others. On normal disconnect,
Guesthouse attempts to restore temporary scheduling changes. The approval
stays saved. See the [permission list](../docs/plugins.md#capabilities).

## Install a ZIP

1. Select the machine and open **Plugins → Choose ZIP**.
2. Check the package name, permissions, license and any files it will install in Windows. A host program runs with your Linux account's access. Only install packages you trust.
3. Choose **Install and Turn On**. Use the switch next to **Show Options** to turn the plugin off or back on. Open **Show Options** to configure it or select **Review Access** if an update needs approval. Opening another panel collapses the previous one. Permission and device prompts stay visible.
4. Check the status under the plugin name. Open **Log** if a feature is waiting for a session, a device or a restart.

The Linux program can start while the machine is running. If the ZIP includes a Windows component, the guest agent installs it on the next full machine start. Save your work before shutting down. A driver warning is based on filenames. An installer may also contain a driver. Check its publisher and signature before proceeding.

## Use Windows apps in Plasma

Enable **App Windows**, sign in to Windows and open **Windows to Plasma Translation Layer → Show Options**. Close **Show Screen** to see individual windows. The [Plasma plugin](Windows/app-fit/) works on its own.

| To do this | Choose this option |
|---|---|
| Open Windows links and shared documents in Plasma | Turn on **Offer Plasma default apps in Windows** and use **Choose default apps in Windows**. Requires a writable share and confirmation in Plasma. |
| Follow Plasma's light or dark mode and accent color | **Share Plasma appearance with Windows**. Turn it off while signed in to restore the previous colors. **Use the Plasma cursor** is a separate switch. |
| Show Linux behind a translucent or shaped window | **Window transparency (SDR)** is off by default. It requires the updated Windows helper and a [supported capture format](Windows/app-fit/TRANSPARENCY.md). Older helpers keep the ordinary view. |
| Restore pinned shortcuts at sign-in | **Show pinned apps only while signed in**. Requires Plasma 6 and `qdbus6`. To keep the pins permanently, wait for them to reappear before turning this off. |
| Open a file from Dolphin | **Open files from Dolphin in Windows**. Right-click a supported file and choose an app. Dolphin keeps the preference and can use the available Linux handler while Windows is offline. |
| Switch between apps with KWin | In **App Windows**, use **Alt+Tab** or **Alt+Shift+Tab** to switch between Linux and Windows apps in the same list. In **Show Screen**, the focused viewer follows Guesthouse’s keyboard shortcut preference and Windows switches its own apps by default. |
| Keep the pointer inside a game | **Capture hidden cursor on click (Wayland)**. In **Show Screen**, click inside the active picture when the game hides the pointer. Focus loss or a visible cursor releases automatic capture. **Ctrl+Alt+M** toggles manual capture. |
| Inspect applications by process | **Windows apps in Plasma System Monitor**. Reopen System Monitor to see the Windows page. **Close window** lets the app prompt you to save. **Force quit** can discard changes in every window of that process. |
| Terminate the application under the pointer | **Ctrl+Meta+Esc ends the selected app** temporarily replaces KWin's shortcut. This can immediately end a Linux app or a process in Windows. Turn the option off to restore the binding. |

The plugin uses Python 3, KDialog and the signed-in Windows account. A PowerShell window may briefly appear. See the [requirements for System Monitor, Wayland and X11](Windows/app-fit/) before enabling those options.

### Windows tray and window controls

Enable **Show Windows icons in the Plasma tray**. Left-click invokes the
Windows action. Right-click requests its menu. Plasma places a readable
menu at the clicked tray item, including on a side panel or another display.
Private windows and commands that cannot be verified stay in Windows.
Use **Choose visible menu and tray apps** in the plugin to hide an item.

The viewer's tray menu also controls **Use Plasma icons** and the optional
floating title and window buttons. See [window behavior](Windows/app-fit/)
for supported file views, drag previews and controls.

### Share folders and save changes

Open **Manage shared folders**. The plugin pairs Linux XDG directories with Windows known folders by role, so their names and languages can differ. Select the locations in one checklist and confirm once.

- The usual selection creates a shared subfolder in each chosen location. Windows can read, change and delete files inside those subfolders.
- To give Windows access to existing files, explicitly choose **one** entire folder. Guesthouse keeps any existing share.
- Leave the plugin on through a full shutdown and start. After the drive connects, open a shared file in place to edit the original. For other files, approve a temporary copy and use **Save As** to keep edits.

To undo sharing, open the same control while signed in. Cancel a pending request or select **Unlink**, then leave the plugin on through shutdown so the drive disconnects. The files stay on disk.

## Share a microphone or camera with Windows

Use [Virtual USB](Windows/virtual-usb/) for ordinary audio and video inputs.
Keep the Linux device connected. The plugin supplies a virtual device to
Windows through the Linux audio and video session. No physical USB assignment
or Windows plugin installer is needed.

1. Shut down the Windows machine normally. Install `virtual-usb.zip` from
   the same preview as the Linux program. The ZIP includes a second QEMU
   with the capture models. Guesthouse verifies both binaries against the
   installed release before using it. No root access or system QEMU changes
   are needed to activate the plugin.
2. Enable **Virtual USB** for this machine, review the `virtual-media`
   permission and start the machine. Open **Choose camera and microphone** and select a source.
   Choose **Share** for each input you want Windows to see.
3. Select the virtual device in the Windows application. A Windows preview
   also counts as a capture request. Closing the last capture stops that
   stream. **Disconnect** removes the virtual device. The next session
   starts with no selected sources.

Turning off the plugin revokes active devices. The next full shutdown
and start uses the base QEMU again. Restarting Windows inside the running VM
keeps the existing process. For incompatible packages, see the
[checks and recovery steps](../qemu/README.md#pair-a-virtual-usb-zip-with-a-release).

Linux keeps its default devices. Concurrent use depends on PipeWire, the
driver and the other application's access mode. If a device is absent, check
the [input requirements](Windows/virtual-usb/README.md#requirements) and whether
another program has exclusive access. Detection uses capabilities and the
source's hardware path. The display's tracking hardware and controllers
stay outside the picker. Physical USB assignment in PC Workspace is a
different operation and makes the selected hardware unavailable to Linux.

## Use head tracking with Windows games

For a supported 3D monitor, keep the tracking camera, lens controller and USB
hub on Linux. The optional **SpatialHub game and video profiles** companion
selects fullscreen games for the Linux viewer. Ordinary webcam sharing is
independent of head tracking.

1. Use SpatialHub 3.6.24 on Linux with the 0.2.0 companion. Check the
   **running service** version after upgrading. Avoid a second service
   trying to own the same display.
2. In **App Windows**, add the game executable name to the companion's
   game list and enter fullscreen again. For **Show Screen**, select the
   game profile for that screen only if you want it applied to the whole
   desktop. Automatic profile detection in Show Screen requires the
   VirtualHub connection described in the companion's guide.
3. Use the Linux game profile to adjust parallax. The Linux viewer combines
   the game image and depth with the locally measured head position. The
   Windows depth provider is optional. It does not need camera frames or
   head coordinates.
4. Leave fullscreen or close the game to finish that session. A separate
   Linux session can keep tracking. Never attach the display's USB branch
   to Windows to enable this feature.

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

## Update or remove a plugin

| Change | What to expect |
|---|---|
| Update Guesthouse only | Keep the machine library and configuration directory. An unchanged compatible plugin retains its settings, approval and on/off state. A user-installed copy takes priority over a bundled one with the same ID. |
| Install a different plugin package | Keep the previous ZIP. Review the changed package once on each machine that uses it. Existing values carry forward where the new settings still accept them. |
| Install a package requiring a newer host | Guesthouse rejects the incompatible replacement and keeps the installed copy. Check the minimum version and any required host extension. |
| Turn off a plugin temporarily | Its program stops on that machine. Re-enabling the unchanged package restores its use without another approval. |

For a plugin that will not start, check its status and log. The [terminal guide](../docs/headless.md#plugins)
explains how to distinguish missing approval from a host compatibility issue.

Before removal, unlink shared folders, restore appearance and pins, and return USB devices as applicable. The switch affects only the selected machine. **Remove** asks for confirmation and removes the user copy from all machines. Guesthouse removes managed Windows components when the agent becomes reachable or on the next start. Firewall changes take effect at startup. External installers may require their own uninstallers. Bundled plugins can be turned off.

To build your own plugin, follow the [first plugin tutorial](README.md#make-your-first-plugin) and the [API reference](../docs/plugins.md).
