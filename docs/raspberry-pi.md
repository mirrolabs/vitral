# A Raspberry Pi as a screen

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

Any board or computer that runs Linux with a desktop and Chromium can be a
screen of a Vitral sender: a Raspberry Pi, or another single-board computer
such as an Orange Pi. Connected to a monitor or a TV over HDMI, it shows the
sender's screen, extended or mirrored, over Wi-Fi or a network cable. The
sender sees it as one more device; nothing on the board needs to be built.

The board runs the browser receiver (`crates/vitral-web`), served by the
sender itself, so the board and the sender always run the same version.

For the other way round, a Raspberry Pi whose own desktop is shown on a phone
or a tablet, see [Sharing a Raspberry Pi's screen](raspberry-pi-sender.md).

## What it needs

- Raspberry Pi 4 or 5 with Raspberry Pi OS (with desktop), or any other board
  with a desktop and Chromium. A Raspberry Pi 3 works for text and windows;
  videos are smoother on a Pi 4 or later.
- `chromium` (or `chromium-browser`) and `curl`:
  `sudo apt install chromium curl`. Chromium from a snap, as on Ubuntu and the
  Ubuntu-based images of some boards, works too: its profile is then kept in
  `~/snap/chromium/common/vitral-screen`.
- The board and the sender on the same network. A wired network gives the
  lowest latency.

### Other boards

An Orange Pi, Banana Pi, Rock Pi or similar board works the same way with an
image that has a desktop (Debian, Ubuntu, Armbian or the maker's own), HDMI
and Chromium. What the board needs is a browser with WebAssembly; video plays
smoothly on 64-bit boards with four fast cores (an Orange Pi 5, or one of the
same class as a Raspberry Pi 4 or 5). The smallest boards, with little memory
or no HDMI, show text and windows but not smooth video.

## Setting it up

1. On the computer, start sharing. The application, or a sender started with
   `--web`, prints the address of the page it serves:
   `without the website, open http://192.168.1.10:7421`.
2. On the board, from a checkout of this repository or a copy of the script:

   ```sh
   scripts/raspberry-pi.sh http://192.168.1.10:7421
   ```

3. Log out and in again, or reboot. The board waits for the sender, then opens
   its page full screen.
4. The first time, the page shows a six-digit pairing code: type it on the
   computer. The board remembers the pairing, so later it connects by itself.

On Raspberry Pi OS, keep the screen from blanking with
`sudo raspi-config nonint do_blanking 1`.

Give the computer a fixed address on the network (a reservation in the
router), so the board finds it after a restart. To change the address, run the
script again with the new one. To undo it: `scripts/raspberry-pi.sh --remove`.

## Over a USB cable

A Pi 4 or 5 linked to the computer by a cable from its USB-C port (a Pi Zero 2 W, from
its USB data port) gets a link of its own, faster and steadier than Wi-Fi. Set the board
up once as a USB Ethernet gadget, then give the script the computer's address on the
cable first, and its address on the network after it:

```sh
sudo apt install dnsmasq-base
sudo scripts/usb-gadget.sh && sudo reboot
scripts/raspberry-pi.sh http://10.55.0.2:7421 http://192.168.1.10:7421
```

The board opens the page at the first address that answers, and returns to the cable
once it answers again; the page shows "USB" as it links through it. See
[`usb.md`](usb.md), which also covers the native receiver and the power the board draws
from the cable.

## How it works

The script writes `~/.local/bin/vitral-screen` and starts it at login (an XDG
autostart entry, and `~/.config/labwc/autostart` where labwc is the desktop).
`vitral-screen`:

- runs once per login, however many autostarts call it;
- waits until the sender answers, so the browser never opens on an error page;
  given several addresses, opens the first that answers, and, shown from a later
  one, opens the first again once it answers;
- opens Chromium in kiosk mode with a profile of its own in
  `~/.config/vitral-screen`, which keeps the pairing;
- opens it again if it ever closes.

The page comes from the sender over plain HTTP on the local network. Browsers
decode video only on secure pages, so Chromium is started with
`--unsafely-treat-insecure-origin-as-secure` for that one address. The link
itself is encrypted and authenticated by Vitral (`docs/security.md`) whatever
the page's address. `scripts/display-video-test.cjs`, run with `HOST` set to
an address of the computer, checks that a page opened this way is secure and
decodes the video layers.

A mouse and a keyboard plugged into the board control the computer, as they do
from any other receiving device.

The sender lists the board as an "ARM board" (with Chromium, "ARM board · Chrome"),
with a picture of a board in the application: the page names a desktop Linux on an
ARM processor so, by the architecture Chromium tells secure pages, or by the
processor Firefox names in its user agent.

## The native receiver on a board

A board can also run the native receiver, `vitral-receiver`, instead of a browser: the
computer's sender connects to it (`vitral-display --connect <board>:7420`). It is built
on the board, or for it, from this repository:

```sh
sudo apt install libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
    gstreamer1.0-plugins-bad gstreamer1.0-libav libasound2-dev
cargo build --release -p vitral-receiver
target/release/vitral-receiver --listen 0.0.0.0:7420
```

With a monitor on each of its HDMI ports, `--monitors` makes the board that many
monitors of the computer, one window full screen on each
([`several-screens.md`](several-screens.md)).

It plays the computer's sound on the board's default output (HDMI or the headphone jack,
as the desktop's sound settings choose), through ALSA, which PipeWire serves on Raspberry
Pi OS, once its window's speaker button asks for it, or at once with `--sound here`
([`audio.md`](audio.md)).

It decodes video layers with GStreamer, the board's video engine first: on a Raspberry Pi
4 and 5 HEVC through the kernel's stateless decoder (`v4l2slh265dec`, from
`gstreamer1.0-plugins-bad`), on a Pi 4 H.264 through its stateful one (`v4l2h264dec`).
It offers the sender only the codecs the video engine decodes where it decodes any (on a
Pi 5, HEVC; on a Pi 4, HEVC and H.264), so a Pi is never sent AV1, which only its
processor decodes; where no hardware decoder works, it offers what the processor
decodes (`dav1ddec`, `gstreamer1.0-libav`). Its log says, when it starts, which decoder
each codec gets: `vitral-video: Hevc video is decoded by v4l2slh265dec (hardware)`. A
hardware decoder counts only if GStreamer converts its pictures: one whose output
GStreamer cannot read, or that fails, is passed over for the processor's.
`VITRAL_VIDEO_DECODER=avdec` makes the processor decode, to compare.

Not yet verified on a Raspberry Pi: the decoders chosen above, and whether GStreamer on
Raspberry Pi OS converts the pictures of the Pi's HEVC decoder, are what the receiver
expects; the offer follows what actually decodes (`docs/video.md`).
