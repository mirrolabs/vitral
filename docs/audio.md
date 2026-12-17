# The computer's sound

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** in development. The protocol, the senders on Linux (GStreamer) and Windows
(WASAPI), `vitral-demo --audio-tone`, the browser receiver and the native receiver
(`vitral-receiver`) and the application's sound row in each device's settings are done.
The protocol
part is in [`spec/protocol-v0.md`](../spec/protocol-v0.md), section 5.18.

## What it does

The sound the computer plays goes to one device, the one its user chose, at high
quality, in few bytes, with a short and steady delay. Every page offers it in its corner
menu, as *Sound here* and as a pin beside the menu's V (the native receiver shows a
button):

- At first no device plays. The first device whose user taps *Play sound here* gets
  the sound; that tap is also what browsers wait for before a page may play sound.
- On the device that plays, the control reads *Sound here*, and a tap mutes it there:
  it stays that device's, and reads *Muted* until tapped again.
- On the others it reads *Sound on* (the device's name) *· Play here*: one tap moves
  the sound there, and the device that had it stops at once, wherever it is.
- Nothing else moves the sound: not input, not a device that connects, not a link that
  closes. When the device that plays disconnects, the sound stops; when it comes back,
  it gets it again.
- One device at a time, because two devices playing the same sound a few tens of
  milliseconds apart echo, and sending it twice doubles its bytes.
- `vitral-display`, `vitral-windows` and `vitral-compositor` take `--audio off` to send
  none (by default `on`, where the sound can be recorded); the log says what is
  recorded, or why nothing is. The application's command `sound DEVICE off` (the device's
  fingerprint) keeps a device from ever getting the sound, and hides its button;
  `sound DEVICE on` allows it again. `sound DEVICE here` moves the sound to the device
  as a tap on its page's button does (`AudioWant` with `play`, on the device's newest
  link); where none of its links takes audio, the log says
  `audio: device DEVICE has no link that takes sound`.
- The log says where the sound is whenever that changes: `audio: plays on NAME (DEVICE)`,
  `audio: muted on NAME (DEVICE)` or `audio: plays nowhere`, the device by its
  fingerprint. The application reads it: the row of the device the sound plays on shows
  a speaker, crossed out where it is muted there; each device's settings have *Play
  sound here* and the switch that lets the device play it, which is remembered for
  the device. A device whose link does not take audio (no `opus` among its features) is
  said to take none.

## The numbers, and why

| Setting | Value | Why |
|---------|-------|-----|
| Codec | Opus (RFC 6716), libopus 1.6 | Royalty-free, BSD-licensed, the best general audio codec at low delay, and every browser with WebCodecs decodes it. |
| Sampling | 48 kHz, stereo | Opus's own rate; what computers play. |
| Frame | 10 ms | Half the delay of Opus's usual 20 ms. Shorter frames (2.5, 5 ms) cost far more bits and many more packets for a few milliseconds: see *Shorter frames*. |
| Bit rate | 112 kbit/s, constrained VBR | Near transparent for music at 10 ms frames: Opus is near transparent at 96 to 128 kbit/s with 20 ms frames, and a 10 ms frame needs about a tenth more for the same quality. Constrained VBR keeps each packet near the mean, so the link sees no bursts. |
| Application | `OPUS_APPLICATION_AUDIO`, complexity 10 | The restricted low-delay mode would save 4 ms, but codes neither SILK (speech, and so in-band FEC) nor runs the analysis that DTX needs to find silence in music. Complexity 10 runs that analysis; a frame costs about a tenth of a millisecond of one core. |
| DTX | on | After 200 ms of silence the encoder codes packets of 1 or 2 bytes; the sender sends the first, which says that silence begins, and drops the others. |
| In-band FEC | on, set from the loss measured, 0 to 5 % | See *Losses*. |
| Buffer | starts at 30 ms; at least 20, at most 200 | See *The buffer*. |

### What it costs on the wire

Measured with `cargo test -p vitral-audio -- --ignored` (`measure_what_sound_files_cost`)
on files of this system: music (two jingles of the KDE Ocean sound theme and two clips
of LibreOffice's gallery), speech (speech-dispatcher's 29 s sample), and silence (the
test `silence_costs_almost_nothing`). *Vitral* adds what each packet carries on a link:
its message (15 bytes), its frame length (4) and its encrypted record (18). *With TCP/IP*
adds a TCP and IPv4 header (52 bytes with timestamps) for each packet, as a packet goes
alone on a quiet link; on a busy link packets share segments with the screen's.

