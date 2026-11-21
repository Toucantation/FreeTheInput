//! One FreeTheInput at a time. Two copies would fight over the devices, so
//! starting it again just shows the window of the one already running
//! (also how to get the window back on a desktop without a tray).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

/// A fixed local port only this machine can reach.
const PORT: u16 = 47_613;
const HELLO: &[u8] = b"freetheinput:show\n";
const REPLY: &[u8] = b"freetheinput:ok\n";

/// What to do when another copy asks to be shown.
static ON_SHOW: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

pub fn on_show(f: impl Fn() + Send + Sync + 'static) {
    let _ = ON_SHOW.set(Box::new(f));
}

/// Becomes the running copy, or, if one is already running, asks it to show
/// its window and returns false (this copy should then quit).
pub fn claim() -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], PORT));
    match TcpListener::bind(addr) {
        Ok(listener) => {
            let _ = thread::Builder::new()
                .name("single-instance".into())
                .spawn(move || serve(listener));
            true
        }
        // Something has the port: if it's FreeTheInput, it answers.
        Err(_) => !ask_to_show(addr),
    }
}

fn ask_to_show(addr: SocketAddr) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_millis(1000)));
    if s.write_all(HELLO).is_err() {
        return false;
    }
    let mut buf = [0u8; 32];
    let n = s.read(&mut buf).unwrap_or(0);
    &buf[..n] == REPLY
}

fn serve(listener: TcpListener) {
    for stream in listener.incoming().flatten() {
        let mut stream = stream;
        let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
        let mut buf = [0u8; 32];
        let n = stream.read(&mut buf).unwrap_or(0);
        if &buf[..n] == HELLO {
            let _ = stream.write_all(REPLY);
            if let Some(f) = ON_SHOW.get() {
                f();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_reaches_the_first() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || serve(listener));
        assert!(ask_to_show(addr));
        // Nothing listening: not FreeTheInput.
        let free = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        assert!(!ask_to_show(free));
    }
}
