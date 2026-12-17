# Windows that move, on GNOME

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** design note, built. A small GNOME Shell extension, shipped with Vitral and
installed per user, lists the windows; without it, GNOME's monitors work as before and a
moved window goes as pixels. What needs a real GNOME desktop is listed at the end.

## The goal

As on Sway, Hyprland and Windows ([`window-moves-windows.md`](window-moves-windows.md)):
a window dragged across a monitor should travel as "these pixels moved from here to
there" (`LayerCopy`, 33 bytes with its frame) and the strip it uncovered, not as the
whole window again with every picture of the drag. The sender already knows how: with
each picture it is told where the windows are (`Latest::set_windows`, or
`Latest::set_stacked_windows` with the stacking order), compares that with where each
receiver has them, and asks the engine to copy each moved window, which it does only
where the copy brings the picture's pixels (`screen/serve/copies.rs`). Where the list is
stacked and a window is partly covered, the parts the windows above it leave visible
are copied (`screen/moves/covered.rs`). What GNOME lacked is the list.

## What GNOME offers

`vitral-display` records GNOME's monitors through Mutter's screen cast
(`org.gnome.Mutter.ScreenCast`, pictures through PipeWire) and drives them through its
remote desktop interface. Neither says where windows are. The damage areas the screen
cast sends with its pictures are in the whole desktop's coordinates and are not used
(`capture.rs`); they say what changed, not what moved.

## The options

### (a) `org.gnome.Shell.Introspect`, `GetWindows`

GNOME Shell's own introspection interface. Read from GNOME Shell 46
(`js/misc/introspect.js`):

- It answers only callers on an allow list, the GTK and GNOME portal backends
  (`org.freedesktop.impl.portal.desktop.gtk` and `.gnome`), or any caller when the shell
  runs in its unsafe mode (a development setting). Any other program gets
  `AccessDenied`.
- For each window it gives the application, title, class, client type, whether it is
  hidden or focused, and its frame's **width and height**: not where it is, so a move
  cannot be seen at all.
- It lists windows as a dictionary keyed by window, application by application: no
  stacking order.
- It lists only normal windows and dialogs, not menus or tooltips.

So it cannot serve, even for an allowed caller. Rejected.

### (b) A GNOME Shell extension shipped with Vitral

An extension runs inside GNOME Shell, in JavaScript, for one user, with no root, and
sees what the shell sees: every window's frame rectangle (`Meta.Window.get_frame_rect`,
the frame without the shadow a client draws around it) and the window actors in
stacking order, menus and tooltips among them (`global.get_window_actors()`).

- **For.** Exact places in the compositor's own coordinates, and the stacking order, so
  that partly covered windows have their visible parts copied as on Windows. No change to
  the protocol, the engine or the receivers; the same path as Sway and Hyprland.
- **Against.** It must be installed and enabled once per user, and GNOME on Wayland
  loads a newly installed extension only at the next login. It must follow GNOME Shell's
  extension format (ES modules, GNOME 45 and later). A user may have extensions turned
  off.

### (c) Moves found in the pictures alone

No window list: the sender compares each picture with the one before and finds areas
that moved, which would also serve X11 desktops and compositors with no list. Measured
with a prototype (not shipped), on one core of the 2.1 GHz Xeon of the development
machine, for a 1280x800 window of text-like content dragged on a 2560x1600 desktop:

| Step, per picture | Time |
|-|-:|
| Bounding box of what changed (the sender finds it already) | 1.9 to 2.7 ms |
| Displacement: 32 distinctive 8x8 blocks of the new picture searched in the old within ±16 pixels, each voting | 0.25 ms |
| the same within ±32 / ±48 / ±64 pixels (fast drags, dropped pictures) | 1.0 / 2.7 / 3.1 ms |
| Area that moved by it, compared by rows of 16 pixels | 0.5 ms |
| Keeping the changed area of the previous picture, which the sender overwrites today | about 0.5 ms (a 4 MB copy) |

That is 1.3 to 4 ms of one core per picture of a drag, 8 % to 25 % of a core at 60
pictures a second, on top of the comparison the sender already makes. The cost is
bearable; what it does not give is:

- **Which window.** A displacement and an area are not a window: where a receiver lags
  by several frames (flow control), moves have to be chained into a track with an
  identity of its own, which a drop or a redraw breaks; a window list gives each window
  its place in every picture, and each receiver is compared with it directly.
- **What is above it.** Without a stacking order, a partly covered window cannot be cut
  around what covers it; its copy is refused where what covers it exceeds a quarter of
  the sampled rows.
- **Flat areas.** A plain background or an empty document matches at any displacement
  and must be told apart from the content that moved; text and edges vote well,
  gradients and photographs less so.