| Content | Opus | Vitral | With TCP/IP |
|---------|------|--------|-------------|
| Music | 113 kbit/s (90 with pauses) | 142 kbit/s | 184 kbit/s |
| Speech | 113 kbit/s | 142 kbit/s | 184 kbit/s |
| Silence | 0.1 kbit/s | 1.6 kbit/s | 3.6 kbit/s |

Constrained VBR holds the mean for speech as for music: at this rate Opus codes both
with CELT. A lower rate while only speech plays would save most of it (Opus codes
speech well at 32 to 48 kbit/s); libopus does not say which it hears, so that is left
for later. In silence, 5 packets
a second still go: the first of each run of silent packets, which says silence begins,
and the update of the background noise that libopus codes every 400 ms.

At 100 packets a second the framing costs about as much as a quarter of the sound:
packets of 20 ms would halve it, for 10 ms more delay.

## The sender

`vitral-audio` records, codes and sends:

- **Recording.** On Linux, through GStreamer, which the senders already use for video:
  `pulsesrc device=@DEFAULT_MONITOR@`, the monitor of the default output, which
  PulseAudio and PipeWire (through its PulseAudio server) both offer, with a buffer of
  20 ms taken in pieces of 5 ms, converted to 48 kHz stereo floats. The environment
  variable `VITRAL_AUDIO_SOURCE` replaces it with any GStreamer source, such as
  `audiotestsrc is-live=true wave=sine freq=440`. On Windows, WASAPI's loopback of the
  default output, in shared mode, converted by Windows to the same format, through the
  `wasapi` crate: no call of Vitral's own, so `vitral-win32` is not involved. Each
  packet of the loopback is placed by the device's clock: the performance counter WASAPI
  gives with it (the clock of `Instant` on Windows, tied to it once through the audio
  clock), not the time it is read; a packet whose device position does not follow the
  one before is a break, as one WASAPI flags. GStreamer's pieces are placed by their
  timestamps, and its `DISCONT` flag is a break.
- **Frames: one every 10 ms.** While sound plays, the sender sends one frame for each
  10 ms of the clock, whatever the recorder does (`frames.rs`). WASAPI's loopback gives
  nothing while the stream rendered pauses, and gives late, in bursts, when the audio
  engine falls behind (heavy audio enhancements on the output device); frames were made
  only from what it gave, and silence only after 100 ms without any. A pause of 20 to
  100 ms then sent no packet at all, with no number missing: the receiver concealed up
  to 6 packets, then ran dry. Measured on a Windows PC with a tablet over Wi-Fi: no
  packet lost, 3 to 5 late, yet 116 concealed and 19 underruns in 6 minutes. Now:
  - Each sample has its place on a timeline that starts with the first sound. A piece
    that follows the one before, within what the recorder's times scatter (2 ms for
    times from the device's clock, up to 20 ms for times taken as pieces are read), and
    after no break, goes right after it: the frames are as steady as the sound card, and
    the timeline follows the recorder's clock slowly, so it never drifts. Another piece
    goes where its time says; what lies between is silence.
  - A frame goes as soon as its sound came. One whose sound has not all come goes
    anyway, with silence for what is missing, once its end is past by as long as 95 %
    of the frames of the last 10 to 20 seconds took to come (pieces longer than a frame
    hold the end of some frames, which come later), and a little more, one frame at
    first: about 15 ms with WASAPI's pieces of 10 ms, 50 ms at most. So the receiver
    gets a packet every 10 ms, and a pause of the recorder is silence on time.
  - Sound that comes after its frame went is dropped: the stream neither stretches nor
    drifts. The little more then grows to how late it came, up to 40 ms, and shrinks by
    2 ms every 2 seconds while all comes in time: a recorder that is late now and then
    (WASAPI's audio engine falling behind, or the recording thread kept waiting on a
    busy computer) loses sound once, not each time. Waiting longer is not free: frames
    of a pause then go later too, and the receiver's buffer may run dry once or twice
    before it grows to match. With a wait that never grew, a tone recorded on a busy
    computer lost sound so often that the page heard it 2 % sharp (the silence put in
    its place, once decoded, crosses zero often).
  - After a second without sound the encoder is well into its silence (DTX): nothing is
    sent, as before, and the coder wakes every 100 ms only.
  - Every 30 seconds in which the recording broke off or came late, the log says so:
    `audio: in the last 30 s the recording broke off N times, and M ms of sound came too
    late to be sent; frames wait W ms for their sound`.
