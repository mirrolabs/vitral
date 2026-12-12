// SPDX-License-Identifier: AGPL-3.0-only
//! Direct cursor datagram dispatch from [`super::Latest::point`], bypassing the
//! frame-encoding loop so pointer moves keep full capture rate even while a
//! video frame is being encoded.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use vitral_proto::Message;

use super::Latest;
use crate::split::Part;
use crate::LinkWriter;

/// One receiver's direct cursor datagram sink, registered on [`Latest`] while
/// it is connected and using `caps::CURSOR_DATAGRAMS`.
pub(crate) struct FastCursor {
    id: u64,
    output: u16,
    writer: LinkWriter,
    part: Part,
    held: AtomicBool,
    active: AtomicBool,
    sent: AtomicU32,
    bytes: AtomicUsize,
    /// The positions of this sink, locked across each datagram so that a
    /// position held back is never sent after a newer one.
    places: Mutex<Places>,
}

/// The last position a [`FastCursor`] sent, and the newest one it held back.
#[derive(Default)]
struct Places {
    sent: Option<(i32, i32, bool)>,
    held: Option<(i32, i32, bool)>,
}

impl FastCursor {
    pub(super) fn new(
        id: u64,
        output: u16,
        writer: LinkWriter,
        part: Part,
        initial: Option<(i32, i32, bool)>,
    ) -> Self {
        Self {
            id,
            output,
            writer,
            part,
            held: AtomicBool::new(false),
            active: AtomicBool::new(true),
            sent: AtomicU32::new(0),
            bytes: AtomicUsize::new(0),
            places: Mutex::new(Places {
                sent: initial,
                held: None,
            }),
        }
    }

    pub(super) fn id(&self) -> u64 {
        self.id
    }

    /// True while the datagram lane is still active and accepting moves.
    pub(crate) fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    /// Pauses datagrams while the receiver has not acknowledged frames.
    ///
    /// On release, the newest position held back is sent once: the serving
    /// loop sends no positions while this sink is active, so the receiver
    /// would otherwise keep the position from before the hold.
    pub(crate) fn set_held(&self, held: bool) {
        let Ok(mut places) = self.places.lock() else {
            return;
        };
        let was = self.held.swap(held, Ordering::AcqRel);
        if was && !held {
            if let Some(next) = places.held.take() {
                self.transmit(&mut places, next);
            }
        }
    }

    /// Sends `(x, y, visible)` directly over the cursor datagram lane when it
    /// differs from the last position sent on this sink. Returns `true` if the
    /// sink remains active (whether or not a datagram was needed).
    ///
    /// While the sink is held, the position is kept to be sent on release.
    pub(super) fn send(&self, x: i32, y: i32, visible: bool) -> bool {
        if !self.active.load(Ordering::Acquire) {
            return false;
        }
        let Ok(mut places) = self.places.lock() else {
            return false;
        };
        let next = (x, y, visible);
        if self.held.load(Ordering::Acquire) {
            places.held = Some(next);
            return true;
        }
        self.transmit(&mut places, next)
    }

    /// Sends `next` unless it is the last position sent. Returns `true` if the
    /// sink remains active.
    fn transmit(&self, places: &mut Places, next: (i32, i32, bool)) -> bool {
        if places.sent == Some(next) {
            return true;
        }
        places.sent = Some(next);
        let (x, y, visible) = next;
        let msg = Message::CursorMove {
            output: self.output,
            x,
            y,
            visible,
        };
        if !self.part.passes(&msg) {
            return true;
        }
        match self.writer.send_cursor_datagram(&msg) {
            Some(bytes) => {
                self.sent.fetch_add(1, Ordering::Relaxed);
                self.bytes.fetch_add(bytes, Ordering::Relaxed);
                true
            }
            None => {
                self.active.store(false, Ordering::Release);
                false
            }
        }
    }

    /// Takes the datagrams and bytes sent since the last call, for `--stats`.
    pub(crate) fn take_stats(&self) -> (u32, usize) {
        (
            self.sent.swap(0, Ordering::Relaxed),
            self.bytes.swap(0, Ordering::Relaxed),
        )
    }
}

impl Latest {
    /// Registers a direct WebTransport cursor datagram sink for one connected
    /// receiver so [`Latest::point`] sends pointer moves without waiting on
    /// frame encoding.
    pub(crate) fn attach_fast_cursor(
        self: &Arc<Self>,
        output: u16,
        writer: LinkWriter,
        part: Part,
        initial: Option<(i32, i32, bool)>,
    ) -> FastCursorGuard {
        let id = self.next_fast_cursor.fetch_add(1, Ordering::Relaxed) + 1;
        let sink = Arc::new(FastCursor::new(id, output, writer, part, initial));
        if let Ok(mut list) = self.fast_cursors.lock() {
            list.push(Arc::clone(&sink));
        }
        FastCursorGuard::new(sink, self)
    }

    pub(super) fn detach_fast_cursor(&self, id: u64) {
        if let Ok(mut list) = self.fast_cursors.lock() {
            list.retain(|s| s.id() != id);
        }
    }

    /// Updates the cursor's picture without disturbing its latest coordinates
    /// (used when a fast coordinate source runs alongside PipeWire metadata).
    pub fn set_cursor_image(&self, image: super::CursorImage) {
        let Ok(mut slot) = self.slot.lock() else {
            return;
        };
        slot.cursor_image = Some(image);
        self.ready.notify_one();
    }

