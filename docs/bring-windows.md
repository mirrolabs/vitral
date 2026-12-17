# Bringing windows, and a device's own screen

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** built. The protocol is in [`spec/protocol-v0.md`](../spec/protocol-v0.md),
sections 4.2.1 and 5.21. What needs a real Windows PC or GNOME desktop to verify is
listed at the end.

## What it does

A tablet or phone used as one more screen of a computer can, from its own menu:

- see the computer's open windows, where each is, and bring one to its own screen
  ("Bring") or send it to any other screen of the computer, a monitor or another
  device's screen; nobody needs to walk to the desk;
- open its keyboard by itself when a finger or a pen on its screen gives a text field
  the focus, never for a field focused with a mouse or a keyboard ("Automatic keyboard",
  which the menu turns off);
- choose for itself how it shows the desktop: its own screen that extends the desktop,
  or a copy of one of the computer's screens (another device's included, such as a
  television copying a tablet's); its own screen's scale (Auto, 100 to 200 %); and,
  on Windows, GNOME and KDE Plasma, whether its screen is the main display (on Windows,
  with the taskbar and Start).

A copy keeps the mirrored screen's own resolution, fitted into the device's screen with
bars where the shapes differ: the computer's monitor never changes its mode for a copy.
The page is told that size, to say so.

## The protocol

All 32 bits of the greeting's features were taken. `Hello` cannot grow: a peer of an
earlier revision closes the link on bytes past its fields or on an unknown message. So
bit 31, `MORE`, says a peer announces a second word of features; when both greetings set
it, each peer sends `Features` (`0x08`) as its next message, and the second word is
negotiated as the first. Its bit 1 is a tablet's pen (`PEN`, [`pen.md`](pen.md)); its
bit 0, `WINDOWS`, covers:

