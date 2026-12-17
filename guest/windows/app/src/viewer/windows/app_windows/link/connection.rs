//! Host authentication, line framing and connection lifetime.

use super::super::form::begin_invoke;
use super::super::state::*;
use crate::viewer::{proof, proof_holds};
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub fn listen(shared: &Arc<Shared>) {
    // With the port taken or the listener gone there is nothing to serve, and the helper that is not listening ends so it can be started again.
    let Ok(listener) = TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], PORT))) else {
        std::process::exit(1)
    };
    loop {
        let Ok((client, from)) = listener.accept() else { std::process::exit(1) };
        let shared = shared.clone();
        std::thread::spawn(move || serve(&shared, client, from));
    }
}

/// Lines from a connection, read as the C# read them a byte at a time: a line of at most `limit` bytes
/// before its end, and within a deadline for the whole line when there is one.
pub struct Lines {
    stream: TcpStream,
    pending: Vec<u8>,
}

impl Lines {
    pub fn new(stream: TcpStream) -> Lines {
        Lines { stream, pending: Vec::new() }
    }

    /// One line, None when the other end closed, the line is too long, or it is not whole within the deadline.
    pub fn read_line(&mut self, limit: usize, within: Option<Duration>) -> Option<String> {
        let until = within.map(|within| Instant::now() + within);
        let mut looked = 0;
        loop {
            if let Some(end) =
                self.pending[looked..].iter().position(|&byte| byte == b'\n').map(|at| at + looked)
            {
                if end > limit {
                    return None;
                }
                let line: Vec<u8> = self.pending.drain(..=end).collect();
                let text = String::from_utf8_lossy(&line[..end]).into_owned();
                return Some(text.trim_end_matches('\r').to_owned());
            }
            looked = self.pending.len();
            if self.pending.len() > limit {
                return None;
            }
            let timeout = match until {
                Some(until) => {
                    Some(until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero())?)
                }
                None => None,
            };
            self.stream.set_read_timeout(timeout).ok()?;
            let mut buffer = [0u8; 4096];
            match self.stream.read(&mut buffer) {
                Ok(0) => return None,
                Ok(read) => self.pending.extend_from_slice(&buffer[..read]),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return None,
            }
        }
    }

    /// Whether more has come, or the connection ended, within the wait (Socket.Poll for reading), and
    /// whether anything is there to read (Available).
    fn poll(&mut self, wait: Duration) -> (bool, bool) {
        if !self.pending.is_empty() {
            return (true, true);
        }
        if self.stream.set_read_timeout(Some(wait)).is_err() {
            return (true, false);
        }
        let mut one = [0u8; 1];
        let seen = match self.stream.peek(&mut one) {
            Ok(0) => (true, false),
            Ok(_) => (true, true),
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                (false, false)
            }
            Err(_) => (true, false),
        };
        let _ = self.stream.set_read_timeout(None);
        seen
    }
}

/// The helper's end of a connection it took, as helper-proof.cs answered: what the caller said after
/// its proof, once each end has shown the other it has the key; None otherwise.
pub fn answer_caller(
    stream: &mut TcpStream,
    lines: &mut Lines,
    key: &str,
    mine: &str,
) -> Option<Vec<String>> {
    stream.write_all(format!("{mine}\n").as_bytes()).ok()?;
    let line = lines.read_line(PROOF_MAX_BYTES, Some(Duration::from_millis(PROOF_WAIT_MS)))?;
    let words: Vec<&str> = line.split(' ').collect();
    if words.len() < 2
        || words[0].encode_utf16().count() != 32
        || !proof_holds(key, &format!("caller {mine} {}", words[0]), words[1])
    {
        return None;
    }
    stream.write_all(format!("{}\n", proof(key, &format!("helper {} {mine}", words[0]))).as_bytes()).ok()?;
    Some(words[2..].iter().map(|word| (*word).to_owned()).collect())
}

fn serve(shared: &Arc<Shared>, client: TcpStream, from: SocketAddr) {
    let mut link: Option<Arc<Link>> = None;
    let (mut counted, mut waiting) = (false, false);
    serve_inner(shared, &client, from, &mut link, &mut counted, &mut waiting);
    if waiting {
        shared.unauthenticated.fetch_sub(1, Ordering::SeqCst);
    }
    if let Some(link) = link {
        {
            let mut links = shared.links();
            if links.current.as_ref().is_some_and(|current| Arc::ptr_eq(current, &link)) {
                links.current = None;
            }
            if counted {
                links.side_links -= 1;
            }
        }
        link.close();
    }
    let _ = client.shutdown(std::net::Shutdown::Both);
}

fn serve_inner(
    shared: &Arc<Shared>,
    client: &TcpStream,
    from: SocketAddr,
    link: &mut Option<Arc<Link>>,
    counted: &mut bool,
    waiting: &mut bool,
) -> Option<()> {
    if from.ip() != IpAddr::V4(HOST_ADDRESS) {
        return None;
    }
    if shared.unauthenticated.fetch_add(1, Ordering::SeqCst) + 1 > UNAUTHENTICATED_MAX {
        shared.unauthenticated.fetch_sub(1, Ordering::SeqCst);
        return None;
    }
    *waiting = true;
    let _ = client.set_nodelay(true);
    client.set_write_timeout(Some(Duration::from_millis(WRITE_TIMEOUT_MS))).ok()?;
    let mut writer = client.try_clone().ok()?;
    let mut lines = Lines::new(client.try_clone().ok()?);
    let mine = crate::viewer::windows::nonce()?;
    let more = answer_caller(&mut writer, &mut lines, &shared.key, &mine)?;
    // "side" after the caller's proof: a command's connection, which does not take the viewer's.
    let side = more.len() == 1 && more[0] == "side";
    if more.len() > 1 || (more.len() == 1 && !side) {
        return None;
    }
    *waiting = false;
    shared.unauthenticated.fetch_sub(1, Ordering::SeqCst);
    let mine = Arc::new(Link::new(Output::Tcp(client.try_clone().ok()?), side));
    *link = Some(mine.clone());
    if side {
        let mut links = shared.links();
        if links.side_links >= SIDE_LINKS_MAX {
            return None;
        }
        links.side_links += 1;
        *counted = true;
    } else {
        // A connection the host gave up on can still come through: QEMU goes on knocking for a helper that was not
        // listening yet and brings the token along once one is (measured: 18 s after a viewer's start, its link was
        // taken by such a connection, which was over at once, and the viewer had to connect again). The host closed
        // it long before, so it is at its end as soon as its token is read, and takes nobody's place.
        let (readable, available) = lines.poll(Duration::from_millis(GHOST_WAIT_MS));
        if readable && !available {
            return None;
        }
        let old = shared.links().current.replace(mine.clone());
        // what the last host could do is not what this one can: it says so again
        shared.host_maximizes.store(false, Ordering::SeqCst);
        if let Some(old) = old {
            old.close();
        }
    }
    let writing = mine.clone();
    std::thread::spawn(move || writing.write_loop());
    let greeted = mine.clone();
    begin_invoke(shared, Box::new(move |helper: &mut Helper| helper.greet(&greeted)));
    while let Some(line) = lines.read_line(LINE_MAX_BYTES, None) {
        let asked = mine.clone();
        begin_invoke(shared, Box::new(move |helper: &mut Helper| helper.on_request(&asked, &line)));
    }
    None
}
