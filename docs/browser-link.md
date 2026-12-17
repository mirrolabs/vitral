# A secure page for the browser receiver

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** in use. Senders accept WebTransport and print the QR code, and the browser
receiver connects over it; this is tested in Chromium (`TRANSPORT=webtransport` in
`scripts/web-test.cjs` and `scripts/video-test.cjs`). The page is published under
`/receiver/` of the website (see [Publishing](#publishing)). This document explains the
design, its cost and its risks, and how anyone can check the page that is published.
The link itself is specified in [`spec/protocol-v0.md`](../spec/protocol-v0.md),
section 3.3.

## The problem

Today a sender serves the browser receiver itself: the tablet opens
`http://<computer>:<port>`, and the page connects back over a WebSocket (specification,
section 3.2). This works on every browser, but the page is not a *secure context*:
browsers give secure contexts only to pages served over HTTPS, or by the device itself
(`localhost`). Two features Vitral needs are reserved to secure contexts:

- **WebCodecs**, the browser's video decoders, which video layers need
  ([`video.md`](video.md)).
- **WebTransport**, a link over QUIC that avoids the head-of-line blocking of TCP.

A computer on a home or office network has no certificate a browser accepts, so it
cannot serve the page over HTTPS by itself.

## The design

The page is published on the project's website, over HTTPS, and connects directly to
the computer on the local network. Only the page comes from the website; the picture,
video and input travel between the device and the computer and never through the
website.

```text
                      1. downloads the page once (HTTPS)
  website  ─────────────────────────────────────────────▶  tablet (browser)
  (static files)                                              │
                                                              │ 2. WebTransport over the
                                                              │    local network, to the
  computer (sender) ◀─────────────────────────────────────────┘    certificate in the QR code
```

1. The sender shows a QR code. It opens the page on the website, with the address of the
   sender and the fingerprints (SHA-256) of the sender's certificates **in the fragment**
   of the address, the part after `#`:

   ```text
   https://vitral.sh/receiver/#v=0&a=192.168.1.5:7421&h=<fingerprint>,<fingerprint>
   ```

   A sender linked to devices by a USB cable adds the cable's addresses in `u`, which
   the page tries first ([`usb.md`](usb.md)).

   Browsers never send the fragment to the website: the website does not learn which
   computer the page connects to.
2. The page opens a WebTransport session to that address and passes the fingerprints as
   `serverCertificateHashes`. The browser accepts the sender's own certificate because
   the page names it in advance; there is no warning and no certificate authority.
3. Inside that session the Vitral link runs exactly as on the other links: the Noise
   handshake, pairing with a code, and encryption of every record (specification,
   section 3.1), post-quantum with ML-KEM-768. The certificate adds a layer, whose key
   exchange is the hybrid X25519MLKEM768 that browsers offer; it does not replace
   Vitral's own.

### The sender's certificates

Browsers accept a certificate named by its fingerprint only if it is valid for at most
14 days and uses ECDSA. The sender therefore keeps a schedule of certificates: the
current one and the next ones, made in advance, each overlapping the next. A new one starts every 6 days, each is valid for 13, and they are made eight
weeks ahead. The QR code carries the fingerprints of the current certificate and of the
next one, which keeps the code small; the page keeps the address it was opened with.
During each session the sender also tells the page the fingerprints of up to 16
certificates, the current one and those that follow (`Certificates`, specification
section 3.3), and the page keeps them with the sender's address. A device that connects
at least once in the weeks they cover, about eight, never needs the QR code again; one
that does not, or a computer whose address changed, scans it again, with the camera from
the page itself (*Scan code*; under the page's own button, such as *Connect again*, the
link *or scan another code*).

### What the sender accepts

- WebTransport sessions only from the page's origin: `https://vitral.sh` for the
  project's page, or the origin of a page the user publishes themselves (see *Hosting
  the page yourself*); and the sender's own page opened on the same computer
  (`http://127.0.0.1` or `http://localhost`, at the sender's port).
- After that, only paired devices, or a pairing with the code, as on every link.

### Linking, and linking again

- **Two tries for a link.** A session that has not opened after 1.2 s gets a second
  beside it; the first is kept, and whichever opens first is taken, the other closed
  (`www/transport.js`). A first try may hang for reasons a second does not share: its
  first packets lost on a Wi-Fi that was dozing, or Chrome holding it while it asks
  whether the page may reach the local network. Only the first link after one that
  opened, or after the device wakes, has a second try. The sender's log says of a try
  the page did not need that the page closed it before opening a stream. A USB link
  tried before the network is given up after 0.6 s, with one try.
- **A new link beside a silent one.** A link that brings nothing for 1 s while the
  page runs, 3 s or more after its first picture, is not closed. The page opens the new link it would have opened in its
  place, held once its session opens and before its stream, and keeps reading the old
  one (`src/standby.rs`). The old link is kept, and the new one closed, if it brings
  data before the new session fails or within 1 s of the new session opening: a phone's
  Wi-Fi that dozes for a few seconds then costs no handshake, no new first picture, and
  the sender keeps its session. Otherwise the new link takes over, or, if its session
  failed, the page links again as after any link that failed. In stalls of 2 to 5 s
  made by dropping every packet (`scripts/short-stall-test.cjs`), the old link answered
  0.05 to 0.9 s after the network came back. The sender's log says of a new link the
  page did not need that the page closed it before opening a stream. Over a WebSocket,
  the link is opened again at once, as before.
- **Chrome's hold on failed sessions.** Chrome counts each WebTransport session of a
  page that fails, or that the page closes after Chrome sent it, against that page (the
  tab's document and its workers) for five minutes, and holds each new session of the
  page before sending it: 10 ms doubled for each session counted, up to a minute, times
  a random factor from 0.5 to 1.5. A session closed while held was never sent, and the
  next waits behind it. So the page never gives up a session itself: the browser
  settles each, within 4 s of sending it (a safety limit of 2 minutes ends one it never
  settles). A page that gives up its sessions sooner than Chrome holds them never
  reaches a computer that was away a minute, while a new tab does at once. The page
  counts its
  sessions that did not open (`src/throttle.rs`); seen again, back online, or tapped
  *Connect again* while Chrome would hold its next session a second or more, it starts
  again as a new page, which Chrome holds nothing against, and links at once. A
  computer away for a while is otherwise reached within the hold, about 15 s after a
  minute away.
- **Spaced from their start.** A link that closes before the sender's first record is
  followed by the next 2 s after it *started*, not after it closed
  (`routes::wait_before_next`). A phone's first link, given up after 1.5 s and followed 2 s
  later, held its first picture back 3.5 s.
- **Saying what to check.** After 10 s looking for the computer, the page no longer
  just says it reconnects: it says it cannot find the computer, to check that Vitral
  still shares and that both are on the same Wi-Fi, with one button, *Connect again*,
  while its link keeps trying.
- **The local network permission.** The page tells its link side what Chrome answers
  (`granted`, `prompt`, `denied`) as it starts and whenever it changes: the steps it
  reports say `local network prompt`, so that a first link held by the question can be
  told from one lost on the way. Once the answer becomes yes, a link waiting to be tried
  again is tried at once; after a refusal, the page reloads.
- **Preparing the screen.** Between the greeting and the first picture the page says
  that the computer is preparing the screen: a computer that makes a monitor for a new
  device (Windows, `windows.md`) may take seconds. The page takes an output's size with
  the first frame of it, so that it keeps what it showed until then rather than black,
  and its `first picture` step is that frame, not the output's announcement.

### Choosing where the page comes from

Senders take `--web-page`:

- the address of the published page, `https://vitral.sh/receiver/`, which the
  application gives its senders by default;
- the address of a copy the user publishes themselves (see *Hosting the page
  yourself*);
- `local`, the default of a sender run on its own: the QR code points to the page the
  sender serves itself, over plain HTTP, and nothing is loaded from any website.

The sender serves its own page in every case, at `http://<computer>:<port>`. That page
is not a secure context, so on another device it has neither WebCodecs nor
WebTransport: it works over a WebSocket, without video, and video areas travel
losslessly. It is also the fallback where the website cannot be reached or the browser
lacks WebTransport.

## Load on the website

The website serves static files: the page and its WebAssembly, about 600 KB. A device
downloads them once and keeps them; afterwards it asks only whether a newer version
exists. There is no program and no database on the website, and the stream of a screen,
several megabits per second, never reaches it. Ten thousand devices cost the website
about 6 GB once, which a content delivery network serves from its own copies.

## Security analysis

| Threat | Effect | Protection |
|--------|--------|------------|
| Someone changes the published page (through the website's hosting, its domain, or the account that publishes it) | Devices that load the changed page while it is published could show its author their screens and pass their input: the page runs the handshake and decrypts the picture, so the link's encryption does not stop it | Prevention: hardware keys or two-factor authentication on every account that can change the website, its CDN or its domain, and publication only by the project's automated build from the repository, never by hand. Detection: each release lists the SHA-256 of every file, and the build is reproducible (see *Auditing*). Avoidance: `--web-page local`, a page hosted by the user, or a native receiver. A content security policy limits what injected code could load, but whoever controls the server also controls that policy, and the page must reach any local address, so it does not protect against this threat. |
| The website learns where devices connect | Privacy | Like any website, it sees the public address of each device that loads the page. The sender's local address and fingerprints are in the fragment, which browsers do not send. The page loads nothing from other sites and has no analytics. |
| Another web site reaches the sender through the browser | Seeing or controlling the computer | Chrome asks the user before a public site reaches the local network, and grants it to that site only. The sender accepts sessions only from the page's origin. Without the fingerprints a page cannot complete the TLS handshake, and without pairing it cannot complete the Vitral handshake. |
| Someone photographs the QR code | Learns the computer's address and certificate fingerprints | Not enough to connect: pairing still needs the code shown at the time, and only paired devices connect afterwards. |
| An attacker on the local network | Reading or changing the stream | TLS to the certificate named in the QR code, and Noise inside it. Unlike today's plain HTTP page, the page itself cannot be replaced on the local network. |
| The website is unavailable | New devices cannot load the page | Devices that loaded it keep their copy. The sender's own page still works, without video. |

The one risk this design adds is the first: trust in the published page, the same
supply-chain risk as any web application that handles secrets in the browser. It
replaces a risk of the sender's own page, which anyone controlling the local network
could replace. A user who accepts neither can host the page themselves, use
`--web-page local` without video in the browser, or use a native receiver.

## Auditing

Everything the website serves is built from this repository:

- `crates/vitral-web/`: the receiver page, compiled to WebAssembly, with its JavaScript
  in `crates/vitral-web/www/`.
- `website/`: the project website, which publishes the receiver page under `/receiver/`.
- `.github/workflows/`: how both are built.

To check the published page:

1. Check out the release tag and build the page with `scripts/build-web.sh`, with the
   Rust toolchain and the `wasm-bindgen` version named in the build files.
2. Compare the SHA-256 of each built file with the list published next to the page
   (`/receiver/files.sha256`) and with the files the website serves.

The build is meant to be reproducible: the same sources and tools give the same bytes.
Until that is checked in continuous integration, a difference must be reported as an
issue so that it can be explained.

### Hosting the page yourself

The page is static: any HTTPS server can serve the files `scripts/build-web.sh` produces.
A sender started with the origin of that page accepts sessions from it, and its QR code
points to it. An organisation can thus run Vitral without depending on the project's
website.

## Browser support

| Browser | WebTransport with certificate fingerprints | To check |
|---------|---------------------------------------------|----------|
| Chrome and Edge, desktop and Android | Supported | The local network permission prompt, from Chrome 147 |
| Safari, iPadOS and iOS | WebTransport since Safari 26.4; reports on certificate fingerprints disagree | On a real iPad |
| Firefox | Supported; earlier versions had bugs in the fingerprint check | On a current version |

## The page's corner menu

The page's controls float over the picture, which they never resize: a pixel V in the
bottom-right corner (`www/menu.js`). A tap opens a menu, a press of half a second opens or
closes the device's keyboard (a bar fills on the V), and nothing done on the V reaches the
computer. Up to four pins above the V, chosen in the menu and kept in the browser's
storage, open the keyboard, move the sound, go to the next tab (Ctrl+Tab) or go full
screen. How transparent the V and its pins are is chosen in the menu, from 15 % to 90 %
visible (60 % at first), and kept with the pins; they are opaque while pressed or with
the menu open.

The menu is a panel by the V, at most 420 pixels wide and 85 % of the screen high, that
scrolls within; on a phone held upright it leaves a margin on both sides, on a short
screen, a phone held sideways, it stands beside the V, up to 600 pixels wide, and on a
wide screen held sideways, as a tablet's, it is up to 720 pixels wide. Where the panel is
wide enough (520 pixels) its sections stand in two columns: *Quick* and *Keys* on the
left, the pins, the transparency and the tab shortcuts on the right, or, where the
computer offers *Screen* and its windows, those on the right and the rest on the left. It
names the computer, as it introduced itself, and the screen's rate, and offers:

- *Quick*: *Sound here*, the keyboard, full screen (left from here, a tap on the picture
  no longer brings it back until asked for here) and the pen (Auto, On or Off; it says
  when a pen was seen), only where the computer takes a pen. The tiles shown fill
  their rows, with no empty cell, whichever show.
- *Keys*, on a touch screen while the computer takes input (`www/keys.js`): Esc, Tab
  and the arrows, as a cluster, and *Copy*, *Paste*, *Undo* and *Select all* (Ctrl+C,
  Ctrl+V, Ctrl+Z, Ctrl+A), the keys a phone's keyboard lacks. The page has no row of
  keys over the keyboard: the menu opens over the device's keyboard, the V standing
  right above it, and leaves it open (nothing in the menu takes the focus from the
  keyboard's field); while the keyboard is open the keys come first, across the menu on
  a phone held sideways, and a key leaves the menu open.
- The pins, the transparency, and shortcuts sent as keys: Ctrl+Shift+Tab, Ctrl+Tab,
  Alt+Tab, Win+D.
- *Screen*, where the computer offers it: what this screen shows now, then two choices
  side by side. *Extend*: a screen of its own, with its size (Auto, 100 to 200 %) and
  whether it is the main screen (the taskbar there), each only where the computer lets
  this device change it, and its resolution. *Mirror*: a
  copy of another screen, one of the computer's monitors or another device's, chosen
  from a list (the main one at first), at that screen's resolution.
- The computer's open windows, where it offers them: each with its screen, *Bring*,
  which brings it here, and the other screens.
- *Disconnect*, and a link to support Vitral.

Three fingers that tap the picture open or close the keyboard. The texts follow the
browser's language, among the 18 the page speaks, English otherwise.

The same page runs over HTTPS from the website and over plain HTTP from a sender. Over
plain HTTP it is not a secure page, and the browser withholds what needs one: the menu
then has no *Sound here* (no WebCodecs nor `AudioWorklet`), the page links over its
WebSocket only, cannot keep the screen on (the screen wake lock), and offers neither the
camera's scanner nor its own install button. Full screen works on both, where the browser
has it (not on an iPhone).

Hooks for the computer's windows and screens, all of whose data comes from the computer
and shows as text only; the page feeds them from the protocol's window list (spec
section 5.21, [`bring-windows.md`](bring-windows.md)), through `src/page/windows.rs`:

- `windows.js`: `setWindowsAvailable(available)`, `setWindowList(windows, screens)`
  (`windows`: `[{ id, title, screen }]`; `screens`: `[{ id, name, here }]`) and
  `onMoveWindow(handler)`, `handler(windowId, screenId)`; the list stays hidden until a
  sender offers it.
- `screen-mode.js`, shown with the same offer: `setScreenOptions({ mode, mirrorOf, scale,
  primary, screens, canScale, canPrimary, integerScale })` (`mode` `'extend'` or
  `'mirror'`; `scale` `'auto'` or 100, 125, 150, 175, 200, only 100 and 200 with
  `integerScale`; `screens`: `[{ index, name, primary, isThisDevice }]`; the size shows
  only with `canScale`, the main screen only with `canPrimary`), or
  `null`; the user's
  choices call `requestScreenMode('extend')`, `requestScreenMode('mirror', index)`,
  `requestScale(value)` and `requestPrimary(on)`, which reach the handlers given to
  `onScreenModeRequest`, `onScaleRequest` and `onPrimaryRequest`.
- `textFieldFocused(focused)`, exported by the receiver's module, and
  `Page::text_field_focused` in `src/page/menu.rs`: the computer says a text field has
  focus, or none has, and the keyboard opens or closes.
- `pen.js` uses the receiver module's `setPenMode`, `penMode`, `penTaken` and `penSeen`,
  and its `vitral-pen` event, where the module has them; elsewhere the pen tile keeps
  its choice for itself. The tile shows only while `penTaken()`, which the page learns
  from the computer's second word of features (`PEN`, spec section 4.2.1).

## Publishing

How the website and the receiver page are published:

- **Where.** The whole of `vitral.sh` is served by GitHub Pages, published from
  the project's repository: the website (`website/`) at the root, and the receiver page
  (`crates/vitral-web/`) under `/receiver/`, the address senders already use
  ([`DEFAULT_PAGE`](../crates/vitral-transport/src/web.rs)). Nothing of Vitral is then
  served by any other server, and every published file can be traced to a commit of
  the repository, which anyone can check.
- **How.** `scripts/build-pages.sh` builds both with the pinned tools and writes
  `/receiver/files.sha256` and `/CNAME`, which names `vitral.sh`; the *Pages* workflow (`.github/workflows/pages.yml`),
  started by hand, runs it and publishes the result. Nobody uploads files by hand.
- **Downloads.** The same workflow copies the packages of the newest release under
  `/download/` (`vitral-windows-x86_64.zip`, `vitral-linux-x86_64.tar.gz` and their
  `SHA256SUMS`), which the website's Download section links to: the same files as the
  release, with the same SHA-256, signatures and provenance ([releasing.md](releasing.md)).
  They are never committed. The run's "Publish the downloads", unticked by
  default, must be ticked for them to be published; without it the site is published
  alone and the section says they are coming.
  `PAGES=target/pages node scripts/web-test.cjs` tests the built site served over HTTPS
  from another origin, as the website serves it.
- **One origin, one rule.** The website and the receiver page share an origin, so they
  share the browser's storage, where the page keeps the device's private key and its
  paired computers. The website therefore **never loads code from another origin**: no
  analytics, advertising, chat widgets or embedded social buttons. Links to other sites
  are fine; scripts from them are not. This holds today and is written in
  [`website/README.md`](../website/README.md).
- **Headers.** GitHub Pages does not set custom headers. The receiver page carries its
  content security policy in a `<meta>` element, and refuses to run inside a frame
  with a check of its own (`www/main.js`), since `frame-ancestors` cannot be given that
  way. Opened over HTTPS without a computer's address, it asks for the QR code.
- **DNS.** In the DNS of `vitral.sh`: the apex points to GitHub Pages, with the `A` and
  `AAAA` records GitHub documents for an apex domain (or an `ALIAS` to
  `<account>.github.io`, the GitHub account that owns the repository), and `www` is a
  `CNAME` to `<account>.github.io`; none of them proxied, so that GitHub can obtain the
  certificate. `vitral.sh` is the custom domain in the repository's Pages settings,
  verified in that account's Pages settings with the `TXT` record GitHub gives, so that
  no one else can publish a page under it; *Enforce HTTPS* is turned on.
- **Moving to another repository** of the same account changes neither the DNS nor the
  verification: the domain is removed from the old repository's Pages settings and
  added to the new one's, and GitHub obtains a new certificate within minutes. The
  address, and what browsers keep for it, stay the same.
- **Accounts.** Every account that can publish to the repository or change the DNS uses
  two-factor authentication, preferably a hardware key.
- **Default.** The application gives its senders the published page; a sender run on
  its own defaults to `local`.

## Steps

1. Done: a WebTransport listener in the senders (`vitral-transport`, feature
   `webtransport`), with the certificate schedule, `--web-page` and the QR code.
2. Done: the WebTransport link in the browser receiver, the sender's address kept for
   the next visit, and the fallback to the WebSocket after three links that bring
   nothing (eight once a link has worked), where the sender served the page.
3. Trying it on real devices: Chrome on Android, Safari on an iPad, Firefox.
4. Publishing, as above, with a reproducibility check in continuous integration.
5. Done: the sender tells a connected page the fingerprints of its upcoming
   certificates.
