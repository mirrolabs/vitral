# Fingers on a Linux desktop

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

A device's fingers reach a Linux desktop in one of two ways, chosen by what the desktop
offers (`caps::TOUCH`, negotiated per link):

| Desktop | How fingers arrive | What programs get |
|---|---|---|
| GNOME (`vitral-display`) | `org.gnome.Mutter.RemoteDesktop`: `NotifyTouchDown`, `NotifyTouchMotion`, `NotifyTouchUp` on a touch screen of GNOME's | Touches (`wl_touch`), with their own scrolling, fling, zoom and on-screen keyboard |
| KDE Plasma 6 (`kde`) | KWin's fake input (`org_kde_kwin_fake_input`): `touch_down`, `touch_motion`, `touch_up`, `touch_frame` | Touches, as on GNOME |
| Sway, Hyprland, labwc (`wlr`) | No protocol of theirs makes a touch screen: the page turns a tap into the pointer's click (`vitral-web` `touch.rs`), and a slide into its distance (`FingerScroll`, `caps::more::FINGER_SCROLL`), which the virtual pointer plays as a touchpad's scrolling | The pointer, and a touchpad's scrolling (`axis_source` finger, `axis_stop`), with their own fling |

## A finger's slide on a wlroots desktop

Where the desktop takes no touches, the page sends the distance a sliding finger
moved, in the monitor's pixels, rather than wheel steps (`FingerScroll`, spec section
5.13), and the end of the slide when the finger lifts. `vitral-display` plays it through
the virtual pointer as a touchpad's scrolling: `axis` with `axis_source` finger while the
finger moves, then `axis_stop` (`wlr/scroll.rs`). Programs take that as they take a
touchpad's: they scroll while it moves and go on by themselves once it stops, slowing
down from the speed they saw. A finger that touches while they may still go on sends
`axis_stop` alone, which stops them, and does not click, as on a phone.

The distance is divided by the monitor's scale (its mode's size over its size in the
layout, `zxdg_output_manager_v1`), and by how much the program under the pointer
multiplies a touchpad's scrolling, its gain (`wlr/programs.rs`): toolkits make a
touchpad scroll farther than the fingers moved. Sway and Hyprland say which window is
under the pointer and its process; the files that process mapped name its toolkit:

| Toolkit | Gain | How it scrolls a touchpad's distance |
|---|---|---|
| Chromium, Electron | 12 | 10 pixels a wheel step, 120 units a step |
| GTK 4 | 2.35 | times 2.5 in its source; 2.2 to 2.4 measured |
| GTK 3 | (view's height)^(2/3) / 10 | 10 pixels a wheel step, a step of the height to the power 2/3 |
| Others, windows of the X server, labwc | 5.5 | not known: the middle, by ratio, of Chromium's and GTK 4's |

The gain is asked once a slide, at its first move, and said in the log when it changes
(`finger scrolling: process 4242 (Gtk4) scrolls 2.35 times as far`). A page or a sender
of an earlier version, which does not announce `FINGER_SCROLL`, keeps the wheel and the
page's own fling.

wlroots' virtual pointer gives `axis_source` to the axis named last before it, so it is
sent after each `axis` and `axis_stop`: sent first, the first frame of a slide came as a
wheel's.

## The input thread

The receivers' input is played on the desktop in a thread of its own
(`vitral-sender` `played`), as `vitral-windows` plays it in its own. Each message is
queued there as soon as it comes off the link, with the time it came, by a thread of the
receiver's own (`vitral-sender` `at_once`), which checks it as the screen's thread would,
through the engine's input gate (`vitral-engine` `InputGate`). The screen's thread, which
also makes and sends the pictures, then takes note of it (where the hand acts) without
playing it again. A frame being coded or sent never holds input back, and the desktop's
answers never hold the pictures back.

Input waits for the screen's thread, as it did before, while the link takes no input (a
link that only views is refused there, as always), before the receiver's first output,
and from any message that may change what is negotiated (`Features`) or end the link (all
but an acknowledgement of a frame sent and a check that was negotiated, which come all the
time) until the screen's thread has taken it. So input is always checked against what was
negotiated, played in the order it came, and never played after a message that ended the
link. Input the gate refuses ends the link, with the error the screen's thread would have
said, and nothing that comes after it is played. As soon as the screen's thread finds that
a link ends, and before what its receiver holds is released, the thread plays no more of
its input.

The input thread takes what waits in order. A finger's move takes the place of the move
of the same finger that waits before it, and a pointer motion the place of the motion
that waits before it, as they are queued; a finger's touch and lift are never merged or
dropped, nothing is merged across a cancel or any other input (a key, a button), and each
finger's events keep their order. At most 1024 messages wait, with room for 256 more
releases (keys, buttons, fingers lifted); input beyond ends the link that sent it, as a
receiver that holds too many keys does.

