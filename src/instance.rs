//! Only one overlay is open at a time. Starting rofinq again closes it, and
//! opens a new one if that was asked to show something else.

use std::fs::{File, TryLockError};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

/// The answers of an open overlay. It closes in both cases.
const SAME: u8 = b's';
const OTHER: u8 = b'o';

/// Held while the overlay is open.
pub struct Instance {
    _lock: File,
}

fn socket_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("ROFINQ_SOCKET") {
        return Ok(path.into());
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    Ok(PathBuf::from(dir).join("rofinq.sock"))
}

/// Becomes the open overlay. Returns `None` if one that shows the same was open,
/// and is now closed.
pub fn claim(shows: &str) -> Result<Option<(Instance, UnixListener)>> {
    let path = socket_path()?;
    let lock_path = path.with_extension("lock");
    let lock = File::create(&lock_path).with_context(|| lock_path.display().to_string())?;
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match lock.try_lock() {
            Ok(()) => {
                let _ = std::fs::remove_file(&path);
                let listener =
                    UnixListener::bind(&path).with_context(|| path.display().to_string())?;
                return Ok(Some((Instance { _lock: lock }, listener)));
            }
            Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Error(e)) => return Err(e).context("locking"),
        }
        // This fails if the other one is just starting or just closing.
        if send(&path, shows).is_ok_and(|reply| reply == SAME) {
            return Ok(None);
        }
        if Instant::now() > deadline {
            bail!("another rofinq is running but does not answer");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn send(path: &PathBuf, shows: &str) -> Result<u8> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.write_all(shows.as_bytes())?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut reply = [0];
    stream.read_exact(&mut reply)?;
    Ok(reply[0])
}

/// Answers a second rofinq. After this, the overlay has to close.
pub fn answer(mut stream: UnixStream, shows: &str) -> Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    let mut wanted = String::new();
    (&stream).take(10_000).read_to_string(&mut wanted)?;
    Ok(stream.write_all(&[if wanted == shows { SAME } else { OTHER }])?)
}
