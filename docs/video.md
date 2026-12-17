# Video layers

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** in development (roadmap stage 6). The protocol, the browser receiver,
`vitral-demo`, the senders `vitral-display` and `vitral-windows`, and the desktop
receiver are done (steps 1 to 4 below); `vitral-compositor` sends no video layers yet.
The protocol part is in [`spec/protocol-v0.md`](../spec/protocol-v0.md), section 5.14.

## Why

Vitral sends only the pixels that changed, without loss. That suits text, windows and
scrolling, which change little at a time, but not a film or a video call: their whole
area changes every frame, so lossless updates cost tens of megabits per second where a
video codec needs a few.

A **video layer** carries such an area as a compressed video stream. The rest of the
screen stays lossless: text next to a video stays sharp.

## The protocol

- **Capabilities.** A receiver announces the codecs it can decode, a sender those it can
  encode, one capability bit each: `VIDEO_AV1`, `VIDEO_VP9`, `VIDEO_H264` and
  `VIDEO_HEVC`. The sender uses the first negotiated one in this order: AV1, HEVC, VP9,
  H.264. AV1 and HEVC reach H.264's quality with about a third fewer bits; their layers
  start at 70 % (AV1) and 75 % (HEVC) of H.264's bit rate, VP9's at 85 %, keeping part
  of the saving for sharper pictures than H.264's. With none negotiated
  there are no video layers, and video areas travel as ordinary lossless updates.
- **4:4:4.** `VIDEO_AV1_444` and `VIDEO_HEVC_444` say that a peer codes that codec in
  4:4:4 in hardware, and `VideoCreate` says whether a layer's stream is 4:4:4: coloured
  text that moves under the video then stays sharp. Only where both sides code it in
  hardware, never changing the codec, and 4:2:0 everywhere else
  ([`video-444.md`](video-444.md)).
- **`VideoCreate`** creates a video layer on an output, with its size and codec. A video
  layer is a layer: `LayerPlace` places and stacks it, `LayerDestroy` removes it. Its
  pixels come only from the stream: `LayerUpdate` and `LayerCopy` on it are errors.
- **`VideoFrame`** carries one coded picture: an AV1 temporal unit, a VP9 frame, or an
  H.264 or HEVC access unit in Annex B, a key frame with its parameter sets. The first frame of a layer, and any frame after which the receiver
  can start decoding, is marked as a key frame.
- **`VideoKeyframeRequest`** goes from the receiver to the sender when the receiver needs
  a key frame to decode again, for example after an error in its decoder.
- A decoded picture replaces the layer's content and is shown with the next `Commit` of
  its output after it is decoded, so a receiver that decodes in the background shows it
  one frame later at most.

## Codecs come from the platform

Vitral contains no video encoder and no video decoder of its own. It uses those of the
device:

