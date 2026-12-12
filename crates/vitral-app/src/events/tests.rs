// SPDX-License-Identifier: AGPL-3.0-only
use super::*;

#[test]
fn the_sender_s_lines_become_events() {
    let url = "https://vitral.sh/receiver/#v=0&a=192.168.1.10:7421&h=abc";
    assert_eq!(
        parse(&format!(
            "vitral-display: on the receiving device, scan this code or open {url}"
        )),
        ProgramEvent::Page(url.into())
    );
    assert_eq!(
        parse("vitral-display: without the website, open http://192.168.1.10:7421 (no video in the browser)"),
        ProgramEvent::LocalPage("http://192.168.1.10:7421".into())
    );
    assert_eq!(
        parse("Pairing code shown on the receiver: "),
        ProgramEvent::AskCode
    );
    assert!(matches!(
        parse("vitral-windows: device 03d8 asks to extend the desktop"),
        ProgramEvent::Asked(id, _) if id == "03d8"
    ));
    assert_eq!(
        parse("vitral-display: paired with iPad · Safari (1b87-109f-cfbd-0752)"),
        ProgramEvent::Paired("iPad · Safari".into())
    );
    assert_eq!(
        parse("vitral-display: Windows · Chrome (1b87-109f) connected through a web browser through 0.0.0.0:7421, features: lz4"),
        ProgramEvent::Connected(arrival("Windows · Chrome", Some("1b87-109f"), false, false))
    );
    // A device on a USB cable, whose link takes the sound.
    assert_eq!(
        parse("vitral-windows: Android · Chrome (03d8-074a) connected through a web browser through 0.0.0.0:7421 over USB, features: lz4, opus, audio-lane"),
        ProgramEvent::Connected(arrival("Android · Chrome", Some("03d8-074a"), true, true))
    );
    assert_eq!(
        parse("vitral-display: 41 frames/s, 10 cursor moves/s, 2.65 Mbit/s, processing p50 15.9 ms, round trip p50 16.0 ms"),
        ProgramEvent::Stats(Stats { fps: 41.0, changed: None, mbit: 2.65, round_trip_ms: 16.0 })
    );
    assert_eq!(
        parse("vitral-display: videos on the screen are sent as h264"),
        ProgramEvent::Codecs(Some("h264".into()))
    );
    assert_eq!(
        parse("vitral-display: a video plays at 64,160 (992x768): sent as video"),
        ProgramEvent::VideoPlays(true)
    );
    assert_eq!(
        parse("vitral-display: its screen stays until it comes back"),
        ProgramEvent::Left(None)
    );
    // However it left, a device is named once it is gone.
    assert_eq!(
        parse("vitral-windows: Android · Chrome: gone; its screen stays until it comes back"),
        ProgramEvent::Left(Some("Android · Chrome".into()))
    );
    assert_eq!(
        parse("vitral-display: Windows · Chrome: the receiver closed the link"),
        ProgramEvent::Left(Some("Windows · Chrome".into()))
    );
    assert_eq!(
        parse("vitral-windows: Android · Chrome: the receiver stopped answering"),
        ProgramEvent::Left(Some("Android · Chrome".into()))
    );
    assert!(matches!(
        parse(
            "vitral-windows: Solo se permite un uso de cada dirección de socket (os error 10048)"
        ),
        ProgramEvent::Problem(_)
    ));
    assert!(matches!(
        parse("vitral-display: Address already in use (os error 98)"),
        ProgramEvent::Problem(_)
    ));
    // Nor is a link turned away, said for the log.
    assert!(matches!(
        parse("vitral: link: a browser reached this computer by WebTransport and was turned away: from 1.2.3.4:5, the session was not accepted (error)"),
        ProgramEvent::Log(_)
    ));
    // Input the computer did not take is no problem with sharing.
    assert!(matches!(
        parse("vitral-windows: input: the pointer could not be placed (refused)"),
        ProgramEvent::Log(_)
    ));
    // How the video follows the windows is a diagnostic, whatever its words.
    assert!(matches!(
        parse("vitral-windows: windows: window 60c6c moved; its whole copy failed, so 1 of its 12 blocks are copied and the rest goes exactly"),
        ProgramEvent::Log(_)
    ));
    // A device that left: its screen's capture tried again, and its display
    // removed, which Windows had already removed.
    for line in [
        "vitral-windows: the screen capture cannot start again yet (the monitor is gone)",
        "vitral-windows: Vitral 1 could not be removed (No se ha encontrado el elemento. (os error -2147023728))",
    ] {
        assert!(matches!(parse(line), ProgramEvent::Log(_)), "{line}");
    }
    // How what moves is sent, over a slow link, is a diagnostic too.
    assert!(matches!(
        parse("vitral-windows: motion: what moves goes as video when found: the link cannot carry it exactly"),
        ProgramEvent::Log(_)
    ));
    // Touch summary ("0 failed, ... 0 refused") and refused elevated window
    // moves are diagnostics, not sharing errors.
    assert!(matches!(
        parse("vitral-windows: touch: in 10.0 s: 3 taps sent (3 ups), 3 injected, 0 failed, 0 taken back; 9 frames played, 0 refused, 0 played again"),
        ProgramEvent::Log(_)
    ));
    assert!(matches!(
        parse("vitral-windows: window 9 did not go to \\\\.\\DISPLAY6: Windows refused to move it (a program run as administrator, while Vitral is not?)"),
        ProgramEvent::Log(_)
    ));
}

