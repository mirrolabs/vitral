# A tablet's pen

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

A tablet with a pen (an Android tablet with its stylus, an iPad with an Apple Pencil, a
Windows tablet) shows a computer's screen in the browser, and its pen works on the
computer as a pen of its own: drawing programs (Krita, Photoshop, OneNote, Whiteboard,
Paint) get its pressure, its tilt, its rotation where the pen measures it, its barrel
button and its eraser, and see it hover where the tablet does.

## On the wire

The receiver sends `Pen` (`0x5f`), receiver to sender, only when both peers announced
`PEN` (bit 1 of the second word of features, which both send in `Features` once both
greetings announced `MORE`, spec section 4.2.1) and `INPUT` (spec section 5.13):

| Field | Type | Meaning |
|-------|------|---------|
| `output` | `u16` | The output the pen is over. |
| `phase` | `u8` | `0` hover, `1` down, `2` move while touching, `3` up, `4` out of range. |
| `x`, `y` | `i32` | Position in the output's pixels, as `Touch`. |
| `pressure` | `u16` | 0 to 65535; 0 unless touching. |
| `tilt_x`, `tilt_y` | `i8` | Degrees, −90 to 90, as the pointer events of browsers and Windows give them. |
| `twist` | `u16` | Degrees clockwise, 0 to 359; 0 when unknown. |
| `buttons` | `u8` | Bit 0 the barrel button, bit 1 the eraser. |

The decoder refuses an unknown phase, a tilt beyond ±90, a twist above 359 and unknown
button bits; the sender closes the link on a `Pen` it did not negotiate or on an
unknown output. There is one pen at a time: no identifier.

## In the page

`crates/vitral-web/src/pen.rs` turns pointer events into the pen's phases;
`src/page/pen.rs` reads them from the browser:

- A pointer the browser calls a pen (`pointerType === "pen"`) goes as `Pen` when the
  computer takes one; otherwise, and with any other pointer, the page does what it did
  before (a pen is a mouse there, a finger a mouse or a touch).
- The tip touches while `buttons & 1`, the eraser while `buttons & 32` (button 5); the
  barrel button is `buttons & 2`. A pen that moves without them hovers; `pointerleave`
  takes it out of range, as does leaving the picture while hovering. A pen dragged off
  the picture while touching stays at its edge.
- Every sample the browser measured goes: those it coalesced into a `pointermove`
  (`getCoalescedEvents()`), and, where the browser has it, each as soon as measured
  (`pointerrawupdate`, whose later `pointermove` is then left).
- Palm rejection: while the pen touches, and for 500 ms after it was last heard of,
  fingers are ignored; when it touches, fingers already down are taken back (`Touch`
  phase 3), so what a resting palm began has no effect.
- `touch-action: none` stays: the browser scrolls and zooms nothing under the pen.

The page's menu switches it through hooks that `vitral_web.js` exports, as it exports
`start` to `www/main.js`:

| Hook | Does |
|------|------|
| `setPenMode(mode)` | `"auto"` (the default: a pen goes as a pen where the computer takes one), `"on"` (one finger goes as the pen too, for a stylus the browser takes for a finger), `"off"` (a pen is a mouse or a finger again). `true` and `false` are `"on"` and `"off"`. A pen near the picture goes away first. Returns the mode. |
| `penMode()` | The mode: `"auto"`, `"on"` or `"off"`. |
| `penTaken()` | True if the computer shown takes a pen. |
| `penSeen()` | True once a pen was used on the page. |

The window hears a `vitral-pen` event when one of these changes. The mode lasts while
the page is open; the menu keeps it if it should last longer.

## In the sender

The engine checks each `Pen` (`vitral-engine`, `input.rs`) and remembers the output a
pen is in range on, to take it away when the link ends. `vitral_engine::pen` makes the
pen ready to deliver, whatever delivers it:

- **Order.** `Pen` turns what arrives into the steps a tablet's own driver gives: a
  pen that touches while away first hovers; one that hovers or goes away while touching
  first lifts; a pen that moves or lifts without touching is ignored. Tilts and twist
  are brought within their ranges, and the pressure is 0 unless the pen touches.
- **Thinning.** Pen samples sample faster than a sender may deliver. Where several
  wait to be played, `thin` keeps the latest of a pen hovering and the latest 8 of one
  touching (the points of a stroke since the page's last picture, so a stroke keeps its
  shape while the sender keeps up); it never drops a touch, a lift or a departure.

## Platforms