On GNOME, the pointer and keys are sent without waiting for GNOME's answer; a finger's
events wait for it. GNOME dates each event when it handles it, not when it was sent, and
programs compute a fling from those dates. Sent without waiting, moves that came while
GNOME was busy (drawing a frame) reached programs in a bunch, a few in the same
millisecond and then none for 40 to 60 ms, which reads as jumps in speed. Waiting for each
answer (well under a millisecond when GNOME is idle) lets the moves that come meanwhile
merge into the latest, which GNOME dates when it takes it. The answer also says when GNOME
refused a finger, which the log counts.

## Where a finger lands

Positions arrive in the pixels of the recorded monitor's pictures. Mutter turns the
position given for a stream into the desktop's coordinates in two ways (Mutter 46 to 49):
a mirrored monitor's stream divides it by the monitor's scale; a stream of a monitor added
for a device (`RecordVirtual`) only adds the monitor's place. So, on a monitor added for a
device and scaled to 150 %, a finger landed 1.5 times as far from the monitor's corner as
it touched, and a drag went 1.5 times as far. `vitral-display` divides those positions by
the scale the display configuration gives the monitor (`GetCurrentState`, read again
every two seconds while input comes), where the layout is logical.

On a wlroots desktop, the virtual pointer's positions are given in the monitor's mode's
pixels, which its pictures have, rather than its size in the layout, which is smaller once
it is scaled.

## The log

While fingers are used, `vitral-display` says every 10 s, as `vitral-windows` does:

```text
vitral-display: touch: in 10.0 s: 3 fingers down (3 ups, 0 taken back), 58 moves
(one every 16.6 ms), 0 merged into a later one; 64 injected, 0 failed; from the link to
the desktop 1.2 ms at the median, 4.2 ms at 95 %, 156.4 ms at most; 1 waiting at most
```

- *fingers down*, *ups*, *taken back*: fingers that touched, lifted, and were cancelled.
- *moves (one every …)*: the moves the device sent, and how often, at the median; a page
  sends one a frame (16.7 ms at 60 Hz).
- *merged into a later one*: moves left out for a later move of the same finger.
- *injected*, *failed*: messages the desktop took, and refused. The first refusal of each
  summary is said on its own line (`touch: the desktop refused a finger: …`).
- *from the link to the desktop*: from the moment the message came off the link until the
  desktop took it (on GNOME, answered it).
- *waiting at most*: how many messages reached the desktop, at most, while one waited.

The first finger of a session waits 150 ms on GNOME, which makes its touch screen then and
tells programs of it only after (`gnome/input.rs`): that wait is the *at most* of the
first summary.

## Measurements

`scripts/gnome-touch-drag-test.sh` (Mutter 46.2, headless, software rendering, a 1920x1080
monitor, fractional scales on, the monitor at 150 %) drags a finger across 60 % of the
monitor in one second from a phone page in Chromium's mobile emulation; a full-screen
window (`vitral-display` example `touch_log`) prints the `wl_touch` events with GNOME's
dates. Before the input thread, then after:

| Mirrored monitor at 150 % | Before | After |
|---|---|---|
| Link to GNOME, median / 95 % | 0.2–0.3 ms / 9–17 ms | 2.2–4.5 ms / 15–25 ms (answered) |
| Waiting at most | 2–3 | 1–2 |
| Motions the program got in the same ms as the one before | 12–30 of 123 | 0–2 |
| Gap between the program's motions, 95 % / most | 39–47 ms / 59–61 ms | 28–37 ms / 38–54 ms |
| Drag travelled, as the program got it | 763 of 768 px | 737–763 of 768 px |

| Monitor added for the phone, at 150 % | Before | After |
|---|---|---|
| A tap at 360,288 of 1200x720 landed at | 360,288 (240,192 expected) | 240,192 |
| Drag travelled | 1.5 times the finger's | 469–477 of 480 px |
| Link to GNOME, median / 95 % | — | 1.1–1.3 ms / 2.9–6.4 ms |
| Motions in the same ms as the one before | — | 0 |

The median from the link to GNOME is longer after: it now includes GNOME's handling of
each finger event, which it did not before (the message was only written to the bus).
What programs get is what counts: their motions are spread as the finger's were, and
the speed over the drag's last 100 ms, which a fling starts from, is the finger's (480
px/s for 480 px/s on the added monitor). With Chromium drawing on the same desktop, GNOME
answers late (31 ms at the median, 91 ms at 95 %), and 14 of 42 moves were merged into a
later one rather than sent to wait behind it.