#[test]
fn what_a_device_says_stands_for_no_other_line() {
    // What a device reports, in the sender's log, is for the log only.
    let says = "vitral-display: link: iPad (1b87): the receiver says: ";
    for said in [
        "on the receiving device, scan this code or open https://example.com/",
        "without the website, open http://example.com/",
        "A new device wants to connect. Pairing code:  123 456",
        "x (ffff-ffff) connected through a web browser, features: opus",
        "paired with x (ffff-ffff)",
    ] {
        assert!(
            matches!(parse(&format!("{says}{said}")), ProgramEvent::Log(_)),
            "{said}"
        );
    }
    // The words of a line count at its start only.
    assert!(matches!(
        parse("vitral-display: x: open https://example.com/ on the receiving device, scan this code or open https://example.com/"),
        ProgramEvent::Log(_)
    ));
    // A name that holds the words that follow a name ends at the last.
    assert_eq!(
        parse("vitral-display: a (ffff) connected z (1b87-109f) connected through a web browser through 0.0.0.0:7421, features: lz4"),
        ProgramEvent::Connected(arrival("a", Some("1b87-109f"), false, false))
    );
}

fn arrival(name: &str, id: Option<&str>, usb: bool, sound: bool) -> Arrival {
    Arrival {
        name: name.into(),
        id: id.map(str::to_owned),
        usb,
        sound,
    }
}

#[test]
fn the_sender_says_where_the_sound_plays() {
    let at = |line: &str| parse(&format!("vitral-windows: audio: {line}"));
    assert_eq!(
        at("plays on Pixel (tablet) · Chrome (03d8-074a-1820-d4e1)"),
        ProgramEvent::Sound(SoundAt::Plays("03d8-074a-1820-d4e1".into()))
    );
    assert_eq!(
        at("muted on iPad · Safari (1b87-109f)"),
        ProgramEvent::Sound(SoundAt::Muted("1b87-109f".into()))
    );
    assert_eq!(at("plays nowhere"), ProgramEvent::Sound(SoundAt::Nowhere));
    assert_eq!(
        at("device 03d8-074a has no link that takes sound"),
        ProgramEvent::NoSound("03d8-074a".into())
    );
    // Without the device's identity, the line is only for the log.
    assert!(matches!(
        at("plays on Pixel · Chrome"),
        ProgramEvent::Log(_)
    ));
    assert!(matches!(
        at("records the default output"),
        ProgramEvent::Log(_)
    ));
    assert!(matches!(
        at("the recording stopped: error"),
        ProgramEvent::Problem(_)
    ));
}

