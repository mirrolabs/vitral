# Sharing a Raspberry Pi's screen

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

A Raspberry Pi with Raspberry Pi OS can share its desktop with Vitral: a phone,
a tablet or a computer opens the page the Pi serves, shows the Pi's screen and
drives it with its fingers, mouse and keyboard. This is the other way round
from [a Raspberry Pi as a screen](raspberry-pi.md), where the Pi shows another
computer's screen.

Since late 2024 the desktop of Raspberry Pi OS is labwc, a Wayland compositor
built on wlroots. `vitral-display` records labwc's monitor through the
screencopy protocol and drives it through a virtual pointer and keyboard, as it
does on Sway and Hyprland. It runs as the desktop's user: no root, no kernel
module, no change to the system.

## What it needs

- A Raspberry Pi 4 or 5 with Raspberry Pi OS (with desktop) on labwc, the
  default since October 2024. An older image on Wayfire or X11 can switch in
  `sudo raspi-config`, Advanced Options, Wayland, labwc.
- `vitral-display` built for the Pi (`aarch64`) and the web receiver beside it:

  ```sh
  sudo apt install build-essential clang pkg-config libpipewire-0.3-dev \
      libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
      gstreamer1.0-plugins-good gstreamer1.0-plugins-bad
  curl --proto '=https' -sSf https://sh.rustup.rs | sh
  cargo build --release --bin vitral-display
  ```

  The web receiver is built on any computer with `scripts/build-web.sh` (it is
  the same for every processor); copy `crates/vitral-web/dist` to a folder
  named `web` beside the program on the Pi, or run the program from the root
  of a checkout that has it.

## Running it

From a terminal on the Pi's desktop:

```sh
vitral-display --web 0.0.0.0:7421
# On the phone or tablet: open http://<the Pi's address>:7421
```

The log says what it found:

```text
vitral-display: labwc adds no monitors for other programs: every device mirrors one of its monitors
vitral-display: recording HDMI-A-1 of labwc
```

The first time, the page shows a pairing code: type it in the Pi's terminal.
`--connector HDMI-A-2` chooses which monitor to mirror where the Pi drives two;
by default it is the first labwc lists.

Started over SSH, the program needs to find the desktop: run it with the
desktop user's `XDG_RUNTIME_DIR=/run/user/$(id -u)` and the name of labwc's
socket there, `WAYLAND_DISPLAY=wayland-0` as a rule. Without labwc's own
variables it then sees a wlroots compositor that lets programs record its
monitors and mirrors it the same way; with `XDG_CURRENT_DESKTOP=labwc` too, it
also uses labwc's keys (below).

## What works

- **Picture.** The monitor is recorded as labwc draws it, pointer included,
  and only what changed is read and sent. The page shows it exactly: the
  sender compares what the device shows with what it recorded and says so in
  its log (`exact: the device shows all ... pixels`).
- **Pointer and keys.** The page's mouse moves, clicks and scrolls on the Pi's
  monitor; keys type on the Pi with the Pi's own keyboard layout.
- **Fingers.** wlroots has no virtual touch screen, so the page turns a tap into
  the pointer's click and a slide into a touchpad's scrolling, as on Sway
  ([`touch-linux.md`](touch-linux.md)).
- **Several devices.** Every device mirrors the same monitor at once.

### A monitor of its own for a device

labwc gives programs no way to add a monitor, but it has actions that add and
remove a headless one, which its user may bind to keys. Where both are bound,
`vitral-display` presses those keys on a virtual keyboard of its own, then
sizes the new monitor to the device and places it right of the others through
the output management protocol, as `wlr-randr` does. Add to the `<keyboard>`
section of `~/.config/labwc/rc.xml` (where there is none, copy
`/etc/xdg/labwc/rc.xml` there first, as labwc then reads only the user's):

```xml
<keybind key="W-A-S-F11"><action name="VirtualOutputAdd" output_name="VITRAL-1" /></keybind>
<keybind key="W-A-S-F12"><action name="VirtualOutputRemove" output_name="VITRAL-1" /></keybind>
```

then `labwc --reconfigure`. Any keys made of Shift (`S`), Control (`C`), Alt
(`A`), Super (`W`) and one of F1 to F12 work; `vitral-display` reads them from
the configuration labwc uses (the `-C` directory it was started with, else
`~/.config/labwc`, else `/etc/xdg/labwc`). The log then says
`adding monitors to labwc, one at a time, through the keys bound to its
actions`.

The first device that connects gets the monitor; the others mirror, as the
keys remove the monitor by its name. The monitor stays while the program runs,
for the device to come back to, and goes when it stops. If labwc adds nothing
when the keys are pressed, the device mirrors and the log says why.

## Video

Exact layers need no video encoder and work everywhere. A video layer, which
sends a playing video at a fraction of the bandwidth, needs one:

- **Raspberry Pi 4** encodes H.264 in hardware through V4L2 (`v4l2h264enc`,
  in `gstreamer1.0-plugins-good`). `vitral-display --list-video-encoders`
  lists it. It codes up to 1920 by 1080; on a larger monitor videos go
  losslessly.
- **Raspberry Pi 5** has no video encoder. By default videos then go
  losslessly, which leaves the processor to the desktop and the video player;
  `--video software` has the processor encode them (VP9 or AV1, where
  GStreamer has them), with half of its cores, so the desktop keeps the others.
- `--video off` sends everything losslessly.

## Limits

- labwc does not tell other programs where its windows are, so a window moved
  is sent again rather than copied by the receiver.
- A rotated monitor (`wlr-randr --transform`) shows rotated on the device.
- Speed has been measured only on x86 machines. A Pi copies each changed
  picture with its processor, which limits how many large changes a second it
  sends.
- The build has been checked for `aarch64-unknown-linux-gnu`, but not run on
  a Pi.

## How it is tested

`scripts/labwc-test.sh` runs labwc headless (software rendering, a 1280 by 720
monitor), `vitral-display` in it, and Chromium on the page, twice. Without the
keys above, it checks that the program finds labwc and mirrors its monitor,
that the page shows it exactly as it changes, that the page's clicks, keys and
right button (labwc's menu) reach the desktop, and that text typed into a
window shows. With the keys bound and labwc reconfigured, it checks that
labwc adds a monitor of the page's size right of its own, that the page shows
it exactly and drives it, that a second device mirrors, and that the monitor
goes when the program stops. It needs `labwc`, `grim`, `wlr-randr`, a built
web receiver and Playwright; `foot` for the window.

What it does not show: speed on a Pi's processor, the Pi 4's encoder, and
Raspberry Pi OS's own configuration of labwc. Those need a real Pi.
