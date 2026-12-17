# Writing a plugin

[Build a first plugin](../plugins/README.md) · [Install and use plugins](../plugins/GUIDE.md)

The **Guesthouse plugin API** defines the manifest, settings, capabilities, lifecycle
and guest payloads. The **link protocol** is the part that carries messages between
a running plugin and Guesthouse. The API and the link each use version 1. A host
release, an optional extension and a plugin package have their own versions.

[Guest selection](#guest-system-selection) · [Host settings](#host-setting-requirements) · [Private components](#private-components) · [Diagnostics](#diagnostics)

[Manifest](#the-manifest) · [Capabilities](#capabilities) · [Link protocol](#the-link) ·
[Updates](#versions) · [CLI](headless.md#plugins)

Choose the smallest integration that does what you need.

| Goal | Package contents | Working example |
|---|---|---|
| Use a feature the host already implements | Settings for a supported host control. Omit `run` and use `capabilities = []`. | [NVIDIA GPU-PV](#nvidia-gpu-pv-controls-for-windows-on-linux) |
| Respond to events or request live changes | A host program or `run = "external"`, plus the capabilities the program needs. | [Session status](../plugins/Windows/session-status/), [Linux scheduling](#linux-scheduling), [memory control](#optional-windows-memory-control) |
| Install a Windows component | `guest-install`, a [Windows payload](#a-windows-payload) and its file hashes. Add a host program and `guest-port` only if you need that communication channel. | [Echo service](../plugins/example/) |

A settings key by itself only stores a value. The host or the plugin must implement
the behavior. Host programs can use any language that supports the link protocol.
They run under the Linux user's account in a separate process.

This fork runs plugins on the Linux host for machines it starts itself. The Proxmox
and libvirt hooks only start the daemon. The test suite uses stand-ins for QEMU,
the guest agent and the desktop. Verify driver behavior separately on the target guest.

## Choosing a host

The default branch includes the full catalog and the Linux host extensions below. For a plugin intended for multiple builds, start with the smallest interface that does the job.

| Build | What it provides |
| --- | --- |
| [Core API and Linux runtime](https://github.com/the-cave-dweller/guesthouse/blob/review/plugins-core-v1/docs/plugins.md) | Strict API 1, ZIP review, per-machine consent, link v1, settings, the Linux CLI and Plugins tab, diagnostics and a single example. Its six permissions are `events`, `watch-screen`, `guest-port`, `move-vcpus`, `usb-devices` and `show-screen`. |
| [Windows provisioning](https://github.com/the-cave-dweller/guesthouse/blob/review/plugins-guest-install/docs/plugins.md) | The same interface plus `guest-install` for an approved Windows payload. |
| Full fork on `main` | Both layers plus the catalog, guest targeting, optional Linux controls, scheduling, memory, paired virtual media and additional settings. |

A Windows or macOS **guest** can run under a Linux host. The Plugins tab is currently available only on Linux hosts. A shared link version does not imply that every host understands every manifest extension. Omit optional fields the target parser does not support. Keep your application protocol in your own program and use a declared guest port when it needs to talk to a guest helper.

## Private components

A Linux program can use helpers, libraries, language runtimes and data from its own `components/NAME/` directory. This is a package layout, with no new manifest key or permission. The [packer](../plugins/README.md#bundle-private-dependencies) accepts a file or an entire build directory for each name. Use lowercase plugin-style IDs. Names are discovered from the package so the review screen can show them before enabling the plugin.

The Linux runtime starts the declared program in the installed plugin directory and sets `GUESTHOUSE_PLUGIN_COMPONENTS` to its `components` path. A companion targeting earlier hosts can resolve that path relative to its startup directory. It chooses the helpers it needs. Guesthouse never adds those directories to its own library or executable search path. Components run with the same user privileges as the plugin. Keep mutable data under `GUESTHOUSE_PLUGIN_STATE`.

A Windows payload can include private files in `guest/windows/components/NAME/`. List their paths relative to `guest/windows/` in `[guest.windows.sha256]` along with the service, session program or installer. Use `guest-install` and increment the Windows payload version when its contents change. Resolve DLLs from the approved installation directory in the guest. The Linux environment variable belongs to the host program only.

The consent digest covers file names, executable bits and contents across the package. A change to one dependency requires fresh approval on each machine. Removing the package removes its private copy of those files. Guest-side cleanup follows the normal Windows removal lifecycle. The optional [paired QEMU](../qemu/README.md#pair-a-virtual-usb-zip-with-a-release) remains subject to release-specific checks. Bundling a helper grants no authority to replace the VM engine.

## Diagnostics

The Linux report includes `enabled_plugins` in the summary and proposed issue text for the selected machine. When the count is positive, `machine/enabled-plugins.txt` lists the IDs and approved versions. This is the saved configuration, even for a stopped machine. A plugin may be waiting for a new approval or a restart. The inventory omits settings, keys, logs, file paths and hashes. An unreadable record is reported as missing data.

To inspect an archive locally, run `guesthouse-report --machine NAME --kind other --description "Plugin check" --save-only`.

## What a plugin is

Each package contains `plugin.toml`, any host program it declares and, when needed,
a `guest/windows/` payload. Guesthouse stores the installed folder under the plugin ID.
It searches the application's `plugins/` directory and the user's plugins under
`$XDG_CONFIG_HOME/guesthouse/plugins/` (normally `~/.config/guesthouse/plugins/`).
A user copy takes precedence over a bundled copy with the same ID.

**Choose ZIP** stages the archive in private storage for review. **Install and Turn On**
installs the reviewed files and enables them for the selected machine. Cancel discards
the staged files. The [CLI](headless.md#plugins) installs a folder or ZIP first and
enables it separately. Use Store or Deflate, at most 4,096 files and 512 MiB unpacked,
with no links. Put the manifest at the archive root or in one enclosing directory.
The [packaging guide](../plugins/README.md#make-your-first-plugin) covers both layouts.

The user approves the requested capabilities together for one machine. Guesthouse
saves the grant and the installed folder's SHA-256 in `plugins.json` beside
`machine.json`. If the content changes during review, the user must review it
again. See [Versions](#versions) for what persists across updates.

## Guest system selection

A package may declare a top-level `target = "windows"` before any TOML tables.
Use `windows`, `macos`, `linux`, `android` or `plain` for a specific guest system.
Use `any` for a portable plugin. The field takes a single string. A Windows-only ZIP selected from a Mac's Plugins tab produces a notice before approval. Already installed packages for another system are hidden from the selected machine's list.

Both [review branches](#choosing-a-host) use a smaller, strict manifest and reject `target`. A portable program can read `machine.os` from the link hello there. The greeting uses `ubuntu` for an Ubuntu machine. In this fork the corresponding manifest target is `linux`.

The target selects guests. It does not grant capabilities, choose the host OS,
install software in the guest or change the link protocol. An older parser
can reject an unknown key. Check for the per-package `target` field in the JSON
listing before distributing packages that rely on this field.

Guesthouse infers a Windows target from a Windows payload, the NVIDIA GPU-PV
extension or the `virtual-media` permission. The `macos` extension requires a macOS guest. A conflicting declaration fails
validation. For older catalog packages without these markers, Guesthouse
recognizes published IDs. Other undeclared packages remain portable.
The display name and download folder do not affect selection.

The Plugins tab and `plugins list NAME` share the same filter. The host
checks the target again when applying settings and starting companions.
Each machine needs separate approval. Use `plugins list` without a
machine name to inspect the whole library.

## Host setting requirements

On this fork, an optional `requirements.toml` sits beside `plugin.toml`. The review screen explains each rule before approval. A change to this file changes the package digest. The host evaluates the rules for the selected machine while the approved plugin is enabled, even when its companion is stopped.

| `key` | Change blocked while the requirement applies |
|---|---|
| `app-windows` | Turning off App Windows on a Windows machine. The package must target Windows or all systems. |
| `share` | Disconnecting or replacing the existing shared folder. |
| `writable-share` | Disconnecting or replacing the folder, or changing it to read-only. |

The [Plasma plugin](../plugins/Windows/app-fit/requirements.toml) requires App Windows throughout its use and protects the shared folder only for specific features.

```toml
[[requirement]]
key = "app-windows"

[[requirement]]
key = "writable-share"
when = "plasma_defaults"

[[requirement]]
key = "share"
when = "large_files"
```

- Use a regular file up to 8 KiB with 1 to 24 `[[requirement]]` entries. Each combination of `key` and `when` must be unique.
- Omit `when` for an unconditional requirement. Otherwise it must name a `toggle` in the same plugin's manifest. Its effective value must be true for the rule to apply.
- Guesthouse checks conflicting changes in the UI and on save, including changes made through the CLI. A missing prerequisite can still be configured. The last dependent feature must be off before a conflicting change can be saved.
- A rule grants no extra access and never edits the machine's preferences. Only the three keys above are supported. Hosts without this fork extension can ignore the file. A companion should still handle missing prerequisites.

[Author a conditional requirement](../plugins/README.md#declare-a-requirement) · [Unlock a setting](../plugins/GUIDE.md#why-a-setting-is-locked)

## The manifest

This example shows a host program with a Windows payload. Replace the three
placeholder digests with the SHA-256 of each built file before installation.
Set `needs_guesthouse` to the oldest host release you have tested if the plugin
requires a specific release. The [minimal example](../plugins/Windows/session-status/plugin.toml)
needs only the events capability.

```toml
api = 1
id = "pad-bridge"
name = "Pad Bridge"
description = "Gives the machine the pads plugged into this PC."
version = "1.2.0"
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
"bin/bridge-service.exe" = "0000000000000000000000000000000000000000000000000000000000000000"
"bin/notify.exe" = "1111111111111111111111111111111111111111111111111111111111111111"
"deps/driver-setup.exe" = "2222222222222222222222222222222222222222222222222222222222222222"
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
  Guesthouse it works with, when that is newer than the first to speak its API. Installation checks
  this minimum before replacing an installed copy. A plugin already on disk that needs a newer host
  stays listed with the reason it cannot run.
- `run` is the program Guesthouse starts on this PC, a path in the folder in forward slashes, at most
  200 characters of letters, digits and `. _ -`. `external` means a program you start yourself, as
  [below](#a-program-you-start-yourself). Without `run`, the host can apply supported
  settings or provision a Windows payload. Only `guest-install` can be requested in that case.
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
- [Buttons and manual USB controls](#optional-linux-plugin-controls) use machine-scoped
  boolean settings. A manual USB control does not grant `usb-devices`.
- `[guest.windows]`, needed with `guest-install` and only with it, is the payload, as
  [below](#a-windows-payload).

A replacement ZIP can change the plugin's display name and the archive name.
Keep the manifest ID stable across updates. A different ID identifies a separate
plugin. Store user choices in the host settings or the plugin data directory
outside the install tree. Reinstallation requires a fresh grant. Use the reset
action in the plugin panel or `guesthouse-vm plugins reset MACHINE PLUGIN --yes`
to return to defaults.

## Capabilities

Declare permissions in the manifest. Check the host's `granted` list before using
them. The host validates each request for the current machine. These permissions
govern the plugin API. The host program also has the access of its Linux user.

| Capability | User-facing scope | What Guesthouse does |
|---|---|---|
| `events` | sees when the machine starts, restarts and stops | sends the events it subscribes to |
| `watch-screen` | sees the guest's screen | hands it a connection to the machine's mirror |
| `guest-port` | can talk to its own program in the guest | makes its ports at each start and hands them over |
| `guest-install` | installs its own program in Windows | installs its payload, keeps it current and takes it out |
| `adjust-memory` | can change the Windows memory budget on this machine | reads memory reports and requests bounded adjustments |
| `schedule-vcpus` | can switch this machine's virtual CPUs to Linux batch scheduling and restore them | changes eligible vCPU threads while connected |
| `schedule-io` | can lower this machine's disk worker priority on Linux and restore it | changes eligible QEMU worker threads while connected |
| `move-vcpus` | moves the machine's virtual CPUs between this PC's cores | moves them as `guesthouse-vm pin` does |
| `virtual-media` | can supply a virtual microphone and camera to the Windows guest | creates a session-scoped [media channel](#virtual-media-on-linux) for each selected kind |
| `usb-devices` | gives the machine USB devices from its list, and takes them back | lists, attaches and detaches the devices its list matches |
| `show-screen` | opens the machine's screen, and can make it fill a monitor | starts the screen, or brings it forward, filling a monitor if asked |

The review lists declared ports, USB devices and Windows programs. Only
`guest-install` works without a host program. Each other capability maps to
one or more [requests](#plugin-requests) over the link.

An unknown capability or manifest key causes validation to fail. To keep an
older package usable, ship a separate variant when it needs extra permissions.
[PC Workspace](../plugins/Windows/shared-cpu/README.md#dynamic-ram-handler)
does this for `adjust-memory`.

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
Use **Log** in the Plugins tab or `guesthouse-vm plugins logs MACHINE PLUGIN` to read it.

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

Link v1 exchanges one JSON object per message, up to 64 KiB, with `t` naming its type. Both peers send `v = 1` in the hello. In the shared Rust codec, `Answer.resources` is the number of resources associated with that answer. Its v1 JSON field remains `fds`. Use `parse_delivery` with the adapter's owned resources to check the count and reject unexpected attachments. A refusal carries no resources. A plugin never sends resources to Guesthouse.

On Linux, each message travels in one Unix `SOCK_SEQPACKET` packet and attached resources arrive by `SCM_RIGHTS`. Other hosts can implement a named-pipe or Unix-socket adapter while preserving peer authentication, message boundaries, the size limit and the association between resources and answers. Return a refusal for an operation the transport cannot provide. Never send raw handle values as JSON. The fixtures in `shared/plugins/tests/golden` specify the v1 bytes for every adapter.

Only your user may connect, as the kernel says of the peer. For a plugin whose program Guesthouse
started, only a process in that program's process group may connect, so no other program takes a
plugin's place while its own starts again: a helper the program starts in a new process group or
session can't connect. A connection says who it is within five seconds or is closed, and a plugin has
one link at a time.

The plugin opens the exchange with one packet.

```json
{"t":"hello","v":1,"plugin":"pad-bridge"}
```

`plugin` must be the id the socket is for. Guesthouse checks the ID and link version
before replying. The response for the example above could look like this.

```json
{"granted":["events","guest-port","guest-install","usb-devices"],"key":"example-only","machine":{"id":"games","name":"Games","os":"windows"},"plugin":"pad-bridge","settings":{"pads":"auto"},"t":"hello","v":1}
```

- `machine.os` is `windows`, `ubuntu`, `macos`, `android` or `plain`.
- `granted` is what you said yes to on this machine, by its words.
- `settings` has every row's value, by key: a value that no longer fits its row, as one an older
  version of the plugin kept, is passed over for the row's default.
- `key` is there for a plugin with a payload in the guest: a key that is new at each start, which the
  guest keeps too, [below](#a-windows-payload).

Each answer echoes the unsigned integer `id` of its request. An answer with
`ok = false` includes a readable `error`. The link stays open after a refusal.
Guesthouse can refuse requests for missing grants, undeclared ports or USB
devices outside the manifest's list.

### Plugin requests

Use a fresh numeric `id` for each outstanding request and match it to the
corresponding answer. A status update and the initial hello have no request ID.

| `t` | Required capability | Fields | What it is |
|---|---|---|---|
| `hello` | — | `v`, `plugin` | first, and once |
| `status` | — | `level` (`ok`, `warn` or `error`), `text` | a line for the plugin's row, cut to 200 characters and shown as plain text |
| `subscribe` | `events` | `id`, `kinds` | the events to send from now on, by name. Those that hold now come at once. |
| `watch-screen` | `watch-screen` | `id` | the machine's mirror |
| `guest-port` | `guest-port` | `id`, `name` | one of its guest ports |
| `memory-status` | `adjust-memory` | `id` | read the current driver report and renew this controller's lease |
| `memory-target` | `adjust-memory` | `id`, `mib` | request an absolute memory budget in MiB |
| `schedule-vcpus` | `schedule-vcpus` | `id`, `background` | `true` requests Linux batch scheduling for eligible vCPUs, `false` releases it |
| `schedule-io` | `schedule-io` | `id`, `background` | `true` requests best-effort I/O priority 7 for eligible workers, `false` releases it |
| `move-vcpus` | `move-vcpus` | `id`, `to` | `vcache`, `other`, `all` or this PC's CPUs, such as `0-7,16-23`, as `guesthouse-vm pin` takes them |
| `media-open` | `virtual-media` | `id`, `kind`, `name`, `serial` | on success, a stream socket in one file descriptor |
| `media-close` | `virtual-media` | `id`, `kind` | removes this link’s device of that kind |
| `usb-list` | `usb-devices` | `id` | the devices plugged in that its list matches |
| `usb-attach`, `usb-detach` | `usb-devices` | `id`, `device` | a device by the id `usb-list` gives, such as `usb-2-9` |
| `show-screen` | `show-screen` | `id`, `fullscreen`, and `output` with `fullscreen` | opens the machine's screen, or brings it forward, filling the monitor of that connector's name, such as `DP-1`, or the one it is on |

### Host messages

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

### Virtual media on Linux

Run `guesthouse-vm plugins list --json` and check for
`host_controls.virtual_media = 1`. This means the Linux host supports the
`virtual-media` permission. Each machine still requires user approval.
The running [QEMU build](../qemu/README.md#usb-capture-on-a-linux-host) must
also include the `guesthouse-usb-mic` and `guesthouse-usb-camera` models.

At startup the machine has no virtual microphone or camera attached.
[Virtual USB](../plugins/Windows/virtual-usb/) lets the user choose a Linux
source. A successful `media-open` request attaches the corresponding device
to Windows. Linux keeps the physical device.

Use `mic` or `camera` for `kind`, a plain display name of 1–63 characters for
`name` and an opaque identifier of 1–48 ASCII letters or digits for `serial`.
Avoid exposing host paths and hardware serial numbers. Read the stream socket
for ASCII `1` to start capture and `0` to stop. Send raw mono 48 kHz signed
16-bit little-endian PCM or 640 × 480 YUY2 video at 30 frames per second.
On EOF, stop capture and close the socket. Use `media-close` to revoke a
selection during the session. Guesthouse also removes the devices when the
plugin link closes.

For example, after the hello exchange and explicit selection, send the
first packet and wait for the second with one attached descriptor.
Only supply frames while the stream requests them. On disconnect, stop
the producer, close the descriptor and send the third packet. Check the
matching answer before selecting another camera.

```jsonl
{"t":"media-open","id":17,"kind":"camera","name":"Office camera","serial":"GHCamera01"}
{"t":"answer","id":17,"ok":true,"fds":1}
{"t":"media-close","id":18,"kind":"camera"}
{"t":"answer","id":18,"ok":true}
```

This is an additive API 1 feature. Keep `api = 1` and the link hello at
`v = 1`. Use a Windows target and request only `virtual-media` for this
feature. Older hosts reject the unknown permission. A media-enabled QEMU
can be built separately or supplied in a [paired ZIP](../qemu/README.md#pair-a-virtual-usb-zip-with-a-release).

`host_controls.virtual_media_bundle = 1` advertises image selection at boot.
`host_controls.virtual_media_paired` reports whether the configured bundled
QEMU has release pairing metadata. This value says nothing about the running
process, current grants or attached devices. Missing fields mean the older
standalone QEMU integration. No plugin can supply a path, arguments, hash
allowlist or launch hook through this API. The runtime image is part of
the package digest covered by the machine's approval.

The physical USB API excludes recognized tracking cameras and lens boards
even for an exact match. These stay with the Linux viewer throughout the
game. The media grant never authorizes USB passthrough.

Each machine can have at most one lease of each kind. The owning link
controls removal. The host supplies fixed USB model and channel IDs.
Closing the link revokes the stream even if a descriptor was duplicated.
Use the [plugin guide](../plugins/GUIDE.md#share-a-microphone-or-camera-with-windows)
for capture behavior and compatibility.

Selecting a game never grants permission to capture an input. A separate
[optional companion](../plugins/GUIDE.md#separate-project-download) can follow
game sessions through the `events` permission.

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

The host handles requests serially for a machine. Each plugin can make up to
30 authorized requests in a rolling minute, including scheduling and memory
operations. `subscribe` is exempt. The host refuses further requests until
space opens in that window. Keep reading replies and events even when idle.
A full socket or a packet over 64 KiB can close the link.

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

The [manifest example](#the-manifest) shows a complete `[guest.windows]` section.
Put the built files under `guest/windows/`. Use paths relative to that directory
in `[guest.windows.sha256]`. The [example build script](../plugins/example/pack.sh)
computes the digest after building its service.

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

## Linux scheduling

Choose `move-vcpus` for CPU placement. To reduce competition with Linux tasks
without changing placement, request one or both scheduling permissions. This
complete example accepts a connection from a program started by the user.

```toml
api = 1
id = "batch-controller"
name = "Background work"
version = "1.0.0"
run = "external"
capabilities = ["schedule-vcpus"]
```

Connect to the [machine's socket](#a-program-you-start-yourself), send
`{"t":"hello","v":1,"plugin":"batch-controller"}` and verify the host's reply.
When `granted` includes `schedule-vcpus`, send one packet.

```json
{"t":"schedule-vcpus","id":1,"background":true}
```

Wait for an answer such as `{"t":"answer","id":1,"ok":true}`. If `ok` is false,
show the returned `error` and keep the previous UI state. To release the change
while still connected, send the following request and check its answer.

```json
{"t":"schedule-vcpus","id":2,"background":false}
```

| Permission and request | Eligible threads | Effect of `background = true` |
|---|---|---|
| `schedule-vcpus` | Normal KVM or TCG vCPU threads | Linux `SCHED_BATCH` scheduling |
| `schedule-io` | Eligible named QEMU workers with default or best-effort I/O priority | Best-effort I/O priority 7 |

To request `schedule-io`, declare it in the manifest and verify the grant.
Use the same boolean and a new ID. The host identifies the running machine and its existing workers.
A later request can include newly created threads. A plugin cannot supply a
PID, arbitrary policy, system command or kernel module through this API.
The effect depends on the Linux scheduler and storage stack.

One connection controls each policy at a time. On release, normal disconnect
or disable, the host tries to restore each live worker whose policy still
matches the applied value. It leaves later changes alone. Abrupt termination
of the host can prevent cleanup. After reconnecting, check the grants and
request the desired policy again.

## Versions

| Field | Meaning | Compatibility rule |
|---|---|---|
| Manifest `api` | Plugin API version | This build accepts `1`. An unknown version fails before other manifest checks. |
| Hello `v` | Link protocol version | Both peers use `1`. A version mismatch ends the handshake. |
| `version` | Plugin package release | Keep the ID stable. Increase the package version when distributing a change. |
| `needs_guesthouse` | Optional minimum host release | A folder or ZIP requiring a newer build is rejected before replacement. |
| `[guest.windows].version` | Windows payload release | The host also checks the payload declaration and hashes at startup. |
| `target` | Guest selection in the fork | [One guest system or all systems](#guest-system-selection). Check for `target` in a package listing. |
| `requirements.toml` | Optional package file in the fork | [Protect specific settings](#host-setting-requirements) after approval. |
| `virtual-media` | Optional API 1 permission | Check [host support](#virtual-media-on-linux) and the running QEMU's [USB capture models](../qemu/README.md#usb-capture-on-a-linux-host). |
| `macos` | Optional Linux extension for installed macOS guests | Check [macOS host controls](#macos-plugins-on-linux). |
| `nvidia_gpu_pv` | Optional host extension version | Check [host support](#nvidia-gpu-pv-controls-for-windows-on-linux) separately. |

### Updating an installation

- **Host only.** Keep the user plugin directory, application settings and machine
  folder. An unchanged compatible package keeps its enabled state, grants and
  saved values. A user copy takes priority over a bundled copy with the same ID.
- **Plugin files or permissions.** Changes to the installed file contents, relative
  paths or executable flags affect the folder digest. Replacing a bundled package
  can also change it. A changed digest or additional permissions require fresh
  approval for each machine. Store mutable data in `GUESTHOUSE_PLUGIN_STATE`.
- **Settings.** Preserve keys, types, scopes and existing choices. Guesthouse
  uses the declared default when a saved value no longer fits. The plugin should
  read all current values from each new hello.
- **Disable or remove.** Disabling keeps the grant and stops the program. Removing
  a user plugin revokes its grants and retains preferences for reinstallation.
  Use **Restore original settings** to reset preferences. See
  [Windows payload cleanup](#a-windows-payload) for installer side effects.

### Checking an API change

Keep the version 1 examples readable and preserve the meaning of existing requests.
Add new behavior through an explicit capability or versioned extension. A plugin
should ignore unfamiliar optional fields in replies. Manifest validation is strict.
New host operations require a host implementation before a ZIP can use them.

Run these checks from the repository root. They cover the catalog manifests, prior
message bytes, saved grants, replacement checks and the Linux plugin host.

```sh
cargo test --locked -p guesthouse-plugins-core
cargo test --locked -p guesthouse-app-core --lib plugin
```

For a release check, install an older plugin on a disposable machine, approve it
and change a setting. Upgrade only Guesthouse. Check
`guesthouse-vm plugins list MACHINE --json` for the same values, `enabled = true`, and null `waits` and `unfit`.
Then try a package requiring a newer host and verify the original still works.
Finally, replace it with a compatible changed package and verify it waits for
approval before running.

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

## macOS plugins on Linux

Check `guesthouse-vm plugins list --json` for `host_controls.macos`. Version 1 is available in Plugins preview 2. The manifest uses `api = 1`, `target = "macos"` and `macos = 1`. Unknown extensions fail before installation. The host checks the machine type and installation state before granting access or using an approval.

[Display Resolution](../plugins/Apple/display-resolution/plugin.toml) is a settings-only example. Use a single machine-scoped choice named `macos_resolution`, no program and no capabilities. The default `Guesthouse setting` leaves the saved resolution in effect. Other choices are `Match monitor`, `Match desktop` and decimal `WIDTHxHEIGHT` pairs from 1024 × 720 through 3840 × 2160. The Linux launcher reads the approved setting at a full start and passes a checked size to the display device. Conflicting choices or an unavailable monitor probe leave the saved size in effect.

[CPU Sharing](../plugins/Apple/mac-cores/) uses the standard version 1 link with `machine.os = "macos"`. It requests `events`, `schedule-vcpus` and `move-vcpus` separately. See [Linux scheduling](#linux-scheduling) for lease and placement behavior.

## NVIDIA GPU-PV controls for Windows on Linux

A settings-only plugin can request the versioned host extension below. The
[example plugin](../plugins/Windows/nvidia-api/plugin.toml) exposes all four
controls. Other packages can expose any nonempty subset.

```toml
api = 1
nvidia_gpu_pv = 2
id = "shared-graphics"
name = "Shared graphics"
version = "1.0.0"
capabilities = []

[[setting]]
key = "nvidia_adapter"
kind = "text"
label = "Shared NVIDIA GPU at next full start"
default = "Machine setting"

[[setting]]
key = "report_board_ids"
kind = "toggle"
label = "Report board IDs at next full start"
default = false
```

The extension version is independent of the plugin API and package version.
Check `guesthouse-vm plugins list --json` for `host_controls.nvidia_gpu_pv`
at least as high as the requested extension. Version 2 accepts version 1
manifests. Only version 2 supports `report_board_ids`. Use the v2 host and
daemon together. A missing field means the host needs an update. Older parsers
reject the new top-level field before installation. Hosts supporting this
extension still accept unchanged API 1 manifests and the two existing switches
of the original `nvidia-api` package. Changed files require fresh consent.

The host owns validation, preflight, GPU selection, driver file verification,
label changes and restoration. The first deployment includes the Linux host,
viewer and matching Windows resources. A ZIP may then change its version,
description, labels and selection of supported controls without rebuilding the
host. Additional operations require a host extension. This contract accepts
neither a program nor a guest payload and grants no capabilities. It accepts
only the following machine-scoped settings.

| Key | Kind and default | Effect on a full start |
|---|---|---|
| `nvidia_adapter` | text, `Machine setting` | The GUI renders a selector. The CLI accepts either the default or a listed address from `nvidia_adapters` in `plugins list MACHINE --json`. |
| `native_nvapi` | toggle, false | Request the host's verified restoration of the current NVIDIA package's 64-bit NVAPI. This can affect DLSS. |
| `display_model` | toggle, false | Display the actual backing model on the virtual display in Device Manager. The host preserves the original friendly name. |
| `report_board_ids` | toggle, false | Version 2. Return the selected card's subsystem vendor and board ID for the physical adapter query. |

The daemon reads the two numbers from the GPU it opens. Neither the plugin
nor the machine file supplies an ID. Missing board data keeps the existing
response. The virtual PCI device, DXGI adapter and driver selection stay the
same. Disabling the switch takes effect on the next full start.

Only installed NVIDIA GPU-PV Windows images qualify. The host validates the
address when setting it and again before boot against supported, present
entries from `same_maker_choices`. Missing cards and conflicting explicit
addresses stop startup with an actionable error. The default abstains. A
toggle is requested when at least one eligible, enabled and consented package
explicitly enables it. A full start takes one snapshot of these preferences
before checking VRAM, preparing the daemon and updating Windows. Changes during
the session take effect at the next full start.

The selection leaves Setup and the saved machine configuration intact. Turning
off or removing every requesting plugin restores the usual card and DLSS
settings and lets the host restore a recorded display label on the next full
start. The host retains the virtual render driver's PCI binding and signatures.
