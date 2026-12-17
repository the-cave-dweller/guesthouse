# Windows to Plasma (v1)

Requires App Windows on Wayland. Uses its own viewer and the signed-in Windows account. Default apps need a writable share. Linux folders need sharing.

Linux host. Guest OS checked on connection: windows. Keep the original edition disabled when testing this separate ID.

Choose an action while running. Choose Ready before repeating it. Saved actions are never replayed on startup.

Use **app-fit-v1.zip** on all supported distributions. When you share personal folders, the helper tries the installed FUSE 3 library first and uses a private copy if necessary. Linux still needs `fusermount3` and access to `/dev/fuse` for that option. Other plugins do not need FUSE.
