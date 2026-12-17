# Testing

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

Vitral is tested at four levels. The first three run locally before every commit, and
in CI when it is started by hand (Actions > CI > Run workflow), with the parts a change
touches ticked: Linux, the browser receiver, video, fuzzing, and Windows and macOS,
which cost many more Actions minutes. The fourth needs two machines.

| Level | What it checks | How to run |
|-------|----------------|------------|
| Unit and end-to-end tests | Every crate, plus complete sessions in memory and over TCP with every negotiated feature set. | `cargo test --workspace` |
| Fuzzing | Hostile and random input against the decoder, codec, receiver core and whole sessions. | See [Fuzzing](#fuzzing) |
| Loopback | The real `vitral-receiver` and `vitral-demo` programs over TCP on one machine. | `scripts/loopback-test.sh` |
| Two machines | A real network, a real window and your own eyes. | See [Two machines](#two-machines) |

## Fuzzing

The harnesses live in `crates/vitral-fuzz`:

- **`decode`:** the decoder never panics, and everything it accepts encodes back to the same bytes.
- **`codec`:** pixel decoding never panics and returns exactly the declared size.
- **`receiver`:** hostile message streams never make the receiver core panic or exceed its limits.
- **`session`:** arbitrary engine calls. The receiver must accept every message the engine produces and show exactly what an independent reference model predicts.
- **`cursor`:** opening arbitrary cursor datagrams and audio lane records never panics.
- **`input`:** no input from a receiver, however hostile, makes the sender panic, and a pen's steps keep a tablet's order.

They run in two ways.

**Randomised, on the stable toolchain.** This is part of `cargo test` on every platform. Inputs come from a fixed seed, so a failure reproduces exactly. For a longer run:

```sh
VITRAL_FUZZ_ITERATIONS=200000 VITRAL_FUZZ_SEED=7 cargo test --release -p vitral-fuzz -- --nocapture
```

The tests report how much real work was done and fail if a harness stops exercising the code.

**Coverage-guided, with libFuzzer.** This needs a nightly toolchain and `cargo-fuzz`. CI runs each target but `input` for 20 seconds and keeps any failing input as a build artifact.

```sh
cargo install cargo-fuzz
cargo +nightly fuzz run session -- -max_total_time=300      # add --target <host> if needed
cargo +nightly fuzz run decode fuzz/artifacts/decode/<crash-file>   # reproduce a failure
```

## Loopback

`scripts/loopback-test.sh` builds the release binaries and runs a test for every receiver feature set (all, without LZ4, without in-layer copies, without both) and every scenario (`idle`, `typing`, `scrolling`, `drag`, `video`). Each test:

1. starts `vitral-receiver --headless --once`;
2. streams frames with `vitral-demo --frames`;
3. compares the receiver's final picture with the sender's. Both are written with `--snapshot` and must be identical byte for byte.

It prints frame rate, bandwidth and round-trip latency for each case. You can tune it with `FRAMES`, `FPS`, `WIDTH`, `HEIGHT` and `PORT`. It runs in bash on Linux and macOS, and in Git Bash or WSL on Windows.

## Slow links

`scripts/slow-link.py` is a TCP relay that limits bandwidth and adds delay, to see how
Vitral behaves on a link like a busy wireless network. For example, 120 Mbit/s with
10 ms each way:

```sh
cargo run --release --bin vitral-receiver -- --headless --once --listen 127.0.0.1:7601 &
scripts/slow-link.py 7600 7601 120 10 &
cargo run --release --bin vitral-demo -- --connect 127.0.0.1:7600 --scenario video,idle --seconds 10
```

The demo reports how many frames flow control skipped each second. Compare with
`--max-in-flight 0`, which disables flow control: without it, the delay grows for as long
as the link is saturated.

## A USB cable

A pair of virtual interfaces, one end named `usb0`, stands in for a phone or a board on a
USB cable; `USB=<address of usb0>` makes `web-test.cjs` serve on every address and check
that the page links through the cable first and that both sides say so, and
`USB_GONE=1` that a page whose cable answers nothing links through the network. See
[`usb.md`](usb.md#tests).

## The lab: two devices on a crowded Wi-Fi

`scripts/lossy-udp.py` relays UDP as a crowded Wi-Fi does: what the sender sends goes
at a rate shared by every receiver, through a short queue that drops what arrives to it
full, and a share is lost at random. `RELAY=MBIT,QUEUE_MS,LOSS,DELAY_MS` makes
`web-test.cjs` route its WebTransport link through it (with `PAGES`, since the page a
sender serves itself may connect only to that sender).

`scripts/lab-test.sh` runs `vitral-display` on a headless Sway serving a phone (2340 by
1080) and a tablet (2560 by 1600) at once, each on a monitor of its own, over
WebTransport from the website's page (`scripts/build-pages.sh` first), through that
Wi-Fi (`LINK`, default `40,30,0.005,3`). Terminals pouring text open full screen on both
monitors at once and close (`ROUNDS`), then both monitors take a wallpaper of noise at
once, the largest burst a screen makes. One line says how the links fared:

```sh
LINK=20,30,0.01,5 ROUNDS=2 scripts/lab-test.sh
# lab: 2 rounds on 2 monitors: 1 silences of 2 s, 0 links let go, 0 links opened again,
#      3 pauses the pages saw, 2 old pictures, 2 lingering videos, 0 failed checks; ...
```

When a receiver stops answering, the sender's log says what QUIC says of its link: round
trip, congestion window, packets lost and congestion events, and what waits on this side.
Changes to the link are compared by running the lab on each build with the same test
files (`NO_BUILD=1` keeps `scripts/sway-test.sh` from building).

Measured this way, the rate that moves by LEDBAT's law (`vitral-sender::rate`, #197)
against the rule of multiplicative increase and additive creep it replaced, with two
devices on a 20 Mbit/s Wi-Fi losing 1 % of packets, video off, three runs each: mean
frame delay 71 to 78 ms against 77 to 86 ms, frames delivered 663 to 738 against 632
to 688, the worst second 1.4 to 2.1 s against 1.9 to 2.3 s, and stalls alike.

`scripts/focus-test.cjs` measures how soon what a click opens shows on a device while a
large change elsewhere fills the link (the focus, `docs/architecture.md`). One device
(1280 by 800) is served over WebTransport through the same Wi-Fi (`LINK`, default
`40,30,0,3`), from the receiver in `crates/vitral-web/dist` served as the website serves
it; its wallpaper alternates between two pictures of noise (`PERIOD`, default 400 ms),
and a terminal (`scripts/lab/menu.py`) answers each click with a menu of 16 rows by 40
columns where it was clicked. For each of `TRIALS` clicks (default 15), the page's picture
is read in a loop and the test prints the time from the click to the first frame that
changes the menu next to it, and to the frame that shows all of it; then the median and
90th percentile of both. The sender runs with `--video off` (`VIDEO`): with video, the
noise goes as a video layer over the whole screen, and the page's picture, its exact
layers, shows the menu only once the video leaves it. `DISPLAY_BIN` names the build to
measure, so that two builds compare on the same session:

```sh
NO_BUILD=1 LINK=15,30,0,3 TRIALS=50 DISPLAY_BIN=/path/to/vitral-display \
    scripts/sway-test.sh scripts/focus-test.cjs
# focus-test: 50 clicks: first change around the click: median 77 ms, p90 170 ms;
#             whole menu: median 128 ms, p90 592 ms (the page's picture read every 12.3 ms)
```

`scripts/sway-test.sh scripts/bring-windows-test.cjs` checks the window list and the
device's own screen ([`bring-windows.md`](bring-windows.md)): the page's corner menu is
told a terminal on Sway's monitor, brings it to the page's screen, scales that screen,
mirrors Sway's monitor and extends the desktop again; `DISPLAY_BIN` as above.

## Two machines

Any pair works: the receiver runs on Linux (X11 or Wayland), Windows or macOS, and the demo sender runs anywhere Rust does. Both machines need the repository and a stable Rust toolchain from [rustup.rs](https://rustup.rs).

On the receiving machine, open a window and wait for a sender:

```sh
cargo run --release --bin vitral-receiver -- --listen 0.0.0.0:7420
```

On Windows, allow the program through the firewall when asked, or open TCP port 7420.

On the sending machine, use the receiver's address on the local network:

```sh
cargo run --release --bin vitral-demo -- --connect <receiver-ip>:7420
```

The first time two devices connect they pair: the receiver prints a six-digit code and
the demo asks for it. Later connections need no code. Every connection is encrypted.

The demo plays every scenario for five seconds each and prints frame rate, bandwidth and round-trip latency once per second. Both programs log the features they negotiated.

Useful variations:

- **`vitral-receiver --disable lz4,layer-copy,delta`:** see the cost of each feature.
- **`vitral-demo --scenario scrolling --width 2560 --height 1440`:** one scenario at a higher resolution.
- **`vitral-receiver --headless`:** statistics only, without a window.

When reporting results, include both machines, the network (cable, Wi-Fi band) and the logs of both programs.

## Real applications (Linux)

`vitral-compositor` is a Wayland compositor whose screen is a receiver. Start a receiver,
then the compositor with the application to show:

```sh
cargo run --release --bin vitral-receiver -- --listen 0.0.0.0:7420
cargo run --release --bin vitral-compositor -- --connect <receiver-ip>:7420 -- foot
```

Any Wayland application that draws into shared memory works: terminals such as `foot`,
GTK and Qt applications (which fall back to shared memory automatically) and
`weston-simple-shm`. Building it needs `libxkbcommon-dev`. Pointer and keyboard input
in the receiver's window reach the application under the pointer; pass the receiver's
keyboard layout, for example `--keyboard-layout latam`, so keys produce the right
characters. `vitral-receiver --view-only` shows applications without sending input.
The receiver shows the cursor each application asks for (text, pointer, resize arrows)
when the application supports `cursor-shape-v1`, as recent GTK, Qt and `foot` do.

To measure real applications against a flat display, see `scripts/measure-apps.sh` and
[benchmarks.md](benchmarks.md#real-applications).

## Monitor for a Linux desktop

In a GNOME session on Wayland (Ubuntu's default), `vitral-display` asks GNOME for a new
monitor and sends it to a receiver:

```sh
sudo apt install libpipewire-0.3-dev clang    # build dependencies
cargo run --release --bin vitral-display -- --web 0.0.0.0:7421 --width 1920 --height 1080
```

Open the printed address on the receiving device. The new monitor appears in Settings,
Displays, where it can be placed next to the others or set to mirror; move windows onto it
with the mouse. `--mirror` (with `--connector` to choose) shows an existing monitor
instead, and `--view-only` refuses input from the receiver. Like the compositor, it keeps
the monitor when the receiver leaves and sends it again when it comes back.

`--refresh 120` gives the new monitor a higher refresh rate, which shortens the wait for
the next picture at the cost of more work while the screen changes. `--stats` prints,
every second, the pictures sent against the pictures of the screen that changed (`58
frames/s of 60 changed`: a still screen sends none, rightly, and smooth means all of
them), the cursor moves sent, the bandwidth, the time from a
picture's arrival to its sending and the round trip to the receiver's acknowledgement.

On Sway or Hyprland, the same command adds a headless output for each device, right of
the other monitors, and removes it when the device's screen ends or `vitral-display`
stops (one left by a run that was killed goes at the next start). It needs no portal: the
compositor's own socket adds the monitor, screencopy records it with the pointer drawn
in, and a virtual pointer and keyboard, with the seat's keyboard layout, drive it.
`scripts/sway-test.sh` runs a headless Sway session and checks, with a browser, that the
monitor has the device's size and place, that the page shows it exactly, pixel for
pixel, as it changes and as a window moves on it, that the page's pointer and keys reach
it, and that it goes away at the end. It needs `sway`, `grim` and, for the window,
`foot`.
`scripts/sway-test.sh scripts/landscape-test.cjs` (or `scripts/gnome-test.sh
scripts/landscape-test.cjs`) checks that a phone held upright, in Chromium's phone
emulation, gets a landscape monitor of 1600x800, which its page fits to its width, and
that the monitor stays as it is when the phone turns on its side, where the page shows
it pixel for pixel, and upright again.
A tablet's output is scaled to 175 % and a phone's to 150 % (`output NAME scale`, or
Hyprland's monitor rule), and the application may choose another; GNOME lets only its own
settings scale a monitor, so a scale chosen in the application opens its Displays page.

On KDE Plasma 6 (Wayland), the same command has KWin add a monitor for each device
(`Virtual-Vitral-1`, then `Virtual-Vitral-2`, ...), sized to its screen, which the
display settings list like any connected one; KWin removes it when the device's screen
ends or `vitral-display` stops, also when it is killed, as the monitor lasts as long as
its stream. It needs no portal and asks nothing of the user: KWin's screen cast protocol
(`zkde_screencast_unstable_v1`) adds the monitor and records it into PipeWire, the
cursor apart from the picture, and KWin's fake input (`org_kde_kwin_fake_input`) takes
the pointer, the wheel, keys and fingers, on a touch screen. KWin 6.0 to 6.7 offer those
two interfaces only to a program that a `.desktop` file names with
`X-KDE-Wayland-Interfaces`: `vitral-display` writes its own,
`~/.local/share/applications/com.mirrolabs.vitral-display.desktop`, at its start (KWin
6.8 asks it only of sandboxed programs). Scales go through `kscreen-doctor`, and the
user's own monitors keep their mode, scale and rotation when one is added. The windows
are listed and moved through a KWin script ([`bring-windows.md`](bring-windows.md)).
The screen cast needs KWin's OpenGL compositing: KWin refuses it ("Unsupported
compositing type") when it draws with QPainter, as it does without a graphics device.

`scripts/kde-test.sh` runs a headless KWin (its virtual backend, OpenGL through Mesa's
software renderer on a render node) with PipeWire, and checks, with a browser
(`scripts/kde-test.cjs`): that KWin adds a monitor of the page's size; that the page
shows it exactly and shows KWin's cursor as its own pointer; that the window list
names a terminal and a touch program, which come to the page's screen when it asks;
that the page's keys reach the terminal and its finger the touch program; that the
monitor is scaled as the page asks; and that it goes away when `vitral-display` ends.
It needs `kwin_wayland`, `kscreen-doctor`, `pipewire`, `wireplumber`, `foot`,
`weston-simple-touch` and a DRM device (`/dev/dri`). Where there is none, as in a
container, `scripts/kde-vm.sh` boots the distribution's kernel in QEMU, without KVM if
need be, with `vgem` as the render node and the host's own `/usr` as the system, runs
the same session there and the browser on the host (`SLOW=6`; Mesa's `softpipe`, as
`llvmpipe`'s generated code crashes under QEMU's emulation).

On labwc, the desktop of Raspberry Pi OS, every device mirrors labwc's monitor, unless
labwc's monitor actions are bound to keys (`docs/raspberry-pi-sender.md`).
`scripts/labwc-test.sh` runs a headless labwc session and checks, with a browser, both:
mirrored, that the page shows labwc's monitor exactly as it changes (labwc's menu, a
window typed into) and that its clicks and keys reach labwc; with the keys bound, that
labwc adds a monitor of the page's size right of its own, which the page shows exactly
and drives, that a second device mirrors, and that the monitor goes at the end. It needs
`labwc`, `grim`, `wlr-randr` and, for the window, `foot`.

`scripts/display-test.sh` runs a headless GNOME session (Mutter with PipeWire) and checks
both modes with `vitral-measure` as the receiver: text typed on the receiver reaches a
terminal on the mirrored monitor, and the virtual monitor has the requested size. It
needs `mutter`, `pipewire`, `wireplumber` and `foot`.

On GNOME, a moved window is copied by the device once Vitral's GNOME Shell extension
lists the windows: the application installs it for the user (as
`vitral-display --install-gnome-extension` does), and it runs from the next login
([`window-moves-gnome.md`](window-moves-gnome.md)).
`scripts/gnome-extension-test.sh` runs a headless GNOME Shell with a home and settings of
its own: the application must install and enable the extension and say to restart or log out,
GNOME Shell started again must run it, and the application must then no longer say so.
`scripts/gnome-shell-test.sh` runs a browser test in a headless GNOME Shell that runs the
extension, by default `scripts/gnome-mirror-test.cjs`: a phone that extends the desktop
mirrors GNOME's monitor from its menu within 2 s, its own monitor removed, then extends
it again, its monitor landscape and where it was.
`scripts/gnome-drag-test.sh` runs a headless GNOME Shell with the extension and two
monitors, its settings in memory, and drags a terminal with `vitral-measure` on a
mirrored monitor and on one added for the receiver, with the extension on and off: with
it, the drag must cost less than a quarter of the bytes and end with the same picture.
It needs `gnome-shell`, `pipewire`, `wireplumber` and `foot`.

## Windows sender

On Windows, with the web receiver in a `web` folder beside the program:

```sh
cargo build --release --bin vitral-windows
target\release\vitral-windows --web 0.0.0.0:7421 --stats
```

`scripts/windows-drag-test.sh` drags a terminal under mutter on X11, with a receiver
that copies within layers and one that does not: the copies must cut what is sent by a
quarter at least, and both receivers must end with the same picture.

`scripts/windows-test.sh` runs the same program on X11 (Xvfb) with `vitral-measure` as
the receiver: text typed on the receiver reaches a terminal, the picture has the
screen's size, and the receiver is asked to hide its own cursor. It needs `Xvfb`,
`xterm` and `xdotool`. `cargo clippy -p vitral-windows --target x86_64-pc-windows-gnu`
checks the Windows build from Linux. See [`windows.md`](windows.md).

## Web browser

Build the web receiver, then start a sender with `--web` instead of `--connect`:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
scripts/build-web.sh
cargo run --release --bin vitral-demo -- --web 0.0.0.0:7421
cargo run --release --bin vitral-compositor -- --web 0.0.0.0:7421 -- foot   # Linux
```

Open `http://<sender-ip>:7421` on the receiving device. The page shows a pairing code;
type it on the sender. A paired browser needs no code again. If the page is reloaded or
the network drops, `vitral-compositor` keeps the applications running and the page
reconnects by itself and shows them again; with `--connect`, the compositor reconnects
to the receiver every two seconds. The compositor ends when the application it started
exits, or with `--once` when the receiver leaves. Pointer, touch and keyboard input work as in the
desktop receiver.

`node scripts/web-test.cjs` runs the same flow in Chromium through Playwright and checks
that the picture in the browser equals the sender's, byte for byte, and that the second
connection needs no code. `RENDERER=webgl` or `RENDERER=2d` chooses how the page draws,
and `ENGINE=page` keeps the link in the page instead of a Web Worker, as on browsers
without module workers. It runs in continuous integration with the default, with WebGL,
with the link in the page and over WebTransport.

`node scripts/pen-test.cjs` draws on the page with Chromium's own pen events, with
pressure, tilt and twist, and checks that `vitral-demo --accept-pen` gets them as `Pen`,
phases in order, with the eraser and the barrel button; that fingers are ignored while
the pen draws; and that a pen switched off, or sent to a computer that takes none, is a
mouse as before ([`pen.md`](pen.md)).

`node scripts/fullscreen-test.cjs` checks, in Chromium's phone emulation, that the first
tap on the picture makes the page full screen, without the browser's bars; that the
corner menu's *Full screen* leaves it, after which a tap on the picture keeps the bars;
and that the menu brings full screen back.

`node scripts/touch-test.cjs` checks, in Chromium's phone emulation, what fingers do on
the picture: with a sender that takes a mouse, a tap clicks, a slide scrolls and a
finger held still right-clicks; with one that takes fingers (`--accept-touch`), they go
as they are, and two fingers enlarge the picture on the device. The device's keyboard,
opened with its pin beside the corner menu's V, types text and keys without enlarging
the picture; the menu opened over it keeps it open, its *Copy* sends Ctrl+C and two taps
on its ← two Left presses, the menu staying open; and three fingers that tap the picture close it and open it
again, clicking nothing.

`node scripts/menu-test.cjs` checks the page's corner menu
([`browser-link.md`](browser-link.md#the-pages-corner-menu)) in Chromium's emulation of
a phone held sideways (844x390 CSS pixels), with `vitral-demo` printing the input it
gets: a tap on the V opens and closes the menu, and the picture's size, place and scale
do not change, nor does anything reach the computer; a long press, the keyboard's pin
and the page's `textFieldFocused` hook open and close the device's keyboard, the V and
its pins standing right above it (a keyboard made by telling the page what Chrome on a
phone would), with no row of keys; held either way, with the keyboard open, the menu
opens over it without closing it, its *Keys* first and all in sight, and its keys send
theirs while the menu stays open; *Sound here* brings the sound, then mutes it
here; the shortcuts (Ctrl+Shift+Tab, Ctrl+Tab, Alt+Tab, Win+D) and a pin send their
keys, as the demo prints them; the quick tiles fill their rows, with no empty cell; the
pen tile goes Auto, On, Off; the open windows' list and the *Screen* section stay hidden
until the page's hooks give them what a computer would say, then show it, as text, and
ask for what the user chooses (a window's move; extend or mirror, a size, the main
screen); the menu and the windows' list fit a phone and a tablet held either way
(844x390, 390x844, 1280x800, 800x1280), within the screen and its margins, at most 85 % of
its height and 420 pixels wide (600, in two columns, on a phone held sideways), nothing
past their sides; the pins and the transparency chosen show, the V and its pins opaque
while pressed or with the menu open, and both stay after a reload; *Disconnect* closes
the link, which the demo sees, and the page links again only when asked, without a code.
Last, a page opened by a name (`vitral`, mapped to 127.0.0.1), over plain HTTP and so not
a secure page, as a sender's own page on the network: the menu works, without sound.
`SHOTS=DIR` saves pictures of the menu closed with its pins, open, with the keyboard up,
its keys over the keyboard (844x390, 390x844),
the windows' list, the *Screen* section extending and mirroring, the transparency slider,
and the menu and the windows' list at each of the four sizes; `LANG=en` shows the page in
English (Spanish by default). Parts of it are in `scripts/lab/menu-views.cjs` and
`scripts/lab/menu-keys.cjs`.

`node scripts/offline-test.cjs` checks the offline service worker of the hosted receiver
(`www/sw.js`): the page in `crates/vitral-web/dist` is served over HTTPS under
`/receiver/`, as the website serves it; the service worker must cache every file that
`www/files.js` lists, and with the network cut the page must open again from the cache,
every file found, and start. `cargo test -p vitral-web` checks that `www/files.js` lists
every file of `www/`.

`node scripts/page-asks-test.cjs` checks that what `www/main.js` asks before the page
starts reaches the page: the computer's answer to how the page came (here `usb`) is
what the page says once linked, and a browser that denies the local network to a page
reached by a name makes the page say so once the link closes; neither answer is left on
`window`.

`node scripts/viewport-test.cjs` checks, in Chromium's phone emulation (a tablet of
1280x800 CSS pixels, 2 device pixels each, showing a 2560x1600 screen), that the picture
stays pixel for pixel while bars come and go: the window loses 25, 60 and 75 pixels of
its height for 100 ms, then 60 for 1.5 s, and a finger drags across the picture; the
picture's CSS size, scale and pixels must not change, only be cropped, and the page must
not scroll. A turned screen lays the picture out again, with black bands around it.

`node scripts/stall-test.cjs` checks that a page or a video decoder slower than the
link never stops it, over WebTransport: in one run the page draws slowly
(`?slow-page=800`, ms per million pixels), in another its decoder stops handing over
pictures (`?slow-decoder=30&decoder-stops=40`). Every second must carry frames, the page
must keep its first link, keep reading it, answer within a second and keep its
decoder's queue short (`linkState()`).

`node scripts/resume-test.cjs` checks that a page seen again after a while hidden keeps
a link that went on bringing data, as a tab left for another; that one whose link
brought nothing meanwhile, as a phone that slept, opens a new link at once (the demo is
stopped while the page is hidden); and that a short hide opens none. Then, as the
published page links (from another origin over HTTPS, over WebTransport, the link in a
worker), a phone asleep (hidden and frozen) while its computer is away for 40 s: seen
again once the computer is back, the page must reach it within 5 s, though Chrome holds
back the sessions of a page whose sessions failed (`src/throttle.rs`); looking for the
computer longer than 10 s, it must say what to check, with one button that connects at
once.

`node scripts/lost-test.cjs` checks that a page that lost its computer keeps trying to
reach it by itself while it is seen, not while it is hidden, at once when it is seen
again, and connects with no tap as soon as the computer answers again. It also checks
that the page shows one button at a time: only *Scan code* on the first screen, and
while lost only its own *Connect again*, with a quiet link under it that opens the
scanner (Chromium's fake camera).

`node scripts/first-picture-test.cjs` measures how soon the published page shows the
screen over WebTransport, as a phone that scans the QR code: from the code typed to the
first picture on a first connection, from the page's start to its first picture as a
known device (three times, on one link each), and with a sender silent for `LATE_MS`
(4000) between its greeting and its first picture, as Windows is while it prepares a
display, where the page must wait on its link rather than open another. Each time is
printed with the page's own account of its steps and checked against `BOUND_MS` (2000).
`RELAY` sends the link through `scripts/lossy-udp.py`, `CPU` slows the page's processor
as a phone's, `WIDTH` and `HEIGHT` set the demo's screen (640x360), and `DEAD_USB=1`
names first a USB link that never answers.
`SENDER=display scripts/sway-test.sh scripts/first-picture-test.cjs` measures the same
with `vitral-display` in a headless Sway session.

`node scripts/pairing-test.cjs` checks that a pairing nobody completes holds up no
other browser: page A shows a code nobody types; page B, another new device, gets a code
of its own at once; A says its pairing was not completed and offers a new code instead
of trying again by itself; typing B's code pairs B. Senders establish each browser's
link in a thread of its own, sharing the trust store and its limit on failed pairings,
and keep one pairing question open at a time, the newest.

`node scripts/video-cadence-test.cjs` measures how evenly a playing video shows in
Chromium: `vitral-demo` plays the video scene at 30 frames a second with 2 frames in
flight, and the page's decoder hands each picture over 45 ms late (`?late-decoder=45`),
later than the next frame arrives, as a phone's hardware decoder does. The page must
show every decoded picture (`linkState()` counts those closed unseen, `videoCadence()`
those replaced before a present and the time between two shown), and all but one
interval in twenty must stay under 1.6 times the time between two frames. `JITTER=150`
holds what the sender sends for 150 ms every second and `MBIT=5` limits the link's
rate, through a relay in the script; `MEASURE=1` only prints the measures.

The same script checks the film's playout buffer (`docs/video.md`, "A film's playout
buffer"). `JITTER=150 IN_FLIGHT=6 LATE=5 STICKS=0 node scripts/video-cadence-test.cjs`
fails if any interval is over 54 ms once the film played two seconds, and if film mode
began more than once; `FILM=off` plays the same without the buffer, and `WHERE=1` lists
the long intervals. At 30 frames a second the page without the buffer shows one
interval of 150 to 183 ms for each pause of the link, 13 in 13 s, and none with it; at
60 a second with 10 frames in flight, 13 of 117 ms and none. `TAP=5000` clicks on the
screen after 5 s: 35 ms later film mode must be off with no frame waiting, and the film
must begin again later. `CURSOR=moves` has the demo move its cursor at every frame, as
a user at the computer does: no film may begin, and every frame shows as it arrives.
The other runs keep the cursor still (`vitral-demo --still-cursor`).

`node scripts/video-test.cjs` checks video layers in Chromium: `vitral-demo --video
software` sends the picture of its video window as a video layer, AV1 in a first run
and VP9 in a second, encoded with the system's software encoders and decoded by the
browser (WebCodecs). The browser's picture must equal the sender's exactly outside the
video layer, and differ by at most 30 on average per colour channel inside it, since
video coding loses a little (about 9 to 15, depending on the encoder's version; a missing
or wrong picture differs far more). The page runs on `127.0.0.1`, which browsers treat as
secure, the condition for WebCodecs. `ENGINE=page` works as above.

`node scripts/audio-test.cjs` plays the computer's sound in Chromium: `vitral-demo
--audio-tone 440` sends a tone as its sound; the test taps the page's sound pin, beside
the corner menu's V, which brings the sound to the page, and checks what the page's `AudioWorklet` played:
the tone, at its pitch and loudness, with a short buffer; then that a tap mutes it and
another plays it again, and that the page told the demo what it plays. `DEMO`, `DIST`
and `CHROME` name the demo, the page and a Chromium to run instead of Playwright's own.
`TRANSPORT=webtransport` links over WebTransport, where the sound must come on the
audio lane (`LANE=off`: on the link); `LINK=MBIT,QUEUE_MS,LOSS,DELAY_MS` puts
`scripts/lossy-udp.py` on the way, the page then served over HTTPS from another origin;
`PICTURES=1920x1080@30,video` and `HOLD=30` measure the sound behind a crowded link
([`audio.md`](audio.md)).

`node scripts/audio-worklet-test.cjs` runs the page's audio worklet under Node.js, without
a browser, with the globals of an `AudioWorkletGlobalScope` it uses: the sound fades out
before the worklet runs dry, fades in after, and sound dropped past the buffer is
crossfaded, with no step between two samples larger than a fade allows.

`scripts/gnome-test.sh scripts/stale-test.cjs` checks that the page shows no old picture
after a window's animation. A headless Mutter animates no window, so the test draws the
scene itself on one full-screen surface: a textured desktop, a blinking caret and a window
with high-contrast edges, maximized, restored, moved and minimized over 200 ms each. After
each step it reads the page's canvas at every animation frame and compares it with the
scene, tile by tile of 32 pixels: a tile nearer to the picture of before the step than to
the scene, or far from both, is an old picture; one near the scene but not exact is the
video's coded picture. No tile may show an old picture 300 ms after the last change
(`CLEAN_MS`), and all must be exact within 400 ms (`EXACT_MS`). It does not run the window
list's rules, which a headless Mutter does not feed
(`crates/vitral-sender/src/screen/sim/ring.rs` simulates those).

`scripts/gnome-test.sh` runs browser tests of `vitral-display --web` in a headless GNOME
session. `takeover-test.cjs`: a second tab of a device takes its screen back, the first
says so and does not reconnect by itself, and its button takes the screen back.
`tabs-test.cjs`: two tabs of a phone over WebTransport, as the published page links:
tab B, opened while tab A is in the background, gets its first picture within 3 s and
the sender replaces A's link; A says another tab has the screen and does not reconnect;
once B is closed, A takes the screen back by itself, without a reload, and the device
keeps its one monitor; again mirrored while a video plays, where A must still hear why
its link closed. `devices-test.cjs`: two browser profiles, a tablet and a laptop, each pair and get a
monitor of their own screen's size, shown at once; a second tab of the tablet takes the
tablet's screen back while the laptop keeps its own. `gnome-touch-test.cjs`: a phone's
finger drawn across the picture reaches `weston-simple-touch`, which takes no pointer,
so GNOME got touches. `display-video-test.cjs`: GStreamer
plays a moving test picture in a window of the desktop; `vitral-display` must find it
and send it as a VP9 video layer the page decodes, and send its area losslessly again
once it stops. With `HOST` set to an address of the computer, the page is opened over the
network as a Raspberry Pi opens it (`docs/raspberry-pi.md`): the test checks that it is a
secure page and still decodes the video.

`scripts/gnome-touch-drag-test.sh` runs `touch-drag-test.cjs` in a headless GNOME of its
own, with fractional scales on and the monitor at 150 %: mirrored, on a monitor added for
the phone (`VIRTUAL=1`), and in Chromium on Wayland (`CHROMIUM=1`). A full-screen window
of `vitral-display`'s example `touch_log` prints the touch events GNOME gives it; a tap
must land where the finger was, in the monitor's logical pixels, and a one-second drag
must reach it whole, in order, as touches and not the pointer, not in bunches, and as far
as the finger went; `vitral-display`'s touch summary must count at most two messages
waiting (`MOST_WAITING`). In Chromium, the page must scroll with the finger. On Sway,
`scripts/sway-test.sh scripts/touch-drag-test.cjs` (with `touch_log` built) checks that
the tap clicks where the finger was and that the drag reaches `touch_log` as a touchpad's
scrolling, as far as the finger went, ended by `axis_stop`. With `APP=gtk` (a GTK 4
window, `scripts/gtk-scroll-probe.py`; `PYTHON` names a Python with PyGObject and GTK 4)
or `APP=chromium` (Chromium on Wayland), a drag held before it lifts must scroll the
program's content as far as the finger, within 10 %, a flick must go on once the finger
lifts and then stop, and a touch must stop it ([`touch-linux.md`](touch-linux.md)).
`scripts/labwc-test.sh scripts/touch-drag-test.cjs` runs the same on labwc, which does
not say which window is under the finger: there the distance a program scrolls is said,
not checked.

`app-test.cjs` runs the application on that GNOME session: a browser profile, paired
first, reconnects by itself once the application shares the screen, and the application
must show it live, with the QR code; a second profile, a new device, opens the page and
the application must ask for its pairing code. The application saves pictures of
itself at each step (`VITRAL_APP_SCREENSHOTS`) into `target/app-test`.

`TRANSPORT=webtransport` makes `web-test.cjs`, `video-test.cjs`, `audio-test.cjs` and
`stall-test.cjs` open the page with the address the sender's QR code carries, so the browser connects over WebTransport to the certificate
named by its fingerprint, as a page from a website does
([`browser-link.md`](browser-link.md)). Pairing, the picture, video and reconnecting
are checked over that link.

## Native receiver with sound

`scripts/native-audio-test.sh` sends `vitral-demo --audio-tone 440` to a headless
`vitral-receiver --sound here`, which asks for the sound at once and plays it on the
stand-in output that writes what it plays to a file (`VITRAL_AUDIO_OUTPUT=file:...`), as
machines without a sound card do. The file must hold the tone: about 440 rises through
zero a second, at about the loudness sent. `BUILD=debug` uses a debug build
([`audio.md`](audio.md)).

## Several screens on one receiver

`scripts/several-screens-test.sh` runs a headless Sway session in which a headless
`vitral-receiver --screens 800x600,640x480` announces two screens and `vitral-display
--connect`, extending the desktop, must add a headless output for each, of its size, the
second right of the first. Each gets a background of its own; once still, the picture
the receiver composed for each output (`--snapshot`, one file per output) must be its
monitor's, byte for byte. `BUILD=debug` uses a debug build
([`several-screens.md`](several-screens.md)).

## Native receiver with video

`scripts/native-video-test.sh [codec...]` runs a headless Sway session in which
`vitral-display --mirror --connect` sends the monitor to a headless `vitral-receiver` on
this machine, a test video playing in a window, once for each codec (AV1, HEVC and VP9 by
default, with the system's software encoders and decoders). The receiver must say it
decodes the video layer; once the video stops, the picture it composed must be the
monitor's exactly, byte for byte, and its check (specification, section 5.17) must make
the sender log `exact`.

Without a desktop, `cargo test -p vitral-receiver video` feeds a receiver core the
messages of a video layer padded past its output, with stand-in decoders: its pictures
must show clipped to the output, only in the tiles of its mask, not while it is hidden,
and when decoded late, with the next commit; a decoder that keeps failing is given up,
and a 4:4:4 one that fails makes the receiver link again in 4:2:0. The same test codes
pictures with the system's software encoders and composes them through the system's
decoders. `cargo test -p vitral-video` checks which codecs are offered for which
decoders (`offer.rs`: a Raspberry Pi 4 and 5 among them) and that every probe stream
decodes with the software decoders installed.

## Black box

A sender keeps a watch over each device it serves (`vitral-sender`,
`screen/serve/watch.rs`). It compares what the device holds, as the engine mirrors it,
with the screen, in cells of 64 by 64 pixels, outside where the video shows: every
600 ms, and every 250 ms while a cell is behind on a screen of up to 3 million pixels,
or of up to 2.5 million while the video shows, since a look copies the whole screen on
the thread that sends the video's pictures; every second while the video covers the
whole screen and no cell is behind. The log then says:

- `black box: the device shows an old picture at X,Y (WxH) for N ms`: cells that stayed
  behind the screen for half a second or more, with what was waiting to be sent, whether
  rows above the first band were waiting (`screen/serve/pace.rs`), and where the video
  showed. The cells then go again at once, first in the next frame, ahead of what waits;
  the line ends `; sent again` when they were not waiting to go already;
- `black box: X,Y (WxH) caught up after N ms`: the same cells once the device holds them;
- `black box: the video still shows at X,Y (WxH) over a picture still for 2 s`: cells
  where the video layer still shows, a little softer than the exact picture below it,
  although the screen there has not changed for two seconds.

A page opens its link again after 1 s in which nothing arrived (`vitral-web`,
`health.rs`), before the sender's own `no answer for 2.0 s`. When the device closes a
link while frames wait for its answer, the sender says what the link held:
`link: NAME: it ended with N frames unanswered (sent S, acked A), the receiver last heard
from H ms ago; QUIC: ...`. With the page's `link detail` (its last acknowledgement, and
its writes still pending), it tells who waited for whom. Acknowledged up to the page's
last acknowledgement, with frames unanswered: what the sender sent did not reach the
page. Heard from as long ago as the page's own silence: the network carried nothing
either way. Heard from a moment ago, with packets lost: the page's side came back
first, as after a Wi-Fi that dropped out for a second. While nothing is acknowledged
QUIC waits ever longer before it sends again what was lost, and a sender whose pictures
fill what QUIC may have on its way sends nothing else meanwhile, so the silence outlasts
the drop-out by up to half a second or more. In a headless test, a link that carried
nothing either way for 1.1 to 1.2 s (a relay that dropped every packet) gave this,
`nothing arrived for 1.6 s` on the page, and nothing before it from the sender. Acknowledged
below the page's last acknowledgement: an acknowledgement the page sent never arrived.

The watch compares the device with the sender's picture of the screen: a change the
capture left out of that picture is not seen there. `vitral-windows` says such changes
itself, when a whole picture finds one (`capture: a whole picture found a change at
X,Y (WxH) the system did not say`, `docs/windows.md`).

When the user sees something wrong on a device, *Report a problem* in the menu (⋯) of
the application's sharing screen sends the sender the command `seen`. Every device's
watch then says at once what it lacks, however short a time it has: `black box: the user
saw something: N cells of 64 px lack the screen now, within X,Y (WxH), the oldest for N
ms`. The application writes the sender's log to its folder (`vitral-windows.log`,
`vitral-display.log`), which holds these lines next to the rest of the session.

One second later, the application writes a problem report in the same folder,
`vitral-report-YYYYMMDD-HHMMSS.txt` (UTC): its version, the system, how links are
secured, what sharing and receiving do (counts and kinds, no device's name), and the end
of every log of the folder, each sender's and receiver's with the logs of its two runs
before (`.prev.log`, `.prev2.log`: each start of a program moves its log one generation
back, as does a log past 2 MiB; the first line of each says when it started, in UTC) and
`crash.log`, at most 2 000 lines and 512 KiB in all. Network addresses (except loopback
and unspecified ones), keys, certificate hashes and fingerprints, pairing codes, the
user's name, home folder and computer name are replaced by placeholders, numbered so
that one address or key keeps its placeholder (`<ip-1>`, `<key-2>`, `<code>`,
`<user>`, `<home>`, `<host>`). The file manager then shows the file and the browser
opens a new issue, to which the user attaches it. *Report a problem* in the home
screen's foot does the same without the mark, as does the menu when nothing is shared.
The issues page is `ISSUES_URL` in `crates/vitral-app/src/report.rs`.

The watch compares what the sender sent. What the page then draws, the picture in its
canvas, is compared by the exactness check only while the screen is still (section 5.17
of the specification).

## ARM boards (emulated)

`scripts/arm-test.sh` runs `web-test.cjs` with the browser of an ARM board, as on a
Raspberry Pi or an Orange Pi: Debian's Chromium for that architecture, in a Debian root
made with `debootstrap` and run under QEMU's user emulation, driven over the DevTools
protocol (`CDP`). `ARCH=arm64` (the default) is a 64-bit board (Raspberry Pi 3, 4, 5, a
recent Orange Pi); `ARCH=armhf` a 32-bit one (an older Raspberry Pi, an Orange Pi PC).
It checks what `web-test.cjs` checks on the PC (pairing, the picture identical, the local
cursor, reconnecting without a code), and says nothing of speed: emulation is many times
slower than a board, so the demo sends more frames (`FRAMES`) and the test waits longer
(`SLOW`). It needs root, `qemu-user-static` registered for the architecture with the
`F` flag, `debootstrap`, a built web receiver and `vitral-demo`; the root is made once
in `target/arm-root-<arch>` and kept.
