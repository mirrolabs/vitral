// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use socket::Sender;

fn packet(x: f64, y: f64, visible: bool, shape_seq: u16) -> [u8; PACKET_LEN] {
    let mut out = [0u8; PACKET_LEN];
    let flags = u32::from(visible) | (u32::from(shape_seq) << 16);
    out[0..8].copy_from_slice(&x.to_le_bytes());
    out[8..16].copy_from_slice(&y.to_le_bytes());
    out[16..20].copy_from_slice(&flags.to_le_bytes());
    out
}

#[test]
fn decodes_valid_packets_and_rejects_short_or_non_finite() {
    assert_eq!(
        decode_packet(&packet(1920.5, 540.25, true, 7)),
        Some((1920.5, 540.25, true, 7))
    );
    assert_eq!(
        decode_packet(&packet(10.0, 20.0, false, 0)),
        Some((10.0, 20.0, false, 0))
    );
    assert_eq!(decode_packet(&[0u8; 19]), None);
    assert_eq!(decode_packet(&packet(f64::NAN, 10.0, true, 1)), None);
    assert_eq!(decode_packet(&packet(10.0, f64::INFINITY, true, 1)), None);
}

#[test]
fn converts_and_scales_rgba_cursor_sprites_for_hidpi_monitors() {
    // 2x2 RGBA with 4 bytes of row padding (stride = 12).
    let rgba = [
        0x10, 0x20, 0x30, 0xff, 0x40, 0x50, 0x60, 0x80, 0, 0, 0, 0, // row 0
        0x70, 0x80, 0x90, 0x00, 0xaa, 0xbb, 0xcc, 0xff, 0, 0, 0, 0, // row 1
    ];
    let base = rgba_to_cursor_image(2, 2, -3, 9, 1, 12, &rgba).expect("valid sprite");
    assert_eq!(
        (base.width, base.height, base.hot_x, base.hot_y),
        (2, 2, 0, 1)
    );
    assert_eq!(
        base.pixels,
        [0xff10_2030, 0x8040_5060, 0x0070_8090, 0xffaa_bbcc]
    );
    // 2x sprite on 100% monitor -> density 2, same bitmap size.
    let fine = scale_cursor_image(base.clone(), 0.5, 1.0);
    assert_eq!((fine.width, fine.height, fine.density), (2, 2, 2));
    // 2x sprite on 200% monitor -> density 1, native size.
    let hidpi = scale_cursor_image(base.clone(), 0.5, 2.0);
    assert_eq!((hidpi.width, hidpi.height, hidpi.density), (2, 2, 1));
    // 1x client sprite (e.g. Chrome) on 200% monitor -> upscaled 2x to match desktop.
    let up = scale_cursor_image(base, 1.0, 2.0);
    assert_eq!((up.width, up.height, up.density), (4, 4, 1));
    assert!(rgba_to_cursor_image(0, 2, 0, 0, 1, 0, &rgba).is_none());
    assert!(rgba_to_cursor_image(257, 1, 0, 0, 1, 1028, &[]).is_none());
    assert!(rgba_to_cursor_image(2, 2, 0, 0, 1, 12, &rgba[..16]).is_none());
}

#[test]
fn maps_global_pointer_across_virtual_and_scaled_monitors() {
    // Extended unscaled virtual monitor Meta-0 right of 1920x1080 eDP-1.
    let meta0 = Placed {
        x: 1920,
        y: 0,
        width: 2340,
        height: 1080,
    };
    assert_eq!(
        map_to_monitor(1920.0, 0.0, true, meta0, (2340, 1080)),
        (0, 0, true)
    );
    assert_eq!(
        map_to_monitor(2767.4, 198.2, true, meta0, (2340, 1080)),
        (847, 198, true)
    );
    // Cursor still on eDP-1 is hidden on Meta-0.
    assert_eq!(
        map_to_monitor(500.0, 300.0, true, meta0, (2340, 1080)),
        (-1420, 300, false)
    );
    // System hid pointer (e.g. touch input): hidden even inside monitor.
    assert_eq!(
        map_to_monitor(2100.0, 300.0, false, meta0, (2340, 1080)),
        (180, 300, false)
    );

    // 150% scaled monitor (1280x720 logical -> 1920x1080 physical pixels).
    let scaled = Placed {
        x: 1920,
        y: 0,
        width: 1280,
        height: 720,
    };
    assert_eq!(
        map_to_monitor(2020.0, 100.0, true, scaled, (1920, 1080)),
        (150, 150, true)
    );
}