- **Sending.** Each packet goes, as soon as it is coded, to the queue of the link that
  plays: four packets, 40 ms. A thread of that link writes what it is given at once,
  under the lock of the link's writer, between two messages of any frame: audio never
  waits for a commit or for the frames in flight (`flow.rs`, `inflight.rs`). On a full
  queue, the link is not taking what it is given: the packet is dropped, as it would
  come too late to be played. So is a packet for a link that holds more than 256 KB not
  yet taken by the network (`QUEUED_MOST`), and one for an audio lane that holds 160 ms
  of sound already, before its seal numbers it: no write of the sound waits for the
  network, and the lock of the link's writer, which the frames share, is never held
  while it would.
- **The audio lane.** On one stream, a packet written while the link carries large
  frames still waits behind what QUIC holds for them: up to 256 KB on the sender's side
  (`QUEUED_MOST`, `inflight.rs`) and QUIC's send window of 1 MB, hundreds of
  milliseconds at 20 Mbit/s. Measured on a phone over Wi-Fi with 15 to 26 Mbit/s of
  video: no packet lost, yet 67 concealed as late in 330 s, 4 underruns, and the buffer
  grown from 30 ms to 120 to 166 ms. So on WebTransport, where page and sender both
  announce `AUDIO_LANE`, the packets go on a QUIC unidirectional stream of their own,
  which QUIC sends before the link's stream (priority 1 against 0): each `AudioStart`,
  on the encrypted link, carries a new random key, and the packets travel sealed under
  it with ChaCha20-Poly1305 (specification, section 5.18.1;
  `vitral-transport::lane`, `vitral-sender::sound::lane`). `AudioStart`, `AudioOwner`
  and `AudioWant` stay on the link. A lane that does not open or fails starts the stream
  again on the link, where it stays; WebSocket and TCP links, and peers without the
  lane, keep the sound on the link as before. The log says
  `audio: the sound goes on a lane of its own`. QUIC's priority acts only on what QUIC
  still holds: the UDP socket's send buffer below it is first in, first out, and a
  packet of sound waits there behind every packet of pictures already queued. On
  Windows, which grants the 2 MiB that the WebTransport socket asks for (Linux caps it at
  `net.core.wmem_max`), the send buffer keeps the system's size
  (`vitral-transport::web::wt::socket`). Measured on Linux over a loopback limited to
  20 Mbit/s, with the stream kept full of pictures: the lane's delay was 230 ms at the
  median with a send buffer of 2 MiB, and 40 to 60 ms with 32 to 64 KiB.
- **Losses.** On TCP, WebSocket and WebTransport streams no packet is lost on the way; a
  packet is lost only when the sender drops it. The share dropped over the last 200
  packets is the loss the encoder is told (`OPUS_SET_PACKET_LOSS_PERC`), so that its
  in-band FEC (a coarse copy of each frame in the next, decoded with `decode_fec`) grows
  with it, and costs nothing while nothing is dropped. It is held at 5 % or less: above
  about 8 %, libopus codes music as speech (SILK) to carry the FEC, which costs music
  more than the FEC gives back. FEC exists only in SILK and hybrid modes: it protects
  speech at lower rates; at 112 kbit/s Opus codes with CELT, which carries none.
- **Why no redundancy.** A copy of each packet in the next (Opus FEC, or the packet
  itself sent again) mends a packet lost, not one late: every link delivers in order, so
  the next packet never comes before a late one, and those links lose none on the way.
  Nor can WebCodecs decode FEC. The cuts measured came from the recorder's pauses, which
  the steady clock removes, with no packet lost; redundancy would add up to its own rate
  for nothing.

## The browser

- **Decoding.** WebCodecs' `AudioDecoder` (codec `opus`, 48 kHz, the stream's channels),
  in the link side's worker, where the packets arrive: no Opus code is in the page's
  WebAssembly. The page announces `AUDIO_OPUS` where `AudioDecoder.isConfigSupported()`
  accepts it; browsers offer WebCodecs only to secure pages ([`video.md`](video.md)).
