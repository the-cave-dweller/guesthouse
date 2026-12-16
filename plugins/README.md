# Plugins for Guesthouse

In **Plugins**, select **Show Options** to manage one plugin at a time. Opening a different plugin folds the previous one. Permission and device confirmations stay visible.

[User guide](GUIDE.md) · [Windows](Windows/) · [macOS](MacOS/) · [API reference](../docs/plugins.md)

This fork adds a **Plugins** tab on the Linux host. Pick a machine, choose **Plugins → Choose ZIP**, read the requested access, then choose **Install and Turn On**. Linux starts the companion when the machine runs. If the package includes a Windows component, Guesthouse installs it through the guest agent at the next full machine start. Check the plugin row and startup notices for any further steps. A restart stays in your hands.

A host program runs as your user. Only install packages from a source you trust. The file checks detect changes. They do not verify a publisher's identity.

For automatic Windows memory sharing, see the optional [Dynamic RAM Handler](Windows/shared-cpu/README.md#dynamic-ram-handler) variant of PC Workspace.

For live disk accounting and snapshot-safe space monitoring, see [Dynamic Storage for Windows](Windows/dynamic-storage/).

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

Start with [the two-sided example](../plugins/example/README.md). Put built files under `guest/windows/`, request `guest-install`, and declare each file's SHA-256 in `[guest.windows.sha256]`. For example, run `sha256sum guest/windows/bin/helper.exe` and use the hex digest under `"bin/helper.exe"`. Use a session program for visible Windows prompts. Keep services non-interactive. Use a status message to tell the user what to check. Some ports and screen features also need a new start.

Keep the same ID on updates, increase the version and repackage. Declare `needs_guesthouse` if a newer host is needed. Verify the link version, machine and granted permissions before working. Ignore unknown optional fields. Stop on revocation. Test replacement, a declined permission, a closed link and a machine restart. A changed package needs fresh consent. Keep your previous ZIP to reinstall if necessary.

## License and removal

Keep the plugin's terms in a plain text `LICENSE` at the package root. Add `NOTICE` for third-party notices if needed. The info button shows these files at ZIP review and on the installed row. The catalog examples are GPL-2.0-or-later. Include applicable notices and source with distributed packages.

**Turn Off** affects the selected machine. **Remove** asks before deleting the user copy and removing it from all machines. Guesthouse removes the Windows components it manages while the machine is reachable or on its next start. Firewall changes take effect on startup. A third-party installer may require a separate uninstaller. Bundled plugins can be turned off.
