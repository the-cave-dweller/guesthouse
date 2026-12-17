# Running machines without a window

`guesthouse-vm` makes, starts and stops machines from a terminal. It has no window, so it runs on a PC with no desktop, over ssh. It's in the same folder as the app, which is `~/.local/lib/guesthouse/current` after `install.sh`. `install.sh` also puts a `guesthouse-vm` command in `~/.local/bin`, so it runs by name where that folder is on your PATH. It makes the same calls the app does, so a machine made or started here is the app's too, and the other way round.

```
guesthouse-vm list [--json]
guesthouse-vm status NAME [--json]
guesthouse-vm events [NAME] [--json]
guesthouse-vm start NAME [--no-wait]
guesthouse-vm stop NAME
guesthouse-vm off NAME
guesthouse-vm log NAME
guesthouse-vm command NAME
guesthouse-vm snapshots NAME
guesthouse-vm take-snapshot NAME SNAPSHOT
guesthouse-vm go-back NAME [SNAPSHOT] [--yes]
guesthouse-vm delete-snapshot NAME SNAPSHOT [--yes]
guesthouse-vm idle NAME [--minutes N]
guesthouse-vm usb NAME list [--json]
guesthouse-vm usb NAME attach DEVICE [--yes]
guesthouse-vm usb NAME detach DEVICE
guesthouse-vm plugins list [NAME] [--json]
guesthouse-vm plugins install FOLDER|PLUGIN.zip
guesthouse-vm plugins enable NAME PLUGIN [--yes --sha256 HASH]
guesthouse-vm plugins set NAME PLUGIN KEY VALUE
guesthouse-vm plugins disable NAME PLUGIN
guesthouse-vm plugins remove PLUGIN [--yes]
guesthouse-vm plugins logs NAME PLUGIN
guesthouse-vm pin NAME vcache|other|all|CPUS
guesthouse-vm windows NAME [--json]
guesthouse-vm app NAME PROGRAM [--start-menu]
guesthouse-vm apps NAME
guesthouse-vm launcher NAME list
guesthouse-vm launcher NAME add PROGRAM
guesthouse-vm launcher NAME remove PROGRAM
guesthouse-vm share

guesthouse-vm new NAME --iso PATH [--kind windows|ubuntu|plain] [--disk GIB] [--disk-folder PATH]
                       [--cores N] [--ram GIB] [--user NAME] [--amd-card PCI]
                       [--amd-driver PATH] [--intel-driver PATH]
                       [--remote-desktop on|off] [--ssh on|off]
                       [--set-up-for RECIPE [--yes]] [--lean on|off]
                       [--skip-scanning on|off] [--windows-server-index INDEX]
guesthouse-vm new NAME --kind macos [--disk GIB] [--cores N] [--ram GIB]
guesthouse-vm new NAME --kind android [--iso IMAGE] [--play on|off] [--disk GIB] [--cores N] [--ram GIB]
guesthouse-vm install NAME [--no-wait]
guesthouse-vm remove NAME [--yes]
guesthouse-vm recipes
guesthouse-vm recipe NAME [--no-wait]
guesthouse-vm duplicate NAME [--name NAME] [--throwaway [--delete-when-stopped]] [--no-wait]
guesthouse-vm export NAME FILE [--no-wait]
guesthouse-vm import FILE [--name NAME]
guesthouse-vm lean NAME [--no-wait]
guesthouse-vm scan-all NAME [--no-wait]

guesthouse-vm show NAME [--json]
guesthouse-vm set NAME SETTING VALUE
guesthouse-vm forward NAME add|remove tcp|udp HOST GUEST

guesthouse-vm setup [--driver PATH] [--card PCI]
```

NAME is a machine's id, or its name in any case. If a name fits two machines, it lists them, and the id picks one.

## Starting and stopping

- `list` has a line for each machine: its name, id, kind and what it's doing.
- `start` does what Start does in the app, and prints each step as the task writes it to the log. It ends when the machine is ready, with exit code 0, or prints what went wrong and exits with 1. A start that fails after Windows has booted turns the VM off. A Windows that asks for a password or PIN is the exception: once it is up at its sign-in screen, `start` leaves the VM on, says so in a note and exits with 0. You sign in by Remote Desktop, or on its screen in the app, and its display and shared folder are set up then. `--no-wait` returns as soon as the start is under way, and `status` says how far it is.
- `stop` asks the guest to shut down and waits. If the guest doesn't shut down in time, the VM is turned off and it says so. `off` is Force Off: the power is cut and the guest gets no chance to save anything.
- A Windows machine with `auto-snapshot` on takes a snapshot first at a start when a change that can leave Windows unable to come up is due, as the app's Start does. See [A snapshot before a risky start](#a-snapshot-before-a-risky-start).
- `log` says where the log is and shows the end of it. The log is one file for every machine, so the lines aren't sorted by machine.

## Following what machines do

`events NAME` prints a line each time the machine changes: it starts, its start takes a step, it is up, Windows restarts, a task runs in it, it stops. With no NAME it follows every machine, and a machine made meanwhile from its first look. It runs until it is ended, with Ctrl+C or by whoever reads it going away, which it notices within a second whether or not anything has changed, and a machine it alone follows that is removed ends it too. It changes nothing and asks the guest nothing. It looks once a second, at what `status` looks at: each slot's task file and the processes that are running. So it follows a machine whatever started it, the app, another `guesthouse-vm` or a task, and with the app closed. A step that comes and goes between two looks is not said, where `start` says it, as `start` reads its own task's steps from the log.

`--json` makes each line one JSON object, for a program to read. `status NAME --json` is one such object, without `event` and `time` and with `notes`, the sentences `status` prints after the state. The fields keep their names and meanings. New ones can come, so a reader should pass over a field it doesn't know.