It is the way for desktops that give no list at all (X11 without a window manager that
lists, other compositors), and fits behind the same interface (a list of moved
rectangles with identities, given with each picture). Not built now.

## Choice: (b), the extension; (c) later, where no list exists

The extension gives what Sway's and Hyprland's sockets give, and the stacking order
besides, for a small piece of code, read-only for this purpose (it now also lists and
moves windows for a device that asks, [`bring-windows.md`](bring-windows.md)). Detection from pictures would be a
fallback for desktops without any list, and is left for later; on GNOME it would
duplicate the extension at a cost in CPU, with less information.

### The extension

`crates/vitral-display/gnome-extension/vitral-windows@mirrolabs.com/`: `metadata.json`
and `extension.js`. When enabled, it takes the session-bus name
`com.mirrolabs.Vitral.Windows` and exports one object, `/com/mirrolabs/Vitral/Windows`,
whose methods answer only Vitral's own `vitral-display`: the caller's process must run
an executable listed in `~/.config/vitral/gnome-extension-callers`, which
`vitral-display` writes with its own path when it starts; any other caller is refused.
The method for window moves is:

```text
com.mirrolabs.Vitral.Windows.GetWindows(x at) -> a(tiiuu)
```

the windows shown (actor visible, not minimized), **topmost first**: Mutter's window
identifier, then the frame's x, y, width and height in the compositor's coordinates, as
they were at `at` (microseconds of the monotonic clock), or as they are now for 0. To
answer for a moment just past, it keeps the last 16 frames each window took, with when
it took them (Mutter's `position-changed` and `size-changed`): a quarter of a second of
a drag. The other methods list the windows Alt+Tab switches between (`ListWindows`),
move one of them to a monitor, as the user could (`MoveWindow`, the only method that
changes anything, for [bringing a window](bring-windows.md) to a device), give the
monitor of a focused text field (`TextFocus`), and give the cursor's picture
(`GetCursorSprite`) and its position, over a local socket while asked
(`WatchCursor`). The extension sends nothing by itself, and stops answering when
disabled (on the lock screen, GNOME disables user extensions). The shell's
own top bar, notifications and overview are not windows and are not listed: a copy that
would bring them along is refused by the engine's check, or corrected by the update that
follows it, as any copy is.

**When the picture was taken.** The sender asks with each picture, as the Sway and
Hyprland senders ask their compositor, but not for where the windows are now: for where
they were when GNOME took the picture, which PipeWire's buffer header says (`pts`,
nanoseconds of the monotonic clock; the sender asks for the header with the cursor). A
list read when the picture arrives is too late: on the development machine (four cores,
busy with other builds) a picture arrived 6 to 45 ms after it was taken, 11.5 ms in the
middle, while the pointer had moved the window again; the place a picture shows was
often neither the place listed with it nor the one listed with the picture before (the
two the sender tries, `Seen::places`), and 63 of 104 copies of a drag were refused. Asked
for the moment of the picture, all 78 copies of the same drag were taken. A list pushed
by the shell at each change would spare the call, but would come through D-Bus while the
picture comes through PipeWire, in either order, and say no more.

The call is made only when a picture arrived, and GNOME sends pictures only when
something changed: a still desktop costs nothing. Measured on the same machine with 20
windows open, a call took 1.5 ms in the middle (2.6 ms for nine in ten) while a window
was dragged on a monitor added for the receiver, 3.5 ms (5.8 ms) on a mirrored one: time
the thread that receives the pictures waits (GNOME Shell's own share of it was not
measured apart). These figures come from a run with the calls timed by hand, not from the
test.

### From the compositor's coordinates to the monitor's pixels

`vitral_sender::gnome::windows` (`on_monitor`, `placement`, with unit tests):

1. **Where the monitor is.** A mirrored monitor's stream says it in its `Parameters`
   property (`position` and `size`, in the compositor's coordinates; seen on GNOME 46:
   `position (1280, 0)`, `size (1024, 600)`, `output-name Meta-1`). A monitor added for a
   device (`RecordVirtual`) says neither on GNOME 46; its connector is found in the
   display configuration when it appears (`added_monitor`, as already done to check where
   GNOME put it), and its place and size there (`GetCurrentState`: the logical monitor's
   position, and its mode divided by its scale where the layout is logical, turned where
   it is rotated). The place is read again every five seconds, for a monitor rearranged in
   Settings, and at once when the picture's size changes.
2. **Scale.** The picture has the monitor's pixels; the compositor's coordinates are
   logical pixels where GNOME lays out monitors so (scaled monitors, fractional scaling),
   physical ones otherwise. The ratio of the picture's size to the monitor's size in the
   compositor's coordinates covers both, without knowing which: 2 for a monitor at 200 %
   in a logical layout, 1 in a physical one.
