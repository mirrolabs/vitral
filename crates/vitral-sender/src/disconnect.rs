// SPDX-License-Identifier: AGPL-3.0-only
//! Telling a link that a receiver ended from a fault: a phone that sleeps,
//! a page that reloads or a tab that closes cuts its connection, and the
//! system reports it as an error ("connection reset", os error 10054 on
//! Windows). That is a device leaving, not a problem to show.

use std::error::Error;
use std::io::{self, ErrorKind};

/// True if `e`, or an error it comes from, is the connection cut by the
/// other side.
pub fn link_cut(e: &(dyn Error + 'static)) -> bool {
    let mut next: Option<&(dyn Error + 'static)> = Some(e);
    while let Some(err) = next {
        if let Some(io) = err.downcast_ref::<io::Error>() {
            if matches!(
                io.kind(),
                ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::BrokenPipe
                    | ErrorKind::UnexpectedEof
                    | ErrorKind::NotConnected
                    | ErrorKind::TimedOut
            ) {
                return true;
            }
        }
        next = err.source();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_connection_is_a_device_leaving() {
        let cut: Box<dyn Error + Send + Sync> = io::Error::from(ErrorKind::ConnectionReset).into();
        assert!(link_cut(&*cut));
        // A browser that stopped answering, after the link's idle time.
        assert!(link_cut(&io::Error::from(ErrorKind::TimedOut)));
        // As Windows says it.
        #[cfg(windows)]
        assert!(link_cut(&io::Error::from_raw_os_error(10054)));
        let other: Box<dyn Error + Send + Sync> = "the screen could not be read".into();
        assert!(!link_cut(&*other));
        let refused = io::Error::from(ErrorKind::PermissionDenied);
        assert!(!link_cut(&refused));
    }
}