| Field | What it is |
|---|---|
| `event` | What happened, from the list below. |
| `time` | When it was seen, in seconds since 1970. |
| `id`, `name` | The machine's id, and its name. |
| `os` | `windows`, `linux` or `plain`, as `list --json` says it. |
| `state` | `off`, `starting`, `installing`, `running` or `stopping`. |
| `task` | The action of the task running for the machine, such as `start`, `stop`, `after_reboot` or `recipe`, or `null` with none. |
| `step` | What that task is doing, in the words the app shows. Empty with no task. |
| `error` | What went wrong last, or a note the machine runs on with. Empty when there is nothing. |
| `slot` | Which VM slot it is in, while it runs or has a task, or `null`. |
| `boots` | How many times the guest has booted since its VM last started, where its firmware says so on the serial port, or 0. |

The first line for each machine is `now`, the machine as it is. The others are:

- `starting`, `installing`, `stopping`: it is in that state now. The line has the task that put it there and its first step.
- `step`: the task took its next step, which is in `step`.
- `ready`: a start or an install has finished and the machine is running. For a Windows machine its desktop is up and set up, or it waits at its sign-in screen, with a note in `error` saying so.
- `running`: it is running, and wasn't starting at the last look: a VM started some other way, such as the one `command` prints, or a stop that left it running.
- `failed`: a start or an install ended with the machine off, and `error` says why.
- `stopped`: it is off. It may have been stopped, turned off or shut down from inside the guest, and the line doesn't tell these apart. If the app was open, `status` says when nobody here stopped it.
- `task-started`, `task-finished`: a task that leaves the state as it was, such as setting up the display or running a recipe again. The `task-finished` line names the task that finished, and has its error.
- `guest-restarted`: the guest booted again in the same VM, as Windows does when it restarts. A start can restart Windows too, so it can come while the state is `starting`. When the app is open it sets the desktop up again after a restart, which comes as an `after_reboot` task.
- `removed`: the machine is gone from the library. The line has it as it was last seen.

`show NAME --json` is the machine's settings as one object, with the keys and words that `show` prints, and its closing sentences in `notes`.

## Moving a running machine's vCPUs

`pin` moves the vCPUs of a running machine, without a restart. A machine's start places them once, with Core Pinning, and nothing moves them after, so this is for a change while the guest runs: onto the V-Cache cores while a game plays in it and back once it ends, or onto cores you name to try them out.

- `vcache` is the cores beside the 3D V-Cache, on an AMD part that has it on one of its dies, and `other` is every other CPU. A CPU without V-Cache has neither.
- `CPUS` is CPUs as the kernel numbers them, such as `0-7,16-23`.
- `all` puts them back where the machine's start puts them: on the cores Core Pinning chose if it is on, and on every CPU if it is off.

Each vCPU gets a CPU of its own where they fit, as a start with Core Pinning gives them: a whole core for each, or both threads of a core for each two if the guest was told of cores with two threads when it started, which a move doesn't change. QEMU's own threads, for its disks, network and display, go to the CPUs the vCPUs don't have. Where the vCPUs don't fit one to a CPU, they and QEMU's own threads share the CPUs asked for. A core another running machine's vCPUs are pinned to is not given out. It says where they went, and the log has the same line, starting with `pin:`.

The machine's settings don't change, so its next start is as it would have been. A machine that is off is refused: Core Pinning in the app is the setting for its starts.

## Reading how busy a machine is

`idle` reads a running machine and says in plain words whether it would count as idle. It acts on nothing: no machine is paused or stopped, and no setting changes. It is the measuring half of stopping or parking a machine nobody uses, which does not exist yet. A reading takes a few seconds.

For a Windows machine it reads four things:

