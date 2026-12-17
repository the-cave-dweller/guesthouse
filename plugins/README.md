# Write a Guesthouse plugin

Start with the [official API 1 reference](https://github.com/ruxnlabs/guesthouse/blob/6023f7613e50ec57df156c3d44357cf42ac8b499/docs/plugins.md) and the small [Windows session example](api1/sources/session-status-v1/). The [service example](example/) also builds a Windows component.

1. Make a folder with `plugin.toml`, your program under `bin/`, a license and a short README. Give the program execute permission. Choose a unique ID and a version.
2. Set `api = 1`. Use `targets = ["windows"]` or `targets = ["macos"]` for guest-specific packages. Leave it out only if all guests are supported.
3. Request just the capabilities you need. Use toggle, choice, number or text settings. Check the guest and prerequisites before acting. Handle stop and disconnect. Keep host-specific transport code out of the version 1 messages.
4. For a ready-to-run folder, use the command below with a fresh destination. The packer can also include declared components. Run it with `--help` for options.
5. Install in an isolated test profile, review the requested access, then test enable, disable, reconnect, removal and update. Include licenses and sources for bundled dependencies as required.

```sh
python3 plugins/pack.py path/to/my-plugin my-plugin.zip
```

[Build the catalog](BUILD.md) · [Installation](GUIDE.md) · [Earlier extended API for reference only](https://github.com/the-cave-dweller/guesthouse-plugins/blob/723d05502a182a37d01156195412f622e302dfdc/docs/plugins.md)
