# Building the plugin ZIPs

Build on a Linux x86-64 host. Use a full clone so the Windows helper build can read its [pinned source revision](api1/sdk-revision) from Git history. If your clone is shallow, run `git fetch --unshallow`. Use a clean checkout when distributing packages. Local edits to plugin sources are included in local builds.

## Windows guests

Install Python 3.11 or later, Git, unzip, tar, gzip, a C compiler, pkg-config, binutils, Rust and the development packages listed in the [packaging workflow](../.github/workflows/plugin-zips.yml). Use a fresh output directory.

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

The standard placement ZIP and three archived preview ZIPs only need Python 3.11 or later, Git, unzip and standard Linux utilities to build.

```sh
bash plugins/Apple/pack-all.sh target/macos-plugins
(cd target/macos-plugins && sha256sum -c SHA256SUMS)
```

Each output directory contains individual ZIPs, SHA256SUMS and COMMIT. See the [installation guide](GUIDE.md).


## Automatic releases

A push to `main` that changes plugins or the packaging workflow builds both guest catalogs. Maintainers can also run **Plugin ZIPs** from the Actions tab. Only the catalog repository publishes releases from its main branch. The build job has read-only access. A separate publishing job verifies the commit and checksums before uploading the ZIPs.

The Windows build requires curl, Meson and Ninja. The [FUSE build script](api1/fuse4.sh) verifies the source archives and compiles two folder helpers. A private libfuse 3.18.3 build, the corresponding library sources, build instructions and license are included for fallback. Use `SYSTEM_FUSE_ONLY=1` for a local build with just your installed ABI. Distribution packages use the default portable build.

```sh
bash plugins/Windows/pack-all.sh target/windows
bash plugins/Apple/pack-all.sh target/macos
python3 plugins/api1/check-catalog.py target/windows target/macos target/catalog
```

The final check requires every ZIP to match a download in the README. Add the package and its direct link in the same commit. Keep archived macOS downloads in their separate section with the `-legacy.zip` suffix.
