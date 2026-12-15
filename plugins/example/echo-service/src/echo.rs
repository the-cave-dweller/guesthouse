//! The echo, with nothing of Windows in it, so its tests run on any PC.
//!
//! A plugin's serial port in the guest is named by Guesthouse's prefix, the plugin's id and the port's
//! name in the manifest. A Windows program opens it as a file, `\\.\Global\` and the name, which only
//! SYSTEM and administrators may do. It is there from the machine's start, whether or not anything on
//! this PC has its other end, and a read waits for something to come. When it can't be opened, or the
//! other end goes, the service opens it again after a moment.

use std::io::{self, ErrorKind, Read, Write};
use std::time::Duration;

/// The plugin's serial port, as a Windows program opens it.
pub const PORT: &str = r"\\.\Global\com.ruxn.guesthouse.plugin.example.echo";
/// How long the service waits before it opens the port again.
pub const AGAIN: Duration = Duration::from_secs(1);
const CHUNK: usize = 4096;

/// Sends back everything that comes, as it comes, until the other end has gone. How many bytes it sent.
pub fn echo(port: &mut (impl Read + Write)) -> io::Result<u64> {
    let mut buffer = [0; CHUNK];
    let mut sent = 0;
    loop {
        let read = match port.read(&mut buffer) {
            Ok(0) => return Ok(sent),
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        port.write_all(&buffer[..read])?;
        port.flush()?;
        sent += read as u64;
    }
}

/// Opens the port with `open` and echoes, over and over. Each time the port can't be opened or its echo
/// ends, `again` hears why, waits, and says whether to go on.
pub fn serve<P: Read + Write>(
    mut open: impl FnMut() -> io::Result<P>,
    mut again: impl FnMut(io::Result<u64>) -> bool,
) {
    loop {
        let ended = open().and_then(|mut port| echo(&mut port));
        if !again(ended) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A port whose other end sent `input`, and which keeps what is written to it.
    struct Port {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
        fail_after: Option<usize>,
    }

    impl Port {
        fn new(input: &[u8]) -> Self {
            Self { input: Cursor::new(input.to_vec()), output: Vec::new(), fail_after: None }
        }
    }

    impl Read for Port {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.fail_after.is_some_and(|most| self.output.len() >= most) {
                return Err(ErrorKind::BrokenPipe.into());
            }
            self.input.read(buffer)
        }
    }

    impl Write for Port {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.output.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn everything_that_comes_goes_back_until_the_other_end_goes() {
        let sent: Vec<u8> = (0..3 * CHUNK + 7).map(|at| at as u8).collect();
        let mut port = Port::new(&sent);
        assert_eq!(echo(&mut port).unwrap(), sent.len() as u64);
        assert_eq!(port.output, sent);
    }

    #[test]
    fn a_port_that_fails_ends_the_echo_with_why() {
        let mut port = Port::new(&[b'x'; 2 * CHUNK]);
        port.fail_after = Some(CHUNK);
        assert_eq!(echo(&mut port).unwrap_err().kind(), ErrorKind::BrokenPipe);
        assert_eq!(port.output.len(), CHUNK, "what came before it went back");
    }

    #[test]
    fn the_port_is_opened_again_when_it_isnt_there_and_when_its_other_end_goes() {
        let mut opens = 0;
        let mut heard = Vec::new();
        serve(
            || {
                opens += 1;
                match opens {
                    1 => Err(io::Error::from(ErrorKind::NotFound)),
                    _ => Ok(Port::new(b"hello\n")),
                }
            },
            |ended| {
                heard.push(ended.map_err(|error| error.kind()));
                heard.len() < 3
            },
        );
        assert_eq!(opens, 3);
        assert_eq!(heard, [Err(ErrorKind::NotFound), Ok(6), Ok(6)]);
    }
}