- the last keyboard or mouse input in the user's session, or that nobody is logged in
- the Remote Desktop sessions that are connected (one that was left disconnected doesn't count)
- what programs have asked Windows to stay awake, from `powercfg /requests`, for the display, the system, away mode and execution
- the guest's CPU time on this PC, as a share of one core over the few seconds the reading takes, which the host reads from QEMU's own process and needs nothing from the guest

Windows words its own output in the PC's language, so none of it is read by a word. The guest says its sessions by Windows' numbers and station names, and `powercfg`'s text is read by its layout. If that layout isn't what was expected, the reading says it could not be read.

A machine counts as idle only when every one of those was read and every one was quiet. Any one that says busy makes it busy, whatever else could not be read. A reading that could not be taken, such as an agent that did not answer, is never idle: it says it cannot tell. `--minutes N` is how old the last input must be to count as quiet, and is 30 by default. The CPU limit is a few percent of one core. Both are first guesses that no idle Windows has been measured against.

For an Ubuntu machine, a plain VM or a macOS machine, only the CPU time can be read, as nothing in them answers Guesthouse. That is not enough to call one idle, so it says it cannot tell, and says busy if the CPU time is.

The reading sends `guest/windows/idle.ps1` through the agent. The only thing it does in Windows is to have Guesthouse's helper in the user's session run a script there for a moment, as only a program there can see that session's input. The script, in `C:\Program Files\Guesthouse`, is removed when it is done.

`windows` lists the app windows a running Windows machine has, one line each: the guest's handle for it, program, title, size and position of the window itself, and in brackets whether it has the focus, is minimized or hidden under an overflow cell, which popup it is of which window, and where its picture is on the guest's screen when that is not where the window is. `--json` prints the helper's last layout as it sent it, which also has each window's process id, class, the title bar's height and the width of its buttons, and whether it can be resized. It is the first step towards showing one program of a guest as a window of its own.

`app NAME PROGRAM` starts a program in a running Windows machine, by its path or name in the guest, such as `C:\Windows\notepad.exe`, and says what the helper answered. With `--start-menu` PROGRAM is the id of a Start menu program instead, as `apps` lists them. It starts the program in the guest only: the guest keeps the window where its helper parks it. `guesthouse --app` does the rest as well.

Both need `set NAME app-windows on` first, which is off for every machine until then, and both say so if it is off. With it on, QEMU gets a forward of its own from a loopback port of this PC it picks, to port 8769 in the guest, as the files helper has one, and the machine needs a start for that. A machine that was started before it was turned on has no such forward, and the commands say to restart it. A helper in the user's session, Guesthouse's own program in the guest (`guesthouse-guest.exe viewer app-windows`, from `guest/windows/app`), answers: the app and the helper first show each other they have the key of the helper's start, which the start's answer gave the app, then both sides send lines of JSON. If it isn't running, `app` starts it through the agent and leaves it running, and `windows` starts it for the look and ends it after, so no helper that a look started is left running. It takes a few seconds more then. With nobody logged in to the guest there is no session for the helper, and the command says so. The helper takes one connection at a time, and a second one replaces the first, so running either command while a window of the machine's own app windows is open makes that one connect again a moment later.

The helper leaves out what no user would call an app window. Menus, tooltips and drop-downs are windows of their own, and are listed as popups with the window they belong to.

`share` prints how each card with a running machine is shared, in the words of the library page's Sharing the Card panel: the whole card, then each machine's GPU time and video memory. It looks twice, a second apart, as AMD's and Intel's engine times need two looks. On NVIDIA each machine's time is the driver's last one-second sample of its processes, and its video memory is shown twice: what the guest allocated against its cap, and what the driver charges its processes with, which is more, as it includes the daemon's own work. It only reads.

### One step from a click to a window

`guesthouse --app NAME PROGRAM [--start-menu]` is the app's own program, not `guesthouse-vm`, as it starts the window viewer. It does everything in one go. It starts the machine if it is off, the same way `start` does, and says each step. It waits for the helper in the guest to answer, which includes a guest that has only just come up and has no session yet. It starts the program, and then makes sure the machine has one viewer for its app windows: if none is running it starts `guesthouse --app-windows NAME` for it, and if one is, it only starts the program and ends. It needs no display itself, so a failure goes to the terminal and to the log, in words. It refuses at once, before it starts anything, for a machine that is not Windows or has app-windows off.

The viewer is one for each machine, whatever starts it. It holds a lock in the machine's run folder as long as it lives, and a viewer that finds it taken says so and ends, so two launches at the same moment leave one viewer. The viewer ends when the machine stops. When the last window of a program closes the viewer stays, with no windows, and the next `guesthouse --app` for the machine finds it and reuses it.

`apps NAME` lists the Start menu programs of a running Windows machine, one line each: the id, which is the shortcut's place in the menu, and the name. Uninstallers and help files are marked. Only programs with a Start menu shortcut are in it. The Store's Notepad and Calculator are not, and are started by name or path, such as `notepad.exe`.

### Launcher entries

`launcher NAME add PROGRAM` puts a program of the machine in this desktop's menu, as `Notepad (Office PC)`, with an entry that runs `guesthouse --app`. PROGRAM is the id or the name of a Start menu program, which also gives the entry the program's icon, or else a path or name in the guest, which has none. A machine that is off cannot be asked, so there PROGRAM is taken as a path or name, and the command says so; add it again with the machine running to get the Start menu's name and icon. `list` shows the entries and `remove PROGRAM` takes one away, by its name, its program or its id.

The entries are `guesthouse-ID-PROGRAM.desktop` in `$XDG_DATA_HOME/applications` (`~/.local/share/applications`) and the icons are in `$XDG_DATA_HOME/icons/hicolor/48x48/apps`. Nothing is written anywhere else, and what the guest says of a program cannot make a file name or a second line in an entry. Removing a machine, in the app or with `remove`, removes its entries and their icons, and no other machine's.

The file's name is also the app id that the program's windows carry in the viewer, so the desktop's task bar puts the windows of one program under one entry, with that entry's name and icon. A program that has no entry of the user's gets a hidden one (`NoDisplay=true`) written by the viewer, which has the same effect and does not show in the menu. A program that has no Start menu shortcut has no icon yet.

## USB devices

`usb NAME list` shows what is plugged into this PC, a line each, as the app's USB Devices card does: the device's id, such as `usb-2-9` for bus 2 and address 9, its vendor and product ids, and its name, with what this PC is using it for, whether the machine has it, and whether this user can open it. Hubs aren't in it, as QEMU can't pass one on. `--json` prints the same as one line of JSON, with the bus and address apart. A machine that is off has nothing attached, and is not asked.

`usb NAME attach DEVICE` gives a running machine a device, by its id or by its vendor and product ids, such as `abcd:0001`, when only one device plugged in has them. It is the app's Attach, by the same calls: Guesthouse opens the device and hands it to QEMU open, as a jailed QEMU can't open one itself. The device stops working on this PC until `usb NAME detach DEVICE` gives it back, or the machine stops. Two things stop it first, as they do in the app. A device this user can't open needs a udev rule, which is the one step that needs root, and `attach` prints it to run once. A device this PC is using, as a keyboard, a mouse, sound, a disk or wireless, goes only with `--yes`. Unmount a disk first.

The ids are QEMU's for the device, so the app's card and `usb list` show the same attached devices, whichever attached them. A device that is unplugged and plugged in again can get another address, and so another id. One unplugged while a machine has it stays attached in QEMU under its old id, and `usb list` shows that id as no longer plugged in, with `"plugged_in": false` and only the id, bus and address in `--json`. `usb NAME detach` with that id removes it.

## Plugins

The [plugin API](plugins.md) supports Linux companion programs, settings-only
integrations and Windows payloads. The CLI installs a package for your account
and enables it separately for each machine.

### Inspect a machine

```sh
guesthouse-vm plugins list --json
guesthouse-vm plugins list NAME --json
```

The first command lists packages and supported host controls. Replace `NAME`
in the second with a machine ID to list packages for its system, including portable packages, with settings and runtime state.

| JSON field | Meaning |
|---|---|
| `plugins[]` | ID, name, package version, source (`app` or `yours`), folder, run mode (`program`, `external` or `none`), capabilities and setting definitions |
| `plugins[].target` | [Guest system](plugins.md#guest-system-selection) declared by the plugin or inferred for an existing package |
| `problems[]` | Packages Guesthouse could not read and the reasons |
| `host_controls.virtual_media` | `1` means the host supports the [virtual-media permission](plugins.md#virtual-media-on-linux). The running QEMU must also provide the USB capture models. |
| `host_controls.nvidia_gpu_pv` | Supported [NVIDIA extension version](plugins.md#nvidia-gpu-pv-controls-for-windows-on-linux), when available |
| `nvidia_adapters[]` | Machine-specific choices with an `address` and a `label` |
| `memory_plan` | Optional host budget for an eligible machine with an approved memory controller. Units are indicated by the field suffixes. |
| `plugins[].machine` | `enabled`, `waits`, `unfit`, effective `settings` and `log` for the selected machine |
| `plugins[].machine.socket` | Socket path when the running host provides it. Runtime fields can also include `state`, `connected`, `reason` and `status`. |

A Windows-only plugin is absent from a Mac's list even if installed. Compare the machine list with the complete library before reinstalling. When an approved plugin protects a [host setting](plugins.md#host-setting-requirements), conflicting `set` commands report which plugin needs it. Turn off the dependent option or plugin on that VM first.

If a plugin does not start, check `problems` first. A non-null `unfit` explains
a compatibility or folder issue. A non-null `waits` explains which approval
is missing. A settings-only plugin can apply preferences without a live socket.

### Install and approve

```sh
guesthouse-vm plugins install ZIP_OR_FOLDER
guesthouse-vm plugins enable NAME PLUGIN
```

Replace `ZIP_OR_FOLDER` with the path to a ZIP or an unpacked plugin folder. Use the plugin ID for `PLUGIN`.
Guesthouse validates the manifest, minimum host version and declared Windows
file hashes before replacing a user copy under `~/.config/guesthouse/plugins/`.
A user copy takes priority over a bundled plugin with the same ID.

The first enable request stops for review. Read the requested access. To approve
it, use the command Guesthouse printed, replacing `HASH` with the exact installed
folder digest from that review. A ZIP checksum or an individual Windows file
hash covers different data.

```sh
guesthouse-vm plugins enable NAME PLUGIN --yes --sha256 HASH
guesthouse-vm plugins list NAME --json
```

The grant persists across restarts and compatible host upgrades. A different
package digest or additional permissions trigger another review. See the
[upgrade checklist](plugins.md#checking-an-api-change) and the
[complete example](../plugins/example/README.md).

### Settings, logs and removal

- `plugins set NAME PLUGIN KEY VALUE` writes a declared setting. Use `on` or
  `off` for a toggle, an exact choice, an integer within the specified range
  or a single line of text. A machine-scoped value belongs to that machine.
  An app-scoped value applies to all machines. Connected programs receive
  updated values. Startup preferences apply on the next full start.
- `plugins logs NAME PLUGIN` shows the program's log path and recent output.
  Logs normally live under `~/.local/state/guesthouse/plugin-logs/`. Each
  machine start retains the previous log beside the current one.
- `plugins disable NAME PLUGIN` stops the program for this machine and keeps
  the grant. Use `plugins enable NAME PLUGIN` to turn it on again.
- `plugins remove PLUGIN` requests confirmation. Add `--yes` to remove the
  user copy and revoke approval on all machines. Saved preferences remain
  available for a compatible reinstall. To reset options, use **Restore Original
  Settings** in the [Plugins tab](../plugins/GUIDE.md#update-or-remove-a-plugin)
  before removal. Bundled plugins can be disabled per machine.

A plugin using `run = "external"` connects to the socket reported for the
running machine and sends the [versioned hello](plugins.md#the-link).

### Guest components and live requests

A plugin's guest ports, the ways to its own program in the guest that its manifest declares, are made when the machine starts, so turning on a plugin with one while the machine runs gives it the port from the next start. A TCP port is forwarded from a loopback port QEMU picks, as the agent's is, and the plugin is told which; Windows' firewall lets it in from this PC's end of QEMU's network only, for each port the plugin's Windows payload names in its `firewall`, and a rule for a port no plugin has any more goes at the next start. A serial port is a virtio serial port of the plugin's own, `com.ruxn.guesthouse.plugin.ID.PORT` in the guest, and the plugin is handed the connection to it. Two plugins on one machine can't have the same TCP port in the guest: the one first by id has it. A machine has at most 30 serial ports for its plugins, and a macOS or Android machine has none. Ports Guesthouse's own programs listen on in the guest are never a plugin's.

A plugin's Windows payload, the files its manifest lists in its `guest/windows` folder, is installed in a Windows machine at its start, once the desktop is up and before the plugin's program starts, and again whenever anything its manifest says of the payload changes, so a snapshot from before an update is brought up to date too. A plugin that waits for you to say yes again, as one whose files changed, keeps the payload Windows has until you do. Guesthouse sends the files through its agent, Windows checks each one's SHA-256, and Guesthouse's own script installs them in `C:\Program Files\Guesthouse Plugins\ID`. Its service, `GuesthousePlugin_ID`, starts with Windows and again when it stops, as SYSTEM unless the manifest names a smaller account. Its session program starts for whoever signs in, from Windows' Run key, and once installed, at once for whoever is at the console. Each installer in `run_once` runs once, in order, as SYSTEM, when the payload is installed; one that asks for Windows to restart is said once the start is done, and Windows is never restarted for it. `C:\ProgramData\Guesthouse Plugins\ID` holds `key.txt`, a key that is new at each start and that the plugin's program on this PC is given in its hello, which only SYSTEM, administrators and the plugin's service can read, so read it again for each connection; and `state`, a folder for files of the plugin's own, which its service may change. Neither folder is one of Guesthouse's own, so Guesthouse's own updates in the guest leave a plugin as it is. Turning a plugin off for a machine, or removing it, takes its payload out of the guest at once while the machine runs, and at its next start otherwise; what an installer put in Windows stays, for its own uninstaller.

The [request table](plugins.md#plugin-requests) lists each message and required
capability. Guesthouse processes requests serially, with a limit of 30 per
minute per plugin excluding subscriptions. The plugin's Linux program runs
as your user.

- `watch-screen` provides one plugin at a time with a [read-only mirror](frame-socket.md).
  Enabling it can make the mirror available at the next Windows start even
  when **Allow a Mirror** is off. `show-screen` opens or raises the viewer.
- `move-vcpus` changes placement like `pin`. [Linux scheduling](plugins.md#linux-scheduling)
  uses separate grants for background CPU and I/O policies.
- `adjust-memory` allows [bounded Windows memory requests](plugins.md#optional-windows-memory-control)
  when the machine's memory feature is enabled and the driver is ready.
- `usb-devices` limits automatic operations to devices matching the manifest.
  A device used by the host requires an explicit product match.

## Making a machine

The disc decides what the machine is, as it does in the app's New Machine dialog: a disc with Windows 11 Pro or Windows 11 IoT Enterprise LTSC is a Windows machine with GPU-PV, an Ubuntu server disc is Ubuntu, and anything else is a plain VM that you install by hand. `new` says which it found. `--kind` is there to say what you expect, and it refuses if the disc is something else here. A disc that would be Windows or Ubuntu on a PC with the GPU part is a plain VM on a PC without it, and `new` says so.

To try **Windows Server 2025** with GPU-PV, pass `--windows-server-index INDEX` to `new` with `--iso PATH` and `--kind windows`. Use the numeric WIM image index for x64 Standard or Datacenter with Desktop Experience, including Evaluation. Server Core is outside this path. Supply trusted media that can install without an interactive product key. The selected image must be build 26100.

This is experimental. The installer records the index and edition, checks them again on retry and asks the guest agent to confirm the installed edition. The Windows 11 selection stays the default. Server drivers and the unattended installation still need testing on actual media.

An Android machine, a [preview](android.md), needs no disc. Without `--iso` it downloads Guesthouse's Android image, or uses the one downloaded before. `--iso` takes an image you built yourself, and `--play on` gives it Play services through microG.

What you don't give, you get as the dialog would start you: the sizes for that kind, with RAM as high as this PC allows, and for Windows the NVIDIA card setup chose, or another card by its address with `--amd-card`: another NVIDIA card, or an AMD or Intel card. For an AMD card, `--amd-driver` takes AMD's installer and unpacks the card's driver from it, as the dialog does when it asks for the installer, and `--intel-driver` does the same with Intel's for an Intel card. `--amd-driver` takes the place of an AMD driver that was unpacked before, and every AMD machine on this PC uses the one that's there. Whatever else would stop the machine, like its sizes or too little room for the install, is said before either installer is read, so a `new` that's refused leaves the driver as it was. The dialog's refusals come out as they are, in plain words, and nothing is made.

A Windows machine gets Remote Desktop and no SSH, as the dialog starts it. `--remote-desktop off` and `--ssh on` change that, and [Getting in](#getting-in) says how you reach either. SSH needs OpenSSH for Windows, which comes with a release. A build from source may not have it, and then `new` refuses `--ssh on` and says why.

`--disk-folder` keeps the disk on another drive. The disk gets a folder of its own inside the one you name, and `remove` takes it with the machine. The disk's file starts small and grows as the guest fills it, so `--disk` is the most it can hold, not what it takes at once.

`new` makes the disk and its settings and stops there. A Windows or Ubuntu machine is then installed with `install`, which follows the install step by step like `start`. The guest account's password is made at the install and kept in the machine's folder. There's no way to choose it here.

`--set-up-for` makes a Windows or Ubuntu machine for a [recipe](recipes.md): it prints the whole recipe first, takes the recipe's sizes unless you typed your own, and runs the recipe's steps once the install has finished and the machine is up. `recipes` lists them, and `recipe NAME` runs a machine's steps again. A recipe of your own that has steps goes ahead only with `--yes` after you've read it.

`--lean on` makes a Windows machine as [lean Windows](recipes.md#lean-windows), without the apps Windows adds for every account, and prints all it takes out and switches off first. It's off unless you say so or the recipe turns it on, and `--lean off` turns a recipe's off. `show` says `lean on` for a machine made with it, and which apps it took out, and `lean NAME` does it again in the running guest.

`--skip-scanning on` has Defender leave out of its real-time scanning the folders the recipe names, and prints what that means first. It's off unless you say it, a recipe can't turn it on, and it needs a recipe that names folders. [Recipes](recipes.md#leaving-folders-out-of-virus-scanning) says what it means and doesn't. `show` says on its `defender` line which folders Defender leaves out, for as long as it does, and `scan-all NAME` has Defender scan them again.

`remove` says what it would delete, and does it when you add `--yes`. A machine whose disk is outside its folder only loses its entry, and the disk stays.

`duplicate` copies a machine that is off. It says what the copy costs, then follows the copy like `start`, and the copy is called NAME Copy unless `--name` says otherwise. `--throwaway` makes the copy a throwaway, which starts clean every time, and `--delete-when-stopped` has it deleted once it has run and stopped, as `set NAME throwaway on` does for any installed machine. [Copies](copies.md) says what a copy keeps and what's new, and how a throwaway works.

`export` writes a machine that is off to one file, for Guesthouse on another PC, and follows the task like `start`. `import` makes a machine of such a file, called what it was called there unless `--name` says otherwise, and says what it changed on the way. [Copies](copies.md) says what goes in the file and how an import checks it.

## Settings

`show` lists a machine's settings, with the port forwards. For a Windows machine it also says how its display driver stands and which vendor ID its next start shows Windows, as the settings page does. Going back to a snapshot puts both back as that disk had them, so `show` is how to check one. `set` changes one:

| Setting | Value | Machines |
|---|---|---|
| `cores`, `ram` | a whole number, within what this PC allows | all |
| `vram` | the video memory cap in GiB, 0 for none | Windows |
| `sound` | on or off | Windows |
| `window-speed` | on or off: whether programs in a window are shown without a copy of every frame, and on NVIDIA whether Vulkan and OpenGL present through DXGI | Windows |
| `dlss` | on or off: whether Guesthouse's NVAPI wrapper, which DLSS needs, is in System32 in place of NVIDIA's. Off for a game whose anti-cheat refuses the unsigned wrapper | Windows on an NVIDIA card |
| `start-unjailed` | on or off: on lets a machine start unjailed where the kernel can't jail it, as "Start without a jail" does in the app. Where it can, the machine is jailed either way | all |
| `throwaway` | on or off: on makes the machine start clean every time, from its disk as it is now, as Throwaway does in the app. [Copies](copies.md) says what goes and what stays. Only while it's off and installed | all |
| `screen` | 1920x1080, 2560x1440 or 3840x2160 | Windows |
| `refresh` | Hz | Windows |
| `network` | nat, none or bridged | not Ubuntu |
| `passt` | on or off, with NAT | not Ubuntu |
| `virtio-net` | on or off: on makes the machine's network card a virtio one in place of the Intel e1000e, in the same slot. It's faster and costs the host less, and the guest needs the driver, which every Linux has. Only while it's off | plain |
| `bridge` | the bridge's name | not Ubuntu |
| `only-through` | an interface's name such as wg0, or off, with NAT | not Ubuntu |
| `dns` | an IPv4 address, or auto | not Ubuntu |
| `share` | a folder, or `none`. Not one that holds a machine's disk, the files a disk is built on or its firmware settings, as the guest can change anything in it. A disc may be in it, as every disc is read as it is and never written. A start checks that again, for its own folder and every other machine's | not Ubuntu |
| `share-read-only` | on or off, with a shared folder: the guest can read the folder and not change it. `show` gives `share-address` too for a guest other than Windows, which the guest's WebDAV client opens | not Ubuntu |
| `auto-snapshot` | on or off: whether a start takes a snapshot first when it has a risky change to make | Windows |
| `remote-desktop` | on or off | Windows |
| `app-windows` | on or off: whether the machine gets a way in for the app windows helper, and the commands `windows` and `app` work. It counts from the next start. | Windows |
| `stream-clocks` | on or off: whether the card's memory clock is held up while another device views the machine, which makes the pictures sooner and costs the card's idle power. A running machine takes it at once. [NVIDIA](card-support.md#nvidia-caveats) | Windows on an NVIDIA card |
| `remote-view` | on or off: whether other devices on the network can view the machine through remoteman, a preview. A running machine is shared, or stops being shared, at once. Pairing a device is the app's. [Remote view](remote-view.md) | Windows |
| `ssh` | on or off | Windows |
| `allow-mirror` | on or off: whether the machine's daemon serves a mirror on `mirror.sock` in the run folder, a second viewer that only watches, for a program of yours that shows the guest's screen itself. It's off unless you turn it on, as a mirror sees the screen without the machine's window showing it. It counts from the next start. `GUESTHOUSE_MIRROR=1` in the app's environment still turns it on for every machine the app starts | Windows |
| `vendor-id` | `retry`: a machine kept on Microsoft's vendor ID after starts without its GPU has its card maker's tried again at the next start. Some games will not start on Microsoft's. It counts from the next start. | Windows |
| `backing-files` | the files a disk built by hand on another file is built on, nearest first, with a colon between them, or `none`. See [A disk built on another file](#a-disk-built-on-another-file) | all |
| `system-drive` | a whole drive of this PC for Windows to start from in place of the disk image, by its name under `/dev/disk/by-id` or a path to the drive's device, or `none`. See [Starting from a drive of this PC](#starting-from-a-drive-of-this-pc) | Windows |

These are the settings pages' own checks, and a running machine refuses what the page greys out, which is all of them except `screen`, `refresh`, `window-speed`, `dlss`, `remote-desktop`, `ssh`, `app-windows`, `allow-mirror`, `remote-view`, `stream-clocks` and `vendor-id`. `app-windows` and `allow-mirror` can be changed at any time, and a running machine has them from its next start. The first two take effect at once if Windows is up on the display driver, as they do in the app, and `window-speed` and `dlss` at the next start. `remote-desktop` and `ssh` reach Windows at once if it's running, and `set` waits for that and says how it went. Otherwise they reach it at the next start, or at the install of a machine that hasn't been installed yet. Everything else in a machine's settings is still the app's, such as HDR, core pinning, the clipboard, USB devices and snapshots.

`auto-snapshot` can be changed at any time, and it counts from the next start. A machine that was never told is off, and `show` says which. A throwaway takes none, whatever it says, and `show` says so.

`forward` adds or removes a port on this PC that reaches a port in the guest. It can only be changed while the machine is off.

## A disk built on another file

The disks Guesthouse makes stand alone. A disk you built on another file yourself, with `qemu-img create -b` or `qemu-img rebase`, starts only once the machine's settings name that file: `set NAME backing-files FILE`, with each file it's built on, nearest first, if there are more. `set` takes them only if they are the files the disk's header names, and records each with its format. A start compares the header with the settings and refuses a disk whose header names anything else, as QEMU writes the disk, header and all. A machine from before this setting names none, so its first start after an update says which file its disk names, and `set` records it. A copy of the machine names the same files.

## Starting from a drive of this PC

`set NAME system-drive DRIVE` has an installed Windows machine start from a whole drive of this PC in place of its disk image, such as the drive a Windows on this PC boots from by itself. DRIVE is the drive's name under `/dev/disk/by-id`, such as `nvme-Samsung_SSD_970_EVO_Plus_1TB_S1234`, or a path to the drive's device, such as `/dev/disk/by-id/nvme-Samsung_SSD_970_EVO_Plus_1TB_S1234`. The machine keeps the name under `by-id`, which stays with the drive from one boot to the next, where a name such as `/dev/nvme0n1` can go to another drive. `set NAME system-drive none` goes back to the disk image, which is left as it was. Both only while the machine is off.

The drive goes on the controller of its kind: an NVMe drive on NVMe, any other on SATA. A Windows that boots this PC by itself has only ever started from its drive on the PC's own controller, so the driver of that kind is the one it starts at boot, and the disk image's controller has nothing to do with it. The guest sees the drive's own sector sizes. QEMU's SATA disk can only have 512-byte sectors, so a SATA drive with larger ones is refused. The moves a Windows machine on an image makes, to NVMe and on to virtio, don't apply.

Only a whole disk can be given, as Windows can't use a partition without its disk. The app doesn't use sudo, so the drive must be one this user can read and write: when it isn't, `set` prints the udev rule that gives it to you, which is the one step that needs root. Two machines never share a drive one of them starts from: `set` refuses a drive another machine starts from or has beside its disk, on or off, and the Storage page doesn't offer a drive another machine starts from. A start refuses the drive while it's missing, while the host has any of it mounted, as swap, or under a volume, and while another machine starts from it or has it beside its disk. The app opens it exclusively while the machine runs, so the host can't mount it then. `command` opens it by its name, and nothing stops a mount there.

The Windows on the drive needs Guesthouse's agent, installed and with this machine's token, as a Windows Guesthouse installed has. Without it the start fails, and the app has nothing to shut Windows down with. Started on this PC, that Windows runs no agent: the agent's service starts it only while the VM's serial controller is there, and otherwise listens on nothing. Apps & features has it as Guesthouse guest tools, whose uninstall takes out the service, its tasks and its folders, and leaves the drivers. A machine on a drive is shut down by the agent, and then by its power button if it hasn't gone, and is only turned off when it still hasn't gone 5 minutes after the stop began, so that Windows' power button must be set to shut down. The same goes for a start that fails. Fast Startup and hibernation must be off in that Windows (`powercfg /h off`, as an administrator, turns off both): a Windows that hibernated in the VM would resume on this PC on hardware it didn't stop on, and the other way round, and write over what the other changed. A start asks Windows as soon as its agent answers, before anything else, and with hibernation on it fails, saying so, and has Windows do a full shutdown (`shutdown /s`), as the power button would save the session for Fast Startup instead. Windows has to be up to be asked, and that boot may already have resumed a session this PC saved, so turn them off before the first start, in that Windows started on this PC.

The Windows on the drive also needs the card maker's own driver, installed there as on any PC, and a start puts nothing of the VM's driver in that Windows' System32 and SysWOW64, its driver store, its registry or NVIDIA's settings store: those are that driver's when this PC starts it, and a copy from the VM's driver could be another version. A machine on an image gets the driver's files where programs look for them by name, NVIDIA's settings store with the present method `window-speed` sets in it, and NVIDIA's Media Foundation transforms; on a drive, Windows has them from its own driver, and `window-speed` sets only Windows' own part. On an NVIDIA card, a start compares NVIDIA's files in System32 and SysWOW64 with the VM's driver, and when any is missing or of another version it says so and goes on: install NVIDIA's driver of the version it names in that Windows, started on this PC. What a start still puts in that Windows is Guesthouse's own, or a setting of the machine: the agent and its folder, the display driver and its name, the screen mode and the GPU's identity, the copy of the VM's driver in the host driver store, which only the VM uses, with the task that brings it up to date at boot, and `window-speed`, `remote-desktop` and `ssh`.

For a machine on an NVIDIA card, `set` turns `dlss` off, as the NVAPI wrapper would replace NVIDIA's `nvapi64.dll` in System32 for the Windows that starts this PC too, where NVIDIA's own is needed. A start then leaves that file and the copies moved aside before it as they are. `set NAME dlss on` puts the wrapper there at the next start. That suits a Windows that puts NVIDIA's file back itself whenever this PC starts it.

What needs a disk image is refused for such a machine, in words: snapshots, the one before a risky start, Throwaway, `duplicate`, `export`, growing the disk, installing Windows again and `backing-files`. Its firmware settings and TPM stay in its folder, as for any machine.

## A snapshot before a risky start

This is off until you turn it on for a machine, with `set NAME auto-snapshot on` or the switch in its Snapshots settings. A snapshot needs the machine off, so a Windows machine with it on takes it as `start` begins, before QEMU runs. It does so only if a change is due that can leave Windows unable to come up, and no successful start has met that change yet:

- Windows is to write the driver package for its card maker's vendor ID, or this is the first start that shows that ID.
- The disk is due to move to NVMe, or is on NVMe and has not started there yet.
- The disk is due to move to virtio, or is on virtio and has not started there yet.
- A new build, or a new host driver, has files to put in the guest.
- A new build of the display driver is to go into Windows.

A start with none of these due takes none, and costs a few small reads. The snapshot is the machine's own, named for what it is before and when, such as `Automatic: before the vendor ID, 23 Nov, 14:05`, and it replaces the one before it. Snapshots you took in the app are never touched. A snapshot that can't be taken, as something else has the disk open or there is no room, is said as a note and the start goes on. A disk that isn't a qcow2 file can't hold one, so it gets none, and the app's settings say so. It also holds the machine's notes about its guest (which vendor ID it shows, and where its disk is), so going back puts them back with the disk.

If that start then fails, `start` says so and tells you the snapshot, and `go-back NAME` goes back to it. It shows what is lost and does it with `--yes`. The machine must be off. A later start that works clears the offer, and so does going back. A start right after going back to a snapshot takes no automatic one, as the snapshot you went back to already is that disk: if the start fails, that snapshot is the one offered, and the automatic snapshot there was stays. `snapshots NAME` lists them all, with the automatic one marked.

## A performance profile

`set NAME profile light`, `balanced` or `gaming` sets the machine's cores, its RAM and Core Pinning in one go, sized for this PC, and says what they came to. The machine must be off. Light is a quarter of the cores (2 to 4) and an eighth of the memory (4 to 8 GiB), for a machine that runs beside your work. Balanced is half the cores (up to 8) and a quarter of the memory (8 to 16 GiB). Gaming pins the machine to the cores Core Pinning uses on this CPU, one core each, which on a CPU whose cores are all alike is every core but the two this PC keeps; it has half the memory (8 to 32 GiB). Each is held within what the machine may have on this PC. The app has it as Performance Profile in the machine's Hardware settings.

Nothing is kept of the choice. `show NAME` says `profile` with the one whose three settings the machine has, and `custom` once `cores` or `ram` was set to something else.

## A snapshot before every start

`set NAME start-snapshots N` has a Windows or plain machine take a snapshot as every `start` begins and keep the last N of them, from 1 to 30; `off` stops it. The app has it as Snapshot Before Every Start in the machine's Snapshots settings. Each is named `Automatic: before a start`, or for the change it is before where the setting above has one due, and the oldest is deleted as a new one comes. Snapshots you took are never touched, and turning it off leaves the ones it took.

The rest is as above. If a start fails, the newest one is offered and `go-back NAME` goes back to it. The next start takes none over it, as the disk may hold part of what the failed start did. A start right after going back takes none. One that can't be taken is said as a note and the start goes on. A snapshot holds what the guest has changed since it was taken, so the disk file is larger for each one kept. A throwaway, a machine that starts from a drive, and an Ubuntu machine take none.

`snapshots NAME` gives each snapshot's tag in brackets. `take-snapshot NAME SNAPSHOT` takes one by that name, as Take Snapshot does in the app. `go-back NAME SNAPSHOT` goes back to the snapshot of that name, or of that tag when two share a name, and `delete-snapshot NAME SNAPSHOT` deletes it. Both say what is lost and do it only with `--yes`. All three refuse where the app's Snapshots page does: while the machine is running, a throwaway's run included, or busy with a task, and before its install has finished. On a throwaway, which is off, they change its clean state, as [Copies](copies.md) says. Linux machines (Ubuntu) and plain machines take none: an Ubuntu machine has no firmware file for a snapshot to keep, and a plain machine has no change that the app makes to its guest.

A change made to a running Windows with no start after it, such as installing the display driver from the settings, takes no snapshot, as there is no moment to take one. Starting a machine with your own QEMU command from `command` takes none either.

## Setup

`setup` does what the first-run wizard does for GPU machines. It looks at the PC and prints each check as the wizard shows it, and stops if one failed. It then copies NVIDIA's driver files from the installer you give with `--driver`, which is the `.exe` for the version it names, and writes down the card. With more than one NVIDIA card it takes the best supported one, as the wizard does, unless you name one with `--card`. That is the card a machine runs on when it wasn't given one of its own. New Machine, a machine's settings and `new --amd-card` can give a machine any of the NVIDIA cards. An AMD or Intel card's driver isn't part of `setup`. `new` unpacks it, with `--amd-driver` or `--intel-driver`.

I couldn't run `setup` on a real card, because the PC I tried this on has none. Its checks, the copy of the driver and the choice of the card are tested with pretend cards.

## What it doesn't do yet

I've run a plain machine this way on a PC with no desktop session, from `new` to `remove`. I haven't tried a GPU machine with no window, or an install of Windows or Ubuntu with `install`.

A plain VM that you install by hand has no screen here either, and a disc that waits for a key, as Windows' does, gets no key. QEMU's own monitor socket in the machine's run folder can send one, but Guesthouse doesn't wrap that yet.

## Getting in

There's no screen. QEMU runs with no viewer, and the machine runs the same. To use Windows you go in over the network, with Remote Desktop or SSH. A new Windows machine has Remote Desktop on from its install, and SSH if you made it with `--ssh on`.

1. With the machine off, forward a port on this PC to the guest's: `guesthouse-vm forward NAME add tcp 3389 3389` for Remote Desktop, and `guesthouse-vm forward NAME add tcp 2222 22` for SSH. It takes effect at the next start. It's `hostfwd` on QEMU's own network, so it only listens on the PC the machine runs on: `127.0.0.1:3389` there goes to port 3389 in Windows.
2. Start the machine, and connect Remote Desktop to `127.0.0.1:3389` on that PC, or run `ssh -p 2222 USER@127.0.0.1` there. From another PC, tunnel it first, with `ssh -L 3389:127.0.0.1:3389 -L 2222:127.0.0.1:2222 you@host`, and connect to the same ports on your own PC.
3. Sign in as the machine's account. Its name is `gpupv` unless you chose one with `--user`, and its password is in the `windows-password` file in the machine's folder, which `show` names. Windows asks for it before the session starts. SSH also takes any key in `~/.ssh/id_*.pub` on the PC the machine runs on: the install puts those in `C:\ProgramData\ssh\administrators_authorized_keys`, and each start adds one that's new. A key you use from another PC has to go in that file too. SSH starts you in Windows' command prompt.

Windows lets Remote Desktop and SSH in from one address only: this PC's end of QEMU's private network, which is where every forward comes from. So a forward is the way in, whatever the machine's network. With `set NAME network bridged` the guest has an address on your network too, and neither answers there. If you want that, open the port in Windows' own firewall yourself. Guesthouse doesn't touch Windows' own rules.

A machine made before this version keeps what its Windows has until you choose. `set NAME remote-desktop on` turns it on, at once if the machine is running, and `show` says `not set` until then. A guest without OpenSSH gets it from this PC when you turn SSH on, so it needs no internet. Turning SSH off stops it and closes its port, and leaves the program in Windows.

Remote Desktop signs into the same session the machine's screen shows, so in the app the window shows Windows' lock screen while you're connected, and after you leave, until you sign in there again.

## Starting it by hand

`guesthouse-vm command NAME` prints what would start a machine: the daemon with its environment, then QEMU's words, as a script. It starts nothing. It is for running the machine from your own script or from libvirt, and [standalone](standalone.md) says how.

## Logging in over ssh

A VM's sockets are in `$XDG_RUNTIME_DIR/guesthouse`. If that variable isn't set, Guesthouse uses `/run/user/<your user id>` when the system has made that folder for you, and only then your state folder. So a login over ssh finds the same machines as the desktop does, as long as the folder is there. With `sudo loginctl enable-linger $USER` systemd keeps your user's folder when nobody is logged in.