- **Playing.** An `AudioWorklet` in the page, in the browser's audio thread, plays what
  the worker gives it, straight from the worker through a `MessageChannel`, at the pace
  of the sound card: it waits until it holds the buffer asked for, when it starts and
  each time it ran dry, and says every 10 ms how much it holds. Where the sound card is
  not at 48 kHz, it resamples. Sound held more than 40 ms past the buffer, as after a
  burst, is dropped down to it, crossfaded over 4 ms. The sound fades out over 4 ms
  before the player runs dry and fades in when it plays again, so that neither edge
  clicks. With each report the worklet says up to which time of the stream it has
  sound; the sound given to the decoder past it is on its way, and counts as held (up
  to 30 ms).
- **Between records.** The worker that reads the link also reads the audio lane,
  decodes the sound and runs the timer that conceals. A record that completes a frame
  is applied and drawn at once, which takes tens of milliseconds for a scroll of a large
  screen: the link's reader lets the worker's other tasks run whenever its records have
  taken more than 4 ms. Measured in headless Chromium with software rendering, 1920 ×
  1080 scrolling at 60 frames a second over WebTransport: records took up to 20 to
  50 ms each, and the worker's timers waited up to 100 to 160 ms; now up to 26 to
  55 ms, one record.
- **Concealing.** A gap in the packet numbers is packets the sender dropped: each is
  concealed by the decoder before the next packet is decoded. When the player is about
  to run dry (by what it last said and the time since) and the next packet has not come,
  it is concealed then; if it comes right after, it is played late, which makes the
  buffer a packet longer, and older ones are dropped. "About to run dry" is the player's
  fade of 4 ms plus the time the concealed sound takes to reach the player: none in
  `vitral-receiver`, whose thread decodes it at once, so 4 ms left; 11 ms in the page,
  for its decoder, its timer and the worklet's report, so 15 ms left. Concealing earlier
  than the receiver needs would replace sound that comes in time. Up to 20 packets in a
  row are concealed, 200 ms, which covers a Wi-Fi link that holds packets for 100 to
  200 ms and then delivers them in a burst; after them, the sender is taken to be quiet. Concealing gives the
  decoder a packet of the TOC byte alone, whose frame is empty: libopus then makes up the
  frame from what came before (packet loss concealment), and after a DTX packet, comfort
  noise. WebCodecs has no way to ask for the FEC in the next packet, so the browser
  conceals with PLC only.
- **The buffer** (`vitral-receiver-core::jitter`) starts at 30 ms and grows only when a
  packet comes later than it covers: to how late it came, measured as its arrival less
  its capture time against the quickest packet of the last 10 seconds, plus 5 ms. It
  grows by a packet each time the player runs dry. It shrinks by 5 ms every 2.5 seconds
  while none comes late (10 ms every 1.5 seconds above 50 ms), down to 20 ms; a packet
  that ends a silence is never late. A second late packet or dry player within 30 seconds
  raises a floor below which it does not shrink, 85 ms at most; after 45 seconds without
  either, the floor falls by 5 ms every 10 seconds, back to 20 ms.
- **What the sender's log hears.** As `Report` notes: the codec, the channels, the
  packet length and the buffer it starts with, when the sound starts here; then every
  30 seconds the buffer, the packets, those lost and late concealed, those that came
  late, and the times the player ran dry.

## The native receiver

`vitral-receiver` plays the sound as the page does, with the same buffer
(`vitral-receiver-core::jitter`) and the same routing. Its links are TCP, so it does
not announce `AUDIO_LANE`: the sound comes on the link.

- **Announcing.** It announces `AUDIO_OPUS` only where the system has an output device
  that says how it plays (`cpal`'s default output device and its default
  configuration), looked for once when it starts; its log says when there is none.
  `--sound off` never announces it.
- **Choosing.** Nothing plays until its user chooses this device. Its window draws a
  speaker button in its top right corner, the one control it draws over the picture,
  shown while the pointer moves over the window and for 3 seconds after, or after the
  sound moves: a grey speaker while the sound is elsewhere or nowhere (a click brings it
  here, and the device that had it stops at once), a white one with its waves while it
  plays here (a click mutes it), a crossed one while muted here (a click plays it
  again); none for a device whose sound the computer's user switched off. The window's
  title says the same in words: *Vitral · Sound on tablet*, *Vitral · Sound here*,
  *Vitral · Muted*. A click on the button never reaches the computer. `--sound here`
  asks for the sound as soon as a computer connects, once per run, for a device whose
  only job is to be a screen and speakers.
