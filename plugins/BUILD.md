# Building the plugin ZIPs

Build on a Linux x86-64 host. Use a full clone so the Windows helper build can read its [pinned source revision](api1/sdk-revision) from Git history. If your clone is shallow, run `git fetch --unshallow`. Use a clean checkout when distributing packages. Local edits to plugin sources are included in local builds.

## Windows guests

Install Python 3.11 or later, Git, unzip, tar, gzip, a C compiler, pkg-config, binutils, Rust and the development packages listed in the [Windows workflow](../.github/workflows/windows-plugins.yml). Use a fresh output directory.

```sh
bash plugins/Windows/pack-all.sh target/windows-plugins
(cd target/windows-plugins && sha256sum -c SHA256SUMS)
```

The build extracts its Rust dependencies into temporary directories. It applies the viewer patch to a private copy, runs its tests and builds the helpers. Only the declared components enter each ZIP. The app installed on the host still comes from upstream Guesthouse. The viewer uses system libraries by default. The [packaging script](api1/pack.py) also accepts a private library next to its license in a component's lib folder when run without `--sistema`.

For an optional physical USB control, build a separate CPU ZIP from the repository root. Substitute the device's real vendor and product IDs. This changes the permissions. Never install both variants of this ID together.

```sh
python3 plugins/api1/pack.py plugins/api1/sources/shared-cpu-v1 target/cpu-usb.zip --usb 1234:abcd
```

## macOS guests

The placement plugin only needs Python 3.11 or later, Git, unzip and standard Linux utilities to build.

```sh
bash plugins/Apple/pack-all.sh target/macos-plugins
(cd target/macos-plugins && sha256sum -c SHA256SUMS)
```

Each output directory contains individual ZIPs, SHA256SUMS and COMMIT. See the [installation guide](GUIDE.md).
