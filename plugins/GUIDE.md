# Installing and managing plugins

1. Choose a Linux Guesthouse build with **Plugins** in the machine view. Select the guest first.
2. In the [compatibility table](../README.md#compatibility), choose the ZIP for your guest. For Windows to Plasma, check your Linux library version below.
3. Keep the individual ZIP compressed. To check it, download [SHA256SUMS](https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/SHA256SUMS) next to the ZIP and run `sha256sum --ignore-missing -c SHA256SUMS`. Check that the ZIP you intend to install is listed as OK.
4. In **Plugins**, choose the ZIP for the plugin you want. Review its publisher, license, program and requested access before granting permission. An external program runs with your Linux account's access. Install only code you trust.
5. Enable it for the selected machine. If a plugin is incompatible, check the reason shown next to its name. A package with a new ID can coexist with an older edition. Disable the older edition before trying its replacement.

## Windows to Plasma on rolling Linux distributions

Run `ldconfig -p | grep libfuse3` on Linux. For `libfuse3.so.3` choose **app-fit-v1.zip**. For `libfuse3.so.4` choose **app-fit-v1-fuse4.zip**. [Both downloads](../README.md#windows-to-plasma) contain the same plugin with a different build of the folder helper. Install only one. If neither library is available, install your distribution’s FUSE 3 package or [build locally](BUILD.md#windows-guests) with its development files.

## First use

- Start Windows and sign in for features that read apps, folders or icons. Windows to Plasma needs App Windows on Wayland. Its optional folder operations require sharing. Use the [plugin notes](api1/sources/app-fit-v1/README.md) to check prerequisites.
- An action exposed as a choice runs when you select it while connected. Select **Ready** before repeating the same action.
- Use one CPU placement plugin per machine. Windows memory reporting does not change the amount of RAM assigned. The macOS package controls placement only.
- For [SpatialHub](Windows/spatial-game-depth/README.md), follow its own configuration and version requirements.

## Updating or removing a plugin

Turn off the plugin for each machine that uses it. Review any new permissions or changed files before enabling its replacement. Use **Remove** to uninstall. If the plugin changed settings inside the guest, use its restore action first where available. Return any attached USB device to Linux first. A previously handed out screen or serial connection can remain usable until the VM stops. Shut the guest down fully to end those connections.

[Back to the package list](../README.md)