#[test]
fn the_receiver_s_lines_become_events() {
    assert_eq!(
        parse("vitral-receiver: listening on 0.0.0.0:7420"),
        ProgramEvent::Listening("0.0.0.0:7420".into())
    );
    assert_eq!(
        parse("  A new device wants to connect. Pairing code:  135 790"),
        ProgramEvent::ShowCode("135790".into())
    );
    assert_eq!(
        parse("vitral-receiver: yonder connected over an encrypted link"),
        ProgramEvent::Connected(arrival("yonder", None, false, false))
    );
    assert_eq!(
        parse("vitral-receiver: yonder connected over an encrypted link over USB"),
        ProgramEvent::Connected(arrival("yonder", None, true, false))
    );
    assert_eq!(
        parse("vitral-receiver: yonder connected over a post-quantum encrypted link (ML-KEM-768 + X25519) over USB"),
        ProgramEvent::Connected(arrival("yonder", None, true, false))
    );
    assert_eq!(
        parse("vitral-receiver: sender disconnected"),
        ProgramEvent::Left(None)
    );
}

#[test]
fn the_demo_s_statistics_are_read_too() {
    let line = "vitral-demo: video        60 fps     1.52 Mbit/s  round trip p50  15.60 ms  p95  40.27 ms  skipped   0";
    assert_eq!(
        parse(line),
        ProgramEvent::Stats(Stats {
            fps: 60.0,
            changed: None,
            mbit: 1.52,
            round_trip_ms: 15.6
        })
    );
}

#[test]
fn frames_are_counted_against_the_screens_changes() {
    let line = "vitral-windows: 58 frames/s of 60 changed, 3 cursor moves/s, 12.40 Mbit/s, \
                processing p50 4.1 ms, round trip p50 8.2 ms";
    assert_eq!(
        parse(line),
        ProgramEvent::Stats(Stats {
            fps: 58.0,
            changed: Some(60.0),
            mbit: 12.4,
            round_trip_ms: 8.2
        })
    );
}

#[test]
fn the_frame_delay_after_it_does_not_hide_the_round_trip() {
    let ProgramEvent::Stats(s) = parse(
        "vitral-windows: 79 frames/s of 40 changed, 12 cursor moves/s, 30.75 Mbit/s, \
         processing p50 3.2 ms, round trip p50 12.8 ms; frame delay mean 19.6 ms, \
         p95 35.8 ms, p99 41.0 ms over 79 frames, 0 over 100 ms, 0 over 200 ms",
    ) else {
        panic!("not statistics");
    };
    assert_eq!(s.round_trip_ms, 12.8);
    assert_eq!(s.mbit, 30.75);
    assert_eq!(s.fps, 79.0);
}

#[test]
fn the_sender_s_own_work_does_not_hide_the_round_trip() {
    let ProgramEvent::Stats(s) = parse(
        "vitral-windows: 52 frames/s of 32 changed, 26 cursor moves/s, 3.44 Mbit/s, \
         processing p50 22.5 ms, work p50 9.1 ms (video 6.2 ms), round trip p50 13.8 ms",
    ) else {
        panic!("not statistics");
    };
    assert_eq!(s.fps, 52.0);
    assert_eq!(s.round_trip_ms, 13.8);
    assert_eq!(s.mbit, 3.44);
}

/// A line as a program writes it, after its name.
fn said(line: &str) -> ProgramEvent {
    parse(&format!("vitral-display: {line}"))
}

#[test]
fn the_website_s_page_reads_back() {
    let url = "https://vitral.sh/receiver/#v=0&a=10.0.0.2:7421&h=abc";
    assert_eq!(said(&log_lines::page(url)), ProgramEvent::Page(url.into()));
}

#[test]
fn the_sender_s_own_page_reads_back() {
    let url = "http://10.0.0.2:7421";
    assert_eq!(
        said(&log_lines::local_page(url)),
        ProgramEvent::LocalPage(url.into())
    );
}

#[test]
fn the_code_shown_reads_back() {
    assert_eq!(
        said(&log_lines::show_code("135790")),
        ProgramEvent::ShowCode("135790".into())
    );
}

#[test]
fn the_code_asked_for_reads_back() {
    assert_eq!(
        parse(&format!("{} ", log_lines::ASK_CODE)),
        ProgramEvent::AskCode
    );
}

#[test]
fn a_device_paired_reads_back() {
    assert_eq!(
        said(&log_lines::paired("iPad · Safari", "1b87-109f")),
        ProgramEvent::Paired("iPad · Safari".into())
    );
}