    /// Dispatches `(x, y, visible)` over every active direct datagram sink and
    /// returns how many sinks remain active.
    pub(super) fn dispatch_fast_cursor(&self, x: i32, y: i32, visible: bool) -> usize {
        let sinks: Vec<Arc<FastCursor>> = self
            .fast_cursors
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default();
        sinks.iter().filter(|s| s.send(x, y, visible)).count()
    }
}

/// Removes a [`FastCursor`] from [`Latest`] when the receiver leaves.
pub(crate) struct FastCursorGuard {
    sink: Arc<FastCursor>,
    latest: Weak<Latest>,
}

impl FastCursorGuard {
    pub(super) fn new(sink: Arc<FastCursor>, latest: &Arc<Latest>) -> Self {
        Self {
            sink,
            latest: Arc::downgrade(latest),
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.sink.is_active()
    }

    pub(crate) fn set_held(&self, held: bool) {
        self.sink.set_held(held);
    }

    pub(crate) fn take_stats(&self) -> (u32, usize) {
        self.sink.take_stats()
    }
}

impl Drop for FastCursorGuard {
    fn drop(&mut self) {
        if let Some(latest) = self.latest.upgrade() {
            latest.detach_fast_cursor(self.sink.id());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::thread;

    use vitral_proto::caps;
    use vitral_transport::cursor_lane::{CursorDatagramLink, CursorOpener};
    use vitral_transport::identity::{Identity, TrustStore};
    use vitral_transport::secure::{self, Side, TerminalPairing};
    use vitral_transport::MessageReader;

    use super::*;
    use crate::screen::Pointer;

    struct CaptureDatagrams {
        sent: Arc<Mutex<Vec<Vec<u8>>>>,
        fail: Arc<AtomicBool>,
    }

    impl CursorDatagramLink for CaptureDatagrams {
        fn send_datagram(&self, record: &[u8]) -> io::Result<()> {
            if self.fail.load(Ordering::Relaxed) {
                return Err(io::Error::other("datagram link closed"));
            }
            self.sent.lock().unwrap().push(record.to_vec());
            Ok(())
        }
    }

    struct DatagramRig {
        writer: LinkWriter,
        sent: Arc<Mutex<Vec<Vec<u8>>>>,
        fail: Arc<AtomicBool>,
        key: [u8; 32],
    }

    fn writer_with_datagrams() -> DatagramRig {
        const CODE: &str = "314159";
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let peer = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let id = Identity::generate().unwrap();
            let mut trust = TrustStore::in_memory();
            let mut pair = TerminalPairing {
                preset: Some(CODE.into()),
            };
            let mut link =
                secure::establish(stream, Side::Receiver, &id, &mut trust, &mut pair, "peer")
                    .unwrap();
            match link.reader.recv().unwrap() {
                Some(Message::CursorLane { key }) => key,
                other => panic!("expected CursorLane, got {other:?}"),
            }
        });
        let stream = TcpStream::connect(addr).unwrap();
        let id = Identity::generate().unwrap();
        let mut trust = TrustStore::in_memory();
        let mut pair = TerminalPairing {
            preset: Some(CODE.into()),
        };
        let link =
            secure::establish(stream, Side::Sender, &id, &mut trust, &mut pair, "sender").unwrap();
        let sent = Arc::new(Mutex::new(Vec::new()));
        let fail = Arc::new(AtomicBool::new(false));
        let writer = LinkWriter::new(link.writer);
        let dgram = Box::new(CaptureDatagrams {
            sent: Arc::clone(&sent),
            fail: Arc::clone(&fail),
        });
        writer
            .use_cursor_lane("test", Some(dgram), caps::CURSOR_DATAGRAMS)
            .unwrap();
        let key = peer.join().unwrap();
        DatagramRig {
            writer,
            sent,
            fail,
            key,
        }
    }

    #[test]
    fn point_dispatches_datagrams_immediately_dedups_and_falls_back_on_error() {
        let latest = Arc::new(Latest::default());
        latest.set_showing(1);
        let DatagramRig {
            writer,
            sent,
            fail,
            key,
        } = writer_with_datagrams();
        let guard = latest.attach_fast_cursor(0, writer, Part::default(), None);
        let point = |x, y| {
            latest.point(Pointer {
                x,
                y,
                visible: true,
                image: None,
                caret: None,
            })
        };
        let moved = |x, y| {
            Some(Message::CursorMove {
                output: 0,
                x,
                y,
                visible: true,
            })
        };

        point(100, 200);
        // Identical position is deduplicated.
        point(100, 200);
        // Held receiver suppresses datagrams; the newest held position is
        // sent once on release.
        guard.set_held(true);
        point(120, 210);
        point(130, 215);
        guard.set_held(false);
        // A release with nothing held back sends nothing.
        guard.set_held(true);
        guard.set_held(false);
        point(140, 220);

        let (moves, bytes) = guard.take_stats();
        assert_eq!(moves, 3);
        assert_eq!(bytes, 3 * vitral_transport::cursor_lane::RECORD_LEN);

        let mut opener = CursorOpener::default();
        opener.install(&key);
        let packets = sent.lock().unwrap();
        let opened: Vec<_> = packets.iter().map(|p| opener.open(p)).collect();
        assert_eq!(opened, [moved(100, 200), moved(130, 215), moved(140, 220)]);
        drop(packets);

        // Datagram error marks the fast sink inactive so serve.rs falls back.
        fail.store(true, Ordering::Relaxed);
        point(150, 230);
        assert!(!guard.is_active());
    }
}