- **Senders** encode with GStreamer, through the encoders the system provides
  (`vitral-video`). By default only hardware encoders are used, so encoding costs the
  processor almost nothing. On Linux these are VA-API's, for Intel and AMD GPUs
  (`vaav1enc`, `vah265enc`, `vavp9enc`, `vah264enc`, or their low-power variants
  `vaav1lpenc`, `vah265lpenc`, `vavp9lpenc`, `vah264lpenc`, the only ones many Intel GPUs
  have), then NVIDIA's,
  through GStreamer's `nvcodec` plugin and NVIDIA's own driver (`nvautogpuh264enc`,
  `nvcudah264enc` or the older `nvh264enc`; `nvautogpuh265enc`, `nvcudah265enc` or
  `nvh265enc` for HEVC; `nvautogpuav1enc`, `nvcudaav1enc` or
  `nvav1enc` on GPUs that encode AV1; NVIDIA GPUs encode no VP9), then a board's V4L2
  H.264 encoder (`v4l2h264enc`, the Raspberry Pi 4's, given its settings as V4L2
  controls and an H.264 level of 4.2; see `docs/raspberry-pi-sender.md`). On a machine with two
  GPUs, the environment variable `VITRAL_VIDEO_ENCODER` names the one encoder to use,
  such as `VITRAL_VIDEO_ENCODER=nvh264enc`, or a family of them by the start of their
  names, such as `nv` for NVIDIA's or `va` for VA-API's; `--list-video-encoders` lists
  the system's hardware encoders. An encoder counts only once GStreamer has made one of
  its elements, which is tried once a process (`crates/vitral-video/src/gst/usable.rs`):
  GStreamer's registry keeps listing a plugin that no longer loads, as NVIDIA's after its
  driver was updated without a restart, and such an encoder is neither offered nor tried.
  The sender names it in its log, and says that restarting the computer usually fixes it.
  Where no GPU encoder is found at all, or with `--video software`, the processor
  encodes, with the system's software encoders: HEVC with `x265enc` (zero-latency tuning,
  its fastest presets, no B-frames and no look-ahead), AV1 with `av1enc` (libaom, in its
  real-time mode) and VP9 with `vp9enc`; a software H.264 encoder is never used on Linux.
  Software encoders are offered only where the machine has no hardware one, so a GPU is
  never passed over for the processor. On an ARM processor (a Raspberry Pi 5, which has
  no encoder), the processor encodes only with `--video software`, and then with half of
  its cores: by default videos go losslessly, leaving the board's few cores to the
  desktop being sent. On Windows, senders encode AV1, HEVC and H.264 with
  the system's hardware encoders through Media Foundation (`vitral-win32`): Intel's,
  AMD's or NVIDIA's, whichever the system ranks first and accepts the picture, in
  low-latency mode, at a variable bit rate whose peak is 125 % of its mean (a
  constant one where the encoder refuses it), the format's Main profile (baseline for
  H.264); where no graphics card encodes, Windows' own H.264 encoder runs on the
  processor; `VITRAL_VIDEO_ENCODER` names one by a part of its name, such
  as `VITRAL_VIDEO_ENCODER=nvidia`, and `vitral-windows --check-video` codes a few
  pictures and says how it went. A sender without an encoder announces no video capability.
- **Receivers in a browser** decode with WebCodecs, the browser's own decoders, and
  announce the codecs that `VideoDecoder.isConfigSupported()` accepts.
- **A device whose decoder draws wrongly.** The page's address may choose: `?video=h264`
  (or `av1`, `vp9`, `hevc`) offers the sender only that codec, `?video=software` decodes
  with the processor (and offers only the codecs it decodes), and `?video=off` offers
  none, so that everything goes exact (`www/decoders.js`). `?without=layer-copy,tiles`
  offers every feature but those named, by the names the sender's log gives them
  (`src/options.rs`): to tell which feature a picture that goes wrong comes from.
