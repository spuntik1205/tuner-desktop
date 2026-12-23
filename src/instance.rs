//! Keeps Tuner to one running copy. The first copy listens on a local port; later ones
//! ask it to show its window and quit. Needed because Tuner can keep playing without a
//! window, where starting it again must not start a second player.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

static PRIMARY: Mutex<Option<Primary>> = Mutex::new(None);
static RELEASED: AtomicBool = AtomicBool::new(false);
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

struct Primary {
    listener: TcpListener,
    /// Proves that a request comes from the same user, who alone can read the file.
    token: String,
}

/// Returns false if another copy is running and has been asked to show itself.
pub fn acquire(cache_dir: &Path) -> bool {
    let file = cache_dir.join("instance");
    if ask_to_show(&file).is_some() {
        return false;
    }
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else {
        return true;
    };
    let token = format!("{:032x}", rand::random::<u128>());
    if let Ok(addr) = listener.local_addr() {
        let _ = crate::storage::write_atomic(&file, format!("{} {token}", addr.port()).as_bytes());
    }
    *FILE.lock().unwrap() = Some(file);
    *PRIMARY.lock().unwrap() = Some(Primary { listener, token });
    true
}

fn ask_to_show(file: &Path) -> Option<()> {
    let content = std::fs::read_to_string(file).ok()?;
    let (port, token) = content.trim().split_once(' ')?;
    let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port.parse().ok()?);
    let timeout = Duration::from_millis(500);
    let mut stream = TcpStream::connect_timeout(&addr.into(), timeout).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.write_all(format!("{token}\n").as_bytes()).ok()?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).ok()?;
    // Anything else is a different program that got the port of a crashed Tuner.
    (reply.trim() == reply_for(token)).then_some(())
}

fn reply_for(token: &str) -> String {
    token.chars().rev().collect()
}

/// Calls `on_show` whenever another copy is started.
pub fn listen(on_show: impl Fn() + Send + 'static) {
    let Some(primary) = PRIMARY.lock().unwrap().take() else {
        return;
    };
    std::thread::spawn(move || {
        for stream in primary.listener.incoming().flatten() {
            if RELEASED.load(Ordering::Relaxed) {
                return;
            }
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let Ok(mut writer) = stream.try_clone() else {
                continue;
            };
            let mut line = String::new();
            let read = BufReader::new(std::io::Read::take(stream, 256)).read_line(&mut line);
            if read.is_ok() && line.trim() == primary.token {
                let _ = writeln!(writer, "{}", reply_for(&primary.token));
                on_show();
            }
        }
    });
}

/// Lets the next copy start normally, for when Tuner restarts itself.
pub fn release() {
    RELEASED.store(true, Ordering::Relaxed);
    if let Some(file) = FILE.lock().unwrap().take() {
        let _ = std::fs::remove_file(file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_copy_wakes_the_first() {
        let dir = std::env::temp_dir().join(format!("tuner-instance-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Left behind by a crash: nothing listens there any more.
        std::fs::write(dir.join("instance"), "1 stale").unwrap();
        assert!(acquire(&dir));
        let (tx, rx) = std::sync::mpsc::channel();
        listen(move || tx.send(()).unwrap());
        assert!(!acquire(&dir));
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        release();
        assert!(acquire(&dir));
        let _ = std::fs::remove_dir_all(dir);
    }
}
