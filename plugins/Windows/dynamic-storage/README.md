# Dynamic Storage for Windows

This Linux host plugin shows how much space the running Windows system disk occupies. Use it to check what happens after installing or removing a large application. It requires Python 3, an installed Windows guest with a standalone qcow2 disk and the **events** grant. It works independently of desktop integration and memory sharing.

## Read the plugin row

- **Disk** is the virtual drive capacity that Windows sees, including partitions other than the Windows volume.
- **Image** is the allocation that Linux attributes to the image file, including qcow2 metadata and internal snapshots.
- **Linux free** is the space available to this user on the filesystem containing the image. The image can be on a different mount from the home folder.
- **Snapshots** counts internal snapshots reported by the running QEMU instance. Host filesystem snapshots are separate.
- **Last change** compares image allocation with the last threshold crossing. Set **Highlight image allocation changes of** to 64 MiB, 256 MiB, 1 GiB or 4 GiB. This affects reporting only. Sampling every ten seconds can miss short-lived peaks.

The companion only asks QEMU for the active block graph. It checks the system disk against the selected machine and uses Linux file metadata for accounting. It ignores physical boot drives, temporary overlays, external backing chains and split data files. It waits during machine tasks and starts a fresh comparison after a restart, a changed image identity or a changed snapshot count. Unknown allocation or available space is shown as unknown.

## Returning space

Guesthouse already enables discard on the virtual [system disk](../../../linux/app-core/src/vm_args/arguments.rs) and its [file layer](../../../linux/app-core/src/vm_args/disk_node.rs). Normal Windows writes allocate space as needed. When Windows reports unused ranges, QEMU can release unreferenced clusters. Blocks still required by a snapshot remain available for restoration. Keep enough free space for future writes and snapshot growth.

After a large deletion, allow Windows time to report free ranges. **Open Optimize Drives in Windows** opens the Windows utility in the signed-in session on a standard Windows installation with App Windows enabled. You can review the system volume there. Opening the dialog is optional. The plugin never schedules maintenance, selects a volume, runs an elevated script or changes Windows settings.

File allocation and usable free space can move by different amounts. Compression, shared extents, quotas, snapshots, other writers and delayed discard all matter. A filesystem can retain blocks even when Windows reports more free space.

## Snapshot safety and removal

The companion never opens the image for I/O, resizes a partition, compacts a disk or creates, deletes or restores snapshots. It retains no disk history across sessions. Disable it to stop reporting. The normal Guesthouse disk and Windows maintenance policies continue unchanged.

## Build and test

Run these commands in a clean checkout of the fork with its Linux build dependencies. The staging directory must be fresh.

```sh
bash plugins/Windows/dynamic-storage/pack.sh target/storage-package
python3 -B plugins/pack.py target/storage-package/dynamic-storage target/storage-package/dynamic-storage.zip
python3 -B -m unittest discover -s plugins/tests -p test_storage.py
```

The [discard test](../../../scripts/test-sparse-disk.py) requires qemu-img and a QEMU system binary with the qemu-io monitor command. Pass a writable directory on the filesystem you want to test. Each run creates a temporary image with two snapshots. The discard overlaps private and shared data. The test checks the active contents, restores each snapshot, compares every byte with the reference and verifies the original capacity. The second run simulates a file layer that retains discarded blocks.

```sh
python3 -B scripts/test-sparse-disk.py /var/tmp
python3 -B scripts/test-sparse-disk.py /var/tmp --retain-blocks
```

The test never connects to an existing machine. A reduction in allocation is reported separately from the integrity checks.
