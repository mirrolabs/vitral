// SPDX-License-Identifier: AGPL-3.0-only
//! What a problem report leaves out.

use super::*;

fn redact(text: &str) -> String {
    Redactor::new(None, None, None).text(text)
}

#[test]
fn ipv4_addresses_become_numbered_placeholders() {
    assert_eq!(
        redact("open http://192.168.1.13:7421/ from 10.0.0.2, then 192.168.1.13."),
        "open http://<ip-1>:7421/ from <ip-2>, then <ip-1>."
    );
    assert_eq!(redact("connect 203.0.113.7"), "connect <ip-1>");
}

#[test]
fn loopback_and_unspecified_addresses_stay() {
    let text = "listening on 0.0.0.0:7420, [::]:7421 and 127.0.0.1, ::1";
    assert_eq!(redact(text), text);
}

#[test]
fn ipv6_addresses_become_placeholders() {
    assert_eq!(
        redact("from [fe80::1c2b:3aff:fe4d:5e6f%eth0]:7421 and 2001:db8::7"),
        "from [<ip-1>%eth0]:7421 and <ip-2>"
    );
    assert_eq!(redact("mapped ::ffff:192.168.1.5"), "mapped <ip-1>");
}

#[test]
fn numbers_that_are_not_addresses_stay() {
    let text = "at 12:34:56.789, 1.52 Mbit/s, round trip p50 15.0 ms, Vitral 0.1.0, std::net";
    assert_eq!(redact(text), text);
}

#[test]
fn keys_hashes_and_fingerprints_become_placeholders() {
    let hash = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    assert_eq!(
        redact(&format!("certificate {hash} (again {hash})")),
        "certificate <key-1> (again <key-1>)"
    );
    assert_eq!(
        redact("iPad · Safari (03d8-074a-91bc-2e5f) asks to extend"),
        "iPad · Safari (<key-1>) asks to extend"
    );
    assert_eq!(
        redact("page https://vitral.sh/receiver/#k=Zm9vYmFyQmF6UXV4MTIzNDU2Nzg5MGFiY2RlZg"),
        "page https://vitral.sh/receiver/#k=<key-1>"
    );
    assert_eq!(
        redact("sha-256 AB:CD:EF:01:23:45:67:89:AB:CD; mac 00:1a:2b:3c:4d:5e."),
        "sha-256 <key-1>; mac <key-2>."
    );
}

#[test]
fn ordinary_identifiers_stay() {
    let text = "vitral-windows: {e6f07b5f-ee97-4a90-b076-33f57bf4eaa7} exit code 3221225477 \
                (0xC0000005) Intel(R) Arc(TM) A770 Graphics";
    assert_eq!(redact(text), text);
    let text = "card NVIDIA_GeForce_RTX_4070_Laptop_GPU at crates/vitral-win32/src/Encoder264.rs";
    assert_eq!(redact(text), text);
}

#[test]
fn pairing_codes_become_placeholders() {
    assert_eq!(
        redact("  A new device wants to connect. Pairing code:  123 456\nnext"),
        "  A new device wants to connect. Pairing code:  <code>\nnext"
    );
    assert_eq!(redact("Pairing code: 654321."), "Pairing code: <code>.");
    assert_eq!(redact("--code=12345678"), "--code=<code>");
    // An exit code is no pairing code.
    assert_eq!(redact("exit code 0"), "exit code 0");
}

#[test]
fn user_folders_lose_their_names() {
    assert_eq!(
        redact(r"C:\Users\jane\AppData\Roaming\Vitral and C:\USERS\Bob\x"),
        r"C:\Users\<user>\AppData\Roaming\Vitral and C:\USERS\<user>\x"
    );
    assert_eq!(
        redact("/home/jane/.config/vitral/vitral-display.log \"/Users/joe\""),
        "/home/<user>/.config/vitral/vitral-display.log \"/Users/<user>\""
    );
    assert_eq!(
        redact(r#"path: "C:\\Users\\jane\\x""#),
        r#"path: "C:\\Users\\<user>\\x""#
    );
}

#[test]
fn this_user_s_home_name_and_computer_are_replaced() {
    let mut redactor = Redactor::new(Some(r"C:\Users\Jane Doe"), Some("jdoe"), Some("JANE-PC"));
    assert_eq!(
        redactor.text(r"C:\Users\Jane Doe\AppData, C:/Users/Jane Doe/x, JDoe on jane-pc; jdoes"),
        "<home>\\AppData, <home>/x, <user> on <host>; jdoes"
    );
    let mut redactor = Redactor::new(Some("/home/jane"), Some("jane"), None);
    assert_eq!(
        redactor.text("/home/jane/.config and /home/janet, jane"),
        "<home>/.config and /home/<user>, <user>"
    );
    // Too short to replace where it stands alone, or the root.
    let mut redactor = Redactor::new(Some("/"), Some("jo"), None);
    assert_eq!(redactor.text("/ jo"), "/ jo");
}

#[test]
fn any_text_is_taken_without_panicking() {
    let mut redactor = Redactor::new(Some("/home/ñandú"), Some("ñandú"), Some("é"));
    for text in [
        "",
        ":",
        "::",
        "code:",
        "code=",
        "CODE: 1",
        "/home/",
        "\\Users\\",
        "é::1é 1.2.3.4é ñandú /home/ñandú/x",
        "ff:ff:ff:ff:ff:ff:",
        "1.1.1.1.1",
        "\u{0}\u{FFFD}🦀 192.168.0.1🦀",
    ] {
        let _ = redactor.text(text);
    }
    let bytes: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
    let _ = redactor.text(&String::from_utf8_lossy(&bytes));
}