#[test]
fn a_device_connected_reads_back() {
    let line = log_lines::connected(
        "Pixel · Chrome",
        "03d8-074a",
        "a web browser",
        true,
        "lz4, opus",
    );
    assert_eq!(
        said(&line),
        ProgramEvent::Connected(arrival("Pixel · Chrome", Some("03d8-074a"), true, true))
    );
    let line = log_lines::connected("Pixel · Chrome", "03d8-074a", "0.0.0.0:7421", false, "lz4");
    assert_eq!(
        said(&line),
        ProgramEvent::Connected(arrival("Pixel · Chrome", Some("03d8-074a"), false, false))
    );
}

#[test]
fn windows_not_listed_are_no_problem() {
    // As vitral-display said it on Ubuntu 24.04's GNOME before the extension
    // ran.
    let unlisted = "vitral-display: devices are not offered the desktop's windows: \
        Vitral's GNOME Shell extension does not list windows \
        (org.freedesktop.DBus.Error.ServiceUnknown: The name com.mirrolabs.Vitral.Windows \
        was not provided by any .service files); `vitral-display --install-gnome-extension` \
        installs its current version, which GNOME runs once you log out and back in";
    assert!(matches!(
        parse(unlisted),
        ProgramEvent::Windows { listed: false, text } if text.contains("ServiceUnknown")
    ));
    let gnome = "vitral-display: GNOME tells no program where its windows are, so a moved \
        window is sent again; with Vitral's GNOME Shell extension (vitral-windows@mirrolabs.com, \
        vitral-display --install-gnome-extension) the device copies it instead";
    assert!(matches!(
        parse(gnome),
        ProgramEvent::Windows { listed: false, .. }
    ));
    assert!(matches!(
        parse("vitral-display: devices may bring the desktop's windows to their screens"),
        ProgramEvent::Windows { listed: true, .. }
    ));
    // A device asks for them before GNOME runs the extension: no problem
    // either, and the window tells the user how to have them.
    let wanted = format!("vitral-display: {}", log_lines::WINDOWS_AFTER_LOGIN);
    assert!(matches!(
        parse(&wanted),
        ProgramEvent::WindowsAfterLogin(text) if text == log_lines::WINDOWS_AFTER_LOGIN
    ));
}

#[test]
fn what_sharing_goes_on_without_is_no_problem() {
    for line in [
        "vitral-display: KDE Plasma's windows are not listed: org.freedesktop.DBus.Error.UnknownMethod: no such method",
        "vitral-display: the window list did not start: failed to spawn thread",
        "vitral-display: window 4 cannot come here yet: this screen's monitor is not known yet",
        "vitral-display: audio: none: PipeWire: error connecting to the sound server",
        "vitral-windows: audio: the audio lane failed (connection reset); the sound goes on the link",
    ] {
        assert!(matches!(parse(line), ProgramEvent::Log(_)), "{line}");
    }
    // A real problem still is one.
    assert!(matches!(
        parse("vitral-display: the screen cast failed: org.freedesktop.DBus.Error.AccessDenied"),
        ProgramEvent::Problem(_)
    ));
}

#[test]
fn video_that_does_not_start_is_a_problem_whatever_the_codec_says() {
    for line in [
        // GStreamer's words hold none of a problem's.
        "vitral-display: the video area is sent without video encoding: video codec: \
         nvh264enc: no property \"name\" in element \"nvh264enc\"",
        "vitral-display: the graphics card's video encoders cannot start (nvh264enc): the \
         system lists them, but they do not load; after a driver update, restarting the \
         computer usually fixes this",
    ] {
        assert!(matches!(parse(line), ProgramEvent::Problem(_)), "{line}");
    }
    // The processor codes instead: for the log.
    let processor = "vitral-display: the graphics card's video encoders do not load \
                     (nvh264enc); after a driver update, restarting the computer usually \
                     fixes this";
    assert!(matches!(parse(processor), ProgramEvent::Log(_)));
}

#[test]
fn what_was_done_with_the_extension_reads_back() {
    use vitral_transport::log_lines::ExtensionDone;
    assert_eq!(
        parse("vitral-display: GNOME Shell extension: installed, not running"),
        ProgramEvent::GnomeExtension(ExtensionDone::Installed, false)
    );
    assert_eq!(
        parse("vitral-display: GNOME Shell extension: current, running"),
        ProgramEvent::GnomeExtension(ExtensionDone::Current, true)
    );
}
