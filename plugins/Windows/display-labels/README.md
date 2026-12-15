# Display Labels for Windows

Choose a GPU label and a virtual monitor label in this plugin's settings. Each machine has its own pair. Clearing a field restores its default. The labels appear only on this plugin's Guesthouse row. They describe the roles on that VM even if the host changes graphics cards. They never change Windows Device Manager, the driver, monitor data, or the name applications read.

At sign-in or on request, the plugin reads the configured size, refresh rate and driver status. These values do not prove the display is receiving frames. If an update changes the format of the reply, the plugin keeps the labels and reports the missing settings without attempting a repair. Preserve the machine's plugin settings and the same plugin ID and setting keys when updating. A changed package requires approval again.

Use a regular ZIP of the folder or run `python3 plugins/pack.py plugins/Windows/display-labels display-labels.zip`.