| Type | Message | Direction |
|------|---------|-----------|
| `0x70` | `WindowList` | sender to receiver: up to 16 screens (name, the devices that show it, which is this device's, the main display, made for a device) and up to 64 windows (an opaque identifier, title, application, screen, minimised) |
| `0x71` | `WindowRequest` | receiver to sender: list now; bring a window here; move it to screen *n* |
| `0x72` | `TextFocus` | sender to receiver: a text field has, or lost, the keyboard on this device's screen |
| `0x73` | `ScreenOptions` | sender to receiver: extending or mirroring, which screen of the list, the picture's size, the scale chosen, main display, what may be asked, whole scales only |
| `0x74` | `ScreenRequest` | receiver to sender: extend; mirror screen *n*; scale (100, 125, 150, 175, 200 % or Auto); main display or not |

A device names windows only by the identifiers the sender gave them, and screens only by
their place in the last list: the sender looks both up in its own tables, ignores (and
logs) a name it does not know, and never takes a handle from a device. A sender that
takes no input (`--view-only`) announces neither `WINDOWS` nor `WINDOWS_AFTER_LOGIN`:
the windows' titles, and moving them or changing a device's screen, are for devices
that may control the desktop (`vitral_engine`'s `own_more_caps`).

Bit 4, `INTEGER_SCALE`, is announced by a sender with `WINDOWS`, and by a receiver
that understands bit 3 (`8`) of `ScreenOptions`'s flags. Where both announced it, the
sender sets that flag while its desktop scales a device's screen by whole numbers only
(GNOME without fractional scaling, `bring::Desktop::fractional_scale`), and the page
then offers only 100 %, 200 % and Auto. With a peer that lacks it, the flag is never
sent and the page offers every scale.

Bit 2, `WINDOWS_AFTER_LOGIN`, is announced instead of `WINDOWS` by a sender whose
desktop lists its windows only once the user logs in again: on GNOME, while Vitral's
extension is installed, current and enabled but GNOME has not loaded it yet
(`vitral-display`'s `extension::after_login`, asked only when the extension does not
answer). With it, the page's corner menu keeps "Open windows ›", and the list says in
one dim line, in the 18 languages, *Restart or log out once so GNOME loads Vitral's
helper. Everything else already works.*; opening it sends a `WindowRequest` of action `0`, the only message of
the five a receiver may send then. The sender answers with no list: it writes
`vitral_transport::log_lines::WINDOWS_AFTER_LOGIN` for the application, which then says
the same on the computer. A receiver or sender of an earlier revision does not announce
the bit, and the window list is simply not offered, as before.

## The sender: `vitral_sender::bring`

What each desktop says goes through `bring::Desktop`: its monitors, the windows a user
switches between, how to move one to a monitor, where a text field has the keyboard, and
whether the program scales a device's screen or makes it the main display. A `Desk`,
shared by a program's screens:

- looks at the desktop every 300 ms while a device that takes the list is connected,
  and at once when a device asks or a window moved;
- gives windows identifiers of its own, kept while the window lives;
- holds a changed list until it held for one look, or for 2 s at most, so that a title
  that changes many times a second, or a window dragged, does not send a list each look;
- says a text field lost the keyboard after a second look, so that the keyboard does
  not close between two fields;
- moves the windows asked for, on a thread of its own;
- asks again every 5 s a desktop that does not answer (GNOME without the extension), and
  offers the list to the devices that connect while it answers.

Each screen tells the main part of each link the list as it sees it (its own monitor
marked), how that device shows the desktop and the size of its picture, and whether a
text field has the keyboard on its monitor; and it answers that device's requests.

**A device's own choices** are done as Vitral's application has them done: the request
becomes the application's command for that device, `mode DEVICE extend`, `mode DEVICE
mirror MONITOR`, `scale DEVICE PERCENT|auto`, or `primary DEVICE on|off`, given to the
program as if typed (`vitral_sender::order`), and a line tells the application, which
takes it as its own choice for the device (shown in its window, and remembered in its
`devices` file for extending or mirroring, so that the next start does not undo it):

```text
vitral-windows: device FINGERPRINT asks to extend the desktop
vitral-windows: device FINGERPRINT asks to mirror MONITOR
vitral-windows: device FINGERPRINT asks for a scale of PERCENT %
vitral-windows: device FINGERPRINT asks for the scale of its kind
vitral-windows: device FINGERPRINT asks to be the main display
vitral-windows: device FINGERPRINT asks no longer to be the main display
```

A request that changes nothing, a screen not of the list, or a scale or main display
not offered (or asked by a device that mirrors) is ignored and logged; so is a request
from a link that was not offered the list. The page says in the sender's log what its
menu asks (`the receiver says: vitral: the menu asks to mirror screen 0`), and why a
request it could not send was not sent. A device that extends the desktop onto the only
monitor listed is told so in the log (`nothing to mirror`), and its menu says that the
computer has no other screen to see in place of an empty list.

On GNOME the monitors are listed from its display configuration (`GetCurrentState`). A
monitor whose current mode GNOME does not mark, as a laptop's panel under some graphics
drivers, is listed at its preferred mode's size; one with no mode at all is left out,
and said once in the log.

## The platforms

| Desktop | Windows listed and moved | Text focus | Scale | Main display |
|---------|--------------------------|------------|-------|--------------|
| Windows | yes | UI Automation, else the system's text cursor | yes | yes |
| GNOME | with Vitral's extension | the input method's focus | yes, through its display configuration (100 % or 200 %, or fractional scales where they are on) | yes, through its display configuration |
| KDE Plasma 6 | yes, through a KWin script | no | yes, through `kscreen-doctor` | yes, through `kscreen-doctor` |
| Sway | yes, through its socket | no | yes | no (no main display) |
| Hyprland | yes, through its socket | no | yes | no |
| labwc, other wlroots | not offered: no way to move a window to an output | | | |

**Windows** (`vitral-win32::windows`, `vitral-windows/src/bring.rs`). The windows are
those Alt+Tab shows: visible, titled, not cloaked (another virtual desktop, a suspended
app), not palettes, owned windows or windows that never take the foreground unless
marked as an application's, and not Vitral's own; with their program's file name.
Moving one: only a window listed again just now, to a monitor listed now; shown in its
normal state, centred within the work area and no larger, maximised again if it was,
placed again if it resized itself for a monitor of another scale; without waiting on its
program (`ShowWindowAsync`, `SWP_ASYNCWINDOWPOS`), so that a hung program holds nothing
back. To take the foreground, Windows requires that the program sent the last input: it
sends one that changes nothing first, a zero mouse motion, then `SetForegroundWindow`;
where Windows still refuses, the window is above the others of its monitor and its
taskbar button flashes. The main display (`vitral-win32::primary`): every monitor moves
by as much as the new main one is from the origin, so that their arrangement stays; the
user's own main display comes back when the device asks, as soon as it leaves, before its
monitor is removed, and when the program ends.

The text focus (`vitral-win32::text_focus`, `vitral-win32::text_field`). Browsers,
Electron programs, modern Office and UWP or WinUI apps show the system no text cursor;
they describe their focused element to UI Automation instead. A thread of its own asks
UI Automation for the focused element ten times a second while a device takes the list,
in one cached request: its control type, whether it is enabled and has the keyboard,
its rectangle, and its value and text patterns. Text typed now goes into it when it is
enabled, has the keyboard, is not a control clicked rather than typed into (a button, a
list item, a slider), and:

1. its value pattern says it is not read-only; a web page's document says it is;
2. else, without a value pattern, its text pattern's document is not read-only, which
   costs two more calls to the program (a word processor's page);
3. else it is an edit box that takes the keyboard.

Its monitor is that of the system's text cursor where the text cursor lies within it,
else that of its centre. Where UI Automation finds no text field, the system's text
cursor decides alone, as for programs that show one but describe nothing. A call to UI
Automation waits on the focused program: a program that does not answer holds that
thread only, for a second at most per call (UI Automation's timeouts), and an answer
older than a second is not used, so that the window list and the pictures never wait.

**GNOME** (`vitral_sender::gnome::listing`). The extension that lists windows for moved
windows' copies ([`window-moves-gnome.md`](window-moves-gnome.md)) also answers
`ListWindows(as connectors) -> a(tssbi)`, the windows Alt+Tab switches between, the most
recently used first; `MoveWindow(t id, s connector) -> b`, which moves one as the user
could (unminimised, centred within the work area unless maximised, activated); and
`TextFocus(as connectors) -> i`, the monitor of the focused window while its input
method has a field. It answers only `vitral-display`, found by the executable of the
calling process, and refuses other programs ([`security.md`](security.md#window-lists-on-linux-desktops)).

**The extension installs itself.** On GNOME (`XDG_CURRENT_DESKTOP` names it), Vitral's
application runs `vitral-display --update-gnome-extension` in the background at every
start, as a build may change the extension without changing Vitral's version
(`crates/vitral-app/src/gnome_extension.rs`):

1. The copy in `~/.local/share/gnome-shell/extensions/vitral-windows@mirrolabs.com`
   (under `$XDG_DATA_HOME` where set) is written where it is missing, older (a lower
   `version` in its `metadata.json`, or none, as copies written before versions had),
   or different at the same version; a newer copy, from a newer Vitral, is left. No
   root, nothing outside the user's own files and settings.
2. A copy written is added to `org.gnome.shell enabled-extensions` with `gsettings`,
   unless the user turned it off (it is in `disabled-extensions`, as the Extensions
   application leaves it), turned every extension off (`disable-user-extensions`), or
   runs a GNOME Shell that `metadata.json` does not list.
3. It says in one line what it did and whether GNOME runs the extension now (its bus
   name has an owner): `vitral-display: GNOME Shell extension: installed, not running`;
   the words are `installed`, `updated`, `current` (enabled, nothing written) or `not
   enabled`, then `running` or `not running`.

GNOME Shell on Wayland runs a new extension, or a new version of one, from the next
login. Nothing else waits for it: sharing works meanwhile. While the extension is
enabled and GNOME does not run it, the application says what the step is for and what
to do, in the 18 languages: *One step to see your windows on your devices* — *Restart or
log out once so GNOME loads Vitral's helper. Everything else already works.* It shows at
the bottom right of the first screen and the guide from the start, and at the foot of
any screen once a device asks for the windows (the line above). A click on it or Escape
closes it until the extension is installed or updated again; it goes once GNOME runs the
extension (the application's next start asks again, and a sharing sender that says the
desktop lists its windows also ends it). What it did is remembered in `~/.config/vitral/gnome-extension`.
A copy updated while GNOME runs an older one says nothing: the older one lists the
windows until the next login. On KDE Plasma, Sway and Hyprland nothing is installed.
`website/public/install.sh` does the same with the `vitral-display` it installed, on
GNOME, and its `--uninstall` removes the extension's folder.

`vitral-display --install-gnome-extension` installs it from a terminal, and
turns it on again where the user had turned it off. Without the extension, or before
GNOME runs it, `vitral-display` says once that devices are not offered the desktop's
windows; the application keeps that line in its log and does not take it for a problem.

**KDE Plasma 6** (`vitral-display/src/kde/windows.rs`). KWin lists its windows to
scripts, which any program of the session may load through `org.kde.kwin.Scripting`
(`loadScript`, then `run` on `/Scripting/Script<id>`) without a permission of its own.
The script `kde/windows.js` lists the windows Alt+Tab switches between (normal windows
and dialogs of their own, not those that ask to be left out of the switcher), the most
recently activated first, with their title, `resourceClass` and output, and the
monitors in KDE's order (`workspace.screenOrder`, or `workspace.screens` before KWin
6.3, which has no order), the first being the main one. Four times a second it calls `Tick` on
`vitral-display`'s own D-Bus name with the list where it changed and the moves it made,
and takes the moves asked in the answer: shown again if minimised, onto the current
virtual desktop, `workspace.sendClientToScreen`, kept within the monitor's usable area
(`clientArea(MaximizeArea, …)`) and centred unless maximised, and activated. It stops
by itself two seconds after `vitral-display` stops answering, and `vitral-display`
unloads it when it ends and loads it again at its start. A window's key is the first
64 bits of its `internalId`. KWin says nothing of text fields. `Tick` answers only the
owner of `org.kde.KWin`.

**Sway and Hyprland** (`vitral-display/src/wlr/listing.rs`). Sway's tree gives the
windows, the most recently focused first, its scratchpad as minimised; a window moves
with `move container to output`, is focused, and, floating, made to fit and centred.
Hyprland's clients give them in focus order, its special workspaces as minimised; a
window moves to the workspace shown on the monitor and is focused, centred if floating.

## The page

The web receiver's glue (`crates/vitral-web/src/page/windows.rs`,
`src/link/apply/windows.rs`) feeds the corner menu's hooks on `self.vitralMenu`, each
called only if it exists:

- `setWindowsAvailable(bool)`; `setWindowList(windows, screens)`, `windows` as
  `[{ id, title, screen, app, minimized }]` (`screen` the id of its screen, or null) and
  `screens` as `[{ id, name, here, primary, own }]`, ids being places in the list, a
  device's own screen called by the device's name;
- `setScreenOptions({ mode: 'extend' | 'mirror', mirrorOf, scale: 'auto' | percent,
  primary, screens: [{ index, name, primary, isThisDevice }], width, height, canScale,
  canPrimary, integerScale })`, or `null` on a new link;
- `Page::text_field_focused(bool)` on `TextFocus`.

It registers `onMoveWindow((windowId, screenId))` (to this device's screen, it brings the
window here), `onScreenModeRequest(('extend') | ('mirror', index))`,
`onScaleRequest(percent | 'auto')` and `onPrimaryRequest(bool)`, and exports the same as
`requestWindows()`, `bringWindow(id)`, `moveWindow(id, screen)`,
`requestScreenMode(mode, index)`, `requestScale(value)` and `requestPrimary(bool)`. It
sends nothing before the computer sent a list on the link, and drops a value the protocol
does not take. `?without=more` leaves the second word, and all of this, out.

## Tests

- **Everywhere:** the messages' round trips and bounds, the second word's negotiation,
  the randomised decoder and receiver harnesses with the new messages; the desk over a
  fake desktop (identifiers, settling, listing, bringing, moving, unknown names, text
  focus, a desktop that does not answer, screen options and every request, a television
  mirroring a tablet's screen) and over a real link; Sway's and Hyprland's answers and
  commands; the extension's methods; which windows Windows lists, where one goes, and
  where the main display moves the monitors; the application's reading of the lines.
- **Sway, in a browser:** `scripts/sway-test.sh scripts/bring-windows-test.cjs` brings a
  terminal to the page's screen, scales it, mirrors Sway's monitor and extends again,
  from the menu's handlers.
- **GNOME 46, headless:** the extension's methods were called by hand in a headless
  GNOME Shell with two virtual monitors (a window listed, moved to `Meta-1` and centred
  there, the text focus following the focused terminal, unknown windows and connectors
  refused), and `vitral-display` found the extension's list.
- **The extension installed by the application:** unit tests of which copy is written
  (missing, older, without a version, changed, newer), the edit of the enabled and
  disabled lists, the supported GNOME Shell versions, when the application asks again
  and when its notice shows (at start on the first screen and the guide, on any screen
  once a device asks for the windows while GNOME does not run the extension; not after
  it was closed, nor once GNOME runs it), and the lines it reads. The engine's tests check that `WINDOWS_AFTER_LOGIN` is
  announced only without `WINDOWS` and takes only the request for the list;
  `scripts/menu-test.cjs` connects the page to `vitral-demo --windows-after-login`,
  which must show the line in place of the list and ask for the list.
  `scripts/gnome-extension-test.sh` runs a headless GNOME Shell 46 with a home and
  settings of its own: the application installs and enables the extension and shows its
  notice; after GNOME Shell starts again, as at a new login, the extension runs and the
  application no longer shows the notice; the extension answers `vitral-display` and
  refuses `gdbus` until it is listed among its callers; an older copy is updated, and
  one the user turned off stays off.
  `scripts/gnome-shell-test.sh` runs `scripts/gnome-mirror-test.cjs` in a headless GNOME
  Shell 46 that runs the extension: a phone that extends the desktop taps Mirror in its
  menu and shows GNOME's monitor within 2 s, its own monitor removed; Extend gives it a
  landscape monitor of its own again, where the first was. The tests of
  `gnome::placement` list the monitors of a laptop's display configuration whose panel
  mode GNOME does not mark current.
  `scripts/installers-test.sh` checks that `install.sh` has `vitral-display` install it
  on GNOME only, and that `--uninstall` removes it.

## To verify on a real desktop

- **Windows** (only Clippy for Windows ran here):
  - which windows are listed (UWP apps, which run in `ApplicationFrameHost`, Explorer,
    windows of an elevated program), and the monitor said for a minimised one;
  - a move between monitors of different scales, a maximised window, a hung program;
  - that the zero mouse motion lets `SetForegroundWindow` through after the device's
    tap, and how it behaves when the user typed on the computer meanwhile;
  - the main display moved to a device's virtual display and back: the taskbar and
    Start there, the arrangement kept, and given back when the device leaves, when its
    display is removed, and when the application stops sharing or ends;
  - the text focus through UI Automation, and the device's keyboard opening and
    closing, in Notepad, Chrome's and Edge's address bars and a web form, a web page
    clicked outside its fields (no keyboard), Word, VS Code, the search of Settings and
    of Start, and Firefox; that a hung program delays nothing else; and the cost of
    UI Automation in a Chromium-based browser over hours;
  - a scale asked from the device, and the application's window showing the device's
    choices.
- **GNOME** on a real login: the extension installed by the application, listed as
  enabled in the Extensions application after logging out and back in; before that, a
  phone's "Open windows" showing the line about restarting and the application's notice
  appearing on the sharing screen then, and both gone after the login; the text focus in GTK 4, Qt and X11 programs; `MoveWindow` on GNOME 45 and 47
  to 51.
- **Hyprland:** listing and moving, only unit-tested here.
- **KDE Plasma 6:** listing and moving were tried on KWin 6.8.2 only, in a virtual
  machine (`scripts/kde-vm.sh`); KWin 6.0 to 6.7 offer the same script API but were
  not run here.