- **Decoding.** libopus, through the `opus` crate already used by the senders, in a
  thread of its own, which the network side hands each audio message as it arrives,
  never with a frame. A packet the sender dropped is concealed before the next one is
  decoded: the last one missing from the in-band FEC the next packet carries, where it
  carries any (which WebCodecs cannot do), the others, and those that have not come
  when the player is about to run dry, by the decoder's packet loss concealment; a
  packet that fails to decode is concealed too.
- **Playing.** Through `cpal` (Apache-2.0): ALSA on Linux, which PipeWire and
  PulseAudio serve on a desktop or a Raspberry Pi, WASAPI on Windows. The output is
  opened at 48 kHz in stereo floats, or 16-bit integers, where the device takes them,
  else as it plays by default, resampled linearly; it is opened when a stream starts and
  closed when it ends, so a receiver the sound is not on holds no device. The player
  waits for the buffer asked for, drops sound held more than 40 ms past it, crossfaded,
  fades out before it runs dry and in after, and says how much it holds, as the page's
  worklet does. The log says what plays where, and the
  buffer every 30 seconds.
- **Without a sound card.** `VITRAL_AUDIO_OUTPUT=null` takes the sound at a sound
  card's pace and plays it nowhere; `VITRAL_AUDIO_OUTPUT=file:PATH` writes it to `PATH`
  as raw 48 kHz stereo floats. Both count as an output device. Building with
  `--no-default-features` leaves the sound out.

## Delay

On a quiet local network, from the sound card of the computer to that of the device:
the recording's buffer (5 to 20 ms), the frame (10 ms; a frame goes as soon as its
sound came, so the steady clock adds nothing while the recorder keeps up), Opus's
look-ahead (6.5 ms), the link (a few ms), the buffer (20 to 40 ms), and the browser's
output (in headless Chromium here, 10 ms of `baseLatency` and 32 ms of `outputLatency`):
about 75 to 110 ms. Sound and pictures are not synchronized: pictures usually come
sooner.

### Shorter frames

Opus also codes frames of 5 and 2.5 ms. Measured on a chord with some noise at the same
112 kbit/s, constrained VBR (complexity 10, encoding and decoding about 1 % of a core in
each case), with the framing above:

| Frame | Packets a second | Opus | Vitral | With TCP/IP | Signal to noise |
|-------|------------------|------|--------|-------------|-----------------|
| 10 ms | 100 | 113 kbit/s | 142 kbit/s | 184 kbit/s | 26.6 dB |
| 5 ms | 200 | 114 kbit/s | 173 kbit/s | 256 kbit/s | 24.8 dB |
| 2.5 ms | 400 | 115 kbit/s | 234 kbit/s | 400 kbit/s | 20.1 dB |

They would save 5 or 7.5 ms of the 75 to 110, for a third or twice more bytes on a quiet
link, a worse sound at the same rate, and two or four times the packets on Wi-Fi and in
the page, where each is a message to the worker and to the worklet. They are not
offered: the receivers' buffer counts some of its limits in packets (20 concealed in a
row before the sender is taken to be quiet, 50 ms at 2.5 ms), the page's decoder counts 10 ms
a packet, and the packet that says silence begins is a TOC byte of 10 ms; each would
have to change, for a gain smaller than the buffer's own variation.

## Tests

- `cargo test -p vitral-audio` codes a tone of 440 Hz and checks the packets (10 ms,
  stereo, near the bit rate, decoded back to the tone at its loudness), that silence
  costs almost nothing, how packets are numbered, that GStreamer records
  `audiotestsrc` live as 48 kHz stereo, and that the hub
  sends a tone as it is made to the device chosen only; `route.rs` tests where the
  sound goes: the first tap takes it, a tap elsewhere moves it, mute keeps it, the owner
  leaving and coming back, nothing moving it without a tap, and a device switched off.
  `frames.rs` runs recorders against the clock, a millisecond at a time: steady; pausing
  15, 40 and 90 ms, with and without saying so; stalling 15, 40 and 90 ms and then
  handing over at once; breaking off; drifting 0.1 % from the clock; stamped as read;
  in pieces of 25 ms. Each sample of each frame must be the sound recorded for its place
  or silence, the frames 10 ms apart, none later than the wait allows. `tests/played.rs`
  plays what the hub makes of pauses and stalls of 15, 40 and 90 ms every half second,
  over 10 s, through the buffer of `vitral-receiver` and a simulated player whose timer
  conceals 5 ms late, as a page's may: what the hub did before concealed 10 packets and
  ran dry 25 times, its buffer growing to 70 to 176 ms; now it conceals none, runs dry
  never on pauses and 3 times on stalls while its buffer grows to the sender's longer
  wait, and ends at 20 to 59 ms. `frames.rs` also checks that a recorder late now and then loses
  sound only the first time, and that the wait shrinks back.