3. **Each window**: its edges, less the monitor's corner, times that ratio, rounded edge
   by edge (so that two windows side by side stay side by side at 150 %); windows not on
   the monitor are left out, the order kept. The list goes to
   `Latest::set_stacked_windows`.

Without the extension, or while it does not answer, the list is empty (asked again
every five seconds), and the log says once how to install it.

### Installing and enabling it

Vitral's application installs or updates it by itself on GNOME, at every start, with
`vitral-display --update-gnome-extension`, and says to restart or log out once
([`bring-windows.md`](bring-windows.md)); `install.sh` does the same. By hand:

```sh
vitral-display --install-gnome-extension
```

writes the two files, built into the program, into
`~/.local/share/gnome-shell/extensions/vitral-windows@mirrolabs.com/` (or under
`$XDG_DATA_HOME`), adds the extension to `org.gnome.shell enabled-extensions` with
`gsettings`, and says to log out and back in once: GNOME Shell on Wayland reads new
extensions only when it starts. It says so if the user turned extensions off
(`disable-user-extensions`). No root, nothing outside the user's own files and settings.
`gnome-extensions uninstall vitral-windows@mirrolabs.com` removes it;
`gnome-extensions disable` turns it off. The same two files can be installed by hand, or
by a package into `/usr/share/gnome-shell/extensions/`. `metadata.json` lists GNOME
Shell 45 to 51; it was run on 46.

## What it saves

Measured by `scripts/gnome-drag-test.sh` (below): a 100x30-character terminal (600x416
pixels) dragged by its title bar 150 pixels right and 40 down in two seconds, on a
1024x600 monitor; the bytes the receiver got from the start of the drag to 1.5 seconds
after it ended, compressed as sent (LZ4 or Zstandard):

| Monitor, run | With the extension | Without | Fewer |
|-|-:|-:|-:|
| Added for the receiver (about 36 pictures a second), first run | 36 216 | 3 646 677 | 100 times |
| the same, second run | 42 435 | 3 948 583 | 93 times |
| Mirrored (headless GNOME sends it about 8 pictures a second), first run | 59 314 | 584 931 | 10 times |
| the same, second run | 13 293 | 665 714 | 50 times |

On the mirrored monitor each picture moves the window farther, so each uncovers a wider
strip, there are fewer pictures to save on, and the figures vary more from run to run.
In a run with every copy logged, all the copies of the drag on the added monitor were
taken.

## Verified here, and to verify on a GNOME desktop

- **Unit tests** (every system): reading the stream's `Parameters`, placing windows
  from the monitor's corner, at 200 % and 150 %, keeping only those shown on the monitor
  in their order, and the installer's update of the enabled extensions.
- **End to end**, `scripts/gnome-drag-test.sh`, in a headless GNOME Shell 46 (Ubuntu
  24.04) with two virtual monitors, its settings in memory: the extension loads and
  lists the terminal; on a mirrored monitor right of the first (placed by the stream's
  parameters) and on a monitor added for the receiver (placed by the display
  configuration), the drag costs less than a quarter of the bytes with the list, and the
  receiver ends with exactly the picture it ends with without it (on the added monitor;
  a mirrored monitor of the headless GNOME sends a few pictures a second while the
  pointer moves, and not always the last of a drag, with or without the extension);
  without the extension, the log says how to install it.
- **On a GNOME desktop**, with a real login:
  - `--install-gnome-extension`, a log out and in, and the extension listed as enabled
    in the Extensions application; then a drag of a window on a device's monitor with
    `--stats`, against the same drag after `gnome-extensions disable
    vitral-windows@mirrolabs.com`.
  - A monitor at 200 % and at a fractional scale (125 %, 150 %), with and without
    *Fractional Scaling* in Settings (the logical and the physical layout), and a
    rotated one: copies must still be taken (`--stats`: few bytes while dragging).
  - Windows of X11 programs (through Xwayland), whose frame GNOME draws, and windows
    with a shadow of their own (GTK 4, libadwaita): the frame rectangle leaves the
    shadow out, as on Windows; the band of shadow that changes at both places is sent.
  - A window dragged under another kept on top, and under a menu.
  - GNOME Shell 45 and 47 to 51, which `metadata.json` names but which were not run
    here; the extension uses only interfaces that have not changed since 45.
  - The extension's cost in a session with many windows: the time GNOME Shell spends
    answering, part of the time of a call measured here, and the frames it keeps.
  - That PipeWire's `pts` stays the monitor's monotonic clock on GNOME 45 and 47 to 51
    (without it, windows are listed as they are when the picture arrives; with another
    clock, as they were at a wrong moment: either way more copies are refused, none is
    wrong, since the engine checks each).
