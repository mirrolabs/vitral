# Security

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

This document describes what Vitral protects, how, and what it does not protect yet.
The first section says it in plain words; the rest is for technical readers. To report
a vulnerability, see [SECURITY.md](../SECURITY.md).

## In plain words

- **Pairing is the key.** The first time a device connects, it shows a six-digit code
  and you type it on the computer. From then on each keeps the other's key, and only
  devices paired this way can see the screen or control the computer. Someone who only
  knows the code shown once, after it was used, can do nothing with it.
- **Everything is encrypted, end to end.** The picture, the video, your touches and keys
  travel encrypted between the computer and the device, whatever network or server is in
  between.
- **Post-quantum.** The keys of every link come from two exchanges at once, the classic
  X25519 and the post-quantum ML-KEM-768: someone who records the traffic today and
  breaks X25519 later with a quantum computer still cannot read it. The application's
  problem reports record the handshake. Nothing
  falls back to the older, classical link: a device that does not speak this one cannot
  connect.
- **The QR code is an address, not a key.** It tells the device where the computer is,
  and the "fingerprints" of the certificates the browser needs to connect to it. A photo
  of the QR code lets no one connect: pairing is still needed.
- **How long the address lasts.** Each certificate is valid for 13 days, the longest
  browsers allow; the computer makes a new one every 6 days, eight weeks ahead. Each time
  a device connects, the computer tells it the certificates of the weeks ahead. A device
  that connects at least once in about eight weeks never needs the QR code again; one
  that does not, or a computer whose address changed, scans it again, also from the page
  itself (*Scan code*).
- **Forgetting a device.** In the application, a device's settings have *Forget this
  device*: the computer no longer trusts it, its connection closes at once, and to come
  back it must pair again, with a new code shown on it and typed on the computer. Do this
  for a lost or sold device.
- **Renewing the certificates.** They grant nothing, so there is nothing to revoke. To
  replace them anyway, close Vitral, delete the `webtransport` folder in Vitral's folder
  (`%APPDATA%\Vitral` on Windows, `~/.config/vitral` on Linux) and start it again: the
  old ones are never presented again, and devices scan the new QR code once.
- **What it does not protect.** A paired device is trusted completely, and a computer or
  a device that is itself compromised is out of reach of any link. The page published on
  the website must be trusted like any web application (see
  [`browser-link.md`](browser-link.md)).

## Threat model

A Vitral link carries the picture of a screen and the keyboard, pointer, touch and pen
input that controls it. The main threats are other devices on the same network:

| Threat | Protection |
|--------|------------|
| Reading the screen by capturing network traffic | Every network link is encrypted (ChaCha20-Poly1305). |
| Recording the traffic now and decrypting it later with a quantum computer ("harvest now, decrypt later") | The link's keys depend on X25519 and on ML-KEM-768 at once (a hybrid key exchange); breaking X25519 alone opens nothing. Over WebTransport, the TLS around the link uses the hybrid X25519MLKEM768 as well. |
| Removing ML-KEM by changing the first bytes of a link (a downgrade) | Peers never fall back to the older handshake: a peer that sends the older preamble is refused. |
| Showing content on a receiver, or receiving its input, without permission | Only paired devices can connect. Pairing needs a code shown on the receiver. |
| Impersonating a paired device | Each device proves its long-term key in the Noise handshake. |
| Intercepting the first pairing (active attacker in the middle) | The code is used with SPAKE2 and the result is bound to the handshake: an attacker gets one guess per attempt, about one chance in a million. |
| Controlling the computer from a device on the network | Input travels only from paired devices, only when both sides negotiated it, and the receiver can refuse to send any (`--view-only`). |
| Guessing the code by trying again and again | Every attempt shows a new code. After three failed pairings every listener pauses pairing, for 30 seconds and then twice as long after each further failure, up to 10 minutes. A failure is any pairing that ends after the other device could test a code, however it ends, or in which a code shown or asked for was not typed in time. Paired devices connect all the same. The receiver page counts its failures the same way, and after a failed pairing waits for its user before it shows a new code. |
| A device paired to show pictures on this computer using that pairing to see or control it | Trust is stored with the role a device paired in: a paired sender is not a paired receiver. |
| A web page from another site reaching the sender through the browser | The sender accepts WebSocket connections only from the page it served, and answers only requests addressed to it by address or by a local name, which stops pages that point a name of their own at it (DNS rebinding). The page cannot be framed by another site. WebTransport sessions are accepted only from the receiver page's origin, and need the fingerprint of the sender's certificate, which only its QR code gives ([`browser-link.md`](browser-link.md)). |
| Keeping a sender or receiver from serving its own devices | Handshakes, requests and the question for a pairing code have deadlines; connections and waiting browsers are capped; a device that fails does not stop a sender from serving the next one. |
| Keys left pressed on the computer when a receiver vanishes | The sender releases every key and button a receiver held when its link ends. |
| Crashing or taking over a receiver with malformed data | Strict validation of every message, memory and size limits, no `unsafe` code where peer input is parsed (only `vitral-win32`, which calls Windows, has any: it takes values already checked and clamped, and coded video, which it hands to Media Foundation as data), and fuzzing of the decoder, the receiver and whole sessions. |