- **The desktop receiver** (`vitral-receiver`, on a computer or a board such as a
  Raspberry Pi) decodes with GStreamer, through the decoders of the system. For each
  codec it tries them once, when it starts, hardware ones first: VA-API's (Intel, AMD),
  NVIDIA's (NVDEC), the kernel's V4L2 decoders (a board's video engine: on a Raspberry
  Pi 4 and 5, `v4l2slh265dec` for HEVC; on a Pi 4, `v4l2h264dec` for H.264), then the
  processor's (`dav1ddec`, `avdec_*`, `av1dec`, `vp9dec`, `openh264dec`). Each is given a
  probe stream of one key frame of a known picture (`crates/vitral-video/src/gst/probes`,
  made by `scripts/video-probes.sh`); the first that gives that picture back, at once,
  decodes the codec's layers. A decoder listed but failing, one whose pictures GStreamer
  cannot convert, or one that gives each picture only when the next comes (libde265),
  is passed over. The log says which decoder each codec gets. Like senders with their
  encoders, the receiver offers the codecs it decodes in hardware where there are any,
  and those of the processor only where there are none: a Raspberry Pi 5, which decodes
  HEVC in hardware and AV1 only on its processor, offers HEVC alone; a Pi 4 offers HEVC
  and H.264. It offers 4:4:4 for a codec only where that hardware decoder also decodes
  the codec's 4:4:4 probe stream; the processor never decodes 4:4:4, and a 4:4:4 decoder
  that fails makes the receiver link again offering 4:2:0 only, as the browser does.
  `VITRAL_VIDEO_DECODER` names one decoder, or a family by the start of their names
  (`avdec` for the processor's, `v4l2` for a board's), and `--disable video` offers no
  codec. The decoded pictures are composed by the receiver core as the browser's are:
  clipped to the output (a layer padded to a multiple of 16 goes past it), only in the
  tiles of the layer's mask, never while the layer is hidden, and with the next commit
  of the output, a picture that comes out of the decoder late included.
  On Windows it decodes through Media Foundation (`vitral-win32`), with the synchronous
  decoders the system lists, in its order: Windows' own for H.264, and those of Windows'
  extensions for HEVC, AV1 and VP9 where they are installed. They run on the processor,
  into memory (they are given no graphics device); hardware decoders, which work
  asynchronously, are not used yet. A codec is announced if one of its decoders takes
  the stream and gives NV12; the NV12 pictures, at the coded size (often aligned to 16),
  are cropped to the layer's size and turned into XRGB as BT.709 in limited range.

Encoders are set for low latency: no picture is held back for a later one (no B-frames,
no look-ahead), the bit rate may rise to 125 % of its mean for a moment where the encoder
takes a variable rate (Media Foundation's, NVIDIA's, x265), and is constant elsewhere; the
stream says its colours, BT.709 in limited range, as the pictures are converted, and the
browser's decoder is told the same. The mean is about 0.19 bit per pixel for H.264 (11.7
Mbit/s for 1920 by 1080 at 30 pictures a second; newer codecs a share of it), at most 30
Mbit/s, lowered while the link is crowded: a screen's text needs more than a film's faces.
It has a one-second buffer (six pictures with
Media Foundation: enough for the first picture of a large change to be sharp, little
enough that no picture holds the link up), and a key frame is made when the receiver asks for one. SVT-AV1, as shipped by distributions today, holds
pictures back even in its low-delay mode, so it is not used. `cargo test -p
vitral-video` checks that each software encoder gives one coded picture per picture,
key frames when asked, and keeps near the bit rate.

