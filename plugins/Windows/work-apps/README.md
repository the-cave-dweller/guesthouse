# Startup Apps for Windows

> Historical preview host notes. For current packages and supported features see the [catalog](../../../README.md).

While signed in to the Windows machine, choose **Open** next to **Choose Windows apps**. Check up to 16 Start menu entries, press OK and use **Open selected apps now** or turn on **Open selected apps at Windows sign-in**. A new install opens nothing by itself. The viewer for individual windows is a separate plugin.

The `events` permission lets the plugin follow Windows sign-in. Its local reader uses the existing Guesthouse connection for the catalogue and app launches. The machine needs App Windows enabled before it starts. The Linux host needs Python 3, KDialog and Guesthouse. The reader asks the existing Windows helper for a fresh catalogue without icons. It excludes minor entries, missing and ambiguous IDs. If an ID or label changes the entry must be reselected. The chosen shortcuts run with the signed-in user's privileges. Choose only trusted applications. All Windows sign-ins on this machine use the same selection.

Turning off automatic launch leaves currently running apps alone. Clear the selection to erase the list. The host retains private plugin data after removal. Reconnecting the plugin to an already signed-in session can count as a sign-in. Only enable automatic launch when that is acceptable.

Build from the repository root with the normal Linux build dependencies.

```bash
bash plugins/Windows/work-apps/pack.sh
python3 plugins/pack.py target/plugins/work-apps work-apps.zip
```
