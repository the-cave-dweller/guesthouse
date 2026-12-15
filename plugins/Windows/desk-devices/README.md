# Work Devices for Windows

Use **Check work setup** with the VM running to see its display, sound, CPU, memory and App Windows settings. The checks list Linux audio endpoints and the presence of video device nodes. They do not capture media or confirm Windows can record it. The Linux host needs Python 3 and KDialog. Audio availability uses pactl if installed.

**Show manual USB controls** expands Guesthouse's own device list. Choose Attach or Detach for one device at a time. Guesthouse shows its normal permission and in-use prompts. Unmount disks first. Keep host input, monitor, tracking and lens devices on the host. Prefer existing virtual sound and input devices. No new virtual USB drivers are installed.

The plugin receives no USB device list or USB control permission. Hiding the list or removing the plugin does not unplug a device you lent manually. Use Detach before removal, the Hardware tab afterwards, or shut down Windows to give it back.

Package the folder with a standard ZIP tool or run `python3 plugins/pack.py plugins/Windows/desk-devices desk-devices.zip`.
