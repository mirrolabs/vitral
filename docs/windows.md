# Windows sender

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** in development (roadmap stage 2d). Level 1 and the first step of level 2
work on Windows computers; they are also tested on X11 (*Tests*, below).

`vitral-windows` shows a monitor of a Windows computer on Vitral receivers: browsers,
the desktop receiver, or the application. Mirroring needs no driver and no
installation: one program, with the web receiver in a `web` folder beside it. Extending
the desktop uses Vitral's own display driver, which comes in the same package (see
[Extending the desktop](#extending-the-desktop)).

```text
vitral-windows --web 0.0.0.0:7421               # browsers show the primary monitor
vitral-windows --list-monitors                  # the monitors: number, name, size, place
vitral-windows --monitor 1 --web 0.0.0.0:7421   # the second one
vitral-windows --connect <receiver-ip>:7420     # a desktop receiver
```

`--capture` sets how the screen is taken (below), and `--fps` how many times a second
it is read when it is read (60 by default). It takes the link options of every sender
(`--web-page`, `--stats`, `--once`, `--view-only`, `--identity-dir`) and the video
options (`--video`, `--video-codec`).

## Installing Vitral

People get the application (`vitral.exe`, with `vitral-windows.exe`, the web receiver
and the display driver) in one of two ways, both described in the website's Download
section and in the package's `LEEME - README.txt` (`scripts/download-readme/`):

- **One command.** In PowerShell, `irm https://vitral.sh/install.ps1 | iex` runs
  `website/public/install.ps1`, served at the root of the site. It asks GitHub for the
  latest release of `mirrolabs/vitral` (the newest pre-release while every release is
  one, as during the beta), downloads `vitral-windows-x86_64.zip` and its SHA-256 (the
  asset `vitral-windows-x86_64.zip.sha256`, or the release's `SHA256SUMS`), and stops,
  changing nothing, unless they match. Where `cosign.exe` is on the `PATH`, it also
  checks the package's Sigstore bundle (`vitral-windows-x86_64.zip.sigstore.json`):
  signed by `.github/workflows/release.yml` for that release's tag, else it stops;
  without cosign it says so and goes on. It then closes Vitral if it runs from
  the install folder (asking its windows first, ending it after 10 seconds), unpacks the
  package beside that folder and swaps the two, so that a failure leaves the previous
  version in place; adds a Start menu shortcut (and a desktop one, when asked at the
  console); and opens Vitral. It needs no administrator rights and connects to GitHub
  only (and cosign, when installed, to Sigstore). Later, extending the screen (the
  display driver) and opening the firewall for devices ask for administrator rights
  once, which a computer managed by someone else may not allow.
  - **A fixed folder.** Vitral goes to `%LOCALAPPDATA%\Programs\Vitral`, replaced in
    place by each update, so that the firewall rules Vitral asks for (by program path)
    are not made again for each unzipped copy.
  - **No SmartScreen prompt.** Files a script downloads carry no Mark-of-the-Web, so
    SmartScreen does not ask before Vitral opens; the script's own SHA-256 check stands
    in for it.
  - **Uninstalling.** `& ([scriptblock]::Create((irm https://vitral.sh/install.ps1)))
    -Uninstall` closes Vitral, runs `vitral-windows.exe --uninstall` (what Vitral added
    to Windows: the display driver and the firewall rules), then deletes the folder and
    the shortcuts. It runs the removal as the user first and, where that is not enough,
    as an administrator, which Windows asks for. If the permission is refused or the
    removal fails, the folder stays, so that the command can run again.
    Settings and paired devices stay in `%APPDATA%\Vitral` and `%LOCALAPPDATA%\Vitral`.
  - **Tested.** `scripts/installers-test.sh` runs the script under PowerShell 7 against a
    release served on the computer (`VITRAL_INSTALL_TEST_SERVER`, for tests only): it
    installs, closes a running copy and replaces it, refuses a package whose SHA-256
    does not match or whose Sigstore signature does not check out (with a stand-in for
    cosign), installs a pre-release, and uninstalls. The *Website* workflow lints it with
    PSScriptAnalyzer and runs that test.
- **The .zip.** `vitral-windows-x86_64.zip` from the website, unzipped anywhere. The beta
  is not signed yet, so the first time `vitral.exe` opens, Windows shows a blue screen
  ("Windows protected your PC"): *More info*, then *Run anyway*. The website explains
  it with a drawing of that screen, and how to verify the download first: its SHA-256
  against `SHA256SUMS`, and `gh attestation verify <zip> --repo mirrolabs/vitral`; the
  same .zip from a GitHub release also carries a Sigstore bundle (see
  [The download](#the-download)).

## Level 1: the whole monitor

- **Pictures.** The sender keeps the last picture, finds the rows and columns that
  changed, and the engine sends only those, compressed, as `vitral-display` does. A
  still screen sends nothing. Pictures are taken in one of two ways (`--capture`):
  - `graphics`, the default: Windows Graphics Capture (through the `windows-capture`
    crate). The system composes the screen on the graphics card and hands over a
    picture when it changes, without the cursor and, where the system allows, without
    a border. Windows 10 (1903) and later; where it cannot start, the sender reads the
    screen instead and says why. Where the system says which areas changed (Windows
    11), only those are read, their bounds grown to the sender's 64-pixel tiles: a
    change said to begin at row 25 is read from row 0, so that the rows next to what
    the system says, a tab strip or a title bar, are compared too. The whole picture
    is still read at most every 2 s, when a picture comes. The log says, at most every
    2 s, the areas the system said when they reach the top 64 rows
    (`capture: the system says changed near the top: …; read: …`), and where a whole
    picture found a change the areas left out
    (`capture: a whole picture found a change at X,Y (WxH) the system did not say`).
    Pictures that come sooner than the devices' rate asks are skipped, their changed
    areas noted (a 144 Hz monitor shown on a 60 Hz device). A skip arms one read, a
    whole interval after the skipped picture: if no picture came by then, the screen
    went still on the skipped one, and what it changed is read through GDI, only that
    area where the system said it. A running animation hands over its next picture
    first, which disarms it; nothing runs while the screen stays still.
    While windows are rearranged the system leaves areas out of what it says changed,
    a window's animation and its shadow, so for one second after any change of the
    window list (a window gone, new, moved or resized) every picture is compared
    whole. A window gone or resized also has the whole monitor read again through GDI,
    every 250 ms, until a read changed something, two reads in a row after it found
    the screen still and one second has passed, for 3 s at most; a window that moved
    asks the same once the list has been still for 250 ms. The request wakes the
    reading thread at once. A picture that arrived while such a read was made may be
    older than the read: it is dropped, the next picture is compared whole, and the
    monitor is read again.
    The system also changes parts of the screen long after its last picture without
    handing one over, as the strip of a taskbar and of the shadow above it up to 2.5 s
    after a window was minimized. So once no picture changed the screen for 250 ms and
    no other read of the whole monitor is planned, the monitor is read whole through
    GDI, then every 500 ms until 4 s after its last change; a read that finds a change
    starts that time again, and a read that finds none leaves the pictures that came
    meanwhile as they are. A read holds the lock a picture is recorded under, so none
    is made while pictures come: a film or an animation of 4 pictures a second or more
    puts every read off.
  - `read`: the whole screen is read `--fps` times a second through the system's
    screen capture (GDI). It works on every computer and on X11, but one read of a
    1920x1080 screen takes about 25 ms on a Windows computer, which limits it to about
    35 pictures a second and adds that time to every change.
- **Order.** A cursor that moved goes before the picture, which may take long to
  prepare and to travel.
- **Cursor.** The screen capture leaves the cursor out. Its position is read every
  4 ms and sent apart, so the receiver draws it at once, without waiting for a picture,
  and when it becomes another cursor (the text beam, the hand over a link, the resize
  arrows), its picture is read from the system and sent once (`vitral-win32`): color
  cursors with their alpha, and monochrome ones, whose inverting pixels are drawn
  black with a white edge. An arrow stands in where a picture cannot be read. The
  pointer's state comes from the system (`GetCursorInfo`), whichever monitor it is on
  and whoever draws it: hidden (a game, a full-screen video, while typing in some
  programs), the receiver hides it too. On Vitral's own displays the pointer is a
  hardware cursor (*Its pointer* below), so it is in no picture there and moving it
  makes none.
- **Input.** The receivers' pointer, buttons, wheel and keys are played through the
  system's input injection. Keys travel as Linux key codes, which name a key's position;
  those of the main block are the PC scan codes, and the extended keys (arrows, Home,
  Delete, the right Ctrl and Alt, the Windows keys) are pressed by name. A tablet's pen
  goes as a pen, with its pressure and tilt, through a synthetic pen device of Windows
  10 1809 and later ([`pen.md`](pen.md)).
- **Fingers.** A tablet's or phone's fingers go as a touch screen's, through Windows'
  touch injection (`vitral-win32::touch`), so that programs get touches, not a mouse.
  Each contact is played as the documentation for `InjectTouchInput` describes one:
  down (`INRANGE | INCONTACT | DOWN`), updated (`INRANGE | INCONTACT | UPDATE`) at
  least every 50 ms while it stays, counted from the last frame played whatever other
  input arrives (Windows takes a contact not heard of for about 100 ms as gone), and
  up (`UP`) where the last update left it, under the same identifier; every frame
  holds every finger touching. A quick tap, even one whose down and up arrive together,
  is played at least 40 ms long, with one update 16 ms or more after the down: a
  contact that lifted with no update since it touched could be lost to programs.
  Identifiers go round below 10, so that a contact that just lifted is not touched
  again at once; a second down of a finger already touching lifts it first. A frame
  refused as too soon (`ERROR_NOT_READY`) is played again a millisecond later; any
  other refusal takes every finger away and starts touch injection again.
  The web receiver keeps a finger's tremble out of its taps (`vitral-web::tap_slop`): a
  finger stays where it touched while within 8 CSS pixels of there, then catches up
  with it over the next 8. On a small device a CSS pixel is several pixels of the
  desktop, and programs take a contact that moved past their own slop (Chrome: 15
  pixels at 100 %) as a drag, so a tap on a tab strip, an address bar or a title bar's
  buttons would otherwise do nothing.
  The log says each contact, at most 40 lines every 10 s:
  `vitral-windows: touch: finger 0 down at 12.345 s at 3900,412, up at 12.429 s at
  3900,412: 84 ms, 3 frames, 0 px at most from where it touched, on \\.\DISPLAY7
  (3833,-7 2560x1600; 67,419 on it)`;
  each refused frame with its error code (`Windows refused a frame at … (fingers 0 up
  at 3900,412): error 87 (invalid parameter: …)`); a lift of a finger not touching; and,
  every 10 s while fingers are used, a summary: `in 10.0 s: 10 taps sent (10 ups), 10
  injected, 0 failed, 0 taken back; 30 frames played, 0 refused, 0 played again; 0
  moves or ups of fingers not touching`.
- **Scaling.** The program declares itself aware of each monitor's scale, so pictures
  and pointer positions are in physical pixels on a scaled screen too.
- **Secure desktop and mode changes.** While the system shows its secure desktop (a
  permission prompt, the sign-in screen) the screen cannot be read; the sender tries
  again every second, finding the monitor anew in case its handle changed.

### Limits

- **Processor.** With `--capture read`, reading the whole screen costs processor time
  even while it stays still.
- **Video.** An area where a video plays goes as an AV1, HEVC or H.264 video layer,
  coded by the system's hardware encoder through Media Foundation (`vitral-win32`), as `vitral-display`
  does with VA-API or NVENC. `--check-video` codes 60 pictures and prints the encoder,
  the time and size of each. On a laptop with Intel graphics it chose Intel Quick Sync
  Video: one coded picture for each picture given, 4 to 13 ms each after the first
  (30 ms, a key frame), 4.3 Mbit/s for 1280x720 bars moving at 60 pictures a second. Without
  a hardware encoder, the processor encodes the area (Windows' own H.264 encoder),
  except on an ARM processor, where it goes losslessly like the rest of the screen.
  `--stress-video` works each codec's encoder the ways the sender does (sizes a tablet's
  video areas take, bit rates changed while it runs, key frames, encoders dropped while
  busy or replaced from another thread, two at once), saying each step before it takes it:
  if an encoder stops the program, the last line names the step.
- **An encoder that stops the program.** Intel's encoder (`mfx_media_merit_64.dll`)
  stopped the sender with an access violation when two were made at once on different
  threads; encoders are now made, started and ended one at a time
  (`vitral_win32::encoder_turn`). Should one still stop the sender, the application
  then starts it again with another card's encoders, where there is one, remembers that
  card, and says so in its log; the card can be chosen again in the window.
- **An encoder that never answers.** The encoders are looked for while the links open.
  A device that connects meanwhile waits for them at most 5 s; past that, it gets every
  change exactly, without video, and the log says
  `the video encoders did not answer within 5 s`. The devices after it do not wait
  again, and those that connect once the search ends are offered video.
- **Secure desktop.** Like any program, the sender cannot see or drive the permission
  prompts and the sign-in screen.

## Level 2: windows that move

A window dragged across the screen changes every pixel it leaves and every pixel it
covers. Sent as pixels, that is the whole window again for every picture of the drag.
The receiver already has the window, so it copies it instead.

**Done: moved windows as copies.** With each picture, the sender lists where the
windows are (their identifier and rectangle). Before a picture is sent to a receiver,
each window that kept its size and moved since the last picture that receiver got is
copied by the receiver from where it was to where it is (`LayerCopy`, the message
scrolling already uses), and only then is the picture compared and sent: what remains
is what the window uncovered, its edges and its shadow.

- **Checked, never trusted.** The engine copies only if the receiver's pixels where
  the window was match the new picture where it is, on three of every four rows
  compared (one row in four). A copy that brings something wrong is corrected by the
  comparison that follows, since the copied area is always compared again.
- **Listed around the picture.** The list is read just after each picture is taken; a
  window that moved meanwhile may show where it was listed before or where it is listed
  now, and both places are tried. The place that matched is the one remembered for the
  next picture.
- **Sent apart.** The area to send is cut along the edges of each copy, so what the
  copy uncovered on one side and the edge it left on the other do not join into a band
  as wide as the window.
- **Measured.** `scripts/windows-drag-test.sh` drags a 900x560 terminal on X11 with a
  window manager: 55 Mbit with copies against 88 Mbit without, and the receiver ends
  with the same picture either way. On X11 the title bar and shadow are outside the
  window's rectangle and still go as pixels; on Windows the rectangle includes the
  title bar.
- **In stacking order.** On Windows the list comes from `vitral-win32` (`top_windows`):
  the windows from the topmost down, each one's frame without its shadow read in one
  call, so a window being dragged never shows at a place it never had; minimized,
  cloaked and click-through windows, and those off the monitor, are left out. Where the
  whole copy of a window fails because others cover part of it, such as the taskbar or a
  window kept on top, the parts they leave visible at both places are copied instead.
  [`window-moves-windows.md`](window-moves-windows.md) compares this with desktop
  duplication's move rectangles and with one layer per window, and says what it saves.

**Next: one layer per window.** Every window recorded apart as a layer of its own, at
its position and place in the stacking order. Moving a window would then send its
position alone, and the receiver would already have what it uncovers. This needs each
window recorded apart (Windows Graphics Capture records a window even when it is
covered), the desktop as the bottom layer, and the screen as before for what cannot be
recorded apart: menus, tooltips and the secure desktop.

## Extending the desktop

Showing a monitor that does not exist, so that the receiver extends the desktop
instead of mirroring it, needs a display driver: Windows lets only a display driver make
a monitor (its indirect display model, IddCx). Vitral has its own, in `drivers/windows`.

### The display driver

An indirect display driver in user mode (UMDF 2, IddCx 1.4 or later: Windows 10, version
1903, or later), written for Vitral from the IddCx documentation, in C++.

- **What it does.** It adds and removes displays as programs ask through its device
  interface (`drivers/windows/control.h`; `vitral-win32::display_protocol` mirrors it):
  the protocol version, add a display, remove one, remove all, and the graphics card
  that draws them. A display is known by an identifier its caller chooses; adding one
  that exists gives it back as it is. The driver offers at most 8 displays
  (`vitral-win32::display_protocol::MAX_DISPLAYS`); how many stay smooth depends on the
  computer (its graphics card's video encoders, its processor) and on the Wi-Fi.
- **Its displays.** Each starts with the mode it is asked for, which Windows prefers,
  and offers the sizes of common phones, tablets and screens at 60 and 120 pictures a
  second (the sender chooses one, *Its rate* below). Its EDID names it ("Vitral 1") and
  carries a serial number taken from its identifier, so that Windows tells displays
  apart and keeps where each goes.
- **Its pictures.** For each display, a thread takes the pictures Windows composes and
  lets them go at once: Vitral records the display with Windows Graphics Capture, not
  through the driver. The thread waits on nothing but the next picture, looks for the
  word to stop at least every 50 ms, and deletes its swapchain when it stops, as IddCx
  asks; when the driver is removed with displays still connected, their threads are
  stopped before Windows deletes the displays. Modes are described with VESA's reduced
  blanking (CVT, version 2).
- **Its pointer.** Each display says it has a hardware cursor
  (`IddCxMonitorSetupHardwareCursor`, `drivers/windows/cursor.cpp`), each time it gets
  a swapchain, as a mode committed brings the system's own drawing back: alpha and
  masked-color pointers (monochrome ones, which Windows turns into masked-color ones),
  up to 256 pixels a side, else 128, else 64. Windows then leaves the pointer out of
  the display's pictures, and only signals an event when it moves or changes, which the
  driver does not read: the sender reads the pointer from the system and sends it apart
  (*Cursor* above). Without it, Windows drew the pointer into the pictures, and every
  move over the display made a picture to compose, record and code. Where Windows
  draws a pointer itself all the same (the call refused, a pointer larger than the size
  accepted), the screen capture still leaves it out (`WithoutCursor`), so no pointer is
  shown twice. The driver's protocol is 2 since: a sender that finds a driver of
  protocol 1 says so, and the application offers to activate the extra screens, which
  installs this one.
- **Who may use it.** Programs of the computer's interactive users may open its
  interface (its INF's security descriptor); only the system and administrators may do
  more.
- **Built and tested.** The Display driver workflow builds it with the Windows Driver
  Kit, then signs it on the runner, installs it, and checks that displays are added,
  found again by their identifier, refused when too small, and removed
  (`drivers/windows/test.ps1`). Its package (`VitralDisplay.inf`, `.dll`, `.cat`) goes
  into the Windows package's `driver` folder (`scripts/windows-driver.sh`), unsigned.

### Installing it

- **Activated.** Where the driver does not answer, the application offers to activate
  the extra screens: it runs `vitral-windows --install-driver` as an administrator
  (Windows asks the user once).
- **Checked.** The sender copies the driver's files into a new folder of Windows' own
  temporary folder, which only administrators can change, and checks them against the
  fingerprints it was built with (`VITRAL_DISPLAY_DRIVER_SHA256`, set by the Binaries
  workflow): a changed copy is refused.
- **Signed for this computer only.** `drivers/windows/sign.ps1` makes a code-signing
  certificate, signs the driver's DLL and catalog with it, trusts its public half in
  the computer's Root and TrustedPublisher stores, and deletes its private key, whatever
  happens: nothing else can ever be signed with it, here or anywhere. A user-mode driver
  needs no signature from Microsoft; Windows installs it with one the computer trusts.
  Certificates of earlier installations are removed first. The trusted certificate is
  named `Vitral display driver` in the stores, where only administrators write, and
  its thumbprint is recorded in `HKLM\SOFTWARE\Vitral` (`DriverCertificate`), so that
  removing Vitral removes that certificate and no other. Some security software refuses
  that registry key even to an administrator: signing then says so and goes on, as the
  name is enough.
- **Logged.** What the sender does as an administrator (`--install-driver`,
  `--allow-network`, `--uninstall`) goes to `%ProgramData%\Vitral\vitral-windows-admin.log`
  too, as the application cannot read those runs' output; *Report a problem* includes it.
  The sender makes that folder owned by Administrators, with an access list of its own
  (SYSTEM and Administrators full control, Users read), and logs nothing where the
  folder is owned by anyone else or is a link; it holds the folder open, so that it cannot
  be renamed, while it opens the log, and does not follow a log that is a link.
- **Installed.** The sender makes a display device node `Root\VitralDisplay` if none
  exists and installs the driver on it from its INF (`vitral-win32::devices`, as the
  system's devcon does), then waits for its interface to answer. It exits with 3010
  when Windows asks to restart.

### Using it

```text
vitral-windows --can-extend                 # "yes" if the driver answers, else "no"
vitral-windows --extend --web 0.0.0.0:7421  # browsers show a new monitor
```

- **A display for each device.** The display of slot 0 is made at the start. A device
  gets the display it had last (`%LOCALAPPDATA%\Vitral\displays.txt`), whichever device
  connects first, so no display changes size for another device; a device seen for the
  first time gets a free display of its size, else any free one (slot 0's, or that of a
  device that has left: a device whose identity changed, its browser's storage cleared or
  a private window, adds no display), else the first slot left. Slots have the same identifiers on
  every run (`display_protocol::display_id`), so Windows keeps each display's place and
  mode. Adding a display leaves the others as they are.
- **Scaled for its device.** A tablet's display is scaled to 175 % and a phone's to 150 %
  (Windows' own scale elsewhere), where text at 100 % is small and soft; the application
  offers another scale for each device (Auto, or 100 to 250 % in steps of 25), remembered
  with the
  display (`displays.txt`, `scale Vitral 1=175`). Windows offers no documented call for a
  monitor's scale: `vitral-win32::scale` uses the request types Windows' own settings use.
- **Kept while the application runs.** Stop, then Share again, finds each display as it
  was: nothing changes that Windows would have to arrange anew, which made every screen
  flicker. The displays are removed when the sender ends with its input without the
  application's `command keep`, as when the application quits.
- **Its graphics card.** Before adding the first display, the sender has the driver draw
  with the card that records it (`vitral-win32::render_card`). A display's pictures are
  composed on the card the driver names, handed to the screen capture on the card of the
  sender's own Direct3D device (the first card Windows lists to the sender, which
  follows its graphics preference), read into memory, converted there, and given to the
  encoder from memory: the one copy between cards is the one from the composition to the
  capture, and none is made where one card does both. The application writes the
  sender's graphics preference for the card whose encoder it asks for
  (`VITRAL_VIDEO_ENCODER`), so that card records too. On one card, on a laptop on
  battery, or without a preference, that is the card that shows the desktop, as before.
  On a laptop that codes on its dedicated card, the dedicated card now composes and
  records the displays too: the built-in card, which drives the laptop's own screen, no
  longer composes them and copies each picture across (measured on a laptop with Intel
  and NVIDIA graphics: Intel's 3D engine over 50 % busy, the pointer sluggish on every
  screen). Where Windows cannot use that card, it chooses another and says so to the
  driver, which draws on the card it is given; where no card is listed, the driver is
  told none and Windows chooses. The log says it in one line:
  `graphics cards: the virtual displays are drawn by …, the card that records them; …
  shows the desktop; video is coded on … too`.
- **The card in Automatic mode.** With more than one card, the application asks for the
  dedicated card (NVIDIA's, or AMD's beside Intel's) when plugged in, and for the
  built-in card on battery, both explicitly, so the sender's choice follows the
  application's rather than Windows' default (`vitral-app`'s `auto_card`). An AC line
  status that Windows reports as unknown (255) counts as plugged in. The choice depends
  on the cards' vendors and the power only, not on their order or the monitors. The
  cards are those whose encoders the sender lists (`--list-video-encoders`), asked when
  the window opens: sharing started before the list comes waits for it (at most 20 s),
  and a list that lacks a card Windows lists is asked for again, once. The sender's log
  has one line from the application, written as it starts: `vitral: graphics card:
  power …; cards …; encoders of …; chosen …, as …`.
- **Its mode.** When a device connects, its display takes the mode of the device's
  shape, the largest no larger than its screen (`extend::suited_mode`,
  `ChangeDisplaySettingsEx`); 1920x1080 before one does. The mode is landscape however
  the device is held (`vitral_sender::layout::landscape`), and stays so when it turns: a
  phone held upright shows its display fitted to its width. Where the mode changes, the
  device is handed its display only once a picture of the new size was recorded, within
  3 s: a device seen for the first time, given the free display of another device's size,
  showed the old size resampled until the next picture, then changed size, a flash. A
  display that changes size or orientation later, by the user, keeps its links: the
  output takes the new size (`OutputConfig` again) and the whole picture is sent again,
  which the page shows once it has it whole. The log says the size the device asked
  for, the mode set or why none was (no mode of its shape, or Windows refused it), and
  when the display showed it.
- **Its rate.** Windows composes a display at its rate on the graphics card, whatever
  changes: at 120 pictures a second a virtual display kept the driver's host
  (`WUDFHost`) at 28 % of a computer's 3D engine, and windows dragged on the other
  monitors took 20 to 143 ms to convert instead of 1 to 3. A display runs at 60 unless
  its device's screen shows more (the page measures it and says so, `DisplayRate`,
  specification section 5.20) and the user chose *Smooth* for the device in the
  application (its settings, *More options*, *Refresh*; `smooth DEVICE on`, remembered
  with the device): then at 120. The driver offers both rates for every size, so the
  rate is set with the mode (`vitral-windows`' `refresh`,
  `vitral_win32::display::set_mode`); no change to the driver. A display added starts
  at 60. A screen that runs at 60 when still and faster only while it moves, as some
  phones', may say 60.
- **Timing.** For each device the log says when it was handed its display, after its
  greeting, and how long the mode and the scale took apart
  (`link: NAME: handed to Vitral 1 16 ms after its greeting; its mode took 1180 ms, its
  scale 95 ms`); when its first picture was sent, and when the device acknowledged it
  (`first picture acknowledged N ms after its greeting; QUIC: …`), which is when it had
  it whole.
- **Mirrored, not extended.** Windows may show a new display as a copy of another, or
  keep one it saw before disconnected. When the display has not appeared after
  2 seconds, the sender connects the driver's disconnected displays right of the others;
  after 6 seconds, it asks Windows to extend the desktop (`SetDisplayConfig`).
- **Waiting for a display.** Meanwhile the sender looks at the monitors 25 ms after
  asking, then 50 ms later, then every 100 ms; once the display is there, it is taken
  when its place stayed the same for 300 ms, looked at every 100 ms (Windows often
  moves a new display once). A device back after its display was removed (15 s gone)
  thus waits mostly for Windows.
- **The application** asks `--can-extend` as it opens and offers Extend where the answer
  is yes; elsewhere it mirrors. In each device's settings it offers *New screen* (a
  display of its own) or *Same as my screen*, and, where the computer has several
  monitors, which one (`--list-monitors`); it tells the sender with
  `mode DEVICE extend` or `mode DEVICE mirror [MONITOR]`, the monitor by its name in the
  list (`\\.\DISPLAY2`) or its number. Devices that mirror the same monitor share its
  screen; one whose monitor is gone mirrors the primary. The application remembers the
  choice for the device and tells a sender that starts, so that the device shows what
  was chosen from its first connection. A device may also choose for itself from its
  own menu (extend, mirror a monitor or another device's display, its scale, and its
  display as the main one, with the taskbar): the sender does it as the application's
  command would, and says so (`device FINGERPRINT asks to ...`), and the application
  takes it as its choice ([`bring-windows.md`](bring-windows.md)).
- **Windows that a device brings.** A device may list the windows Alt+Tab shows and
  bring one to its display, or send it to any monitor (`vitral-win32::windows`); and
  its keyboard opens by itself when a text field on its display takes the keyboard
  ([`bring-windows.md`](bring-windows.md)). The text field is found through UI
  Automation (`vitral-win32::text_focus`), which browsers, Electron programs, Office
  and UWP or WinUI apps describe their focused element to, and otherwise by the
  system's text cursor, which only some programs show.
- **The pointer.** The system's input injection places the pointer by the primary
  monitor's size, which cannot reach another monitor; on Windows the sender places it
  by the pixel instead (`vitral-win32::pointer`, `SetCursorPos`), after clamping the
  receiver's position to the monitor shown, so a receiver drives any monitor it shows.

## Removing Vitral

Vitral runs from its folder: the one it was unzipped to, or the one the command installs
it in (*Installing Vitral*, above). What it installs on the computer outside that folder is removed in one step, as an administrator: in the
application, *Advanced options* > *Remove Vitral from this computer…*, which asks
first in the window, stops sharing and has Windows ask for permission; or by hand:

```text
vitral-windows --uninstall     # as an administrator; exits with 3010 if Windows asks to restart
```

It removes the displays the sender shows, then, through the system's PowerShell
(`drivers/windows/uninstall.ps1`):

- the display adapter's devices (hardware ID `Root\VitralDisplay`) and the driver
  package from Windows' driver store (`pnputil /remove-device`, `/delete-driver`);
- the certificate made to sign the driver for this computer, from the computer's
  Root, TrustedPublisher and My stores: only one whose subject is exactly
  `CN=Vitral display driver (this computer only)`, and either whose thumbprint was
  recorded at installation (`HKLM\SOFTWARE\Vitral`, removed too) or that issued itself,
  as the signing script makes them, named `Vitral display driver` or, where nothing was
  recorded, under any name;
- the firewall's rules for Vitral's programs, by name with `netsh`, whatever folder they
  were made for (an older unzipped copy included): Vitral's own, `Vitral (vitral-windows)`
  and `Vitral (vitral-receiver)`, and those Windows made when it asked the user about
  them, `vitral-windows`, `vitral-windows.exe`, `vitral-receiver` and
  `vitral-receiver.exe`; then any other rule for the two programs of this copy, by path.
  The firewall's PowerShell cmdlets are not used, as on some computers they take minutes
  over a few hundred rules;
- the network policy that marks the sender's traffic for the Wi-Fi's fast lane
  (`Vitral-vitral-windows`). The system-wide `Do not use NLA` value that lets such
  policies apply outside a domain is left as it is: other policies may rely on it.

One removal runs at a time (the mutex `Global\VitralUninstall`): another one started
meanwhile ends at once, as failed. PowerShell is stopped after 2 minutes, and the
removal then fails; the application reports a removal that has not ended within 3
minutes as failed, and offers it again. Each time the sender lets devices through the
firewall (`--allow-network`, `--install-driver`), it first removes every rule of these
names, so that each program has one rule, for its current folder.

Each step goes on whatever the others did, and the log says what each removed or what is
left. The `driver` workflow runs it after its test and checks that nothing of the
driver is left. Then the folder can be deleted; the application's settings stay in
`%APPDATA%\Vitral` and `%LOCALAPPDATA%\Vitral` for a later copy, and can be deleted
too.

## The download

The beta's programs are not signed yet: on the first start, Windows' SmartScreen says
it does not know the application, and *More info* > *Run anyway* starts it (the
download's `LEEME - README.txt` says so). The Binaries workflow signs them as soon as a
code-signing certificate is configured (`WINDOWS_SIGNING_CERTIFICATE` and
`WINDOWS_SIGNING_PASSWORD` in the repository's secrets; skipped without them).

Meanwhile a download can be checked: `SHA256SUMS`, published beside the packages, holds
their SHA-256, and each package and program carries GitHub's build provenance
attestation, which says it was built by this repository's workflows from a given commit
(once the repository is public):

```text
gh attestation verify vitral-windows-x86_64.zip --repo mirrolabs/vitral
gh attestation verify vitral.exe --repo mirrolabs/vitral
Get-FileHash vitral-windows-x86_64.zip -Algorithm SHA256   # PowerShell, against SHA256SUMS
```

The packages of a GitHub release (the Release workflow, [docs/releasing.md](releasing.md))
are also signed with Sigstore, keylessly, by that workflow for the release's tag, and,
once the project's release key exists, with GPG. With
[cosign](https://docs.sigstore.dev/cosign/system_config/installation/), from the
release's `vitral-windows-x86_64.zip.sigstore.json`:

```text
cosign verify-blob --bundle vitral-windows-x86_64.zip.sigstore.json `
  --certificate-identity-regexp '^https://github\.com/mirrolabs/vitral/\.github/workflows/release\.yml@refs/tags/v' `
  --certificate-oidc-issuer https://token.actions.githubusercontent.com `
  vitral-windows-x86_64.zip
gpg --verify vitral-windows-x86_64.zip.asc vitral-windows-x86_64.zip   # once the key is published
```

The one-command installer runs the same cosign check by itself when `cosign.exe` is on
the `PATH`. [SECURITY.md](../SECURITY.md#verifying-downloads) has every command and the
release key's fingerprint.

## Switches for tests

Two variables, read once at start, turn the video's newer rules off without rebuilding,
to compare them on a device ([video.md](video.md#switches-for-tests)):

```powershell
$env:VITRAL_STEADY = "0"          # no steady screen: video starts and stops as before
$env:VITRAL_WINDOW_AWARE = "0"    # the windows no longer decide where the video shows
vitral.exe                        # or vitral-windows.exe; the application passes them on
```

The log says the values it runs with (`video rules: steady off (VITRAL_STEADY), …`).

## Tests

`scripts/windows-test.sh` runs the same program on X11 (Xvfb), where the screen capture
and the input injection go through X11 instead: `vitral-measure` plays the receiver,
clicks a terminal and types a line, which must reach it; the picture must have the
screen's size and the receiver must be asked to hide its own cursor. It needs `Xvfb`,
`xterm` and `xdotool`. `scripts/windows-drag-test.sh` drags a window under a window
manager and checks that copies cut what is sent and keep the picture exact; it also
needs `mutter` and `dbus-daemon`. On Windows, the CI workflow's Windows option runs
`cargo clippy` and `cargo test` for the whole workspace and codes and decodes video through
Media Foundation; the driver's own workflow installs and tests the display driver.