While a video plays on the monitor, the screen's thread codes each of its frames (VP9 in
software, 15 to 20 ms at the median for 992x544, in a headless GNOME on four processors);
input taken off the link by that thread waited for it. A phone page tapped three times
and dragged for one second, in turn, for 20 s, three runs each, before and after the
input went to the input thread as it came off the link (summaries after the first, whose
most is the first finger's 150 ms):

| Video coded, mirrored monitor | Before | After |
|---|---|---|
| Link to the input thread, median / 95 % | 4.7–8.0 ms / 19–32 ms | 0.1–0.4 ms / 4–11 ms |
| Link to GNOME, median / 95 % | 9.5–12.6 ms / 26–45 ms | 3.8–7.4 ms / 17–28 ms |
| Link to GNOME, most | 38–81 ms | 25–51 ms |
| Moves merged into a later one | 11–20 % | 0–3 % |

On Sway (`scripts/sway-test.sh scripts/touch-drag-test.cjs`, 150 %), a tap on a mirrored
monitor clicked at 384,287 before (256,192 expected) and at 255.9,191.3 after. With the
wheel, the drag reached the program as 56 to 58 wheel events, one every 17 ms, none in
the same millisecond, and the page's fling as some 54 more after the lift. As a
touchpad's scrolling, it reaches `touch_log` as 54 to 57 scroll events from fingers, one
every 17 ms, which add up to 508 to 512 of 512 pixels once multiplied by the gain, then
`axis_stop`, and nothing after.

A drag up 70 % of the monitor in one second, held still before it lifts, scrolled a
program's content, as a part of the finger's travel; then a flick of 25 % of the
monitor in 120 ms, and the same flick touched again 200 ms after it lifted:

| Sway | Wheel (before) | Touchpad's scrolling (after) |
|---|---|---|
| GTK 4 at 150 %, drag | 0.80 to 0.89 | 0.99 (0.93 with a gain of 2.5) |
| GTK 4 at 100 % / 200 %, drag | — | 0.97 / 1.00 |
| GTK 4, flick | the page's fling: 1 s | goes on 280 to 490 px, stops 2.2 to 2.5 s after the lift |
| Chromium at 150 %, drag | 4.49 | 0.98 to 1.00 |
| Chromium at 100 % / 200 %, drag | — | 0.99 / 0.99 |
| Chromium, flick | the page's fling, at 12 times: 1.3 s | goes on 130 to 1100 px, stops 0.3 to 1.9 s after the lift |
| A touch 200 ms after a flick | — | stops both within 100 ms |
| GTK 3 at 150 %, drag (gain 1) | — | 6.12, the gain in the table above |
| labwc at 150 %, drag: GTK 4 / Chromium (middle gain) | as on Sway | 0.43 / 2.17 |

Chromium's fling, from the speed of the last moves before the lift, varies more from one
flick to the next than GTK's. Chromium is the one of Playwright (Chrome for Testing 153,
`--ozone-platform=wayland`), GTK 4.14 and GTK 3.24.

## What programs do with touches

What happens next is the program's: Vitral gives GNOME and KWin touches, and they hand
them to programs as a touch screen's.

- GTK 3 and 4, Qt on Wayland, Chromium and Electron run as Wayland clients
  (`--ozone-platform=wayland`, or `auto`), and Firefox on Wayland, take touches, with
  their own scrolling, fling and zoom, as from a touch screen of the computer's.
- Programs under Xwayland get touches as X input 2 touch events where they ask for them
  (Chromium and Electron under X11 do; Firefox does with `MOZ_USE_XINPUT2=1`); other X11
  programs get the pointer that Xwayland emulates from the first finger: a drag selects or
  moves, it does not scroll, and nothing flings.
- A program that takes only the pointer gets the same emulated pointer under Wayland.
- On Sway, Hyprland and labwc, a tap is the pointer's click and a slide a touchpad's
  scrolling, which programs on Wayland take with their own fling. A slide moves the
  content as far as the finger where the program's toolkit is known (Chromium, Electron,
  GTK 4 and GTK 3 on Sway and Hyprland), and within about 2.2 times of it otherwise (the
  middle gain). Programs under Xwayland get it through the X server, at the middle
  gain; how far they scroll was not measured.
- Chromium drawing in software in a headless GNOME draws a few frames a second, too few to
  fling, so the test checks only that it follows the finger (0.96 to 0.98 of the travel,
  the rest the page's tap slop); its fling is not measured there.

A mirrored monitor reconfigured while it is recorded (its scale or mode changed in
GNOME's settings) is forgotten by GNOME's remote desktop session: each finger is then
refused with "Unknown stream", which the log now counts and says, until the monitor is
recorded again.