## Design

The details are normative and live in the protocol specification, section 3.1. In short:

- **Handshake:** Noise `XXpsk3` with X25519, ChaCha20-Poly1305 and BLAKE2s, using the
  [`snow`](https://crates.io/crates/snow) implementation, hybrid with ML-KEM-768 (FIPS
  203) from the pure Rust [`ml-kem`](https://crates.io/crates/ml-kem): the sender sends
  a new encapsulation key in the first message, the receiver the ciphertext in the
  second, and both mix the shared secret in as the pre-shared key of the third. The
  transport keys depend on both exchanges, and the handshake hash covers the ML-KEM key
  and ciphertext. See [Post-quantum security](#post-quantum-security).
- **Pairing:** SPAKE2 over Ed25519, using the [`spake2`](https://crates.io/crates/spake2)
  implementation, followed by HMAC-SHA256 key confirmation over the handshake hash. The
  same construction, a password-authenticated key exchange over a short code, is used by
  Magic Wormhole.
- **Keys:** each device creates an X25519 key pair on first use. The identity and the list
  of paired devices are stored in the user's configuration directory, readable by the
  owner only, and written whole or not at all.
- **Pairing codes for scripts:** `--pairing-code` replaces the question with a fixed code,
  for automated tests. Whoever learns that code can pair; the pause after failed
  pairings still limits guessing it.

No cryptographic primitive or protocol is designed by the project.

## Post-quantum security

The threat is "harvest now, decrypt later": someone records the encrypted traffic today
and decrypts it years from now with a quantum computer, which would break X25519 and
every other elliptic-curve exchange. Vitral's links resist it with a hybrid key
exchange, so their security never drops below what it was with X25519 alone:

- **The secure link** (specification, section 3.1) mixes an ML-KEM-768 shared secret
  into the Noise handshake as its pre-shared key. Its keys come from the three X25519
  results and the ML-KEM secret together: an attacker must break both. This covers
  every network link, TCP, WebSocket and WebTransport, and the audio lane, whose key
  travels inside it. The device names, the pairing messages and every frame are sent
  after the handshake, under these keys.
- **The TLS of WebTransport links** (section 3.3) offers the hybrid group
  `X25519MLKEM768`, which current browsers use, and prefers it; Chromium negotiates it
  with the sender. It is a second layer: the link inside does not depend on it.
- **What is not post-quantum, and why that is acceptable.**
  - *Pairing* (SPAKE2 over Ed25519) and the *signatures of the certificates* (ECDSA
    P-256) are classical. Both authenticate, in real time: they decide who may connect
    at the moment of connecting. A recording does not help to break them later, since
    by then the link is long over, and its keys never depended on them alone. A quantum
    computer would threaten them only if it could break them during a pairing or a TLS
    handshake, which is beyond the threat addressed here; they will be replaced when
    post-quantum signatures and PAKEs are mature and available in browsers.
  - *The devices' static X25519 keys* are sent in the handshake before the ML-KEM
    secret is mixed in, protected by X25519 only. A recording broken later would show
    which two devices met, not what they exchanged.

Measured on this project's development machine (an Intel Xeon at 2.3 GHz, release
build), the handshake grows from 192 bytes in its three messages to 2 480 (1 232, 1 184
and 64), and from about 0.4 ms of computation for both peers together to about
0.65 ms: ML-KEM-768's key generation, encapsulation and decapsulation take about 0.25
ms. The page that runs in a browser adds about 40 KB of WebAssembly. No round trip is
added. Reconnecting devices, which skip pairing, pay the same.

## Certificates and revocation

- **Certificates** are needed only by browsers on WebTransport (specification, section
  3.3): ECDSA P-256, each valid for 13 days, one starting every 6 days, made eight weeks
  ahead and kept in `webtransport/` of the identity directory. The QR code names the
  current one and the next by SHA-256 fingerprint; during each session the sender names
  up to 16 (`Certificates`), and the page keeps them. They authenticate nothing: TLS here
  only lets the browser accept the connection, and the Noise handshake authenticates the
  peers. Its key exchange is the hybrid `X25519MLKEM768` wherever the browser offers it.
  Fingerprints are not secret; they travel inside the encrypted link, to paired
  devices only. Deleting `webtransport/` makes the sender create new ones at its next
  start.
- **Revoking a device**: the sender's command `forget DEVICE` (the application's *Forget
  this device*) removes the device's key from the trusted peers, in every role, saves the
  store, and closes the device's link at once; running senders share the store with the
  links they open, so the device must pair again before it connects. `vitral-receiver
  --forget-devices` forgets every paired computer on a native receiver.

## What leaves the computer

- **The screen, the sound and the input** travel only between the computer and its
  devices, over the local network or a USB cable, inside the encrypted link. There are
  no accounts, no relay, no cloud service and no telemetry.
- **The receiver page.** A browser downloads the page from the website (or from the
  sender, see [Limitations](#limitations)). The sender's address and certificate
  fingerprints are in the fragment of the page's address, which browsers do not send
  to the website.
- **Use counts** that decide when the application suggests supporting the project are
  kept in the file `support` in Vitral's folder and sent nowhere.

## Problem reports

*Report a problem* (`crates/vitral-app/src/report.rs`) writes one plain-text file,
`vitral-report-YYYYMMDD-HHMMSS.txt`, in Vitral's folder (`%APPDATA%\Vitral` on Windows,
`~/.config/vitral` on Linux), shows it in the file manager and opens a new issue on
GitHub in the browser; the user attaches the file, or not. The application uploads
nothing. The file holds:

- the Vitral version, the time, the operating system and its version, and how links
  are secured;
- what the application was doing: the screen shown, the sharing settings, and counts
  and kinds of devices, never their names;
- the last lines of the logs in Vitral's folder (and, on Windows, of the log of the
  sender's runs as an administrator, in `%ProgramData%\Vitral`), 2 000 lines and
  512 KiB at most in all.

Before it is written, the whole text goes through a redactor
(`crates/vitral-app/src/report/redact.rs`): the home folder, the user's name, the
computer's name, network addresses (except loopback and unspecified ones), runs of
hexadecimal or base64 long enough to be keys, hashes or fingerprints, and pairing codes
are replaced by placeholders (`<home>`, `<user>`, `<ip-1>`, `<key-2>`); each address or
key gets a number of its own, the same each time it comes back, so that the logs can
still be followed. The logs may still name devices, as their browsers
describe them. The file is meant to be read before it is attached.

## Window lists on Linux desktops

The window list that paired devices may use ([`bring-windows.md`](bring-windows.md)) comes
from the desktop through interfaces on the user's session bus, which every program of the
session can reach. Vitral restricts who may use its own:

- **GNOME.** Vitral's GNOME Shell extension (`vitral-windows@mirrolabs.com`) answers its
  D-Bus methods (`GetWindows`, `ListWindows`, `MoveWindow`, `TextFocus`, `WatchCursor`,
  `GetCursorSprite`) only to
  `vitral-display`. For each new caller, it asks the bus for the caller's process ID
  (`GetConnectionUnixProcessID`) and compares the executable of that process
  (`/proc/<pid>/exe`) with the paths listed in `~/.config/vitral/gnome-extension-callers`
  (under `$XDG_CONFIG_HOME` where set); any other caller gets
  `org.freedesktop.DBus.Error.AccessDenied`. `vitral-display` writes its own path to that
  file each time it starts on GNOME and when it installs or updates the extension, keeping
  the four most recent paths that still exist, so that a copy of Vitral moved or unpacked
  elsewhere is answered without a new login. The extension reads the file again at most
  once a second.
- **GNOME's cursor.** The extension sends the pointer's position as datagrams to a Unix
  socket that `vitral-display` binds in `$XDG_RUNTIME_DIR/vitral/`, a directory of mode
  0700, as a file of mode 0600: only the user's own processes can send to it.
  `vitral-display` takes a datagram only when its credentials (`SCM_CREDENTIALS`) name
  this user and the process that owns the extension's bus name, GNOME Shell. It removes
  the sockets of `vitral-display` processes that ended when it binds a new one.
- **KDE Plasma.** The KWin script reports windows to `vitral-display`'s `Tick` method on
  its own bus name. `Tick` accepts calls only from the current owner of `org.kde.KWin`
  and refuses any other caller with `AccessDenied`.

These checks keep GNOME's restriction of window titles and places to allow-listed
programs, and keep other programs from feeding `vitral-display` a window list. They are
no boundary against a program that can change the user's files, which is out of scope
([`SECURITY.md`](../SECURITY.md)).

## The Windows display driver

Vitral's display driver for Windows (`drivers/windows`) runs in user mode (IddCx). It is
shipped unsigned and signed on the computer where it is installed, as an administrator
(`drivers/windows/sign.ps1`, [`windows.md`](windows.md)):

- the sender first checks the driver's files against the SHA-256 fingerprints it was
  built with, in a folder only administrators can change;
- a new code-signing certificate is made on that computer, with a non-exportable key;
  it signs the driver's DLL and catalog, and its public half is added to the computer's
  Root and TrustedPublisher stores;
- its private key is then deleted, whatever happened: nothing else can ever be signed
  with it, on that computer or elsewhere. Certificates of earlier installations are
  removed first.

Vitral has no kernel module and no service running as an administrator; apart from
installing this driver, opening the firewall and removing Vitral, each when the user
accepts, it runs with the user's rights.

## Limitations

- **Trust is per device, not per user.** Anyone who can use a paired computer can connect
  to the receivers it is paired with, and anyone who holds a paired device can connect to
  the computer. A sender forgets one device at once (*Forget this device*); a native
  receiver forgets every paired computer with `vitral-receiver --forget-devices`, and a
  receiver that is running keeps the pairings it loaded until it is restarted.
- **The private key is stored unencrypted** in the configuration directory, protected
  only by file permissions, like an SSH key without a passphrase.
- **A sender gives a paired receiver the whole desktop.** Its pointer and keyboard
  input reach every application of the desktop session, as at the computer itself, with
  `vitral-display` and with `vitral-windows`. Pair only devices you control, and use
  `--view-only` to show the desktop without accepting input. A sender with `--view-only`
  also offers no device the list
  of the desktop's windows, nor moving them or changing how the device shows the
  desktop ([`bring-windows.md`](bring-windows.md)).
- **The receiver page a sender serves itself comes over plain HTTP.** The application
  opens the page published on the website, over HTTPS, by default; its risks are
  described in [`browser-link.md`](browser-link.md). A sender can serve the page itself
  instead (the application's *Receiver page: This computer*, and the command-line
  senders unless given `--web-page`). The link is then still encrypted by Noise, and
  the sender accepts WebSocket connections only from the page's own origin, but someone
  who controls the local network could replace the page before it runs. In both cases
  the browser keeps the device's private key in its local storage for that site. Use a
  native receiver where that matters.
- **A paired device is trusted completely.** Do not pair devices you do not control.
- **Denial of service.** A device on the network can still slow down the pairing of new
  devices: unknown devices are handled one at a time, and repeated failures pause
  pairing. It cannot read or show anything, and it cannot keep paired devices out for
  longer than the deadlines above.
- **Local applications.** The compositor accepts any application started by the same
  user, like any Wayland compositor. The window list's interfaces answer only Vitral
  (see [Window lists on Linux desktops](#window-lists-on-linux-desktops)).