To see which hardware encoders a Linux system offers, list GStreamer's VA-API and
NVIDIA elements: `gst-inspect-1.0 va | grep enc` and `gst-inspect-1.0 nvcodec | grep
enc` (NVIDIA's appear only where its driver, with its encoding library, is in use). They come with `gstreamer1.0-plugins-bad` and need the
GPU's VA-API driver (for Intel GPUs, `intel-media-va-driver`); `vainfo` lists what the
driver encodes. `vitral-demo` says when it finds no encoder.

### In the browser

The link side hands each `VideoFrame` to the layer's `VideoDecoder` and waits for the
decoded picture before it applies the messages that follow, at most 250 ms. The picture
therefore shows with the `Commit` that follows its frame, like any other update. The
picture is drawn at the layer's size on an `OffscreenCanvas`, read back and composed
with the other layers by the receiver core. After a decoder error the receiver skips
frames until a key frame and asks the sender for one.

A layer that nothing covers is drawn straight instead: its decoded pictures go to the
page as they are, and the page shows them in the tiles the layer's mask names. Three
rules keep an old picture off the screen there:

1. **A picture is known by its frame.** The link side numbers the frames it gives a
   decoder (`crates/vitral-web/src/frames.rs`) and finds, from a picture's timestamp,
   the frame it was decoded from. The wait for a frame's picture ends only with that
   picture or a later one. A decoder that hands a frame's picture over only once given
   the next frame is found at its first wait that times out with that frame alone inside
   it; it is not waited for again, and the sender's log says so. The page's notes to the
   sender also say how many frames a decoder held back at least when given the next.
2. **A tile opens on a picture decoded after it was added.** For each tile the link side
   keeps the first frame whose picture may show there
   (`crates/vitral-web/src/framed_mask.rs`): the next frame, each time a mask adds the
   tile, and for every tile when the layer hides. The page draws the video in a tile
   only if the mask names it and the picture on screen comes from that frame or a later
   one. A tile that left the video, changed exactly and came back therefore shows its
   exact pixels until a picture coded since arrives.
3. **A commit reaches the page whole.** The link side tells the page nothing of a frame
   before its `Commit` is applied, and sends what one turn draws (exact pixels, masks and
   the decoded picture) as one message (`crates/vitral-web/src/link/outbox.rs`). The
   page applies it in one task, before the next animation frame presents. A picture the
   page is not ready for, its last one not shown yet, waits, and the exact pixels of its
   frame wait with it.

#### A film's playout buffer

A Wi-Fi link holds its data for 100 to 200 ms now and then and hands it over in a burst.
Shown as they arrive, a film's pictures stick and then jump. The page therefore plays a
film through a buffer, as it does the sound:

- **Film mode** (`crates/vitral-web/src/film.rs`) begins once frames that carry video
  came for a second at 20 a second or more, evenly, by the sender's stamps (`sent_us`),
  and nobody acted on the screen for a second. It ends at once when somebody does, when
  a frame comes more than 200 ms late, and when the video stops. Acting on the screen
  is any input of this device (pointer, touch, pen, key, wheel, a window or screen
  request) and, for a user who drives the screen from the computer, a move of the
  computer's cursor (`CursorMove`) or of its text cursor (`Caret`), which the sender
  already says: a window dragged or a text typed there shows without delay, however
  steadily it changes. Keys pressed at the computer that move neither, as in a game
  played with the keyboard alone, are not known to the page, and such a picture plays
  with the film's delay. The sender is told nothing: the protocol is unchanged.
- **The delay** is how much later than the fastest frame of the last seconds the latest
  frame of the last 30 s arrived, plus 20 ms, within 60 and 150 ms; not less than the
  sound's buffer while sound plays, so pictures and sound stay together; plus the time
  the decoder takes, 50 ms at most. It grows by a fifth of the film's time, so entering
  film mode repeats a picture now and then for half a second rather than pausing.
- **The queue** (`crates/vitral-web/src/playout.rs`) gives each frame the time its
  `sent_us` plus the delay falls on, and the link side applies the messages received in
  their order, each frame whole, when its time comes. The page is handed the same
  pictures and exact pixels, in the same messages, as without the buffer, only later:
  the three rules above hold unchanged. Exact updates outside the video wait with the
  frames around them. Sent ahead, a window drawn exactly would move over a video that
  has not moved yet.
- **The decoder is fed ahead** (`crates/vitral-web/src/video/ahead.rs`): each frame is
  given to it as long before its time as the decoder takes, three frames at most, so a
  decoder that takes longer than the time between two frames still shows every picture.
  What waits is coded frames, a few kilobytes each: decoded pictures are the decoder's
  own buffers, and holding many stops it.
- **Acknowledgements** go as a film's frame arrives (spec §5.12), so the sender measures
  the link and not the buffer, and keeps its frames in flight and its bit rate. A device
  that applies frames later than due gets no early acknowledgement, and leaves film mode
  past 250 ms.
- **Leaving** releases every frame at once. The link side applies them in one turn and
  waits only for the picture of the newest video frame, which shows with the exact
  pixels of its own frame; the pictures between are closed unseen.

Outside film mode the link side skips pictures the same way once two later frames of a
video could be applied: showing every picture takes a frame of the screen each, and a
page that fell behind in a pause of the link would otherwise stay behind for as long as
the video plays. `?film=off` in the page's address turns film mode off, to compare, and
`linkState()` says whether a film plays, its delay and why film mode last ended.

A sender lets the pictures of 150 ms be in flight while a video shows, 10 frames at
most (`crates/vitral-sender/src/flow.rs`): with fewer, it has no frame to send for the
end of a pause that the buffer would cover.

Browsers offer WebCodecs only to secure pages: HTTPS, or a page of the computer itself
(`localhost`, `127.0.0.1`). A page served over plain HTTP to another device is not
secure: there the browser receiver announces no codec, and video areas travel as
lossless updates, as before. Video in browsers on other devices therefore needs the
page served over HTTPS, with a certificate the browser accepts:
[`browser-link.md`](browser-link.md) describes how.

## Finding motion

- **`vitral-compositor`** knows each window and is to make video layers of its own
  (not done yet): a surface whose client marks it as video (the `wp_content_type_v1`
  protocol), or that changes whole at least 20 times a second for a second, would become
  a video layer while it does.
- **`vitral-display`** and **`vitral-windows`** see whole screens: each receiver that
  decodes video gets a full-screen video layer, kept warm and hidden while still, shown
  in the moving tiles whenever motion starts or keeps playing, and returned to lossless
  updates once still.

`vitral-display` and `vitral-windows` decide whether sustained motion plays on the screen
(`crates/vitral-sender/src/motion.rs` and `video.rs`, shared by every whole-screen
sender). Each picture is summarized only by how many 32-pixel tiles changed across the
screen and whether those changes span a video-sized 2D band (at least 48 changed tiles
across at least 5 horizontal bands of 6 or more changed tiles, about 256 by 192 pixels,
so thin borders, toolbars, clocks and cursors do not count). No per-tile change frequency
table is kept and no sub-rectangles are combined or cropped: the video layer always covers
the full output (`video_cover`), and `Motion::playing` returns only a yes/no signal.
Over the last second, if at least 12 video-sized pictures arrived and kept arriving for
another 0.4 seconds, sustained motion is active (about 0.8 seconds from the first frame),
staying active while frames still change at least 16 tiles and ending 1.5 seconds after
the screen goes still (or 0.5 seconds if only small unrelated changes keep arriving).
Desktop menus, scrolling and window movements stay on the lossless layer protocol
(`LayerCopy` and `LayerUpdate`): sustained motion does not start while windows move and
for 0.7 seconds after, nor while content scrolls (a receiver's finger moving or wheel
turning, or the engine finding rows moved) and for 1.5 seconds after, as a page flicked
goes on moving once the finger lifts.

Whether moving content activates video sooner also follows the link's cost
(`crates/vitral-sender/src/screen/cost.rs`): when the link cannot carry exact updates
(lossless frames cost over 4 Mbit/s and over half a byte per pixel and either exceed
about 100 Mbit/s or wait 50 ms or more in the median) or a video layer is already
showing, smaller moving content (at least 24 changed tiles across at least 5 bands of 5
tiles, seen over 5 pictures for 120 ms, `crates/vitral-sender/src/motion/pressed.rs`)
activates the video layer too. Only windows moving, which layer copies send for a few
bytes, still hold video back while pressed.

The video layer shows only where something moves, where the receiver takes masks
(`VIDEO_MASK`, `crates/vitral-sender/src/video/tiles.rs`): the screen is cut in tiles of
32 pixels, those that change and the ones around them show the video, and the rest stay
exact below the layer, sent as they change. Once what moved is still for 66 ms, four
pictures at 60 a second, its exact pixels go below the video, unseen, held only by what a
frame may carry (the bands of exact updates and the link's room); once all of a region's
are there, its tiles go back to exact at once, and the mask without them goes in the
commit that carries the last of those pixels
(`crates/vitral-sender/src/video/tiles/settle.rs`): the receiver swaps the video's picture
for the exact one in one step, and no swap shows in bands. Where a film plays, a tile
waits 150 ms instead, and the tiles of the film that stand still for a moment stay in the
video (`tiles/film.rs`, `tiles/hold.rs`): a film is a window that the window list says has
played for a second, or, without a list, a region one of whose tiles has kept changing
for a second. A window's animation is no film, whatever changes after it: a window
minimized over a page where a caret blinks goes back to exact a few frames after it has
gone. While something else still moves, the exact pixels of what stands still go at a
pace that would take half a second for the whole screen, at 60 % of it while that motion
is young, and only away from what moves, so that what a dragged window leaves behind goes
back to exact within about half a second of standing still, while the drag goes on. The
layer hides once no tile has shown it for a second, so that it does not hide and show
again at each change.

Where the windows are listed (`crates/vitral-sender/src/windows_map.rs`), the last place
of a window that left the list, moved or took another size animates as one region for a
second. That region includes the window's edge ring: the tiles the window covered less
than half of, and those within 32 pixels of it, where the system draws its shadow. Such a
tile enters the video only when it changes itself, and leaves it with the rest of the
region. What the window uncovered is not counted as a change of the window below, which
does not start to play for it.

What moves at intervals, a page's small animations or a banner repainted every few hundred
milliseconds, entered the video at each change and left it a moment later, and its sharpness and
colours flickered with each swap. A tile remembers when it left the video
(`crates/vitral-sender/src/video/tiles/recall.rs`): an isolated small change whose tiles went in
and out of the video twice within a second stays exact as a whole until its tiles keep changing
at most 100 ms apart for half a second, as a film does; until then what changes there goes
exactly, and the memory lasts as long as it does. Recall is evaluated per connected region so a
moving region never splits into mixed video and lossless tiles, and frame-wide changes covering
at least a quarter of the screen (scrolling or switching pages) bypass recall and clear stale
memory from the previous view. A tile that entered the video once, a page shown as a tab opened,
enters it again at once, as a film that starts there. Nothing stays video longer: still tiles go
back to exact as before. In a simulation of such a page at 1920 by 1080
(`crates/vitral-sender/src/screen/sim/field.rs`: a banner whose two ends repaint together every 150
to 600 ms, two small elements that blink apart, a tab opened and closed, a page scrolled and a film
that plays for a second and a half), the tiles that go in or out of the video fall from 2806 a
second to none once the banner has gone in and out twice, those that go back in within a second of
leaving from 875 a second to 125, and the longest the video shows over a still tile from 1016 ms to
550 ms; the film still goes as video from its first picture, and what stands still at the end goes
back to exact within 216 ms (233 ms before).

A finger that moves is not always a scroll: it draws a selection rectangle on the desktop,
drags a window's edge, or draws. Its first frames tell which
(`crates/vitral-sender/src/screen/latest/hand.rs`). Once it has moved 16 pixels from where
it touched, what changes is held back from video as a scroll's, as above; a frame in
which rows were copied as a scroll, or a window was copied, makes the drag a scroll,
exact until the finger lifts or the copies stop paying. Two frames in a row that each
change a 400th of the screen or more with nothing copied (one, if the finger set off as
much across as down, as no scroll does) make it a drag that is no scroll: what it changes
goes as video from the next frame, as after a tap, until the finger lifts; a window that
moves still keeps it exact. Two frames, so that what the touch itself lit and leaves, a
list's row pressed, is not taken for the drag. While such a drag goes on, the layer also
shows changes of 3 tiles or more apart from the video, thin or small (a selection's edge
as it grows, a window's edge), which otherwise go exactly; and what the drag left still
goes back to exact only once all of its region has stood still for 66 ms, the finger
resting, or once the finger lifts, rather than tile by tile while the finger still moves.
A selection drawn over a photograph so went exactly edge by edge, and what it covered
went exactly again while it grew; as video, the exact layer below never takes the
selection, so when it disappears there is little to send again. In a simulation of such
a selection, drawn for a second at 1920 by 1080 over a photograph
(`crates/vitral-sender/src/screen/sim.rs`), the exact bytes fall from 3.3 MB, with a frame
of 1.7 MB when the finger lifts, to 23 KB, with at most 1.6 MB of video, from 83 ms after
the selection began; a page of text scrolled by a finger sends the same 56 copies and 45
KB as before. Mouse drags are left as they were: the sender does not follow a held
button as it follows a finger.

The video layer is awake: as soon as a receiver that decodes video comes, the sender
starts an encoder for the whole output and makes its layer, hidden
(`crates/vitral-sender/src/video/idle.rs`). While nothing moves, the screen goes
exactly, as ever; the hidden layer does not encode every change. Once what changed
below it has stayed still for 400 ms, it takes one unseen picture, so its encoder and the
receiver's decoder hold the screen as it is and the next motion starts from a small change;
and it sends a frame at least every 5 s, so neither sits idle long enough to be put to
sleep. When something moves (sustained motion playing, or a single picture that
changes a fortieth of the screen or more while no window moves: a menu opening, a page
shown), the layer shows at once, and stays shown while what started goes on changing, down
to an animation's last, small steps, so a motion never turns exact halfway through; once still, it sends six more pictures of
the still screen, each sharper than the last, and only then hides, so the exact picture
takes the place of one just as sharp. For 600 ms after a click or a tap from the receiver,
a picture that changes a four-hundredth of the screen starts video too, with no encoder to start and no key frame: its first picture
is the change from the last one, which the rate buffer of six pictures leaves room for. Once nothing moves, or the screen stays still for
200 ms, it hides again and the screen is sent exactly below it. A layer shown
again shows what is below it until its next picture is decoded, so nothing older ever
shows. With the encoder warm and the link pressed, smaller moving content activates
video once seen for 120 ms over five pictures.

Each receiver that decodes video gets the area as a video layer above the screen layer,
encoded by an encoder of its own; the screen layer keeps sending what changes outside
it. Starting an encoder takes a while, a GPU's especially, so each starts in a thread
of its own, and the layer of the previous area, if any, goes on until it is ready. `--video off` turns this off; `--video software` lets the processor encode when the
GPU cannot; `--video-codec` limits the codecs offered (for example `av1,vp9`).
`scripts/gnome-test.sh scripts/display-video-test.cjs` plays a test video on a headless
GNOME desktop and checks that a browser decodes it as a video layer, and that its area
goes back to lossless updates when it stops.

### Switches for tests

`vitral-windows` and `vitral-display` read two variables once at start, to compare the
video's rules on a device without rebuilding:

- `VITRAL_STEADY=0` (or `off`, `false`, `no`) turns the steady screen's rules off (when video starts, how long it
  plays, frames sent whole while no video shows);
- `VITRAL_WINDOW_AWARE=0` has the windows no longer decide where the video shows. Only
  Windows and GNOME list their windows in stacking order; KDE Plasma and wlroots
  compositors are never window-aware.

Any other value, or none, leaves the rule on; `VITRAL_WINDOW_AWARE` takes the same
values. The log says the values the sender runs
with: `video rules: steady on (VITRAL_STEADY), window-aware off (VITRAL_WINDOW_AWARE)`.
While a device could show video, a change of a fortieth of the screen or more that goes
exactly is said once with the rule that kept it exact:
`motion: a change of N tiles in window <id> (<class>) goes exactly: <reason>`.

## Steps

1. The protocol: messages, capabilities, the specification, the receiver core and the
   engine, with tests and fuzzing.
2. The browser receiver decodes with WebCodecs. Tested with `vitral-demo` sending a
   video scene encoded with the software VP9 and AV1 encoders
   (`scripts/video-test.cjs`).
3. Senders encode with the system's encoders (GStreamer on Linux, Media Foundation on
   Windows) and find video areas: `vitral-display` and `vitral-windows` (done), then the
   compositor.
4. The desktop receiver decodes with GStreamer on Linux and Media Foundation on Windows
   (done).
5. Measurements: bandwidth and processor use with and without video layers, on a machine
   with a GPU.
