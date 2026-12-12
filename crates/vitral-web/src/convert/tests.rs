// SPDX-License-Identifier: AGPL-3.0-only
//! Unit tests for [`super`].

use super::*;

#[test]
fn renderers_on_the_processor_are_recognised() {
    for software in [
        "Google SwiftShader",
        "ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero)), SwiftShader driver)",
        "llvmpipe (LLVM 17.0.6, 256 bits)",
        "Microsoft Basic Render Driver",
    ] {
        assert!(is_software(software), "{software}");
    }
    for gpu in [
        "Mali-G78",
        "Adreno (TM) 650",
        "Apple GPU",
        "ANGLE (Intel, Mesa Intel(R) UHD Graphics)",
    ] {
        assert!(!is_software(gpu), "{gpu}");
    }
}

#[test]
fn the_sender_comes_from_the_fragment() {
    let zeros = "A".repeat(43);
    let ones = format!("{}8", "_".repeat(42));
    let fragment = format!("#v=0&a=192.168.1.5:7421&h={zeros},{ones}");
    let (url, hashes) = sender_from_fragment(&fragment).unwrap();
    assert_eq!(url, "https://192.168.1.5:7421/link");
    assert!(is_phone(
        "Mozilla/5.0 (Linux; Android 14; SM-S916B) AppleWebKit/537.36 Chrome/150.0 Mobile"
    ));
    assert!(!is_phone(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/150.0"
    ));
    assert_eq!(
        sender_page(&fragment).as_deref(),
        Some("http://192.168.1.5:7421/")
    );
    assert_eq!(hashes, [vec![0u8; 32], vec![0xff; 32]]);
    assert!(sender_from_fragment(&format!("v=0&a=[::1]:7421&h={zeros}")).is_some());
    for bad in [
        "".to_string(),
        format!("v=1&a=192.168.1.5:7421&h={zeros}"),
        format!("v=0&a=evil.example/x&h={zeros}"),
        format!("v=0&a=192.168.1.5:7421&h={}", "A".repeat(42)),
        "v=0&a=192.168.1.5:7421&h=".to_string(),
        "v=0&a=192.168.1.5:7421".to_string(),
    ] {
        assert!(sender_from_fragment(&bad).is_none(), "{bad}");
    }
    assert_eq!(base64url_decode("Zm9vYmE").as_deref(), Some(&b"fooba"[..]));
    assert_eq!(base64url_decode("Zm9vYg").as_deref(), Some(&b"foob"[..]));
    assert_eq!(base64url_decode("Z"), None);
}

#[test]
fn devices_are_named_by_system_and_browser() {
    let ipad = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
    assert_eq!(device_name(ipad, 5, "", ""), "iPad · Safari");
    assert_eq!(device_name(ipad, 0, "", ""), "Mac · Safari");
    let windows = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
    assert_eq!(device_name(windows, 0, "", ""), "Windows · Chrome");
    let edge = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0";
    assert_eq!(device_name(edge, 0, "", ""), "Windows · Edge");
    let android = "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36";
    assert_eq!(device_name(android, 5, "", ""), "Android · Chrome");
    // With the model Chrome says: two devices of a system told apart.
    assert_eq!(
        device_name(android, 5, "Pixel 9", ""),
        "Android Pixel 9 · Chrome"
    );
    let tablet = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
    assert_eq!(device_name(tablet, 10, "", ""), "Android tablet · Chrome");
    assert_eq!(
        device_name(tablet, 10, "SM-X200\u{0}<b>", ""),
        "Android tablet SM-X200b · Chrome"
    );
    let firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";
    assert_eq!(device_name(firefox, 0, "", ""), "Linux · Firefox");
    // A Raspberry Pi: Chromium names x86_64 but says its processor is
    // ARM; Firefox names the processor.
    let chromium = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0.0.0 Safari/537.36";
    assert_eq!(device_name(chromium, 0, "", "arm"), "ARM board · Chrome");
    assert_eq!(device_name(chromium, 0, "", "x86"), "Linux · Chrome");
    let pi_firefox = "Mozilla/5.0 (X11; Linux aarch64; rv:140.0) Gecko/20100101 Firefox/140.0";
    assert_eq!(device_name(pi_firefox, 0, "", ""), "ARM board · Firefox");
    let armhf = "Mozilla/5.0 (X11; Linux armv7l; rv:140.0) Gecko/20100101 Firefox/140.0";
    assert_eq!(device_name(armhf, 0, "", ""), "ARM board · Firefox");
    // Android on ARM stays what it is.
    assert_eq!(device_name(android, 5, "", "arm"), "Android · Chrome");
}

