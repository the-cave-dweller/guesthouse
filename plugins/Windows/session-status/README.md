# Windows Session Status

> Historical preview host notes. For current packages and supported features see the [catalog](../../../README.md).

This example distinguishes a running virtual machine from a signed-in Windows desktop. It shows **Signed in** or **Waiting for sign-in** on its plugin row.

## Requirements and access

Use the Linux version of Guesthouse with plugin support, a Windows machine and Python 3. The only requested capability is `events`. The companion listens for sign-in, sign-out and shutdown. It does not request user names, read files inside Windows or install a guest service.

## Try it

1. From the repository root run `python3 plugins/pack.py plugins/Windows/session-status session-status.zip`.
2. Choose the machine and install the ZIP under **Plugins**. Grant session events.
3. Start Windows and sign in. Watch the row change after a sign-out. Locking the screen may leave the session signed in.

Choose **Turn Off** to stop listening. Removing the package requires no Windows cleanup.
