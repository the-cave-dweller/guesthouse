# The example plugin

A plugin to start from, as small as one can be and still use the main parts: a program on this PC, a
setting, the machine's events, a guest port and a Windows payload. [docs/plugins.md](../../docs/plugins.md)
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

The repo holds the sources, so `plugin.toml` has no SHA-256 for the service yet. `pack.sh` builds the
service for Windows, which needs Rust's `x86_64-pc-windows-gnu` target and MinGW, and makes the plugin
as you add it, with the SHA-256 written in:

```
plugins/example/pack.sh
guesthouse-vm plugins install target/plugins/example
guesthouse-vm plugins enable MACHINE example --yes
```

A machine that runs already has its program at once, and its serial port and service from its next
start. `guesthouse-vm plugins logs MACHINE example` shows what the program printed.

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
