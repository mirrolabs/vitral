# Several screens on one receiver

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** in development. The protocol, the senders (`vitral-display` on GNOME, Sway
and Hyprland, `vitral-windows`) and the native receiver (`vitral-receiver --monitors`)
are done and tested on headless Sway; real monitors on a board, GNOME and Windows have
not been tried yet (*What needs hardware*, below). The protocol part is in
[`spec/protocol-v0.md`](../spec/protocol-v0.md), section 5.19.

## What it does

A board with several HDMI ports, such as a Raspberry Pi 4 or 5 (two) or an Orange Pi 5
Plus (three), with a monitor on each, becomes that many monitors of the computer, as a
display adapter with several ports does: each monitor a screen of the computer's
desktop, of its own size, the computer's windows moved from one to another as between
any of its monitors.

```sh
vitral-receiver --monitors --listen 0.0.0.0:7420      # on the board
vitral-display --connect board:7420                    # on the computer
```

- The receiver lists its monitors through its windowing library and opens one window
  full screen, without borders, on each, which shows the output of that monitor's
  screen.
- It announces them all to the sender (`Screens`): each with an identifier, its size in
  pixels, its scale and its place among the board's monitors, the primary one first.
- The sender makes one monitor of its desktop per screen, of the screen's size: the
  first where it puts a device's monitor anyway, the others side by side to its right,
  left to right in the order of the board's monitors. It remembers them by device: a
  board that comes back gets the same ones.
- A monitor plugged in or out is followed: the receiver looks at its monitors every 2
  seconds and announces them again when they changed; the sender then closes the link,
  connects again, and makes what the screens now need. A monitor
  whose screen is no longer announced stays, as a device's monitor stays when the device
  leaves, until the device comes back with it.
- One link carries every screen: one encrypted connection, one pairing, one keyboard and
  mouse. The mouse goes from one monitor to the next as on the computer; keys go to the
  screen the pointer last moved on.
- The browser receiver announces one screen, as before, and a native receiver without
  `--monitors` shows the first output in one window.

## The protocol

`Screens` (`0x06`, receiver to sender), with the capability `SCREENS` (bit 23): 1 to 16
screens, each `id` (`u16`), `width` and `height` (`u32`), `scale` (`u16`, percent, 50
to 400), `x` and `y` (`i32`). Every sender announces the bit, as it does `SCREEN_SIZE`; a
receiver announces it only when it is several screens. Nothing changes for older peers:
without the bit, a receiver says its main screen's size with `ScreenSize`.

A sender that makes a screen for each sends it as the output whose identifier is the
screen's `id`. One that makes a single screen, or shows one it has (`--mirror`,
`vitral-compositor`, `vitral-demo`), sends its outputs as before, and the receiver shows
an output that matches no screen on its main screen. Version 0 has no way to remove an
output from a link, so screens that change start the link again.

## The sender

`vitral-sender::split` splits the link of a receiver of several screens into one
`ConnectedReceiver` per screen, in placement order, so that each is served by the thread
of a screen of its own (`screen::serve`) exactly as a receiver of one screen is:

- **Writing.** The parts share the link's writer; each message goes whole, so messages
  of different outputs interleave between messages, which the receiver composes per
  output on each output's own `Commit`.
- **Reading.** A thread routes what the receiver sends: acknowledgements, checks,
  pointer motions and fingers by their output; requests for key frames by their layer
  (part `k` numbers its layers from `16 k`); keys, buttons, the wheel and typed text to
  the part the pointer last moved on; the sound asked for, reports and screens announced
  again to the main part, the first.
- **Engines.** Each part has an engine of its own, already greeted with the receiver's
  `Hello`: its own frames, flow control and video layer.
- **The rate.** A link has one rate (`rate::Shared`), fed by the acknowledgements of
  every part, with the bytes of all of them on their way. Each part sizes its frames,
  and its video's bit rate, by its share of it, by need, as water fills vessels: a part
  that needs less than an even share, a still screen, gets what it sent of late, and the
  parts that change share the rest evenly. A link of one screen takes the whole rate.
- **The cursor.** A link has one cursor: of the parts' cursor messages, only those of
  the part whose screen the pointer is on go, so that another screen hiding its cursor
  does not hide it.
- **Leaving.** The main part closes the link when it goes, and only it tells the sender
  that the receiver left, so that a sender that connects to its receiver connects again
  once, not once per screen.

On Linux, `vitral-display` adds a monitor for each other screen of a device, of its
size: on GNOME a virtual monitor of its screen cast, which GNOME places and its
Settings arrange; on Sway and Hyprland a headless output, moved right of the one
before. `--width` and `--height` still give a device one monitor of that size. On
Windows, `vitral-windows --extend` asks Vitral's display driver for one more display per
other screen (the next free slot), gives it the screen's mode, and puts it right of the
display before it on the desktop.

## The receiver

- `--monitors`: the monitors winit lists, the primary one first (on Wayland, which names
  none, the leftmost), the others left to right; at most 16; each window full screen on
  its monitor, opened once its output has a picture; the speaker button on the main
  screen's window. Closing any window ends the program.
- `--screens 1920x1080,1280x1024@125%+1920+0` announces those screens instead: each in a
  window of its size, or, with `--headless`, nowhere. With `--snapshot PATH`, each
  output's picture is written to `PATH` with `-OUTPUT` before its extension.
- Every output's frames are acknowledged, shown or not.

## Tests

- `cargo test -p vitral-proto screens`: `Screens` round trips, its bounds, and the
  placement order.
- `cargo test -p vitral-sender --features video split`: where the receiver's messages
  go, the one cursor, the screens remembered by device and place, and a receiver of two
  screens over a real link served as two outputs by two screens of their own (stand-ins
  for a desktop's monitors), each of its screen's identifier and size, each showing its
  own picture.
- `cargo test -p vitral-receiver`: a receiver of two screens composes both outputs from
  interleaved frames and acknowledges both; one of one screen shows the first only;
  monitors as screens, `--screens`, which output each screen shows, and the snapshots'
  names.
- `scripts/several-screens-test.sh`: in a headless Sway session, `vitral-receiver
  --headless --screens 800x600,640x480` and `vitral-display --connect`; the sender must
  add two headless outputs of those sizes, the second right of the first, and once still,
  each output the receiver composed must be its monitor's picture, byte for byte.

## What needs hardware

- A Raspberry Pi 4 or 5 with a monitor on each HDMI port, and an Orange Pi 5 Plus with
  three: that winit lists them all under the board's desktop (labwc or Wayfire on
  Raspberry Pi OS), that each window goes full screen on its own monitor, and that
  plugging a monitor in or out is seen.
- GNOME: two virtual monitors for one device, and where GNOME puts them.
- Windows: two displays of the driver for one device, and their placement.
- The frame rate of two or three screens over one link on Wi-Fi: each part assumes the
  whole link is its own when it sizes its frames.