- On Windows, `capture/wasapi.rs` tests that packets read late, in a burst, are placed
  where the device recorded them, and that a jump in the device position is a break.
- `cargo test -p vitral-receiver-core jitter` plays streams against a simulated player:
  steady, with packets dropped, late, silent, a player that runs dry, a sender gone
  quiet, a stall longer than the buffer. `jitter/tests/wifi.rs` plays 10 minutes of a
  Wi-Fi link that loses nothing but holds packets for 20 to 60 ms every 2 to 6 s and
  for 100 to 200 ms every 15 to 45 s, through a simulation of the page: a decoder 3 or
  6 ms slow, a timer 2 or 4 ms late, a sound card that takes 10 ms at a time. With
  concealment at 4 ms left and for 60 ms at most, the player ran dry 8 to 12 times (21
  to 23 with the slower page), for 0.4 to 1.4 s of silence; now it never does, and
  conceals 136 to 191 packets, most of them in the stalls; it held 91 to 96 ms on
  average instead of 100 to 109, and 30 ms on a steady link, as before.
- `node scripts/audio-worklet-test.cjs` runs the page's worklet under Node.js: its
  fades, and that neither running dry nor dropping a burst plays a step larger than a
  fade allows.
- `node scripts/audio-test.cjs` plays the tone end to end in headless Chromium
  ([`testing.md`](testing.md)), over the WebSocket, or with `TRANSPORT=webtransport` on
  the audio lane (`LANE=off` keeps it on the link). With `LINK` and `PICTURES` it
  measures the sound behind a crowded link; through `scripts/lossy-udp.py` at 20 Mbit/s
  (30 ms queue, 0.5 % loss) while the demo sends 1920 × 1080 of lossless video at
  about 19 Mbit/s, over 30 s: on the lane, buffer 39 to 41 ms, 2 to 3 packets concealed
  as late, no underrun; on the link, buffer 200 ms, about 340 concealed as late,
  92 underruns, and 3 to 4 s of the 30 not played.
- `cargo test -p vitral-transport --features webtransport sound_on_the_lane` sends a
  packet every 10 ms on the link's stream and on the lane at once, while frames keep
  the stream as full as the sender lets it, through a relay of 20 Mbit/s with a 30 ms
  queue and a 10 ms round trip: on the lane p50 41 ms and p95 48 ms (the relay's own
  queue and round trip), on the stream p50 529 ms. `cargo test -p vitral-transport
  lane` checks the records against the specification's test vector, their counter, key
  changes and records altered; `cargo test -p vitral-sender sound::lane`, where the
  sender sends each message, and its fallback to the link.
- `cargo test -p vitral-receiver sound` plays a tone through the native receiver's
  stream and player against a simulated sound card, with packets dropped and
  concealed, and through its thread on the stand-in output that writes to a file; the
  speaker button's states, place and drawing are tested in `button.rs`.
- `scripts/native-audio-test.sh` sends `vitral-demo --audio-tone 440` to
  `vitral-receiver --headless --sound here` playing to a file, and checks that the file
  holds the tone at its loudness.
- What needs a device: WASAPI's loopback on a real Windows PC, and PulseAudio or
  PipeWire on a Linux desktop (tests here use `audiotestsrc`); the native receiver on a
  real sound card (ALSA through PipeWire on a desktop and a Raspberry Pi, WASAPI on
  Windows), and its speaker button in a window; the latency and the
  buffer over Wi-Fi to a phone or tablet, with and without the audio lane under video; Safari and Firefox, whose `AudioDecoder` for
  Opus has not been tried.
