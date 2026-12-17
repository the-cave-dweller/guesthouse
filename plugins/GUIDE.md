# Using Guesthouse plugins on Linux

[Download the Linux preview and plugin ZIPs](https://github.com/the-cave-dweller/guesthouse/releases/tag/plugins-preview-0.20.1-2) · [Build from source](BUILD.md)

**Guesthouse 0.20.1 · Plugins preview 2** runs on Linux x86-64 with glibc 2.39 or later. The packages below add features to Windows and macOS VMs. You can use Guesthouse without installing any of them. For a quick first test, try Windows Session Status on a Linux host with Python 3.

[Windows ZIPs](#choose-a-zip) · [macOS ZIPs](#macos-guests-on-linux) · [Install a ZIP](#install-a-zip) · [Compatibility](#find-a-plugin-for-your-machine) · [Locked settings](#why-a-setting-is-locked) · [Troubleshooting](#troubleshoot-a-plugin) · [Camera and microphone](#share-a-microphone-or-camera-with-windows) · [Plasma](#use-windows-apps-in-plasma) · [Memory](#share-memory-with-linux) · [Remove a plugin](#update-or-remove-a-plugin)

## Changes on the main branch

The current source includes [private dependencies](README.md#bundle-private-dependencies) and [plugin diagnostics](../docs/plugins.md#diagnostics). The preview linked above predates these additions. A plugin author can include its libraries in the same ZIP. Review the listed components and permissions before enabling it. Changing a library requires another approval. When reporting a problem, check the enabled plugin IDs and versions in `machine/enabled-plugins.txt` inside the diagnostic archive. A disabled plugin stays installed and is omitted from this list.

## Install the Linux preview

Use the Linux x86-64 archive and the plugin ZIPs from the **same fork release**.
The separate upstream installer downloads upstream builds. This preview uses
the same per-user installation and machine folders as Guesthouse. Close active
VMs normally and back up important machine data before changing builds.

Download `guesthouse-0.20.1-plugins.2-x86_64.tar.xz` and `SHA256SUMS` from **Assets** to an empty directory. Add the individual
ZIPs you want. Check that each downloaded file is listed and passes verification.
Run the installer as your desktop user. Inspect the dry run before continuing.

```sh
sha256sum --ignore-missing -c SHA256SUMS
tar -xf guesthouse-0.20.1-plugins.2-x86_64.tar.xz
cd guesthouse-0.20.1-plugins.2-x86_64
sh ./install.sh --linux --dry-run --payload="$PWD"
sh ./install.sh --linux --payload="$PWD"
```

The installer checks host libraries and can request system dependencies
and optional helpers. Keep the archive for reinstalls. Upstream updates
can replace the fork's plugin support. Windows guest tools in this preview
are unsigned. Verify their origin before installing them in your VM.

## Choose a ZIP

For a **Windows guest**, download only the features you want. Install each ZIP as downloaded. Both PC Workspace builds share the same plugin ID, so pick one.

| ZIP | Use it for | What to check first |
|---|---|---|
| `session-status.zip` | Check whether someone is signed in to Windows | Python 3 on Linux |
| `app-fit.zip` | Show individual Windows apps in Plasma, integrate the tray and link folders | Enable App Windows, then sign in to Windows |
| `work-apps.zip` | Launch a group of Windows apps together or automatically at sign-in | Enable App Windows before VM startup. Install KDialog on Linux |
| `plasma-icons.zip` | Apply Plasma icons to supported folders and desktop items in Windows | Enable **Use Plasma icons in Windows** while signed in |
| `shared-cpu.zip` | Manage CPU placement and inspect hardware | Standard PC Workspace |
| `shared-cpu-memory.zip` | Add experimental dynamic RAM to PC Workspace | Replaces the standard variant. Review the extra memory permission |
| `virtual-usb.zip` | Share a supported camera or microphone with Windows | Use the paired release ZIP and a complete shutdown and start |
| `nvidia-api.zip` | Configure the GPU identity or native 64-bit NVAPI | Requires NVIDIA GPU-PV controls v2. Native NVAPI can affect DLSS |
| `rtx-frame-generation.zip` | Request or restore the Cyberpunk 2077 6× multiplier | Use **Check GPU and Cyberpunk settings** first |

See the [Windows catalog](Windows/) for each plugin's requirements. The **Actions** bundle is for developers. Its smaller Virtual USB ZIP needs a host already built with capture support. Use the ZIP in **Releases** with the Linux preview.

## macOS guests on Linux

Use an [installed macOS guest](../docs/macos.md) on a compatible Linux host. Guesthouse downloads the macOS support component separately. Select that machine, open **Plugins → Choose ZIP**, review access and enable either or both packages. These plugins work from Linux.

| ZIP | How to use it | How to undo it |
|---|---|---|
| [`display-resolution.zip`](Apple/display-resolution/) | Select **Match monitor** for physical pixels, **Match desktop** for scaled dimensions, or a fixed size. Shut down the VM fully and start it again. | Select **Guesthouse setting** or turn the plugin off, then fully stop and start the VM. |
| [`mac-cores.zip`](Apple/mac-cores/) | On a Linux host with Python 3, leave **Startup** and **Follow Linux** selected to yield CPU time during sustained contention. | Select **Startup** after manual placement, then choose **Normal** or disable the plugin. |

On Plasma, a 4K screen at 150% gives 2560 × 1440 with **Match desktop**. Other desktops may report a single size for both automatic modes. A guest restart alone keeps the current virtual display. CPU sharing can improve host responsiveness under load. A compute-heavy guest may take longer to finish.

### Separate project download

`spatial-game-depth.zip` is an optional companion for the independent SpatialHub project. It connects fullscreen games and video to SpatialHub profiles. Skip it if you do not use that project. Guesthouse and all eleven ZIPs above work independently of it. The companion includes its own README and Python source.

## Find a plugin for your machine

A ZIP can specify a guest system. You choose the individual VM by selecting it in Guesthouse. For example, if you have two Windows VMs and a Mac, installing Windows Session Status on the first Windows VM makes it available on the second one. You still choose whether to enable it there.

| With a macOS VM selected | What you see in Plugins |
|---|---|
| A macOS plugin such as Display Resolution | The plugin appears. Finish installing macOS before enabling it. |
| An installed Windows-only plugin | The row is hidden. Switch to a Windows VM to see it again. |
| A Windows-only ZIP selected with **Choose ZIP** | A notice identifies the required system. Guesthouse stops before installing or replacing anything. |
| A plugin for all systems | The row appears on each supported machine. Approval and the on/off switch belong to the selected VM. |

The list and count follow the selected machine. App-wide settings can be shared across machines. A new machine starts with no grants.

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

## Why a setting is locked

A plugin can declare a setting it needs when you review the ZIP. Guesthouse shows the name of the dependent plugin on the affected control. You can still turn on a missing prerequisite.

For example, **Windows to Plasma Translation Layer** needs **App Windows**. Its **Linux folders (read-only)** option needs a shared folder. **Offer Plasma default apps in Windows** also needs write access to that folder.

To change a protected setting, open **Plugins → Show Options** on the same VM and turn off the feature that needs it. If the requirement applies to the entire plugin, use the plugin switch. When several plugins depend on the setting, release each dependency. Your saved setting stays in place until you change it.

## Install a ZIP

1. Select the machine and open **Plugins → Choose ZIP**.
2. Check the package name, permissions and any files it will install in Windows. **License** opens the included terms in a separate dialog. Close it with **×** or **Esc** to return to the same review. A host program runs with your Linux account's access. Only install packages you trust.
3. Choose **Install and Turn On**. Use the switch next to **Show Options** to turn the plugin off or back on. Open **Show Options** to configure it or select **Review Access** if an update needs approval. Opening another panel collapses the previous one. Permission and device prompts stay visible.
4. Check the status under the plugin name. Open **Log** if a feature is waiting for a session, a device or a restart.

The Linux program can start while the machine is running. If the ZIP includes a Windows component, the guest agent installs it on the next full machine start. Save your work before shutting down. A driver warning is based on filenames. An installer may also contain a driver. Check its publisher and signature before proceeding.

## Use Windows apps in Plasma

Enable **App Windows**, sign in to Windows and open **Windows to Plasma Translation Layer → Show Options**. Close **Show Screen** to see individual windows. The [Plasma plugin](Windows/app-fit/) works on its own.

| To do this | Choose this option |
|---|---|
| Open Windows links and shared documents in Plasma | Turn on **Offer Plasma default apps in Windows** and use **Choose default apps in Windows**. Requires a writable share and confirmation in Plasma. |
| Follow Plasma's light or dark mode and accent color | **Share Plasma appearance with Windows**. Turn it off while signed in to restore the previous colors. **Use the Plasma cursor** is a separate switch. |
| Show Linux behind a translucent or shaped window | **Transparency and high performance** is off by default. It requires the updated Windows helper and a [supported capture format](Windows/app-fit/TRANSPARENCY.md). Older helpers keep the ordinary view. |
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

The viewer's tray menu also controls **Use Plasma icons** for the integrated viewer. This leaves the Windows icon associations untouched. For changes inside Windows itself, use the separate **Plasma Icons for Windows** plugin. **Floating title bar** and **Blur behind translucent title bars** control the frame. Use **Windows buttons on floating bar** in the tray menu to switch the window symbols. See [window behavior](Windows/app-fit/) for supported file views and drag previews.

To bring Windows notifications into Plasma, enable **Windows notifications in Plasma**. For read-only access to Linux folders, use **Linux folders (read-only)**. Follow the sharing instructions below when Windows needs write access.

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

On Linux, check for Python 3.10 or newer, PySide6, a graphical session, PipeWire with a session manager and GStreamer with PipeWire support. The picker checks the source and its hardware path. A working device can be absent if the route cannot be verified. The guest receives standard USB video or audio with a generated serial number.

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

## Choose startup apps and CPU settings

### Startup Apps for Windows

1. Install KDialog and Python 3 on Linux. Enable **App Windows** before starting the machine, then sign in to Windows.
2. In **Plugins**, install `work-apps.zip`. Open **Startup Apps for Windows → Show Options → Choose Windows apps** and select up to 16 Start menu entries.
3. Try **Open selected apps now**. For example, open your editor and terminal together. Automatic launch starts off.
4. Enable **Open selected apps at Windows sign-in** only if every account on this VM should use that selection. Reconnecting to an existing session can launch the apps again.

If a shortcut changes, select it again. Turning off automatic launch leaves open programs running. Use **Clear selection** before removal to erase the saved list. This plugin uses the built-in App Windows feature. The Plasma viewer plugin is optional.

### PC Workspace

[PC Workspace for Windows](Windows/shared-cpu/) manages CPU placement, local GPU and display labels, and device checks. **Balanced** can adjust placement as Linux load changes. Enter Windows game executable names separated by commas. Keep your keyboard, mouse and tracking devices on Linux. Unmount disks before lending them over USB and return borrowed devices when finished.

## Share memory with Linux

Install Windows normally first. The experimental **Dynamic RAM Handler** is an optional build of PC Workspace. It replaces the standard package under the same ID and requests the additional `adjust-memory` permission. The standard package keeps its original permissions.

> We recommend at least **16 GiB of physical RAM for the entire PC** for light work. Games may need more. With only 8 GiB, the desktop and GPU reserves can prevent a safe start. Swap does not increase the budget.

1. Download `shared-cpu-memory.zip` from the release. Review and install the ZIP. Keep `shared-cpu.zip` if you plan to switch back.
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

## Troubleshoot a plugin

| Symptom | What to check |
|---|---|
| The plugin disappears after switching machines | Check the [guest system](#find-a-plugin-for-your-machine). The library is shared and each machine has its own filtered view. |
| An update asks again for permissions | An updated helper, library or requirements file changes the package fingerprint. Review the new contents under **Review Access** on each VM that uses it. |
| A plugin is enabled but waiting | Check its status and **Log**. Some features need a guest login, a device or a full shutdown and start. |
| A setting says it is required | Look for the plugin name and [turn off the dependent feature](#why-a-setting-is-locked) before changing the setting. |

On a build from `main`, create a local support report from the directory where you want to save it. Replace `NAME` with your machine ID and describe the problem.

```sh
guesthouse-report --machine NAME --kind other --description "Plugin waits after sign-in" --save-only
```

Open the archive and check `enabled_plugins` in `summary.json`. If the count is positive, `machine/enabled-plugins.txt` lists the IDs and approved versions. This describes the saved configuration even when a VM is off. Use the plugin status to check whether its program is running. Review the archive before sharing it.

## Update or remove a plugin

| Change | What to expect |
|---|---|
| Update Guesthouse only | Keep the machine library and configuration directory. An unchanged compatible plugin retains its settings, approval and on/off state. A user-installed copy takes priority over a bundled one with the same ID. |
| Install a different plugin package | Keep the previous ZIP. Review the changed package once on each machine that uses it. Existing values carry forward where the new settings still accept them. |
| Install a package requiring a newer host | Guesthouse rejects the incompatible replacement and keeps the installed copy. Check the minimum version and any required host extension. |
| Turn off a plugin temporarily | Its program stops on that machine. Re-enabling the unchanged package restores its use without another approval. |

For a plugin that will not start, check its status and log. The [terminal guide](../docs/headless.md#plugins)
explains how to distinguish missing approval from a host compatibility issue.

**Restore Original Settings** resets the selected machine’s options and the plugin’s shared preferences. It preserves approval, personal files and recovery data. Changes inside a guest can take effect when the companion reconnects. To restart a companion while keeping your options, turn the plugin off and on.

Before removal, unlink shared folders, restore appearance and pins, and return USB devices as applicable. The switch affects only the selected machine. **Remove** asks for confirmation and removes the user copy from all machines. Guesthouse removes managed Windows components when the agent becomes reachable or on the next start. Firewall changes take effect at startup. External installers may require their own uninstallers. Bundled plugins can be turned off.

To build your own plugin, follow the [first plugin tutorial](README.md#make-your-first-plugin) and the [API reference](../docs/plugins.md).
