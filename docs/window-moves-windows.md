# Windows that move, on the Windows sender

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** design note for level 2 of [`windows.md`](windows.md). Approach (b) is
recommended and built; what it needs verified on a Windows desktop is listed at the end.

## The goal

A window dragged across a monitor changes every pixel it leaves and every pixel it
covers. Sent as pixels, the whole window travels again with every picture of the drag.
The receiver already has the window: what should travel is "these pixels moved from
here to there" (`LayerCopy`, [`spec/protocol-v0.md`](../spec/protocol-v0.md) section
5.7, 33 bytes with its frame) and the strip the window uncovered.

## What existed before

- **Capture.** `vitral-windows` takes pictures through Windows Graphics Capture
  (`capture/graphics.rs`), or by reading the screen at a steady pace (`capture/read.rs`).
  It does not use desktop duplication: no `IDXGIOutputDuplication`, so no move
  rectangles (`GetFrameMoveRects`) and no duplication dirty rectangles. Windows Graphics
  Capture reports dirty regions on Windows 11; the sender uses their bounds only to read
  less of each picture back from the graphics card.
- **Window list.** With each picture the sender already lists the windows
  (`capture/window_list.rs`, through the `xcap` crate: `EnumWindows`, the frame without
  its shadow, `DWMWA_EXTENDED_FRAME_BOUNDS`, cloaked windows left out) and gives the list
  to `Latest::set_windows`, as the Sway and Hyprland senders do.
- **Copies.** For each receiver, `serve/copies.rs` compares where each window is with
  where that receiver has it, asks the engine to copy the window's inside
  (`copy_if_moved`, which copies only if three of every four sampled rows match the new
  picture), and cuts the area to send along the copies (`moves::split`). The copied area
  is always compared again, so a wrong copy is corrected, never kept.

So approach (b) below was already in place, in a first form. What it lacked:

1. **Torn rectangles.** `xcap` reads each of `x`, `y`, `width` and `height` with a call
   of its own: a window dragged between two of them gives a corner from one moment and
   the other from the next, a place it never had, and the copy is refused.
2. **No stacking order.** A window under another one, or under the taskbar, is copied
   with the pixels of what covers it. Where those cover more than a quarter of the rows
   the engine samples, the copy is refused and the whole window goes as pixels.
3. **Cost.** About a dozen calls per window and picture (class name, style, process,
   title of tool windows, cloaking, four frame reads, minimized), for every window of
   every monitor.

## The approaches

### (a) Desktop duplication move rectangles

Desktop duplication (`IDXGIOutput1::DuplicateOutput`, then `AcquireNextFrame`,
`GetFrameMoveRects`, `GetFrameDirtyRects`, `ReleaseFrame`) hands over, with each frame,
the rectangles the system moved (a source point and a destination rectangle) and those
it redrew, relative to the frame acquired before.

- **For.** Exact in time: a move rectangle describes the picture it comes with, where a
  window list is read a moment after the picture and may be one place ahead (the sender
  tries both places today).
- **Against.**
  - A second capture path: a Direct3D 11 device on the adapter that drives the monitor,
    the duplication, a staging texture, mapping it, and the recovery from lost access
    (mode changes, the secure desktop, full-screen programs); about ten new calls in
    `vitral-win32`, each with pointers into the system's memory, and every failure mode
    Windows Graphics Capture already handles for the sender today (`capture/graphics.rs`).
  - Moves are relative to the previous frame, while each receiver lags by its own number
    of frames (flow control, section 4.3): moves would have to be composed per receiver,
    and a chain broken by a redraw would have to be dropped. Window places compare
    directly with what each receiver has.
  - Whether the system reports a drag as a move, and for which windows and versions, is
    not something the documentation promises; it has to be measured.
  - The number of programs duplicating an output at once is limited.
- **Saves.** At best the same as (b): a copy and the uncovered strip.

### (b) Window rectangles from the Windows API, per picture

`EnumWindows` lists the top-level windows in their stacking order, the topmost first.
For each visible one, `DWMWA_EXTENDED_FRAME_BOUNDS` gives its frame without the shadow,
in physical pixels whatever the monitor's scale (the program declares itself aware of
each monitor's scale); `DWMWA_CLOAKED` says whether it is hidden by the composition
(another virtual desktop, a suspended app); `IsIconic` whether it is minimized; and its
extended style whether it is a click-through overlay (`WS_EX_LAYERED` with
`WS_EX_TRANSPARENT`), which covers nothing. The list goes to `Latest::set_windows`, as
Sway's does.

- **For.** Built on what exists and is measured on X11 (`scripts/windows-drag-test.sh`);
  no change to the protocol, the engine or the receivers; five calls per visible window,
  on its handle and this program's memory; every copy is checked by the engine.