| Sender | Pen | How |
|--------|-----|-----|
| Windows 10 1809 and later (`vitral-windows`) | Yes: pressure (0 to 1024), tilt, rotation, barrel, eraser, hover | A synthetic pen device: `CreateSyntheticPointerDevice(PT_PEN, 1, …)` and `InjectSyntheticPointerInput` with a `POINTER_PEN_INFO` (`vitral-win32::pen`). |
| Older Windows | No | The device cannot be made: the sender does not announce `PEN`, and the pen is a mouse or a finger. |
| GNOME (`vitral-display`) | No | Mutter's remote desktop interface (`org.gnome.Mutter.RemoteDesktop`) injects a pointer, a keyboard and touches, and no tablet tool; libei, the input emulation library that may follow it, has no tablet device either. |
| KDE Plasma 6 (`vitral-display`, `kde`) | No | KWin's fake input (`org_kde_kwin_fake_input`) gives a pointer, buttons, a wheel, keys and touches, and no tablet tool. |
| Sway, Hyprland, other wlroots compositors (`vitral-display`, `wlr`) | No | Their protocols for virtual input give a pointer (`wlr-virtual-pointer`) and a keyboard (`virtual-keyboard`); no virtual tablet protocol exists for them. `tablet-v2` carries a tablet from the compositor to its programs, not into the compositor. |
| `uinput`, any Linux desktop | Not used | A virtual tablet through `/dev/uinput` would deliver pressure everywhere, but needs root or a group with write access to it; Vitral runs in user space only. |
| `vitral-compositor` | No, for now | Its own Wayland compositor could hand a pen to its programs through `tablet-v2`, a possible extension. |

A sender announces `PEN` only where the programs get the pressure; elsewhere the page
sends the pen as before.

On Windows, the input thread (`vitral-windows`, `input.rs`) thins what waits, puts it
in order and plays each step at the position clamped to the monitor shown, as fingers
are (`pen.rs`). Windows takes a pen not heard of for a while as gone: while it touches
and stays still, it is said to be there again every 100 ms. A touch, a lift or a
departure that the system refuses makes a new device, and the next touch starts anew;
a refused move is a point less. The flags of each step:

| Step | `pointerFlags` |
|------|----------------|
| Hover | `INRANGE \| UPDATE` |
| Down | `INRANGE \| INCONTACT \| DOWN` |
| Move | `INRANGE \| INCONTACT \| UPDATE` |
| Up | `INRANGE \| UP` |
| Out | `UPDATE` (not in range) |

`penMask` is always `PRESSURE | ROTATION | TILT_X | TILT_Y`; `penFlags` holds `BARREL`,
`INVERTED` for the eraser end and `ERASER` too while it touches.

## Tests

- `vitral-proto`: round trips of every phase and of the edges of every range, and what
  the decoder refuses (`src/wire/tests/pen.rs`).
- `vitral-engine`: the order of steps, the clamping and the thinning (`src/pen/tests.rs`);
  a pen needs `PEN` negotiated and a known output, and goes away with the link
  (`input.rs`).
- `vitral-windows`: the player with a pen that records what it is given: a stroke in
  order inside its monitor, held still and said again, refused steps, a burst thinned,
  the pressure as Windows takes it (`src/pen/tests.rs`). The Windows calls are checked
  by `cargo clippy --target x86_64-pc-windows-gnu -p vitral-win32 -p vitral-windows`.
- `vitral-fuzz`: the `input` harness (and `fuzz/fuzz_targets/input.rs`) plays hostile
  input against the engine and the pen's order and thinning.
- `vitral-web`: the page's pen logic, natively (`src/pen/tests.rs`).
- `node scripts/pen-test.cjs`, after `scripts/build-web.sh` and
  `cargo build --release --bin vitral-demo`: Chromium's own pen events (with pressure,
  tilt and twist) on the page of a `vitral-demo --accept-pen`, which prints the `Pen`
  it gets: phases in order with their values, the eraser and the barrel button, a palm
  ignored while the pen draws and fingers back after it, `setPenMode("off")`; and,
  with a sender that takes no pen, a pen that clicks as before.

What only a real pen shows: the pressure and tilt reaching Krita, Photoshop, OneNote and
Paint on Windows; hover on tablets that report it (Apple Pencil on recent iPads, Samsung
S Pen); the eraser end and the barrel button as each browser reports them; palm
rejection with a hand on the screen; and a stroke's smoothness over Wi-Fi.
