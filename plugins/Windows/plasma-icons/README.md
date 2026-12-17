# Plasma Icons for Windows

> Historical preview host notes. For current packages and supported features see the [catalog](../../../README.md).

This optional Guesthouse plugin uses the current Plasma icon theme for matching Explorer icons in the signed-in Windows account. It operates independently of the window viewer and of color synchronization.

## Enable or restore

1. Install the plugin ZIP in **Plugins** for a Windows machine with current Guesthouse session tools. The Linux desktop needs Python 3 and PySide6 with SVG support.
2. Sign in to Windows. Under **Plasma Icons for Windows → Show Options**, turn on **Use Plasma icons in Windows**. This choice starts off and applies to one machine.
3. Turn off that option or the plugin to remove its overrides. The plugin also requests cleanup when the machine stops. If the host disappears, the Windows worker expires after 90 seconds without a renewal.

The host follows the theme name in Plasma's configuration. It renders icons locally in ten sizes from 16 to 256 pixels. An exact theme name for each role is required. For example, a theme that has only a plain folder keeps the Windows Downloads icon. The Recycle Bin needs distinct empty and full icons. Rendering and transfer happen when starting the session or changing themes. The ZIP contains no Plasma artwork.

## Scope

The plugin covers Explorer's per-user folder defaults, open folders, local and optical disk icons, standard desktop and personal folder namespace icons, network, printers, Control Panel, fonts, recent items, favorites and Recycle Bin. Explorer decides which views use these defaults. A custom folder picture, thumbnail, pinned application, embedded application icon or a view that supplies its own artwork can take precedence. Some Explorer views hold icons in memory until reopened. The plugin requests a shell icon refresh. It leaves Explorer running.

A companion on Linux subscribes to session events and uses Guesthouse's authenticated session link. The only Windows worker runs in the interactive user session. It reads a set of icons from standard input and stores them under a private temporary directory. The worker creates volatile keys in the current user's Explorer and Classes sections, skips existing customization keys, and removes only matching values and empty keys it created. It does not touch system files, file associations, desktop.ini, Start menu links, user documents, the system theme or Windows services. An abrupt shutdown can leave icon files in the Windows temporary directory. The overrides expire when Windows unloads the user hive.

## Build and test

From the repository root, use a fresh output directory for each build.

```sh
python3 -B -m unittest discover -s plugins/Windows/plasma-icons/tests
pwsh -NoProfile -File plugins/Windows/plasma-icons/tests/test_registry.ps1
pwsh -NoProfile -File plugins/Windows/plasma-icons/tests/test_bridge.ps1
bash plugins/Windows/plasma-icons/pack.sh /tmp/plasma-icons-build
python3 -B plugins/pack.py /tmp/plasma-icons-build/plasma-icons /tmp/plasma-icons.zip
```

The tests use a synthetic theme, a local socket and an in-memory registry. They never change a Windows session. On a test machine, check the Documents and Downloads icons, an existing custom icon, a live theme change, opt-out, and a plugin disconnect. A file already associated with an application should still open in that application.

Licensed under GPL-2.0-or-later. See [LICENSE](LICENSE).
