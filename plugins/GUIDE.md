# Installing and managing plugins

1. Choose a Linux Guesthouse build with **Plugins** in the machine view. Select the guest first.
2. Open the latest successful run of [Windows plugin ZIPs](https://github.com/the-cave-dweller/guesthouse/actions/workflows/windows-plugins.yml) or [macOS guest plugin ZIPs](https://github.com/the-cave-dweller/guesthouse/actions/workflows/macos-plugins.yml). Download the artifact while signed in, or [build locally](BUILD.md).
3. Extract the outer artifact once. Keep the individual ZIPs closed. The file named `COMMIT` identifies the source revision. Run `sha256sum -c SHA256SUMS` in the extracted folder to check the files for corruption.
4. In **Plugins**, choose the ZIP for the plugin you want. Review its publisher, license, program and requested access before granting permission. An external program runs with your Linux account's access. Install only code you trust.
5. Enable it for the selected machine. If a plugin is incompatible, check the reason shown next to its name. A package with a new ID can coexist with an older edition. Disable the older edition before trying its replacement.

## Windows to Plasma on rolling Linux distributions

The GitHub build uses Ubuntu 24.04. Its personal folder helper needs `libfuse3.so.3`. Some distributions, including newer CachyOS installations, ship `libfuse3.so.4` instead. If your distribution has only version 4, [build the Windows ZIPs locally](BUILD.md#windows-guests) and choose the resulting `app-fit-v1.zip`. This links the helper against your installed FUSE version. Do not rename the library or create a cross-version symlink. The other plugins do not use that helper.

## First use

- Start Windows and sign in for features that read apps, folders or icons. Windows to Plasma needs App Windows on Wayland. Its optional folder operations require sharing. Use the [plugin notes](api1/sources/app-fit-v1/README.md) to check prerequisites.
- An action exposed as a choice runs when you select it while connected. Select **Ready** before repeating the same action.
- Use one CPU placement plugin per machine. Windows memory reporting does not change the amount of RAM assigned. The macOS package controls placement only.
- For [SpatialHub](Windows/spatial-game-depth/README.md), follow its own configuration and version requirements.

## Updating or removing a plugin

Turn off the plugin for each machine that uses it. Review any new permissions or changed files before enabling its replacement. Use **Remove** to uninstall. If the plugin changed settings inside the guest, use its restore action first where available. Return any attached USB device to Linux first. A previously handed out screen or serial connection can remain usable until the VM stops. Shut the guest down fully to end those connections.

[Back to the package list](../README.md)
