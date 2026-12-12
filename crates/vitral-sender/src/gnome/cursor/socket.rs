// SPDX-License-Identifier: AGPL-3.0-only
//! The Unix datagram socket that receives the extension's cursor datagrams.
//!
//! The socket lives in `$XDG_RUNTIME_DIR/vitral/`, a directory of mode 0700,
//! and is itself of mode 0600: only processes of the same user can send to it.
//! Each datagram also carries its sender's credentials (`SCM_CREDENTIALS`), so
//! the listener takes only those GNOME Shell sends ([`trusted`]).

use std::env;
use std::fs;
use std::io::{self, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use rustix::net::{recvmsg, sockopt, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, UCred};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// The process and user that sent a datagram.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sender {
    pub(crate) pid: i32,
    pub(crate) uid: u32,
}

impl From<UCred> for Sender {
    fn from(cred: UCred) -> Self {
        Self {
            pid: cred.pid.as_raw_pid(),
            uid: cred.uid.as_raw(),
        }
    }
}

/// A socket bound for the extension's datagrams, its file removed when dropped.
pub struct Bound {
    socket: UnixDatagram,
    path: PathBuf,
    /// `WatchCursor` already succeeded for this socket.
    pub(super) subscribed: bool,
}

impl Bound {
    /// Binds a new socket in `$XDG_RUNTIME_DIR/vitral/` whose reads time out
    /// after `timeout`, once the sockets of programs that ended are removed.
    pub(super) fn new(timeout: Duration) -> io::Result<Self> {
        let runtime = env::var_os("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR is not set"))?;
        let dir = PathBuf::from(runtime).join("vitral");
        fs::create_dir_all(&dir)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        remove_stale(&dir, |pid| Path::new(&format!("/proc/{pid}")).exists());
        Self::in_dir(&dir, timeout)
    }

    /// Binds a new socket in `dir`, which only this user may enter.
    pub(super) fn in_dir(dir: &Path, timeout: Duration) -> io::Result<Self> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("cursor-{}-{id}.sock", std::process::id()));
        let _ = fs::remove_file(&path);
        let socket = UnixDatagram::bind(&path)?;
        let bound = Self {
            socket,
            path,
            subscribed: false,
        };
        fs::set_permissions(&bound.path, fs::Permissions::from_mode(0o600))?;
        sockopt::set_socket_passcred(&bound.socket, true)?;
        bound.socket.set_read_timeout(Some(timeout))?;
        Ok(bound)
    }

    /// The socket's path, as `WatchCursor` takes it.
    pub(super) fn path(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    /// Receives one datagram into `buf`, returning its length and who sent it.
    ///
    /// The sender is `None` only where the kernel attached no credentials.
    pub(super) fn recv(&self, buf: &mut [u8]) -> io::Result<(usize, Option<Sender>)> {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmCredentials(1))];
        let mut control = RecvAncillaryBuffer::new(&mut space);
        let message = recvmsg(
            &self.socket,
            &mut [IoSliceMut::new(buf)],
            &mut control,
            RecvFlags::empty(),
        )?;
        let sender = control.drain().find_map(|m| match m {
            RecvAncillaryMessage::ScmCredentials(cred) => Some(Sender::from(cred)),
            _ => None,
        });
        Ok((message.bytes.min(buf.len()), sender))
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// True when a datagram from `sender` may move the cursor.
///
/// It must come from this user (`uid`), and from GNOME Shell's process
/// (`shell`, the owner of the extension's bus name) where that is known.
pub(crate) fn trusted(sender: Option<Sender>, uid: u32, shell: Option<i32>) -> bool {
    sender.is_some_and(|s| s.uid == uid && shell.is_none_or(|pid| pid == s.pid))
}

/// The user this program runs as.
pub(crate) fn own_uid() -> u32 {
    rustix::process::getuid().as_raw()
}

/// Removes from `dir` the cursor sockets of processes for which `alive` is
/// false: the files of a program that ended without removing them.
pub(crate) fn remove_stale(dir: &Path, alive: impl Fn(u32) -> bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let owner = name.to_str().and_then(socket_owner);
        if owner.is_some_and(|pid| !alive(pid)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The process ID in a cursor socket's file name, `cursor-<pid>-<id>.sock`.
pub(crate) fn socket_owner(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("cursor-")?.strip_suffix(".sock")?;
    let (pid, id) = rest.split_once('-')?;
    id.parse::<u64>().ok()?;
    pid.parse().ok()
}
