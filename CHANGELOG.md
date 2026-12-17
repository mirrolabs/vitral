# Changelog

All notable changes to this project are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the
project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html) once it
reaches 1.0.

## [Unreleased]

## [0.1.1-beta] - 2026-12-17

### Fixed

- **The Linux package starts on Ubuntu 24.04, Linux Mint 22 and Debian 13.** It was built
  on Ubuntu 26.04 and needed glibc 2.43, so it did not start on systems with an older
  glibc. It is now built on Ubuntu 24.04, and the build fails if a program needs a glibc
  newer than 2.39.
- **The Windows programs carry Vitral's icon.** `vitral.exe`, `vitral-receiver.exe` and
  `vitral-windows.exe` showed Windows' generic program icon in Explorer, the Start menu,
  shortcuts and the taskbar. The icon the window draws is now built into each program,
  at the sizes Windows uses.
- **Linux: an X11 session is said plainly.** Sharing needs a Wayland session; in an X11
  session `vitral-display` failed only when a device connected, with GNOME's screen cast
  error. The application now says so on the sharing screen, with how to choose a Wayland
  session, and `vitral-display` stops at once with the same reason.
- **Windows: a window that cannot open is said plainly.** Without OpenGL from the graphics
  driver (in some virtual machines, over Remote Desktop, with Windows' basic display
  driver) the application closed without a word. It now says why in a message box.
- **The website's downloads are the release's packages.** The *Pages* workflow built its
  own packages, from the same commit but not byte for byte the same, so a download from
  vitral.sh did not match the release's `SHA256SUMS` or its signatures. It now copies the
  newest release's packages and their `SHA256SUMS` as they are.
- **Uninstalling with the PowerShell command removes the driver and the firewall
  rules.** `install.ps1 -Uninstall` ran `vitral-windows.exe --uninstall` without
  administrator rights, so the display driver, its certificate, the firewall rules and
  the network policy stayed, while the folder was deleted and the script said Vitral was
  uninstalled. It now has Windows ask for permission where the removal takes an
  administrator, and keeps the folder if the permission is refused or the removal fails.

## [0.1.0-beta] - 2026-12-12

The first public version. Vitral turns phones, tablets, laptops and Raspberry Pis into
extra monitors for a Windows or Linux computer, over Wi-Fi or a USB cable. A device
installs nothing: it opens a page in its browser.

### Added

- A contributor licence agreement based on the Apache Individual CLA v2.2, signed with one
  comment on a pull request, with plain-language summaries in 18 languages.
- **Releases** built by GitHub Actions from the public source, with SHA-256 checksums,
  Sigstore signatures and build provenance for every download; one-command installers
  for Windows and Linux that check them.
- **The website in 18 languages**, with step-by-step guides for Windows, Linux and a
  wireless second screen, a Raspberry Pi guide, and a summary for AI assistants
  (`/llms.txt`).
- **The application** (`vitral`, Windows and Linux): share this computer's screen with
  devices that scan its QR code, or use this computer as a screen for another. It lists
  the paired devices with their link figures, and each device's settings: a new screen
  of its own or a copy of an existing one, size, refresh rate (60 or 120 Hz), cursor
  size, and where the sound plays.
- **Several screens at once.** Each device extends the desktop with a monitor of its own
  (up to 8 on Windows), or mirrors one; a desktop receiver with several monitors shows
  one screen on each.
- **Windows** 10 and 11: screen capture, input, video through the system's encoders,
  and Vitral's own indirect display driver, shipped in the package and signed on the
  computer that installs it, so that each device gets a real extra monitor. Mirroring
  needs no driver.
- **Linux**: GNOME (a virtual monitor through Mutter and PipeWire), KDE Plasma 6 (a
  monitor added by KWin's screen cast, with its windows listed and brought to a device
  through a KWin script), Sway, Hyprland and labwc, the desktop of Raspberry Pi OS (a
  headless output, recorded through screen copy). No kernel module and no administrator
  rights.
- **The browser receiver**: Rust compiled to WebAssembly, drawing on a canvas in any
  current browser (Android, iPhone, iPad, laptops, TVs). It can be kept on a home screen
  as an app, keeps trying when the computer is lost, and fits the picture to the
  device's screen, with pinch to enlarge.
- **A desktop receiver** (`vitral-receiver`) for Linux and Windows, and a guide to use a
  Raspberry Pi 4 or 5 as a screen or as a sender.
- **Exact text, video only where things move.** The screen is cut into tiles; what keeps
  changing travels as video (H.264, HEVC, VP9 or AV1, 4:4:4 where the hardware codes it),
  everything else exact and lossless. A still screen sends nothing, and a window that
  moves is copied by the device from what it already has.
- **Compact exact updates**: LZ4, Zstandard on slow links, a packed form for flat
  colours and text, tiles kept by the device and drawn again, and areas faded by the
  receiver.
- **Touch, pen and keyboard.** Taps, scrolls and fingers (as a touch screen on Windows),
  a tablet's pen with its pressure and tilt on Windows, the device's keyboard with extra
  keys (Esc, Tab, Ctrl, arrows), and typed text in any language. The picture follows the
  text cursor while typing.