#[test]
fn screen_sizes_are_the_devices_pixels_within_a_limit() {
    // A desktop at 100 %: its own size.
    assert_eq!(screen_size(1920.0, 1080.0, 1.0), Some((1920, 1080)));
    // An iPad (1024 x 768 CSS pixels, twice as dense): native 2048 x 1536.
    assert_eq!(screen_size(1024.0, 768.0, 2.0), Some((2048, 1536)));
    // Portrait.
    assert_eq!(screen_size(768.0, 1024.0, 2.0), Some((1536, 2048)));
    // Larger than 3840 is scaled down to fit.
    assert_eq!(screen_size(2560.0, 1440.0, 2.0), Some((3840, 2160)));
    // Odd sizes become even.
    assert_eq!(screen_size(1365.0, 1023.0, 1.0), Some((1366, 1024)));
    assert_eq!(screen_size(0.0, 768.0, 2.0), None);
    assert_eq!(screen_size(800.0, 600.0, f64::NAN), Some((800, 600)));
}

#[test]
fn tv_browsers_are_capped_to_1080p_while_tablets_and_desktops_stay_native() {
    let fire_ua =
        "Mozilla/5.0 (Linux; Android 11; K) AppleWebKit/537.36 Chrome/140.0.0.0 Safari/537.36";
    // Fire TV Stick 4K Max with explicit AFTKM model.
    assert!(is_tv_browser(fire_ua, "AFTKM", 0, 960.0, 540.0, 4.0));
    // Fire TV Stick 4K with reduced UA (empty model, 960x540 @ 4.0 DPR).
    assert!(is_tv_browser(fire_ua, "", 1, 960.0, 540.0, 4.0));
    // Silk browser on Fire TV.
    let silk = "Mozilla/5.0 (Linux; Android 11; AFTR) AppleWebKit/537.36 Silk/120.0 Chrome/120.0 Safari/537.36";
    assert!(is_tv_browser(silk, "", 0, 960.0, 540.0, 4.0));
    // Capped screen size for 4K TV becomes clean 1920x1080.
    assert_eq!(
        screen_size_with_cap(960.0, 540.0, 4.0, TV_MAX_SCREEN_SIDE),
        Some((1920, 1080))
    );

    // Xiaomi Pad 5 tablet (2560x1600, 2.25 DPR, touch) must NOT be treated as TV.
    let pad_ua =
        "Mozilla/5.0 (Linux; Android 13; K) AppleWebKit/537.36 Chrome/140.0.0.0 Safari/537.36";
    assert!(!is_tv_browser(pad_ua, "21051182G", 10, 1138.0, 711.0, 2.25));
    // Phone with high DPR must NOT be treated as TV.
    let phone_ua = "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 Chrome/140.0.0.0 Mobile Safari/537.36";
    assert!(!is_tv_browser(phone_ua, "Pixel 9", 5, 412.0, 915.0, 3.5));
    // 4K Windows desktop must NOT be treated as TV.
    let win_ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/140.0.0.0 Safari/537.36";
    assert!(!is_tv_browser(win_ua, "", 0, 3840.0, 2160.0, 1.0));
}