- **Against.** The list is read a moment after the picture (handled: both places are
  tried); windows that draw their own shadow or a translucent background (Mica, Acrylic)
  change where they go (handled: when copies stop paying, what moves goes as video,
  `Latest::frame_sent`).
- **Saves.** Below.

### (c) One protocol layer per top-level window

Each window recorded apart (Windows Graphics Capture records a window even when it is
covered), sent as a layer, placed and stacked with `LayerPlace`; a move is then one
`LayerPlace`, and the receiver already has what the window uncovers.

- **Against.**
  - A capture session per window, its picture kept on the graphics card and compared
    apart; every window sent whole when it appears, covered parts included, and kept up
    to date while covered.
  - Layers are opaque (XRGB8888). Shadows, rounded corners, translucent backgrounds,
    menus, tooltips and the shell's own surfaces cannot be recorded apart or shown over
    other layers without a new per-pixel alpha or mask in the protocol, and would stay
    in a screen layer above the windows' that cannot be partly transparent.
  - The desktop's background and icons as a bottom layer, and the stacking order kept
    exact while windows open, close and are raised.
- **Saves over (b).** The uncovered strip (about 13 000 pixels a picture below) and
  the shadow band, if the receiver drew shadows itself. Not worth it while (b) leaves
  that little.

## Recommendation: (b), with the window list read in one piece and the stacking order

1. **The list from `vitral-win32`** (`top_windows`): one `EnumWindows`, then for each
   visible window its frame read once, whether it is cloaked, minimized or a
   click-through overlay. `capture/window_list.rs` keeps the windows shown on the
   monitor, in its pixels, in stacking order (`on_monitor`, tested on Linux), and gives
   them with `Latest::set_stacked_windows_with_classes`. On Linux, where the sender is tested on X11,
   `xcap` lists them as before, without an order.
2. **Copies around the windows above** (`moves::covered`). Where the list is stacked and
   the whole window's copy is refused, the part of the window that the windows above it
   leave visible, where the receiver has it and where it is now, is copied instead: the
   window's inside without each window above and a margin for its shadow, at most eight
   parts, the largest first, each checked by the engine. The whole window is tried
   first, so a copy that passed before passes the same way.

## What it saves: a drag on a 2560x1600 monitor

A 1280x800 window dragged at 600 pixels a second across and 240 down, 60 pictures a
second: 10 and 4 pixels a picture. Bytes are those of the pixels before compression
(4 a pixel, XRGB8888); LZ4 or Zstandard then shrink them by a factor that depends on
the content and has to be measured.

| | Pixels a picture | Bytes a picture |
|-|-:|-:|
| Without copies: the old and new place, 1290x804 | 1 037 160 | 4 148 640 |
| Copy (b): `LayerCopy` | | 33 |
| + the strip uncovered, 10x800 and 1280x4 less their corner | 13 080 | 52 320 |
| + the 2-pixel edge the copy leaves out, 1280x800 less 1276x796 | 8 304 | 33 216 |
| **Copy (b), total, without the shadow** | **21 384** | **85 569** |

That is about 48 times fewer bytes. The shadow Windows draws outside the frame changes
in a band at both places: for a band `S` pixels wide, about 8 320 x `S` pixels more
(33 280 bytes for each pixel of width), to be measured on a Windows desktop.

With a window kept on top over the middle third of the dragged one (300x300), the
whole copy fails the engine's check: before this change, all of the first row (about
4.1 MB a picture). Cut around it, four copies (132 bytes) and the band around the
window above, which the receiver has from where the dragged window was (about 36 000
pixels, 144 000 bytes, with a 24-pixel margin for its shadow), on top of the 85 569:
about 230 000 bytes, some 18 times fewer.

## Verified, and to verify on Windows

- **Here (Linux).** The cutting around windows above, the choice of the windows on a
  monitor and their order, and the copies they make, are unit tests that run on every
  system; the CI workflow's Windows option runs Clippy and the tests on Windows.
- **On a Windows desktop.**
  - That `EnumWindows` gives the stacking order, topmost first: this note relies on it as
    observed behaviour, not as a documented guarantee; and the place in it of the window
    being dragged and of the taskbar.
  - That `DWMWA_EXTENDED_FRAME_BOUNDS` stays in physical pixels on monitors at 125 % to
    200 % and when a window crosses to a monitor of another scale.
  - The width of the shadow band (`S` above) and whether 24 pixels around a window above
    is enough (`moves::covered::SHADE`).
  - The cost of the list per picture with many windows open, and the bytes of a drag
    with `--stats`, against `scripts/windows-drag-test.sh` on X11.