- **The computer's windows on a device**: a tablet or phone can list them and bring one
  to its own screen, or make its screen the main display.
- **Sound**: the computer's audio plays on the chosen device, coded as Opus.
- **USB links**: a phone or tablet that shares its connection over a cable, or a board
  set up as a USB network gadget, is reached over the cable first.
- **Secure links**: end-to-end encryption with the Noise protocol and a post-quantum
  hybrid key exchange (ML-KEM-768); devices pair once with a six-digit code; there is no
  unencrypted mode. Browsers connect over WebTransport, or a WebSocket.
- **18 languages** in the application, the browser receiver and the website.
- **Install with one command** on Windows (`irm https://vitral.sh/install.ps1 | iex`) or
  Linux (`curl -fsSL https://vitral.sh/install.sh | sh`), for the user only, without
  administrator rights; or download a `.zip` or `.tar.gz` and check it against
  `SHA256SUMS`. On Windows, *Remove Vitral from this computer* removes the driver, the
  firewall rules and the files.
- **Report a problem** from the application: it collects the logs, with addresses, keys
  and names removed, and opens the project's bug report form.
- **An open protocol**, specified in `spec/protocol-v0.md` with test vectors, and a
  website at `https://vitral.sh` that serves the browser receiver from the same origin
  and loads nothing from other sites.

### Changed

- The application lets devices through the Windows firewall on private networks only, and
  says whether they can get through when sharing starts.
- Frames in flight follow the link's round trip, so that a slow or distant link keeps a
  smooth picture, and a crowded link lowers the video's resolution and bit rate instead
  of stalling.
- The pointer moves ahead of pending pictures: on WebTransport links its moves travel as
  separate datagrams.
- A finger dragging what does not scroll (a selection rectangle, a window's edge, a
  drawing) goes as video while it moves and is exact once still; scrolling stays exact.
- Windows driver: swapchain worker and mode descriptions rewritten from the reference
  documentation; modes now use reduced blanking, and the swapchain workers stop before
  the driver is removed, also with displays still connected.
- GNOME: the application installs Vitral's GNOME Shell extension by itself, in the
  user's own folder and without root, and updates an older copy, once per version and
  in the background; it enables the extension unless the user turned it off. Until GNOME
  runs it, the application says what the step is for and to restart or log out once: on
  its first screen from the start, and on any screen once a device asks for the
  windows; the device's corner menu says the same where the list would be
  (`WINDOWS_AFTER_LOGIN`, bit 2 of the second word of features; earlier pages and
  senders are unchanged). Nothing else waits for it. `install.sh` does the same on GNOME,
  and its `--uninstall` removes the extension. `vitral-display --update-gnome-extension`
  does it from a terminal; `--install-gnome-extension` also turns the extension on again
  where the user had turned it off.

### Fixed

- The application no longer shows *Something went wrong* while sharing works because the
  desktop does not list its windows (GNOME before its extension runs), or because the
  computer's sound goes on the link or nowhere.
- Windows: removing Vitral from the computer ends, also with hundreds of firewall rules
  left by earlier copies: the rules go by name through `netsh`, PowerShell is stopped
  after 2 minutes, the application reports a removal still running after 3 minutes as
  failed, and one removal runs at a time. Each start that lets devices through the
  firewall removes the earlier rules for Vitral's programs, Windows' own included, so
  that they no longer pile up across copies and updates.
- Windows: installing the display driver no longer fails where security software refuses
  the registry record of its certificate; the certificate is named in the store instead.
  The Wi-Fi fast-lane policy has a name Windows accepts. What the sender does as an
  administrator is logged where *Report a problem* finds it.
- A device whose network stopped for a moment no longer holds up the other devices of
  the same screen: no write to a device waits for its network.
- Behaviour found in testing on real devices before this release: phones' keyboards,
  taps and scrolls; pictures at the edges of screens whose size is not a multiple of 16;
  video lingering over areas that stood still; sound cutting out when the recording
  pauses; displays coming back after a device left.

### Security

- Every message from a peer is checked before use, with limits on memory and time, in
  Rust without `unsafe` code where peer input is handled; fuzz targets cover the
  decoder, the receiver and whole sessions.
- Pairing never sends the code over the network (SPAKE2), and pauses for longer after
  each three failed attempts. A device paired to send pictures cannot use that pairing
  to see or control a screen, and input is accepted only from paired devices.
- Senders accept browser sessions only from their page's own origin, and the page
  refuses to run inside a frame.
- See `SECURITY.md` to report a vulnerability privately.

[Unreleased]: https://github.com/mirrolabs/vitral/compare/v0.1.1-beta...HEAD
[0.1.1-beta]: https://github.com/mirrolabs/vitral/compare/v0.1.0-beta...v0.1.1-beta
[0.1.0-beta]: https://github.com/mirrolabs/vitral/releases/tag/v0.1.0-beta