#[test]
fn keys_map_by_physical_position() {
    assert_eq!(evdev("KeyA"), Some(30));
    assert_eq!(evdev("KeyQ"), Some(16));
    assert_eq!(evdev("KeyM"), Some(50));
    assert_eq!(evdev("Digit1"), Some(2));
    assert_eq!(evdev("Digit0"), Some(11));
    assert_eq!(evdev("F1"), Some(59));
    assert_eq!(evdev("F12"), Some(88));
    assert_eq!(evdev("F13"), Some(183));
    assert_eq!(evdev("IntlBackslash"), Some(86));
    assert_eq!(evdev("Enter"), Some(28));
    assert_eq!(evdev("KeyAB"), None);
    assert_eq!(evdev("Fn"), None);
}

#[test]
fn positions_follow_object_fit_contain() {
    assert_eq!(
        to_output((10.0, 20.0), (640.0, 360.0), (640, 360)),
        Some((10, 20))
    );
    assert_eq!(
        to_output((10.0, 20.0), (1280.0, 720.0), (640, 360)),
        Some((5, 10))
    );
    // Bars above and below in a taller element.
    assert_eq!(to_output((0.0, 59.0), (640.0, 480.0), (640, 360)), None);
    assert_eq!(
        to_output((0.0, 60.0), (640.0, 480.0), (640, 360)),
        Some((0, 0))
    );
    assert_eq!(to_output((1.0, 1.0), (0.0, 0.0), (640, 360)), None);
}

#[test]
fn the_picture_is_drawn_around_a_video() {
    let r = Rect::new(0, 0, 100, 50);
    let around = outside(r, Rect::new(20, 10, 30, 20));
    let area: u32 = around.iter().map(|p| p.w * p.h).sum();
    assert_eq!(area, 100 * 50 - 30 * 20);
    assert_eq!(outside(r, Rect::new(200, 0, 5, 5)), [r], "apart");
    assert!(outside(r, Rect::new(0, 0, 100, 50)).is_empty(), "covered");
}

#[test]
fn a_finger_near_the_edge_reaches_it() {
    // Bars of 60 CSS pixels above and below the picture.
    let near = |y| to_output_within((100.0, y), (640.0, 480.0), (640, 360), 24.0);
    assert_eq!(near(50.0), Some((100, 0)), "over the bar, near the top");
    assert_eq!(near(30.0), None, "too far into the bar");
    assert_eq!(
        near(430.0),
        Some((100, 359)),
        "over the bar, near the bottom"
    );
    assert_eq!(near(200.0), Some((100, 140)));
    assert_eq!(shown_scale((1280.0, 720.0), (640, 360)), Some(2.0));
}

#[test]
fn wheel_and_pixels_convert() {
    assert_eq!(wheel_steps(0.0, 1.0, 1), (0, 120));
    assert_eq!(wheel_steps(0.0, -15.0, 0), (0, -120));
    let mut out = Vec::new();
    to_rgba(&[0x0011_2233], &mut out);
    assert_eq!(out, [0x11, 0x22, 0x33, 0xff]);
    let mut back = Vec::new();
    from_rgba(&[0x11, 0x22, 0x33, 0x80, 1, 2, 3, 4], &mut back);
    assert_eq!(back, [0x0011_2233, 0x0001_0203]);
    assert_eq!(button(0), Some(0x110));
    assert_eq!(button(2), Some(0x111));
}

#[test]
fn tv_remote_keys_map_to_scroll_and_navigation() {
    assert_eq!(tv_remote_scroll("ChannelUp", "", 0), Some(-360));
    assert_eq!(tv_remote_scroll("", "ChannelDown", 0), Some(360));
    assert_eq!(tv_remote_scroll("", "Unidentified", 427), Some(-360));
    assert_eq!(tv_remote_scroll("", "Unidentified", 428), Some(360));
    assert_eq!(tv_remote_scroll("ArrowUp", "ArrowUp", 38), None);
    assert_eq!(soft_key_evdev("ArrowUp", 0), evdev("ArrowUp"));
    assert_eq!(soft_key_evdev("PageDown", 0), evdev("PageDown"));
    assert_eq!(soft_key_evdev("Unidentified", 40), evdev("ArrowDown"));
    assert_eq!(soft_key_evdev("GoBack", 0), evdev("Escape"));
}
