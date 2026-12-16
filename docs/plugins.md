# Writing a plugin

[Build a first plugin](../plugins/README.md) · [Install and use plugins](../plugins/GUIDE.md)

A plugin is a program of its own that works beside a machine: a bridge for a device, a viewer, a tool
that watches the machine start and stop. Anyone can write one, in any language.
It runs in a process of its own, never inside Guesthouse, and asks Guesthouse for what it needs over a
socket. This page is the whole contract: the folder, the manifest, what a plugin may ask for, the
messages, and what Guesthouse does in the guest for it. [Headless](headless.md#plugins) has the
commands, and `plugins/example` is a plugin to start from.

Only the Linux host runs plugins so far, and only for machines it starts itself: Proxmox's and
libvirt's hooks start a machine's daemon and nothing else. The tests of the plugin host use stand-ins
for QEMU, the guest's agent and the desktop. Validate driver behavior separately on the target guest.

## What a plugin is

A folder named for the plugin's id, holding:

- `plugin.toml`, the manifest, which says what the plugin is and what it asks for;
- a program for this PC, if it has one, anywhere in the folder;
- `guest/windows/`, the files of its payload for a Windows guest, if it has one.

Plugins come from two folders: the app's own `plugins/` in its program folder, and yours,
`~/.config/guesthouse/plugins/`. One of yours takes the place of the app's with the same id. A folder
that isn't a plugin is listed with the reason, and never stops the rest. The Plugins tab on a
machine and `guesthouse-vm plugins install FOLDER` add one by copying its folder into
yours, once its manifest is read and each file of its payload has the SHA-256 the manifest gives. A
folder with a link in it is refused, as is one of more than 4096 files or 512 MiB.

**Choose ZIP** reads the package in private storage, checks its manifest and Windows hashes and shows
the requested permissions for the selected machine. **Install and Turn On** copies the reviewed files
and enables that exact content on this machine. Cancel discards the staged files. Files may be at the
root or in a single enclosing directory. Use Store or Deflate. Keep an uncompressed copy for development.
Extra Windows programs are provisioned on the next machine start. [Guide](../plugins/README.md).

A plugin runs on a machine only once you turn it on for that machine and say yes to what it asks for.
The machine keeps what you agreed to in `plugins.json` beside `machine.json`, with the SHA-256 of the
plugin's whole folder that what you read was made from. A plugin whose folder changes while you are
asked asks again, and one whose folder has changed since, or that asks for more, waits for you to say
yes again, so a plugin is never run as other files than the ones you saw. You agree to a plugin's
capabilities all together: there is no saying yes to some.

## The manifest

```toml
api = 1
id = "pad-bridge"
name = "Pad Bridge"
description = "Gives the machine the pads plugged into this PC."
version = "1.2.0"
needs_guesthouse = "0.21.0"
run = "bin/pad-bridge"
capabilities = ["events", "guest-port", "guest-install", "usb-devices"]

[[guest_port]]
name = "control"
kind = "serial"

[[guest_port]]
name = "bulk"
kind = "tcp"
guest = 43241

[[usb_devices]]
match = "045e:028e"
label = "Xbox 360 pad"

[[setting]]
key = "pads"
label = "Pads"
kind = "choice"
choices = ["auto", "always", "off"]
default = "auto"

[guest.windows]
version = "1.2.0"
service = "bin/bridge-service.exe"
session = "bin/notify.exe"
firewall = ["bulk"]
run_once = [{ program = "deps/driver-setup.exe", args = ["/S"], may_restart = true }]

[guest.windows.sha256]
"bin/bridge-service.exe" = "9f2c…"
"bin/notify.exe" = "51ab…"
"deps/driver-setup.exe" = "0c7e…"
```

A key Guesthouse doesn't know is refused with its name and line, and so is anything else that doesn't
fit what follows. Every text in a manifest is plain text, with no character that draws nothing, as it
is shown to you before you say yes.

- `api` is the version of the plugin API the plugin is made for, 1 today. A manifest for another is
  refused with both numbers, and read no further.
- `id` is 2 to 40 lowercase letters, digits and hyphens, starting with a letter. It names the plugin's
  folder, its socket, its services and folders in the guest and its serial ports, so keep it from one
  version to the next.
- `name` is at most 40 characters and `description` at most 160, each one line.
- `version` is the plugin's own, three numbers such as `1.2.0`. `needs_guesthouse` is the oldest
  Guesthouse it works with, when that is newer than the first to speak its API. An older Guesthouse
  lists it, and says why it won't turn it on.
- `run` is the program Guesthouse starts on this PC, a path in the folder in forward slashes, at most
  200 characters of letters, digits and `. _ -`. `external` means a program you start yourself, as
  [below](#a-program-you-start-yourself). A plugin with no `run` has nothing on this PC, and then it
  can only ask for `guest-install`.
- `capabilities` lists what it asks for, each a word from [the list](#capabilities), once.
- `[[guest_port]]`, needed with `guest-port` and only with it: at most 8 ports, each a `name` of up to
  20 lowercase letters, digits and hyphens, and a `kind`, `serial` or `tcp`. A TCP port says which port
  the guest listens on as `guest`, never one of Guesthouse's own (7791 and 8765 to 8769), and never
  twice.
- `[[usb_devices]]`, needed with `usb-devices` and only with it: at most 32, each a `match` of a vendor
  id and a product id in lowercase hex, `045e:028e`, or a vendor id and `*`, `045e:*`, with an optional
  `label` of up to 40 characters.
- `[[setting]]`: at most 24 rows. Each has a `key` of up to 32 lowercase letters, digits and
  underscores, starting with a letter, a `label` of up to 40 characters, a `kind`, a `default` that
  fits it, and a `scope`, `machine` (each machine has its own value, the default) or `app` (one value
  for every machine). A `toggle` is `true` or `false`. A `choice` has 2 to 16 `choices`, and its value
  is one of them. A `number` is a whole number, with an optional `min` and `max`. A `text` is one line,
  of at most `longest` characters, 200 unless it says, and at most 1000. The Plugins tab draws the
  rows under a plugin that is on for the machine: a switch, chips, or a field with Set, which checks
  what is typed against the row. `guesthouse-vm plugins set MACHINE PLUGIN KEY VALUE` sets one too, a
  toggle as `on` or `off`. Guesthouse keeps a machine's values in its `plugins.json`, and the app's in
  `~/.config/guesthouse/plugin-settings.json`, and a value is the row's default until one is set. A
  plugin of a running machine gets every value again in a `settings` message as soon as one changes.
- `[guest.windows]`, needed with `guest-install` and only with it, is the payload, as
  [below](#a-windows-payload).

## Capabilities

Each is something Guesthouse does for the plugin, with its own checks. None hands out what Guesthouse
keeps to itself: the guest's agent or its token, the helpers' keys, QEMU's monitor, a machine's files or
the daemon's environment. The second column is what you read before you say yes, after the plugin's
name.

| Capability | What you read | What Guesthouse does |
|---|---|---|
| `events` | sees when the machine starts, restarts and stops | sends the events it subscribes to |
| `watch-screen` | sees the guest's screen | hands it a connection to the machine's mirror |
| `guest-port` | can talk to its own program in the guest | makes its ports at each start and hands them over |
| `guest-install` | installs its own program in Windows | installs its payload, keeps it current and takes it out |
| `adjust-memory` | can change the Windows memory budget on this machine | reads memory reports and requests bounded adjustments |
| `move-vcpus` | moves the machine's virtual CPUs between this PC's cores | moves them as `guesthouse-vm pin` does |
| `usb-devices` | gives the machine USB devices from its list, and takes them back | lists, attaches and detaches the devices its list matches |
| `show-screen` | opens the machine's screen, and can make it fill a monitor | starts the screen, or brings it forward, filling a monitor if asked |

Before them, you read that the plugin's program runs as you and can do anything you can, and that what
you allow is what Guesthouse hands it, not a limit on what the program can do on this PC. The ports,
the devices and everything the payload runs are listed by name. Only `guest-install` works without a
program; every other capability is used by asking over the socket.

The list only grows. A word this Guesthouse doesn't know is refused with that word, never dropped, so a
plugin made for a newer Guesthouse says so instead of running with less.

## The program and its lifecycle

`guesthouse-plugin-host` runs a machine's plugins, a program of its own for each running machine that
has one, as `guesthouse-remote-view` is for remote view. It starts once the machine's start is done
and the desktop is up, so the start's own restarts of QEMU don't make plugins come and go, it outlives
the app, and it ends once the machine is off. A plugin turned on while the machine runs starts then;
one turned off or removed ends then, as does one whose folder is installed again, which waits for you
to say yes to the new one.

It starts the plugin's program in the plugin's folder, in a process group of its own, with no input,
and with these in its environment:

- `GUESTHOUSE_PLUGIN_SOCKET`, the plugin's socket;
- `GUESTHOUSE_PLUGIN`, the plugin's id;
- `GUESTHOUSE_MACHINE`, the machine's id;
- `GUESTHOUSE_PLUGIN_STATE`, a folder for the program's own files, such as its settings, a cache or
  what it learns, `~/.local/state/guesthouse/plugin-data/ID`, which only your user may open. It is the
  plugin's on every machine, so a program that keeps something for one machine keeps it under the
  machine's id, and it stays when the plugin is removed.

Treat the plugin's own folder as read-only. It is what you said yes to, by its SHA-256, so a program
that writes there, a file next to itself or Python's `__pycache__` the first time it imports a module
of its own, changes it, and the plugin stops and waits for you to say yes again. Python can be told
not to write there with `PYTHONDONTWRITEBYTECODE=1`, or `sys.dont_write_bytecode = True` before the
first import.

What the program prints, on both outputs, is the plugin's log,
`~/.local/state/guesthouse/plugin-logs/MACHINE/ID.log`, held to 1 MiB by keeping its start and its
newest lines. Each start of the machine begins a new one and keeps the last beside it as `ID.log.old`.
The Plugins tab's Log button and `guesthouse-vm plugins logs` show it.

When the machine stops, Guesthouse tells a plugin that subscribed to `stopped`, and closes its link;
when the plugin is turned off, it closes the link. The program then has a second to end by itself,
which is what it should do once its link closes, then its process group is asked to end, and two
seconds later what is left of it is killed.

A program that ends with status 0 has ended, and is left so until the machine's next start. One that
fails, or is killed, starts again after 1 second, then 5, then 30 at every stop after, and one that has
stopped three times in two minutes stays off until the machine's next start, with the reason in its
row. A run of two minutes starts the waits again from the shortest. A program is started again only
while its folder still has the SHA-256 you said yes to; one whose files changed stays off and waits
for you.

## A program you start yourself

With `run = "external"` Guesthouse starts nothing. While the machine runs, the plugin host serves the
plugin's socket and waits, and a program you run connects to it and says which plugin it is.
`guesthouse-vm plugins list MACHINE --json` gives the socket's path as `socket`; for the machine in slot
0 it is `$XDG_RUNTIME_DIR/guesthouse/run-notes/plugins/ID.sock`, and `run-1-notes` to `run-3-notes` for
slots 1 to 3. The socket is there only while the machine runs, and is made again at each start, so a
program that outlives a machine connects again when it starts.

## The link

The plugin's socket is a unix socket of type `SOCK_SEQPACKET`, in a folder only your user can open.
Each message is one packet holding one JSON object, at most 64 KiB, with `t` naming its type. A file
descriptor that comes with an answer comes in the same packet, by `SCM_RIGHTS`. A plugin never sends
one; any that comes is closed. `shared/plugins` has the Rust for both sides, and its golden files in
`shared/plugins/tests/golden` hold every message's bytes. A plugin doesn't need that crate: the example
speaks the link with Python's own library.

Only your user may connect, as the kernel says of the peer. For a plugin whose program Guesthouse
started, only a process in that program's process group may connect, so no other program takes a
plugin's place while its own starts again: a helper the program starts in a new process group or
session can't connect. A connection says who it is within five seconds or is closed, and a plugin has
one link at a time.

The plugin speaks first:

```json
{"t":"hello","v":1,"plugin":"pad-bridge"}
```

`plugin` must be the id the socket is for. Guesthouse answers with its own hello, and sends nothing,
not even that, before:

```json
{"granted":["events","guest-port"],"key":"k3y","machine":{"id":"games","name":"Games","os":"windows"},"plugin":"pad-bridge","settings":{"pads":"auto"},"t":"hello","v":1}
```

- `machine.os` is `windows`, `ubuntu`, `macos`, `android` or `plain`.
- `granted` is what you said yes to on this machine, by its words.
- `settings` has every row's value, by key: a value that no longer fits its row, as one an older
  version of the plugin kept, is passed over for the row's default.
- `key` is there for a plugin with a payload in the guest: a key that is new at each start, which the
  guest keeps too, [below](#a-windows-payload).

A request carries an `id`, a whole number the plugin picks, and its answer the same `id`, with `ok`.
When `ok` is false, `error` says why in words a person can read; a refusal never ends the link, and the
plugin may ask again. A request for a capability you didn't grant is refused, as is one the plugin's
manifest doesn't allow, such as a port it doesn't declare or a device off its list.

What a plugin sends:

| `t` | Fields | What it is |
|---|---|---|
| `hello` | `v`, `plugin` | first, and once |
| `status` | `level` (`ok`, `warn` or `error`), `text` | a line for the plugin's row, cut to 200 characters and shown as plain text |
| `subscribe` | `id`, `kinds` | the events to send from now on, by name. Those that hold now come at once. |
| `watch-screen` | `id` | the machine's mirror |
| `guest-port` | `id`, `name` | one of its guest ports |
| `memory-status` | `id` | read the current driver report and renew this controller's lease |
| `memory-target` | `id`, `mib` | request an absolute memory budget in MiB |
| `move-vcpus` | `id`, `to` | `vcache`, `other`, `all` or this PC's CPUs, such as `0-7,16-23`, as `guesthouse-vm pin` takes them |
| `usb-list` | `id` | the devices plugged in that its list matches |
| `usb-attach`, `usb-detach` | `id`, `device` | a device by the id `usb-list` gives, such as `usb-2-9` |
| `show-screen` | `id`, `fullscreen`, and `output` with `fullscreen` | opens the machine's screen, or brings it forward, filling the monitor of that connector's name, such as `DP-1`, or the one it is on |

What Guesthouse sends:

| `t` | Fields | What it is |
|---|---|---|
| `hello` | as above | first, once the plugin has said who it is |
| `answer` | `id`, `ok`, and as it applies `error`, `fds`, `port`, `devices`, `memory` | `fds` counts the descriptors that came with it; `port` is a TCP guest port's port on this PC's loopback; `devices` is `usb-list`'s, each with `id`, `vendor`, `product`, `name` and `attached` |
| `event` | `kind`, and `reason` with `stopped` | something that happened to the machine |
| `settings` | `settings` | every value again, after one changed |
| `revoked` | `capability` | a capability you took back, which Guesthouse refuses from then on. This Guesthouse ends the plugin instead when what you granted changes, and starts it with the new grant. |

The events, in the order a start, a restart and a stop go through them: `qemu-up`, `qemu-replaced` (a
start ran QEMU again, as it can while it sets the machine up), `agent-ready`, `start-finished`,
`guest-restarting`, `signed-in`, `nobody-signed-in`, `stopping` and `stopped`, whose `reason` says why
in words.

### Optional Windows memory control

The `adjust-memory` grant and a per-machine `dynamic_memory` toggle defaulting to
`false` are both required. Only local GPU boots after installation support it.
A full shutdown and start connects the driver. The standalone command retains
the saved RAM. [PC Workspace](../plugins/Windows/shared-cpu/README.md) includes
a separate experimental package with this grant.

The managed schema uses two machine choices, `startup_memory` and
`memory_ceiling`, both defaulting to `Automatic`. Only a single approved
controller can take over sizing. The saved Hardware size is preserved for
when the switch is off. Installation boots always use normal provisioning.
Legacy manifests with defaults of `Full ceiling` and `Configured` keep the
previous behavior. See [PC Workspace](../plugins/Windows/shared-cpu/README.md)
for the available sizes and operating limits.

Incremental q35 boots omit ACPI S4 to allow negotiation with the guest
memory driver. A sparse address range needs a compatible guest to install
additional memory. PC Workspace waits for a quiet desktop and at least
60 seconds before a 512 MiB probe. It compares the size Windows sees with
the acknowledged memory before accepting an increase.

`memory-status` returns a `memory` object. Memory sizes use MiB.
`initial` records the boot size. If `growth_limited` is true, an unconfirmed
extension has been withdrawn and `maximum` reflects the confirmed limit.
`growth_room` deducts pending grants to other slots and accepted pages
that still have no backing in the guests' RAM files. A slot can return
and later borrow part of its boot size, so this check also covers the
original range. Reports renew this accounting separately from each pending
grant. `waiting_guests` counts peers that recently needed memory. `paging` vetoes
reclamation during Windows paging or commit pressure.
When the guest driver reports a positive commit charge, `committed` gives
that charge in MiB. A launch may increase commit before the application
touches all those pages. Treat the value as a demand signal. The charge
can include page file use and can exceed the physical budget. Older hosts
and drivers may omit it.
`maximum` is the effective ceiling, `baseline` the basis for reserves and
`minimum` the lowest permitted budget. `actual` is the budget acknowledged by
the guest driver. Windows reports `available` inside that budget. Linux reports
`linux_available` and the controller protects `linux_margin` for the desktop
and GPU. Never add the guest's current budget to Linux's available memory.

A successful `memory-target` answer means the request was accepted. Poll
`memory-status` for completion before another move. Targets must be multiples
of 256 MiB. One plugin controls a guest at a time. A 25-second lease lets the
running host release a stalled controller. The host checks the Windows-visible
total independently after adjustments. If the driver or guest report is
unavailable, stop adjusting and report that state to the user.

When Windows stops reporting its visible RAM, the host pauses adjustments and restores the guest budget. To resume, the driver must confirm the restored target and Windows must report the same visible total twice, at least five seconds apart, with no commit pressure. A conflicting total stops adjustments for the rest of the boot.

### Request behavior



- `watch-screen` hands the plugin a connection to the machine's `mirror.sock`, which speaks as
  [A viewer of your own](frame-socket.md) says, starting with the plugin's own hello there. A Windows
  machine with GPU-PV that runs a plugin granted `watch-screen` serves a mirror from its next start,
  whatever Allow a Mirror says. One plugin holds it at a time, until its link closes; a second is told
  which plugin has it.
- `guest-port` hands a serial port over as a connection, `fds` 1, once the process listening on its
  socket is the machine's own QEMU. A TCP port's answer has `port`, the loopback port QEMU forwards to
  it.
- `move-vcpus` is `pin`'s move, and its refusals are `pin`'s.
- `usb-attach` and `usb-detach` take only a device plugged in that the list matches. One this PC is
  using, as a keyboard, goes only when the list names its product, not its maker alone, and one this
  user can't open is refused with where to fix that. Attaching what is attached, or detaching what
  isn't, is done. What a plugin attached stays attached when the plugin ends, until the machine stops.

Guesthouse does one request at a time, on one thread for all of a machine's plugins.
`guest-port`, `watch-screen`, `move-vcpus`, `memory-status`, `memory-target`, `show-screen` and the `usb-` requests count towards at most 30 a minute
for each plugin; past that they are refused until a minute has gone. A plugin that stops reading, so
that its socket fills, loses its link, as does one that sends a packet longer than 64 KiB.

A packet that can't be read is refused when it has an `id` to answer, and logged either way. A request
of a type this Guesthouse doesn't know is refused with its name; a message without an `id` of a type it
doesn't know is passed over.

## Guest ports

Ports are made at the machine's start, from what the plugins on it declare, so they're there for
every QEMU a start runs. Turning on a plugin with a port while the machine runs gives it the port from
the next start.

- A **serial** port is a virtio serial port of the plugin's own, on the device Guesthouse adds for
  plugins' ports beside the agent's. In the guest it is `com.ruxn.guesthouse.plugin.ID.PORT`: a
  Windows program opens it as `\\.\Global\com.ruxn.guesthouse.plugin.ID.PORT`, which only SYSTEM and
  administrators may do, and a Linux one finds it in `/dev/virtio-ports/`. It needs no network and no
  firewall rule, so it suits a service. A machine has at most 30 serial ports for its plugins, and a
  macOS or Android machine has none.
- A **TCP** port is a forward from a loopback port QEMU picks to the port the guest listens on, as the
  agent's is. Windows' firewall lets it in from this PC's end of QEMU's network only, and only for a
  port the payload names in `firewall`. Any program on this PC can reach a loopback port, so the
  plugin's program in the guest should check the key before it trusts a connection. Two plugins on one
  machine can't have the same TCP port in the guest: the one first by id has it, and the other is told
  so.

The guest can't reach this PC's loopback, so a link is always made from this PC to the guest, or over
the serial port.

## A Windows payload

```toml
[guest.windows]
version = "1.2.0"
service = "bin/bridge-service.exe"
session = "bin/notify.exe"
firewall = ["bulk"]
run_once = [{ program = "deps/driver-setup.exe", args = ["/S"], may_restart = true }]

[guest.windows.sha256]
"bin/bridge-service.exe" = "9f2c…"
```

- `version` is the payload's own.
- `service` runs as a Windows service, `GuesthousePlugin_ID`, started with Windows and again after 5,
  10 and 30 seconds when it stops. It runs as SYSTEM unless `account` is `local-service` or
  `network-service`, Windows' accounts for a service that needs less, which can't open a serial port.
- `session` runs as whoever signs in, from the value `GuesthousePlugin_ID` in Windows' Run key for
  every account, and at once for whoever is at the console when it is installed.
- `firewall` names the TCP guest ports Windows' firewall lets in, as above.
- `run_once` is up to 8 installers, such as a driver's own setup, each with up to 16 arguments of up
  to 260 characters. They run once, in order, as SYSTEM, when the payload is installed. One with
  `may_restart` may ask for Windows to restart, which Guesthouse says once the start is done, and never
  does itself.
- `sha256` lists every file of the payload, 1 to 256, by its path in `guest/windows`, with its SHA-256
  in lowercase hex. Each program above is one of them, and an `.exe`, and a payload runs at least one.

At each start, once the desktop is up and before the plugins' programs start, Guesthouse asks the
guest which payloads it has, by a digest of all the manifest says of each, and installs every one
that differs, so a new version, a changed file, or a snapshot from before either, is put right. Its
files go to the guest as Guesthouse's own do, through its agent, and Guesthouse's own script installs
them, with the manifest only as data, once Windows has checked each file's SHA-256. The plugin never
reaches the agent.

The payload goes in `C:\Program Files\Guesthouse Plugins\ID`. `C:\ProgramData\Guesthouse Plugins\ID`
holds `key.txt`, the key of this start of the machine, which the plugin's program on this PC is given
in its hello and which only SYSTEM, administrators and the service's account can read, so read it
again for each connection; and `state`, a folder for the plugin's own files, which its service may
change. Only SYSTEM and administrators can change either folder. Neither is one of Guesthouse's own,
so Guesthouse's updates in the guest leave a plugin's alone.

Turning a plugin off for a machine, or removing it, takes its payload out of the guest at once while
the machine runs, and at its next start otherwise: the service, the Run value and both folders. Its
firewall rules go at the next start. What an installer put in Windows stays, for its own uninstaller.
A plugin that waits for you to say yes again keeps the payload Windows has until you do.

Guesthouse signs nothing for a plugin, adds no certificate to Windows and never turns on test signing.
A driver in a payload needs its own publisher's signature. The consent screen flags potential driver
files by their .sys, .inf or .cat names and warns about persistent changes from any installer. A
file name cannot establish what an installer contains. The warning does not verify signatures or
grant a plugin a kernel interface.

## Versions

- `api` in the manifest is the version of the plugin API. A plugin for another is refused, saying
  both.
- `v` in both hellos is the link's version, 1 today. It goes up with any change to a message's bytes,
  and each side refuses a hello of another version: Guesthouse drops the connection and logs both
  numbers, and a plugin should end with a word in its log. A message type, an event or a field the
  other side never asked for doesn't come, so new ones come without a new version, and a plugin passes
  over a field it doesn't know.
- `version` is the plugin's, and `needs_guesthouse` the Guesthouse it needs. `[guest.windows]` has its
  own `version`, though any change to the payload installs it again.
- Capabilities are only ever added.

## What a plugin can and can't do

[Security](security.md) has the whole of it. In short: a plugin's program runs as you, so it can do
what your account can, and Guesthouse says so before you turn one on. What it asks for limits what
Guesthouse hands it, not what the system lets it do. It never gets the agent, a token, QEMU's monitor or
a machine's files, and never runs in the daemon or a jail, which no plugin widens but by the ports it
declares. Its socket is yours alone, and a plugin changed since you said yes waits for you again.
In the guest, a payload's service runs as SYSTEM unless it names a smaller account, and its installers
run as SYSTEM, which you read before you say yes. Everything a plugin or a guest sends is read as
untrusted and held to a size.

## The example

`plugins/example` uses each main part in as little as it can: a Python program on this PC with nothing
but Python's own library, which prints each event and sends its greeting setting through a serial port,
and a Windows service in Rust that sends back whatever comes over it. `pack.sh` builds the service and
makes the folder you add, with its SHA-256 in the manifest. Its [README](../plugins/example/README.md)
says how to try it, and its tests run the program against a stand-in Guesthouse.

## Optional Linux plugin controls

The fork supports two additional per-machine rows, both with a boolean value and
`default = false`. Hosts unaware of these kinds reject the manifest.

- `kind = "button"` offers Open while the companion is connected. Each press flips
  the stored bit. Treat hello as the initial state and react to changes only.
  Concurrent edits can be coalesced. Use it for a picker or another user interface.
- `kind = "usb"` expands the host's manual USB controls. The user operates them
  directly, including any permission prompts. The companion learns only the
  expanded state. It receives no device control capability or inventory from this row.
