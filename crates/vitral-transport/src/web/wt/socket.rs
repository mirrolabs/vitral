// SPDX-License-Identifier: AGPL-3.0-only
//! Tuned UDP socket binding for WebTransport links: enlarges kernel send and
//! receive buffers to match QUIC's flow-control windows and applies best-effort
//! interactive priority and DSCP 34 (AF41, interactive video, RFC 8325) on Unix.
//!
//! On Windows the send buffer keeps the system's size. Windows grants the
//! whole 2 MiB asked for, where Linux caps it at `net.core.wmem_max`. The
//! send buffer is a queue below QUIC, first in, first out: a packet of the
//! audio lane, which QUIC sends before the link's stream
//! ([`super::lane::PRIORITY`]), waits there behind every packet of pictures
//! already queued.

use std::io;
use std::net::{SocketAddr, UdpSocket};

use socket2::{Domain, Protocol, Socket, Type};

/// DSCP 34 (AF41) shifted into the IPv4 TOS / IPv6 TCLASS byte, matching the
/// Wi-Fi video-queue policy on Windows (`vitral-windows/src/qos.rs`): in the
/// voice queue, a link's pictures can keep a device's own messages, which go
/// up in the best-effort queue, waiting.
#[cfg(unix)]
pub(crate) const DSCP_AF41_TOS: u32 = 34 << 2;

/// Target UDP kernel send/receive buffer size (2 MiB). Linux's default of
/// ~208 KiB is much smaller than QUIC's 1 MiB send and 4 MiB receive windows,
/// risking tail drops on keyframe bursts over Wi-Fi.
const UDP_BUFFER_BYTES: usize = 2 << 20;

/// The send buffer size asked for, or `None` to keep the system's.
///
/// Windows keeps its own: with 2 MiB, sound on the audio lane waited behind
/// pictures in the send buffer and came late at the receiver.
const fn send_buffer_bytes() -> Option<usize> {
    if cfg!(windows) {
        None
    } else {
        Some(UDP_BUFFER_BYTES)
    }
}

/// Highest unprivileged Linux `SO_PRIORITY` (`TC_PRIO_INTERACTIVE`), placing
/// packets ahead of bulk background transfers without requiring `CAP_NET_ADMIN`.
#[cfg(any(target_os = "linux", target_os = "android"))]
const INTERACTIVE_PRIORITY: u32 = 6;

/// Binds a UDP socket on `addr` with enlarged kernel buffers and best-effort
/// interactive QoS hints.
///
/// On Linux/Unix, socket-level `SO_SNDBUF`/`SO_RCVBUF` and `SO_PRIORITY` take
/// effect immediately for all QUIC packets without root privileges. Socket-level
/// `IP_TOS`/`IPV6_TCLASS` is also set best-effort (note that `quinn-udp`
/// currently writes ECN via per-packet `IP_TOS` cmsg on Unix, which overrides
/// socket-level DSCP until upstream supports preserving DSCP alongside ECN).
pub(super) fn bind(addr: SocketAddr) -> io::Result<UdpSocket> {
    let domain = match addr {
        SocketAddr::V4(_) => Domain::IPV4,
        SocketAddr::V6(_) => Domain::IPV6,
    };
    let socket = Socket::new(domain, Type::DGRAM, Some(Protocol::UDP))?;
    if let Some(bytes) = send_buffer_bytes() {
        let _ = socket.set_send_buffer_size(bytes);
    }
    let _ = socket.set_recv_buffer_size(UDP_BUFFER_BYTES);
    apply_qos(&socket, addr.is_ipv4());
    socket.bind(&addr.into())?;
    Ok(socket.into())
}

/// Applies best-effort DSCP 34 and interactive socket priority on Unix.
#[cfg(unix)]
fn apply_qos(socket: &Socket, is_ipv4: bool) {
    if is_ipv4 {
        let _ = socket.set_tos_v4(DSCP_AF41_TOS);
    } else {
        let _ = socket.set_tclass_v6(DSCP_AF41_TOS);
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let _ = socket.set_priority(INTERACTIVE_PRIORITY);
}

#[cfg(not(unix))]
fn apply_qos(_socket: &Socket, _is_ipv4: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_tuned_udp_socket_with_best_effort_qos() {
        let sock = bind(([127, 0, 0, 1], 0).into()).expect("bind IPv4 loopback");
        assert_ne!(sock.local_addr().unwrap().port(), 0);
        let s2 = socket2::SockRef::from(&sock);
        let plain = UdpSocket::bind("127.0.0.1:0").unwrap();
        let system = socket2::SockRef::from(&plain).send_buffer_size().unwrap();
        if cfg!(windows) {
            assert_eq!(
                s2.send_buffer_size().unwrap(),
                system,
                "Windows keeps the system's send buffer"
            );
        } else {
            assert!(
                s2.send_buffer_size().unwrap() >= system.max(64 << 10),
                "send buffer should remain usable"
            );
        }
        assert!(
            s2.recv_buffer_size().unwrap() >= 64 << 10,
            "recv buffer should remain usable"
        );
        #[cfg(unix)]
        assert_eq!(s2.tos_v4().unwrap(), DSCP_AF41_TOS);
        #[cfg(any(target_os = "linux", target_os = "android"))]
        assert_eq!(s2.priority().unwrap(), INTERACTIVE_PRIORITY);
    }

    #[test]
    fn only_windows_keeps_the_systems_send_buffer() {
        assert_eq!(
            send_buffer_bytes(),
            (!cfg!(windows)).then_some(UDP_BUFFER_BYTES)
        );
    }
}
