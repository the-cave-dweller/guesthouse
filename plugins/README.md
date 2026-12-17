# Plugins for Guesthouse

Select a machine, then open **Plugins**. The list follows its guest system.
A Windows machine shows Windows and portable packages. An installed Mac shows macOS and portable packages.
Install a package once on Linux and approve it on each machine where
you want to use it.

In **Plugins**, use the switch to the right of **Show Options** to turn a plugin on or off for the selected machine. Open **Show Options** for settings and actions. If a plugin is already on and an update needs approval, choose **Review Access** there. Opening a different plugin folds the previous one. Permission and device confirmations stay visible.

[User guide](GUIDE.md) · [Build guide](BUILD.md) · [Windows](Windows/) · [macOS guests](Apple/) · [API reference](../docs/plugins.md)

This fork adds a **Plugins** tab on the Linux host. Pick a machine, choose **Plugins → Choose ZIP**, read the requested access, then choose **Install and Turn On**. If the plugin has a companion, Linux starts it when the machine runs. If the package includes a Windows component, Guesthouse installs it through the guest agent at the next full machine start. Check the plugin row and startup notices for any further steps. A restart stays in your hands.

A host program runs as your user. Only install packages from a source you trust. The file checks detect changes. They do not verify a publisher's identity.

For automatic Windows memory sharing, see the optional [Dynamic RAM Handler](Windows/shared-cpu/README.md#dynamic-ram-handler) variant of PC Workspace.

## Choose a plugin API feature

Use `api = 1` in the manifest. A program also uses `v = 1` in its socket
hello. A plugin package has its own release number in `version`.
See the [compatibility table](../docs/plugins.md#versions) before publishing an update.

| Feature | Where to start |
|---|---|
| Session events and settings | [First plugin](#make-your-first-plugin) and [request permissions](../docs/plugins.md#plugin-requests) |
| CPU placement, CPU scheduling and disk priority | [Linux scheduling](../docs/plugins.md#linux-scheduling) distinguishes the three permissions |
| Shared camera and microphone | [Virtual USB](Windows/virtual-usb/) and the [virtual media protocol](../docs/plugins.md#virtual-media-on-linux) |
| Memory reports and changes | [Windows memory control](../docs/plugins.md#optional-windows-memory-control) |
| Settings applied by the Linux host at startup | [NVIDIA GPU-PV](../docs/plugins.md#nvidia-gpu-pv-controls-for-windows-on-linux) |
| A service or session program in Windows | [Two-sided example](example/README.md) with a serial port and per-file hashes |

## Make your first plugin

1. Copy [Windows/session-status](Windows/session-status) to a folder called `my-status`. Its executable and manifest are the two files to edit.
2. In [plugin.toml](Windows/session-status/plugin.toml), change `id` to `"my-status"` and choose a display name. Use the same ID in [bin/host](Windows/session-status/bin/host). This Python 3 example reports sign-in events. Edit the labels to try your first change.
3. Select the folder in Ark, 7-Zip or your file manager and create a normal **ZIP** using Deflate or Store. Put the ZIP outside the folder. No password, links or extra wrapper folders.
4. Install the ZIP on a test machine. Sign in to Windows and check the status under the plugin's name. Disable it to stop the companion.

```text
my-status/
  plugin.toml
  bin/host
```

You can also run `python3 plugins/pack.py my-status my-status.zip` with Python 3.11 or newer. This checks the package layout and Windows file hashes. It never compiles source files. Ship programs ready to run. ZIPs may place the files directly at the root or under one folder. The limit is 4,096 files and 512 MiB unpacked.

## Bundle private dependencies

Use the current fork's packer to assemble a release from separate builds. The source folders stay unchanged. For example, a reusable codec can contain `bin/convert`, `lib/libcodec.so.1` and its license.

```sh
python3 -B plugins/pack.py my-status my-status.zip \
  --component codec=build/codec \
  --component labels=assets/labels.json
```

The first option copies the directory contents to `components/codec/`. The second adds `components/labels/labels.json`. Repeat the option for more dependencies. Each name must be unique, 2 to 40 characters, start with a lowercase letter and use lowercase letters, digits or hyphens, ending with a letter or digit. A file manager can produce the same layout. Use regular files, preserve executable bits on helpers and include each component's license. Keep the ZIP outside all input folders.

A host program can invoke a private helper even on an earlier API 1 build. Resolve its location before changing directories.

```sh
components=${GUESTHOUSE_PLUGIN_COMPONENTS:-"$PWD/components"}
"$components/codec/bin/convert" "$components/labels/labels.json"
```

Link a native Linux helper with `-Wl,-rpath,'$ORIGIN/../lib'` to load its own adjacent libraries. Package the real file under the name the loader expects. Symlinks are rejected. Two helpers can use different versions of a library with the same name in separate processes.

For an existing Windows payload, add `--windows-component codec=build/windows/codec.dll` and declare `"components/codec/codec.dll"` with its SHA-256 under `[guest.windows.sha256]`. Bump the payload version when changing the DLL. The packer rejects undeclared files and mismatched hashes. See [private components](../docs/plugins.md#private-components) for scope, review and removal.

## Give it a menu

Add a setting to your manifest. Guesthouse draws it under your plugin in **Plugins**. Use the initial `settings` in the hello packet and handle later `settings` messages. Keep your feature's behavior inside your program. Use `toggle`, `choice`, `number` or `text` for a saved setting. See [PC Workspace for Windows](Windows/shared-cpu/plugin.toml) for a working choice.

```toml
[[setting]]
key = "show_status"
label = "Show session status"
kind = "toggle"
default = true
```

For a one-time action, use `kind = "button"` and `default = false`. Save the initial value from `hello` and act only when a later `settings` message changes it. For manual USB controls, use `kind = "usb"` and the same default. The host asks the user to select a device. The plugin gains no automatic USB access. Both controls apply to one machine.

## When you need Windows code

Start with [the two-sided example](example/README.md). Put built files under `guest/windows/`, request `guest-install`, and declare each file's SHA-256 in `[guest.windows.sha256]`. For example, run `sha256sum guest/windows/bin/helper.exe` and use the hex digest under `"bin/helper.exe"`. Use a session program for visible Windows prompts. Keep services non-interactive. Use a status message to tell the user what to check. Some ports and screen features also need a new start.

## Update a plugin

Keep the same ID, setting keys and scopes. Increase `version` and keep the last
working ZIP. Set `needs_guesthouse` when you depend on a minimum host release.
For a versioned host extension, also check the extension's own support field.
An older host can reject an unknown manifest field even when `api = 1`.

A host-only update keeps the grant for the same machine and unchanged package.
Changing packaged files requires fresh consent. Write runtime data under
`GUESTHOUSE_PLUGIN_STATE`, with a separate location for each machine. Prevent
Python imports from creating `__pycache__` inside the package.

Check each hello for the link version, plugin ID, machine and grants. Read the
initial settings again on reconnect. Stop using a capability on revocation and
release resources on disconnect. Run the [upgrade checks](../docs/plugins.md#checking-an-api-change)
before distributing a new build.

## License and removal

Keep the plugin's terms in a plain text `LICENSE` at the package root. Add `NOTICE` for third-party notices if needed. The info button shows these files at ZIP review and on the installed row. The catalog examples are GPL-2.0-or-later. Include applicable notices and source with distributed packages.

Switching a plugin off affects only the selected machine. **Remove** asks before deleting the user copy and removing it from all machines. Guesthouse removes the Windows components it manages while the machine is reachable or on its next start. Firewall changes take effect on startup. A third-party installer may require a separate uninstaller. Bundled plugins can be turned off.