#[test]
fn watch_calls_again_after_silence_and_while_the_extension_is_gone() {
    let t0 = Instant::now();
    let mut watch = Watch::default();
    assert!(watch.due(t0), "the first call is due at once");
    assert!(
        watch.called(true, t0),
        "a successful call starts a subscription"
    );
    assert!(!watch.live(t0), "nothing heard yet");
    watch.heard(t0 + Duration::from_millis(10));
    assert!(watch.live(t0 + Duration::from_secs(1)));
    // A moving pointer keeps the subscription quiet.
    watch.heard(t0 + Duration::from_secs(2));
    assert!(!watch.due(t0 + Duration::from_secs(4)));
    // An idle pointer: the heartbeat call is due after REWATCH of silence.
    let idle = t0 + Duration::from_secs(2) + watch::REWATCH;
    assert!(watch.due(idle));
    assert!(!watch.called(true, idle), "still subscribed: no new start");
    assert!(!watch.due(idle + Duration::from_secs(1)));
    // The screen locks: GNOME Shell disables the extension, which neither
    // answers nor sends. The positions turn stale, and the call fails.
    let locked = t0 + Duration::from_secs(2) + watch::STALE;
    assert!(!watch.live(locked), "the extension's positions are stale");
    assert!(watch.due(locked));
    assert!(!watch.called(false, locked));
    assert!(!watch.subscribed() && !watch.live(locked));
    // Unsubscribed, it calls every REWATCH, and starts again once the
    // extension answers after the unlock.
    assert!(!watch.due(locked + Duration::from_secs(1)));
    let unlocked = locked + watch::REWATCH;
    assert!(watch.due(unlocked));
    assert!(watch.called(true, unlocked), "a new subscription starts");
    watch.heard(unlocked);
    assert!(watch.live(unlocked));
}

#[test]
fn only_gnome_shell_of_this_user_moves_the_cursor() {
    let shell = Sender {
        pid: 1200,
        uid: 1000,
    };
    assert!(socket::trusted(Some(shell), 1000, Some(1200)));
    // Another process of the same user, while GNOME Shell's is known.
    let other = Sender {
        pid: 4321,
        uid: 1000,
    };
    assert!(!socket::trusted(Some(other), 1000, Some(1200)));
    // Another user, whatever its process.
    let stranger = Sender {
        pid: 1200,
        uid: 1001,
    };
    assert!(!socket::trusted(Some(stranger), 1000, Some(1200)));
    // GNOME Shell's process not known yet: the user alone decides.
    assert!(socket::trusted(Some(other), 1000, None));
    // No credentials: refused.
    assert!(!socket::trusted(None, 1000, None));
}

#[test]
fn receives_datagrams_with_their_senders_credentials() {
    let dir = std::env::temp_dir().join(format!("vitral-cursor-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bound = Bound::in_dir(&dir, Duration::from_secs(5)).unwrap();
    let path = bound.path();
    let client = std::os::unix::net::UnixDatagram::unbound().unwrap();
    client.send_to(&packet(1.0, 2.0, true, 3), &path).unwrap();
    let mut buf = [0u8; 64];
    let (n, sender) = bound.recv(&mut buf).unwrap();
    assert_eq!(decode_packet(&buf[..n]), Some((1.0, 2.0, true, 3)));
    let own = Sender {
        pid: std::process::id() as i32,
        uid: socket::own_uid(),
    };
    assert_eq!(sender, Some(own));
    drop(bound);
    assert!(!std::path::Path::new(&path).exists(), "removed on drop");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn removes_only_the_sockets_of_programs_that_ended() {
    assert_eq!(socket::socket_owner("cursor-4242-7.sock"), Some(4242));
    assert_eq!(socket::socket_owner("cursor-4242.sock"), None);
    assert_eq!(socket::socket_owner("cursor-x-1.sock"), None);
    assert_eq!(socket::socket_owner("callers"), None);
    let dir = std::env::temp_dir().join(format!("vitral-stale-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "cursor-10-1.sock",
        "cursor-20-1.sock",
        "cursor-10-x.sock",
        "other",
    ] {
        std::fs::write(dir.join(name), b"").unwrap();
    }
    socket::remove_stale(&dir, |pid| pid == 20);
    let mut left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["cursor-10-x.sock", "cursor-20-1.sock", "other"]);
    std::fs::remove_dir_all(&dir).unwrap();
}
