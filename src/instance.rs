//! Only one overlay is open at a time. Starting rofinq again closes it, or
//! switches it to other modes.

use std::fs::{File, TryLockError};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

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

/// Becomes the open overlay, or returns `None` after telling the one that is.
pub fn claim(modes: &[&str]) -> Result<Option<(Instance, UnixListener)>> {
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
        if send(&path, modes).is_ok() {
            return Ok(None);
        }
        if Instant::now() > deadline {
            bail!("another rofinq is running but does not answer");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn send(path: &PathBuf, modes: &[&str]) -> Result<()> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    writeln!(stream, "{}", modes.join(" "))?;
    stream.shutdown(std::net::Shutdown::Write)?;
    Ok(stream.read_exact(&mut [0])?)
}

/// The modes that a second rofinq asks for.
pub fn receive(mut stream: UnixStream) -> Option<Vec<&'static str>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_millis(200))).ok()?;
    let mut modes = String::new();
    (&stream).take(100).read_to_string(&mut modes).ok()?;
    stream.write_all(b"\n").ok()?;
    crate::modes::parse(&modes.split_whitespace().collect::<Vec<_>>()).ok()
}
