# The example plugin

A plugin to start from, as small as one can be and still use the main parts: a program on this PC, a
setting, the machine's events, a guest port and a Windows payload. [docs/plugins.md](https://github.com/ruxnlabs/guesthouse/blob/6023f7613e50ec57df156c3d44357cf42ac8b499/docs/plugins.md)
is the whole contract.

- `plugin.toml` asks for `events`, `guest-port` and `guest-install`, declares the serial port `echo`, and
  has one setting, `greeting`.
- `bin/example` is the program on this PC, in Python with nothing but its own library. It prints each
  event of the machine, which Guesthouse keeps as the plugin's log, and sends its greeting through
  `echo` to the guest. Its status line says when the greeting has come back.
- `echo-service` is the Windows service, in Rust. Guesthouse installs it as `GuesthousePlugin_example`,
  and it sends back whatever comes over `echo`.

Neither program uses any of Guesthouse's own code: the link is JSON over a socket, so a plugin can be
written in any language. Copy the folder, give it an id of your own, and change what you need. The
example itself is under Guesthouse's licence, GPL-2.0-or-later, as the rest of the repo is.

## Making it

From the repository root, build the example using Rust's
`x86_64-pc-windows-gnu` target and MinGW. The source manifest contains a
placeholder hash. The build script writes the service's actual SHA-256 in
the packaged manifest. Install the output folder on a test system.

```sh
plugins/example/pack.sh
guesthouse-vm plugins install target/plugins/example
guesthouse-vm plugins enable MACHINE example
```

Replace `MACHINE` with a Windows machine ID. On first use the last command
stops for review. Check the requested access, including the Windows service
running as SYSTEM. If you approve, use the command printed by Guesthouse.
Replace `HASH` below with the 64 hexadecimal characters it displayed for
the installed folder. The service file's SHA-256 covers only that file.

```sh
guesthouse-vm plugins enable MACHINE example --yes --sha256 HASH
guesthouse-vm plugins list MACHINE --json
```

A running machine can start the Linux program immediately. The serial port
and service require a full shutdown and start. Once Windows has started,
try changing the greeting and check the log for the reply.

```sh
guesthouse-vm plugins set MACHINE example greeting "Hello from Linux"
guesthouse-vm plugins logs MACHINE example
```

[Updating Guesthouse](https://github.com/ruxnlabs/guesthouse/blob/6023f7613e50ec57df156c3d44357cf42ac8b499/docs/plugins.md#updating-an-installation) keeps
the existing approval for an unchanged package. If you rebuild and replace
the service, review any new digest before re-enabling the example.

## Tests

```
python3 plugins/example/tests/test_example.py
cargo test -p guesthouse-example-echo
cargo test -p guesthouse-plugins-core --test example
```

The first runs the program against a stand-in Guesthouse that sends what the link's golden files hold,
and `pack.sh` with a stand-in `cargo`. The second runs the echo on any PC. The third holds the example
to what this build of Guesthouse reads and says.

This example, including the host companion and Windows service, is licensed under GPL-2.0-or-later. The packaging script includes [LICENSE](LICENSE).
