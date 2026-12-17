# Guidelines for AI coding assistants

These rules apply to any AI assistant working in this repository, in addition to
[`CONTRIBUTING.md`](CONTRIBUTING.md).

## Content

- Everything committed is in English and technical in tone. The one exception is
  translations: the README's translated copies (`docs/readme/README.<lang>.md`) and the
  translated text tables of the user interfaces (the application, the browser receiver and
  the website), and translated, non-binding summaries of the CLA under docs/cla/; the
  English text stays the reference.
- Commit only technical material: code, tests, specification, technical documentation,
  CI and governance files.
- Never commit business strategy, pricing, competitive analysis, legal strategy,
  conversation transcripts, personal information or notes addressed to a specific
  person.
- Do not name or comment on other companies or products, except where a technical
  reference is necessary (for example, a cited standard or a dependency).
- Follow the provenance rules in `CONTRIBUTING.md`: no material derived from
  proprietary drivers, firmware, protocol captures or confidential documents.

## Workflow

- Never push to `main`. Work on a branch and open a pull request.
- Use Conventional Commits with crate scopes, as described in `CONTRIBUTING.md`.
- Keep commits focused; do not mix refactoring with behaviour changes.
- Before every commit, run:
  `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
  and, when documentation changes, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`.

## Code

- No `unsafe`, except in `vitral-win32`, the crate that calls Windows where no safe
  library does: one call per unsafe block, each with a `SAFETY:` comment, and never on
  input received from a peer, except positions clamped to the monitor shown before the
  call: the pointer's (`vitral-win32::pointer`), two integers to a call that touches no
  memory; the fingers' (`vitral-win32::touch`), under identifiers the sender gives, in
  contacts built in the program's own memory, which the call only reads; and a pen's
  (`vitral-win32::pen`), its pressure, tilt and rotation clamped to their ranges too,
  with two button flags, in one pen's information built in the program's own memory,
  which the call only reads; and, as a device asks for itself, a window the program
  listed itself (`vitral-win32::windows`), named by the sender's own number for it,
  moved to one of the program's own monitors, chosen from a peer's screen index once
  checked against the sender's list, or that device's own monitor made the main display
  (`vitral-win32::primary`) or given back; and, on the native receiver, coded video from
  a peer, handed as data to Media Foundation's decoder (`vitral-win32::video`). No panics
  on input received from a peer.
- New behaviour requires tests; protocol changes require a matching update to `spec/`.
- Every source file starts with the SPDX identifier of its crate.
- Comments and doc comments follow "Comments and documentation" in `CONTRIBUTING.md`:
  plain technical English, a first line that stands alone, one idea per sentence, the
  established term rather than a paraphrase, and the present state rather than history.
- The website (`website/`) shares its origin with the browser receiver: it never loads
  code from another origin (no analytics, ads, widgets or CDN scripts).

## Architecture in brief

- `vitral-proto`: message types and wire format. Changes here are protocol changes.
- `vitral-codec`: pixel encodings and pixel helpers shared by both sides.
- `vitral-transport`: links; each link implements `MessageWriter` and `MessageReader`.
- `vitral-engine`: sender state; mirrors the receiver cache and emits only changes.
- `vitral-receiver-core`: receiver state; layer cache and compositor.
- `vitral-receiver`, `vitral-compositor`, `vitral-tools`: applications built on the crates above.
  `vitral-compositor` is a Wayland compositor (Linux only) whose screen is a receiver.
- `vitral-web`: receiver for web browsers, compiled to WebAssembly; senders serve it with `--web`.
- `vitral-display`: a receiver as a monitor of a Linux desktop: GNOME and KDE Plasma 6 (`kde`),
  recorded through PipeWire; Sway and Hyprland, recorded through screencopy (`wlr`); or as
  a mirror of a monitor of labwc or another wlroots compositor.
- `vitral-windows`: a receiver as a monitor of a Windows computer (screen capture and
  input injection; tested on Windows by CI's Windows option, and on X11 by
  `scripts/windows-test.sh`). See `docs/windows.md`.
- `drivers/windows`: Vitral's display driver for Windows (IddCx, user mode, C++), which
  `vitral-windows` asks for a display per device; built and tested by its own workflow.
- `vitral-win32`: the calls to Windows no safe library offers (the display driver, the
  pointer, touch and pen, windows and the main display, the cursor's picture, video
  encoding and decoding, the focused text field through UI Automation, among others);
  the only crate allowed `unsafe`.
- `vitral-sender`: what every sender (`vitral-compositor`, `vitral-display`,
  `vitral-windows`) shares: links, input checked and merged, statistics, video areas, the
  serving of a recorded screen (`screen`); GNOME's interfaces behind the `gnome` feature.
- `vitral-audio`: the computer's sound recorded and coded as Opus for the receivers (GStreamer
  on Linux, WASAPI loopback on Windows). See `docs/audio.md`.
- `vitral-video`: video encoding and decoding for video layers, through the system's codecs
  (GStreamer on Linux, Media Foundation on Windows); Vitral bundles no codec. See
  `docs/video.md`.
- `vitral-app`: the application (`vitral`), a window over `vitral-display` (Linux) or
  `vitral-windows` (Windows) and `vitral-receiver`, which it runs; the Geist fonts it
  bundles are under the OFL.
- `vitral-fuzz`: fuzz targets for the decoder, the codec, the receiver core, whole sessions,
  cursor datagrams and the sender's input.
- Vitral runs in user space only: no kernel module, no root. An earlier Linux kernel
  display driver was archived and is not part of this repository.
- Files hold one responsibility each and stay at 500 lines or fewer, tests included
  (`scripts/check-sizes.sh` checks it); the tests of a module that would pass that go in
  its own `tests.rs` (`module/tests.rs`).
