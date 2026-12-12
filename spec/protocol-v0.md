# Vitral protocol, version 0

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

**Status:** draft. Version 0 is experimental; incompatible changes may be made until
version 1.

The key words "MUST", "MUST NOT", "SHOULD" and "MAY" are to be interpreted as described
in [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119).

## 1. Overview

Vitral connects a **sender**, which produces the content of one or more screens, to a
**receiver**, which displays them. The sender describes each screen (an **output**) as a
stack of **layers**. The receiver keeps a cache with the pixels of every layer and
composes the visible picture from that cache.

Messages that change layers are applied to the cache as soon as they arrive. The picture
of an output is recomposed only when a `Commit` for that output is received, so every
frame is presented atomically.

Appendix B shows a whole exchange, from connecting to the first frame; appendix A gives
test vectors for the handshake and the pairing.

### 1.1 Terms

| Term | Meaning |
|------|---------|
| sender | The device whose screen is shown: it produces outputs and accepts input. In the secure handshake it is the Noise initiator. |
| receiver | The device that shows the outputs and may send input. In the secure handshake it is the Noise responder. |
| peer | Either of the two. |
| link | One connection between a sender and a receiver, from the preamble until it closes. |
| output | One screen, of a fixed size, that the receiver shows. A link may carry several. |
| layer | A rectangle of pixels that belongs to one output, cached by the receiver, and placed, stacked, shown or hidden on that output. |
| frame | The picture of one output between two commits. |
| commit | The `Commit` message that ends a frame: the receiver then composes the output. |
| message | One protocol message (section 5). |
| frame (framing) | A message with its length prefix, as sent on the link (section 3). |
| record | One unit of the secure link (section 3.1): before encryption, the Noise handshake; after, an encrypted piece of the stream of frames. |
| chunk | The part of the stream of frames that one record carries. |

### 1.2 Layers of a link

```
  messages (section 5)            Hello, LayerUpdate, Commit, Ack, ...
        |
  frames (section 3)              u32 length + one message
        |
  chunks                          the stream of frames, cut into pieces of at most 65 519 bytes
        |
  encrypted records (3.1)         one chunk each, ChaCha20-Poly1305 with the Noise keys
        |
  records (3.1)                   u16 length + record on TCP and WebTransport (3.3);
                                  one binary message on WebSocket (3.2)
        |
  preamble (3.1)                  "VTRLSEC2", once in each direction
        |
  TCP connection, WebSocket, or WebTransport stream
```

## 2. Conventions

- All integers are little-endian. `u8`, `u16`, `u32`, `u64` are unsigned; `i16`, `i32`
  are two's complement.
- `bool` is one byte: `0` (false) or `1` (true). Any other value is invalid.
- A `rect` is four `u32` fields: `x`, `y`, `w`, `h`. `w` and `h` MUST be non-zero and
  `x + w` and `y + h` MUST NOT exceed 16384.
- Pixels are **XRGB8888**: one `u32` per pixel, `0x00RRGGBB`; the top byte is ignored.
  Cursor pixels are **ARGB8888** with straight (non-premultiplied) alpha.
- Pixel arrays are row-major with no padding between rows.

## 3. Framing

Each message is sent as a frame:

| Field | Type | Description |
|-------|------|-------------|
| `length` | `u32` | Length of `payload` in bytes; 1 to 33 554 432 (32 MiB). |
| `payload` | bytes | One message. The first byte is the message type. |

A receiver MUST close the link on a frame whose length is out of range. Senders split
large pixel updates into several messages to respect the limit.

### 3.1 Link security

Links that leave the machine over a network (TCP) MUST be encrypted and authenticated as
described here. A link over a direct physical cable MAY carry frames as they are.

The sender opens the TCP connection and the receiver listens, by default on port 7420.
On WebSocket links (section 3.2) the sender listens instead, by default on port 7421, and
on WebTransport links (section 3.3) on the same port number over UDP.

1. **Preamble.** Each peer sends the 8 bytes `VTRLSEC2` and checks the peer's.
   A peer MUST close the link on any other preamble, as on any malformed link. This
   includes `VTRLSEC1`, the preamble of earlier versions, whose handshake (`Noise_XX`,
   without ML-KEM) was not post-quantum: a peer MUST NOT fall back to that handshake,
   since the preamble is not authenticated and an attacker on the path could otherwise
   strip ML-KEM from a link between two current peers.
2. **Records.** From here on, everything is sent as records: a `u16` length followed by
   that many bytes, 1 to 65 535. A record of length zero is a protocol error.
3. **Handshake.** The peers run the Noise `XXpsk3` pattern ([Noise Protocol
   Framework](https://noiseprotocol.org/noise.html), revision 34, section 9) with the
   protocol name `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s` and an empty prologue, the
   sender as initiator, hybrid with the key encapsulation mechanism ML-KEM-768 ([FIPS
   203](https://csrc.nist.gov/pubs/fips/203/final)). Each handshake message is one
   record:
   1. sender to receiver: `e`; payload: an ML-KEM-768 encapsulation key `ek`, 1 184
      bytes;
   2. receiver to sender: `e, ee, s, es`; payload: an ML-KEM-768 ciphertext `c`, 1 088
      bytes;
   3. sender to receiver: `s, se, psk`; empty payload.

   The sender makes a new ML-KEM-768 key pair for every handshake, `(ek, dk) =
   ML-KEM.KeyGen()`, and forgets it once the handshake ends. On message 1 the receiver
   MUST close the link if the payload is not 1 184 bytes or if `ek` fails the check of
   FIPS 203, section 7.2; otherwise it computes `(K, c) = ML-KEM.Encaps(ek)`. On
   message 2 the sender MUST close the link if the payload is not 1 088 bytes, and
   computes `K = ML-KEM.Decaps(dk, c)`. Both take the 32-byte shared secret `K` as the
   pre-shared key of the `psk` token, which the sender mixes in when it writes
   message 3 and the receiver when it reads it. A peer MUST close the link if
   message 3 has a payload.

   The messages are 1 232, 1 184 and 64 bytes long: 2 288 bytes more than without
   ML-KEM. In a handshake with a pre-shared key `e` also gives a key (Noise, section
   9.2), so the payload of message 1 carries a 16-byte tag, but that key comes from
   public values only: `ek` is effectively sent in the clear, which is all it needs.

   Why this design: the keys that `Split()` gives come from the chaining key, which
   takes in the three X25519 results and `K`. Someone who records a link today and
   breaks X25519 later, for instance with a quantum computer, still has to break
   ML-KEM-768 to read it; if ML-KEM-768 were broken instead, X25519 protects the link
   as before. The handshake hash `h` covers `ek` and `c`, so a key or ciphertext changed
   on the way makes the handshake fail. `psk3` is the earliest position the secret can
   take: the receiver learns `K` when it writes message 2, the sender only once it has
   read it. Until then the handshake is classical, so the static public keys that
   messages 2 and 3 carry, which name the two devices, are protected by X25519 only;
   everything after the handshake (the names in the trust messages, the pairing and the
   frames) is protected by both. ML-KEM authenticates nothing: the static keys and the
   pairing authenticate the peers, as before.

   Each peer has a long-term X25519 key pair, its **static key**. At the end each knows
   the other's static public key and the handshake hash `h` (32 bytes), and `Split()`
   gives one cipher for each direction. Every later record is encrypted with the cipher
   of its direction: ChaCha20-Poly1305 with empty associated data, a 16-byte tag, and the
   nonce encoded as Noise specifies. Each direction has one nonce counter, starting at 0
   for the first record after the handshake and increasing by one with every record, in
   that direction, whatever it carries: the trust message, the pairing messages and then
   the frames (step 6). A peer MUST close the link on any record that fails to decrypt.
4. **Trust.** As soon as its handshake ends, each peer sends one record that holds one
   byte, `1` if it already trusts the other peer's static key in that peer's role, `0`
   otherwise, followed by its name: at most 64 bytes of UTF-8, cut only between
   characters. A byte other than `1` means "not trusted". A peer MUST NOT rely on the
   other's name: it shows it to the user only, after replacing invalid UTF-8 and
   removing control characters.
5. **Pairing.** Unless both peers sent `1` and each trusts the other's key in its role,
   the peers pair:
   - The receiver chooses six decimal digits uniformly at random and shows them to the
     user; the user enters them on the sender. Only the digits count; the **password** is
     the six digits as ASCII (for example `123456`).
   - The peers run SPAKE2 (below), the sender as side A with identity `vitral sender`
     and the receiver as side B with identity `vitral receiver`. Each sends its SPAKE2
     message as one record: the receiver as soon as it has the sender's trust message,
     the sender once the user has entered the code. The receiver's message may therefore
     arrive before the user has typed the code; the sender keeps it until then.
   - Each peer that holds both SPAKE2 messages computes the key `K` and sends one record
     with its confirmation: the sender `HMAC-SHA256(K, "vitral pairing sender" || h)`, the
     receiver `HMAC-SHA256(K, "vitral pairing receiver" || h)`, 32 bytes each, where the
     labels are ASCII. Each peer MUST verify the other's confirmation and close the link
     if it differs.

   **SPAKE2.** This is SPAKE2 over the Ed25519 curve as the `spake2` libraries for
   Python (version 0.8) and Rust (version 0.4) implement it. `B` is the Ed25519 base point
   and `ℓ` its prime order, `2^252 + 27742317777372353535851937790883648493`.

   - `w`, the password as a scalar: the 48 bytes of HKDF-SHA256 ([RFC
     5869](https://www.rfc-editor.org/rfc/rfc5869)) with an empty salt, the password as
     input key material and the info `SPAKE2 pw`, read as a big-endian integer, modulo `ℓ`.
   - The constants `M` and `N` are the points with these compressed encodings:
     `M = 15cfd18e385952982b6a8f8c7854963b58e34388c8e6dae891db756481a02312`,
     `N = f04f2e7eb734b2a8f8b472eaf9c3c632576ac64aea650b496a8a20ff00e583c3`.
   - Side A chooses a random scalar `x` and sends `X = x·B + w·M`; side B chooses `y` and
     sends `Y = y·B + w·N`. A SPAKE2 message is 33 bytes: `0x41` (`A`) or `0x42` (`B`),
     then the 32-byte compressed encoding of the point ([RFC
     8032](https://www.rfc-editor.org/rfc/rfc8032), section 5.1.2). A peer MUST close the
     link on a message of another length, with the wrong side byte, or whose point does
     not decode.
   - Side A computes `Z = x·(Y − w·N)`, side B `Z = y·(X − w·M)`; both give the same
     point.
   - `K = SHA-256(SHA-256(password) || SHA-256("vitral sender") ||
     SHA-256("vitral receiver") || X || Y || Z)`, where `X`, `Y` and `Z` are the 32-byte
     encodings, without the side byte. `K` is 32 bytes.

   Appendix A gives the values for fixed secrets.
   - On success each peer stores the other's static public key as trusted in the role
     it had in this link. A key trusted as a sender MUST NOT be accepted without
     pairing as a receiver, nor the reverse: a receiver sees the screen and may
     control it.

   Because `h` is bound into the confirmation, a pairing exchange cannot be relayed
   between two different handshakes. A receiver SHOULD show a new code for every
   attempt.

   A peer that has sent its confirmation has let the other peer test one code. If the
   link then ends without a verified confirmation from the other peer, for any reason
   (a wrong value, a closed link, a timeout), the pairing counts as failed. A peer
   MUST pause pairing after repeated failures, for a time that grows with each further
   failure, and MUST keep accepting peers it already trusts while pairing is paused.

   A peer SHOULD give up a handshake whose steps take too long, so that a silent peer
   cannot keep others from connecting.
6. **Transport.** Frames (section 3) are concatenated and cut into chunks of at most
   65 519 bytes (a record, less the tag); each chunk is sent as one record, encrypted as
   step 3 describes. A chunk may end in the middle of a frame, and the next one
   continues it. Without pairing, the first chunk in each direction uses nonce 1; after
   pairing, nonce 3.

### 3.2 WebSocket links

A receiver that runs in a web browser cannot open or accept TCP connections, so the
sender accepts a WebSocket connection ([RFC 6455](https://www.rfc-editor.org/rfc/rfc6455))
instead. Everything in section 3.1 applies, with these differences:

- Each record is one binary WebSocket message, without the `u16` length prefix. The
  preamble is the first message in each direction.
- The path of the upgrade request is not significant; receiver pages served by the
  sender use `/link`.
- Senders send no Ping frames, and browsers send none on their own. Version 0 senders
  ignore a Ping frame instead of answering it, and on a Close frame close the TCP
  connection without echoing it; both are departures from RFC 6455 that browsers
  tolerate.
- The sender is the WebSocket server, and it usually also serves the page that runs
  the receiver. It MUST refuse an upgrade whose `Origin` is not the address the page
  was served from, so that pages from other sites cannot reach it.
- The sender MUST refuse every request, for the page or for an upgrade, whose `Host`
  is neither an address nor a name that only the local network can give (`localhost`,
  a name without dots, a name under `.local`). A page on the internet can point a name
  of its own at the sender's address; without this check the browser would treat that
  page as the receiver page.
- Text messages are a protocol error, as are a message longer than a record, a
  fragment out of order and a control frame that is fragmented or longer than 125
  bytes. Closing the WebSocket closes the link.

The link is encrypted by Noise as on TCP, so it does not depend on TLS. The page itself
is delivered over plain HTTP on the local network; a user who needs to rule out a
tampered page on that network should use a native receiver.

### 3.3 WebTransport links

A receiver page served over HTTPS, for example by a website, cannot open a WebSocket to
an address on the local network, and the sender has no certificate that browsers trust.
Such a page reaches the sender over WebTransport (HTTP/3) instead, and names the sender's
certificate by its SHA-256 fingerprint (`serverCertificateHashes`). Everything in
section 3.1 applies, with these differences:

- The sender is the server. It listens on UDP, on the port number of its WebSocket
  listener. The path of the session request is `/link`; the sender MUST refuse other
  paths, and sessions whose `Origin` is not one it was configured to accept.
- The receiver opens one bidirectional stream. The stream carries the link exactly as
  TCP does: the preamble, then records, each preceded by its length (`u16`). Closing
  the stream closes the link.
- When `AUDIO_LANE` was negotiated (section 4.2), the sender MAY open one
  unidirectional stream to the receiver, the **audio lane**, which carries its audio
  packets apart from the link (section 5.18.1). It opens no other stream.
- When `CURSOR_DATAGRAMS` was negotiated (section 4.2), the sender MAY send its cursor
  moves as WebTransport datagrams, sealed under a key that `CursorLane` carries
  (section 5.9.1). No other datagrams are sent.
- The sender's certificates use ECDSA with P-256 and are valid for at most 14 days, as
  browsers require for certificates named by fingerprint. A sender keeps certificates
  made in advance, each starting before the previous one ends, so that receivers can
  learn their fingerprints before they are used.
- A sender tells a receiver page where it is in the fragment of the page's address,
  which browsers do not send to the server of the page:
  `v=0&a=<host>:<port>&h=<fingerprint>,<fingerprint>...`, where each fingerprint is
  the SHA-256 of a certificate in unpadded base64url (RFC 4648, section 5). A page MUST
  ignore a fragment whose version is not `0`, and MUST ignore keys it does not know. A
  sender usually shows this address as a QR code.
- A sender that is also reachable over USB links, network interfaces to a device on a
  cable (a phone sharing its connection, a board set up as a USB Ethernet gadget), MAY
  add their addresses, in the order to try them: `&u=<host>:<port>,<host>:<port>...`.
  A page tries those first, then `a`, and SHOULD take one of them once it answers while
  linked through `a`. A page MAY pass over all but the first four. Which addresses are on
  such links is the sender's knowledge; nothing in the link itself depends on it.

A sender that accepted a receiver over WebTransport, when `CERTIFICATES` was
negotiated, MAY tell it the certificates it will present in the weeks ahead, once the
greeting is done:

`Certificates` (`0x05`):

| Field | Type | Description |
|-------|------|-------------|
| `count` | `u8` | 1 to 16. |
| `hashes` | `count` × 32 bytes | SHA-256 fingerprints, the certificate presented now first, then those that follow, oldest first. |

A receiver page keeps them in place of the fingerprints of the address it keeps for that
sender, so that it reaches the sender again, without a new address, for as long as one
of them is valid. Fingerprints are not secret: they let a browser accept a certificate,
and grant nothing; they travel inside the encrypted link, to a paired receiver only. A
receiver MUST close the link on `Certificates` when `CERTIFICATES` was not negotiated,
or with a count outside 1 to 16.

The TLS layer authenticates nothing on its own: the certificate is named by whoever
gave the page its address. The Noise handshake of section 3.1 authenticates the peers,
as on every link.

The sender speaks TLS 1.3 only. Its key exchange SHOULD include the hybrid group
`X25519MLKEM768` (codepoint `0x11EC`, X25519 and ML-KEM-768), which current browsers
offer, and prefer it to classical groups whenever the browser sends a share for it;
it MAY accept X25519 and P-256 from a browser that offers neither. The link inside is
post-quantum on its own (section 3.1); the hybrid TLS keeps a recording from showing
even the framing and the record lengths around it.

## 4. Session

### 4.1 Handshake

1. As soon as the link is open, each peer sends `Hello` as its first message. Neither
   peer waits for the other before sending its own `Hello`.
2. A peer MUST close the link if the first message it receives is not `Hello`, if the
   other peer's `version` differs from its own, or if the other peer's `role` is not
   the expected one.
3. A peer MUST close the link if it receives a second `Hello`.
4. The sender MUST NOT send any message other than `Hello` until it has received and
   accepted the receiver's `Hello`. It then sends `OutputConfig` for every output before
   referring to it.

### 4.2 Capabilities

Each peer announces in `Hello` the optional features it supports, as bit flags:

| Bit | Name | Meaning |
|-----|------|---------|
| 0 | `LZ4` | The peer accepts or produces LZ4-encoded updates. |
| 1 | `LAYER_COPY` | The peer accepts or produces `LayerCopy`. |
| 2 | `INPUT` | Receiver: it sends pointer and keyboard input. Sender: it accepts input. |
| 3 | `VIDEO_AV1` | Receiver: it decodes AV1 video layers. Sender: it encodes them. |
| 4 | `VIDEO_VP9` | The same for VP9. |
| 5 | `VIDEO_H264` | The same for H.264. |
| 6 | `SCREEN_SIZE` | Receiver: it says its screen's size with `ScreenSize`. Sender: it accepts that message. |
| 7 | `TOUCH` | Receiver: it sends fingers with `Touch`. Sender: it accepts them, as a touch screen. Used only with `INPUT`. |
| 8 | `TEXT` | Receiver: it sends typed text with `Text`. Sender: it types it. Used only with `INPUT`. |
| 9 | `CARET` | Sender: it says where the text cursor is with `Caret`. Receiver: it takes it. |
| 10 | `LZ4_SUB` | The peer accepts or produces `Lz4Sub` updates (section 5.6). |
| 11 | `ZSTD` | The peer accepts or produces `Zstd` updates (section 5.6). |
| 12 | `TILES` | Receiver: it keeps tiles and draws them again (section 5.7a). Sender: it may ask. |
| 13 | `BLEND` | Receiver: it fades areas as told (section 5.7b). Sender: it may ask. |
| 14 | `VIDEO_HEVC` | The same for HEVC (H.265). |
| 15 | `VIDEO_MASK` | Receiver: it shows a video layer only in the tiles a `VideoMask` names (section 5.14). Sender: it may send masks. |
| 16 | `REPORT` | Receiver: it may send `Report` (section 5.13). Sender: it writes reports to its log. |
| 17 | `CHECK` | Receiver: it may send `Check` (section 5.17). Sender: it compares checks with what it records. |
| 18 | `CURSOR_DENSITY` | Receiver: it takes cursor pictures finer than the output (section 5.8). Sender: it may send them. |
| 19 | `CERTIFICATES` | Sender: it may send `Certificates` (section 3.3). Receiver: it keeps them. |
| 20 | `VIDEO_AV1_444` | Receiver: it decodes AV1 video layers in 4:4:4 (section 5.14). Sender: it may encode them. Used only with `VIDEO_AV1`. |
| 21 | `VIDEO_HEVC_444` | The same for HEVC in 4:4:4. Used only with `VIDEO_HEVC`. |
| 22 | `AUDIO_OPUS` | Sender: it sends the sound it plays as an Opus stream (section 5.18). Receiver: it plays it. |
| 23 | `SCREENS` | Receiver: it may announce several screens with `Screens`, and shows on each the output of its identifier (section 5.19). Sender: it accepts that message. |
| 24 | `AUDIO_LANE` | On WebTransport links only (section 3.3). Sender: it may send its audio packets on the audio lane (section 5.18.1). Receiver: it reads that lane. Used only with `AUDIO_OPUS`. |
| 25 | `DISPLAY_RATE` | Receiver: it may say how many pictures a second its screen shows with `DisplayRate` (section 5.20). Sender: it accepts that message. |
| 26 | `PACKED` | The peer accepts or produces `Packed` updates (section 5.6.1). |
| 27 | `VIDEO_SCALE` | Receiver: it takes `VideoScale` and decodes a video layer at a smaller coded size (section 5.14). Sender: it may send it. |
| 28 | `TILES_4K` | Receiver: it keeps 4096 tiles instead of 1024 (section 5.7a). Sender: it may use them. Used only with `TILES`. |
| 29 | `ZSTD_DICT` | The peer accepts or produces `Packed` updates compressed with the built-in Zstandard dictionary (section 5.6.1). Used only with `PACKED` and `ZSTD`. |
| 30 | `CURSOR_DATAGRAMS` | On WebTransport links only (section 3.3). Sender: it may send its cursor moves as datagrams, with `CursorLane` (section 5.9.1). Receiver: it reads them. |
| 31 | `MORE` | The peer announces more features in a second word, with `Features` (section 4.2.1). |

A peer MUST ignore a bit it does not implement, so that peers implementing a later
revision remain compatible. Bit 31 is the last of the word: later features go in the
second word.

#### 4.2.1 The second word: `Features` (`0x08`)

| Field | Type | Description |
|-------|------|-------------|
| `caps` | `u32` | The features of the second word the peer supports, as bit flags. |

`Hello` cannot grow: a peer of an earlier revision closes the link on a `Hello` with
bytes past its fields, or on a message type it does not know. So the second word goes
in a message of its own, sent only to a peer that said it takes it:

1. A peer that supports any feature of the second word sets `MORE` in its `Hello`.
2. Once a peer has accepted the other's `Hello`, and both set `MORE`, it sends
   `Features` as its next message: the sender before `OutputConfig`, the receiver
   before `ScreenSize`, `Screens` or `DisplayRate`. A peer whose `Hello` set `MORE`
   but received a `Hello` without it, or whose own `Hello` did not set it, never
   sends `Features`.
3. The negotiated features of the second word are the bitwise AND of the two `Features`,
   restricted to the bits defined below; bits this document does not define are
   ignored. A peer MUST NOT use a feature of the second word before it received the
   other's `Features`.
4. A peer MUST close the link on `Features` when `MORE` was not negotiated, or on a
   second `Features`.

| Bit | Name | Meaning |
|-----|------|---------|
| 0 | `WINDOWS` | Sender: it lists its windows and screens with `WindowList`, moves a window where `WindowRequest` asks, says with `TextFocus` when a text field has focus on the receiver's screen, tells the receiver how it shows the desktop with `ScreenOptions`, and does for it what `ScreenRequest` asks (section 5.21). Receiver: it takes them, and may ask. |
| 1 | `PEN` | Receiver: it sends a tablet's pen with `Pen` (section 5.13). Sender: it accepts it, as a pen of its own whose applications get its pressure. Used only with `INPUT`. |
| 2 | `WINDOWS_AFTER_LOGIN` | Sender: it does not list its windows yet, and will once its user logs in again, as when the desktop's extension that lists them is installed and enabled but not loaded yet; announced only without `WINDOWS`. Receiver: it may tell its user so, and asks for the list with `WindowRequest` to say that its user wants it (section 5.21). |
| 3 | `FINGER_SCROLL` | Receiver: it sends a finger's slide as `FingerScroll` (section 5.13), the distance it moved in the output's pixels, where `TOUCH` was not negotiated. Sender: it scrolls by that distance as a touchpad's fingers would, and lets its applications go on scrolling by themselves once the finger lifts. Used only with `INPUT`. |
| 4 | `INTEGER_SCALE` | Receiver: it understands bit 3 of `ScreenOptions`'s `flags` (section 5.21), and then offers only the scales `100` and `200`, and the sender's choice, for its own screen. Sender: it sets that bit where its desktop scales a device's screen by whole numbers only. Announced by a sender only with `WINDOWS`. |
| 5 | `DELTA` | The peer accepts or produces `Delta` updates: a rectangle's new pixels as their difference from the pixels the receiver holds there (section 5.6.2). |

Bits 6 to 31 of the second word are reserved; a peer sends them as zero.

The **negotiated** features of a link are the bitwise AND of the two announced sets,
restricted to the bits defined above. Only negotiated features may be used:

- A sender MUST NOT send an `LZ4`-encoded `LayerUpdate` unless `LZ4` was negotiated. It
  sends raw pixels instead.
- A sender MUST NOT send an `Lz4Sub`-encoded `LayerUpdate` unless `LZ4_SUB` was
  negotiated. It sends `LZ4` when that was negotiated, and raw pixels otherwise.
- A sender MUST NOT send a `Zstd`-encoded `LayerUpdate` unless `ZSTD` was negotiated.
- A sender MUST NOT send a `Packed`-encoded `LayerUpdate` unless `PACKED` was
  negotiated, nor one of its Zstandard forms (`4`, `5`) unless `ZSTD` was negotiated
  too, nor the form with the dictionary (`5`) unless `ZSTD_DICT` was negotiated too
  (section 5.6.1).
- A sender MUST NOT send a `Delta`-encoded `LayerUpdate` unless `DELTA` of the second
  word was negotiated (section 4.2.1), nor one whose inner encoding, or the form of it,
  the rules above forbid it to send as an update of its own (section 5.6.2).
- A sender MUST NOT send `TileKeep` or `TileDraw` unless `TILES` was negotiated, nor
  name a slot from 1024 on unless `TILES_4K` was negotiated too.
- A sender MUST NOT send `LayerBlend` unless `BLEND` was negotiated.
- A sender MUST NOT send `LayerCopy` unless `LAYER_COPY` was negotiated. It sends the
  destination area as a `LayerUpdate` instead.
- A receiver MUST NOT send input messages (section 5.13) unless `INPUT` was negotiated,
  nor `Touch`, `Text`, `Pen` or `FingerScroll` unless `TOUCH`, `TEXT`, `PEN` or
  `FINGER_SCROLL` (the last two of the second word, section 4.2.1) was negotiated too,
  and a sender MUST treat input it did not negotiate as a protocol error. A sender
  announces `TOUCH`, `TEXT`, `PEN` and `FINGER_SCROLL` only with `INPUT`, `PEN` only
  where the applications it delivers the pen to get its pressure, and `FINGER_SCROLL`
  only where it does not take fingers as a touch screen. A receiver sends fingers as
  `Touch` where `TOUCH` was negotiated, and never `FingerScroll` then.
- A sender MUST NOT create a video layer with a codec that was not negotiated (section
  5.14). With several negotiated, it SHOULD prefer AV1, then HEVC, then VP9, then H.264:
  the fewest bits for a picture. The 4:4:4 bits play no part in that choice.
- A sender MUST NOT send `VideoScale` unless `VIDEO_SCALE` was negotiated (section
  5.14).
- A sender MUST NOT send `CursorLane`, nor cursor datagrams, unless `CURSOR_DATAGRAMS`
  was negotiated (section 5.9.1). A peer announces `CURSOR_DATAGRAMS` only on a
  WebTransport link (section 3.3).
- A sender MUST NOT create a 4:4:4 video layer unless both the codec's bit and its
  4:4:4 bit (`VIDEO_AV1_444` with `VIDEO_AV1`, `VIDEO_HEVC_444` with `VIDEO_HEVC`)
  were negotiated. A peer SHOULD announce a 4:4:4 bit only where it codes such
  streams in hardware: 4:4:4 must not move decoding or encoding to the processor.
- A sender MUST NOT send `AudioStart` or `AudioPacket` unless `AUDIO_OPUS` was
  negotiated, nor `AudioOwner`, and a receiver MUST NOT send `AudioWant` unless it was
  (section 5.18).
- A sender MUST NOT open an audio lane, nor send an `AudioStart` with a `key`, unless
  both `AUDIO_OPUS` and `AUDIO_LANE` were negotiated (section 5.18.1). A peer
  announces `AUDIO_LANE` only on a WebTransport link (section 3.3).
- A receiver MUST NOT send `Screens` unless `SCREENS` was negotiated (section 5.19).
- A receiver MUST NOT send `DisplayRate` unless `DISPLAY_RATE` was negotiated
  (section 5.20).
- A sender MUST NOT send `WindowList`, `TextFocus` or `ScreenOptions`, and a receiver
  MUST NOT send `WindowRequest` or `ScreenRequest`, unless `WINDOWS` of the second word
  was negotiated (sections 4.2.1, 5.21). A sender announces `WINDOWS` only where it can
  list and move its desktop's windows, and `WINDOWS` and `WINDOWS_AFTER_LOGIN` only with
  `INPUT`: a sender that only shows its desktop offers neither. The one exception: where `WINDOWS_AFTER_LOGIN`
  was negotiated and `WINDOWS` was not, a receiver MAY send a `WindowRequest` of action
  `0`, and no other.
- A receiver MUST treat the use of a feature that was not negotiated as a protocol
  error (section 6).

Raw pixel updates and every message without a capability bit are always available.

### 4.3 Flow control

A receiver acknowledges every `Commit` (section 5.12). A sender SHOULD limit
the number of commits per output that are sent but not yet acknowledged; three is a
suitable default.

When the limit is reached, the sender SHOULD NOT queue further frames. It keeps its
changes and sends them, combined, in the next frame it is allowed to send. Because only
the difference with the receiver's cache travels, the receiver then jumps directly to the
latest state. On a link that cannot carry every frame, the frame rate drops while the
delay between a change and its presentation stays bounded.

A sender MUST treat an acknowledgement of a commit it has not sent as a protocol error.

Audio (section 5.18) is outside flow control: its messages are not part of any frame,
are not counted among the frames in flight and are never held back while frames wait.
On a link that queues frames below the protocol, as QUIC does, an audio packet still
waits behind the frames queued before it; the audio lane (section 5.18.1) lets it go
before them.

## 5. Messages

| Type | Name | Direction |
|------|------|-----------|
| `0x01` | `Hello` | both |
| `0x02` | `OutputConfig` | sender → receiver |
| `0x03` | `Goodbye` | sender → receiver |
| `0x04` | `ScreenSize` | receiver → sender |
| `0x05` | `Certificates` | sender → receiver |
| `0x06` | `Screens` | receiver → sender |
| `0x07` | `DisplayRate` | receiver → sender |
| `0x08` | `Features` | both |
| `0x10` | `LayerCreate` | sender → receiver |
| `0x11` | `LayerDestroy` | sender → receiver |
| `0x12` | `LayerPlace` | sender → receiver |
| `0x13` | `LayerUpdate` | sender → receiver |
| `0x14` | `LayerCopy` | sender → receiver |
| `0x15` | `TileKeep` | sender → receiver |
| `0x16` | `TileDraw` | sender → receiver |
| `0x17` | `LayerBlend` | sender → receiver |
| `0x20` | `CursorImage` | sender → receiver |
| `0x21` | `CursorMove` | sender → receiver |
| `0x22` | `CursorShape` | sender → receiver |
| `0x24` | `CursorDensity` | sender → receiver |
| `0x23` | `Caret` | sender → receiver |
| `0x25` | `CursorLane` | sender → receiver |
| `0x30` | `Commit` | sender → receiver |
| `0x31` | `Ack` | receiver → sender |
| `0x40` | `VideoCreate` | sender → receiver |
| `0x41` | `VideoFrame` | sender → receiver |
| `0x42` | `VideoKeyframeRequest` | receiver → sender |
| `0x43` | `VideoMask` | sender → receiver |
| `0x44` | `VideoScale` | sender → receiver |
| `0x50` | `PointerMotion` | receiver → sender |
| `0x51` | `PointerButton` | receiver → sender |
| `0x52` | `PointerAxis` | receiver → sender |
| `0x53` | `Key` | receiver → sender |
| `0x54` | `Touch` | receiver → sender |
| `0x55` | `Text` | receiver → sender |
| `0x56` | `Report` | receiver → sender |
| `0x57` | `Check` | receiver → sender |
| `0x58` | `FingerScroll` | receiver → sender |
| `0x5f` | `Pen` | receiver → sender |
| `0x60` | `AudioStart` | sender → receiver |
| `0x61` | `AudioPacket` | sender → receiver |
| `0x62` | `AudioWant` | receiver → sender |
| `0x63` | `AudioOwner` | sender → receiver |
| `0x70` | `WindowList` | sender → receiver |
| `0x71` | `WindowRequest` | receiver → sender |
| `0x72` | `TextFocus` | sender → receiver |
| `0x73` | `ScreenOptions` | sender → receiver |
| `0x74` | `ScreenRequest` | receiver → sender |

Types `0x45`–`0x4f` are reserved for video layers, `0x64`–`0x6f` for audio, `0x75`–`0x7f`
for the window list. Unknown types MUST be treated as a
protocol error.

### 5.1 `Hello` (`0x01`)

| Field | Type | Description |
|-------|------|-------------|
| `magic` | 4 bytes | ASCII `VTRL`. |
| `version` | `u16` | Protocol version; `0` for this document. |
| `role` | `u8` | `0` sender, `1` receiver. |
| `caps` | `u32` | Capability bits (section 4.2). |

### 5.2 `OutputConfig` (`0x02`)

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | Output identifier chosen by the sender. |
| `width`, `height` | `u32` | Size in pixels, 1 to 16384. |
| `refresh_mhz` | `u32` | Nominal refresh rate in millihertz; `0` if unknown. |

Sending `OutputConfig` again for an existing output resizes it: its picture becomes
black and is composed whole at its next `Commit`. Its layers and the numbering of its
frames (`seq`) stay as they are. Version 0 has no way to remove an output.

Where no layer covers an output, it is black (`0x00000000`).

### 5.3 `LayerCreate` (`0x10`)

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Layer identifier, unique among live layers. |
| `output` | `u16` | Output the layer belongs to. |
| `width`, `height` | `u32` | Size in pixels, 1 to 16384. |

A new layer is filled with zero pixels, is hidden, and is placed at (0, 0) with `z = 0`.

### 5.4 `LayerDestroy` (`0x11`)

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Layer to remove. Its cache is released. |

### 5.5 `LayerPlace` (`0x12`)

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Layer to place. |
| `x`, `y` | `i32` | Position of the layer's top-left corner on its output. May be negative. |
| `z` | `i16` | Stacking order; higher values are drawn on top. Ties are broken by ascending layer identifier. |
| `visible` | `bool` | Whether the layer is drawn. |

Parts of a layer outside its output are clipped.

### 5.6 `LayerUpdate` (`0x13`)

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Layer to update. |
| `rect` | `rect` | Area of the layer to replace. MUST lie inside the layer. |
| `encoding` | `u8` | `0` raw, `1` LZ4, `2` Lz4Sub, `3` Zstd, `4` Packed, `5` Delta. |
| `length` | `u32` | Length of `data`. |
| `data` | bytes | Encoded pixels of `rect`. |

Encodings:

- **Raw (`0`):** `rect.w × rect.h` pixels; `length` MUST equal `rect.w × rect.h × 4`.
- **LZ4 (`1`):** a `u32` holding the uncompressed size, which MUST equal
  `rect.w × rect.h × 4`, followed by one LZ4 block. A receiver MUST check the declared
  size before decompressing and MUST NOT allocate more than that size.
- **Lz4Sub (`2`):** the same LZ4 block as encoding `1`. Before compression, each byte
  is stored as the difference from the byte four positions earlier in the same row
  (the same colour of the pixel to the left). The first pixel of every row is stored
  unchanged. A receiver restores the pixels after decompressing, one row of `rect.w`
  pixels at a time. The result is exact.
- **Zstd (`3`):** a `u32` holding the uncompressed size, which MUST equal
  `rect.w × rect.h × 4`, followed by exactly one Zstandard frame (RFC 8878) of the
  pixels, with nothing after it. The frame MUST NOT name a dictionary, MUST NOT ask for
  a window larger than 8 MiB, and, if it states its content size, MUST state the size
  above. A receiver MUST check these before decompressing, MUST NOT allocate more than
  the declared size, and MUST treat a frame that yields more or fewer bytes as a
  protocol error. Senders use it for large updates, which it shrinks about twice as much
  as LZ4, at some more time to decode.
- **Packed (`4`):** one of the forms of section 5.6.1, chosen by the sender for each
  update.
- **Delta (`5`):** the difference between the new pixels of `rect` and the pixels the
  layer holds there, in one of the encodings above (section 5.6.2).

#### 5.6.1 Packed updates

Interface pictures are mostly flat colours, a few colours of text, or anti-aliased text
whose colour channels move together. A `Packed` update stores such a rectangle in one of
six forms. Its `data` starts with two bytes:

| Field | Type | Description |
|-------|------|-------------|
| `form` | `u8` | `0` to `5`, below. Any other value is a protocol error. |
| `top` | `u8` | The top byte (the `X` of XRGB8888) of every pixel of the rectangle. |

Let `n` be `rect.w × rect.h`, which MUST be 1 or more; colours are stored as three bytes,
blue, green, red. What follows depends on `form`:

- **Solid (`0`):** one colour, three bytes, and nothing after it. Every pixel is that
  colour.
- **Palette (`1`, `2`):** `count_minus_one` (`u8`), 1 to 15, then `count_minus_one + 1`
  colours, then the pixels' indices into them. Each index takes 1 bit with 2 colours,
  2 bits with 3 or 4, and 4 bits with 5 to 16; pixel `i`, in row order, is the index at
  bit `(i mod k) × bits` of byte `i div k`, the least significant first, where
  `k = 8 / bits`. The indices take `ceil(n / k)` bytes. Form `1` stores those bytes as
  they are, and nothing after them; form `2` stores one LZ4 block of them, without a
  size before it, which MUST decompress to exactly `ceil(n / k)` bytes. An index of no
  colour is a protocol error.
- **Planes (`3`, `4`, `5`):** the pixels as three planes of `n` bytes, one after the
  other: green, red minus green, blue minus green (each modulo 256). In each plane, row
  by row of `rect.w` bytes, every byte is stored as its difference, modulo 256, from the
  byte before it in the same row; the first byte of a row is stored as it is. Neutral
  colours, as in most text, make the two last planes zeros. Form `3` stores one LZ4
  block of the `3 × n` bytes, without a size before it, which MUST decompress to exactly
  `3 × n` bytes. Form `4` stores them as encoding `3` stores pixels: a `u32` holding
  `3 × n`, then one Zstandard frame under the same rules. Form `5` is form `4` with one
  difference: the frame MUST name the dictionary `0x56540001` (its `Dictionary_ID`,
  RFC 8878, section 3.1.1.1.3), and is decompressed with that dictionary; a frame that
  names no dictionary or another one is a protocol error.

The dictionary of form `5` is part of this protocol: the 16 384 bytes of
`crates/vitral-codec/src/ui_dict.zstd` in the reference implementation, a Zstandard
dictionary (RFC 8878, section 5) whose SHA-256 is
`9b2829ac9684d07cc2ce4ad290f9b570e508333671347848d27f89bbb9ca9657`. It was made from
synthetic interface pictures only (`scripts/ui-dict.sh`); a dictionary with other
content takes another identifier. Senders use form `5` for small and medium updates on
slow links, where a dictionary saves the most.

Every form is exact: the receiver rebuilds the same pixels the sender had. The sender
chooses the form of each update (the reference implementation takes a palette for 16
colours or fewer, and otherwise the smallest of the planes' forms it may use); the
receiver needs nothing but the form.

#### 5.6.2 Delta updates

A picture that changes a little everywhere, as a page whose text is drawn again with
other anti-aliasing, or a gradient one level lighter, costs as much in any encoding
above as a new picture. A `Delta` update sends what changed instead: for each byte of
each pixel of `rect`, the new byte minus the byte the layer holds there, modulo 256.
Unchanged pixels become zeros, and a colour that moves by the same step everywhere
becomes one constant; both compress to almost nothing. Its `data` is:

| Field | Type | Description |
|-------|------|-------------|
| `inner` | `u8` | The encoding of the differences: `0` to `4`. `5`, or any other value, is a protocol error. |
| `differences` | bytes | The differences, as encoding `inner` stores the pixels of `rect` (sections 5.6, 5.6.1), under the same rules. |

The receiver decodes `differences` as encoding `inner` would decode the pixels of `rect`,
into `rect.w × rect.h` values of four bytes. It then adds each byte, modulo 256, to the
same byte of the same pixel the layer holds, the unused top byte included. The pixels
added to are those of the layer as it stands after every message before the update, in
the same frame or an earlier one. The result is exact.

The rules of `LayerUpdate` apply: the layer MUST exist and MUST NOT be a video layer,
and `rect` MUST lie inside it. A receiver MUST check them, and the features `inner` and
its form need (section 4.2), before decoding.

A sender keeps a copy of every layer as the receiver holds it, so it knows the pixels
the differences apply to. It sends a `Delta` where that is smaller than the same pixels
in the encodings it may use on their own; the reference implementation codes small
updates both ways, and chooses for large ones from a sample of their rows. Subtraction,
rather than exclusive
or, keeps a step of one level a constant: a gradient one level lighter gives a
difference of `1` in every byte, while exclusive or gives `1`, `3`, `1`, `7` and so on.

### 5.7 `LayerCopy` (`0x14`)

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Layer to modify. |
| `src` | `rect` | Source area inside the layer. |
| `dst_x`, `dst_y` | `u32` | Top-left corner of the destination inside the same layer. |

Copies pixels already in the cache, as if through an intermediate buffer, so source and
destination may overlap. Both areas MUST lie inside the layer. Typical use: scrolling.

### 5.7a Tiles: `TileKeep` (`0x15`) and `TileDraw` (`0x16`)

A receiver that announced `TILES` keeps up to 1024 tiles, in slots numbered 0 to 1023,
each of at most 64 by 64 pixels: at most 16 MiB. When `TILES_4K` was negotiated too, it
keeps up to 4096, in slots 0 to 4095: at most 64 MiB. A session starts with every slot
empty.
The sender chooses the slots and knows what each holds, so what comes back on the screen
(a menu reopened, a window restored, a tab shown again) is drawn from a kept tile
instead of travelling again.

`TileKeep`:

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Layer the pixels are kept from. |
| `src` | `rect` | Area of the layer kept, as it is now. 1 to 64 pixels wide and high. |
| `slot` | `u16` | Slot that keeps them, below the number of slots; what it kept before is dropped. |

`TileDraw`:

| Field | Type | Description |
|-------|------|-------------|
| `slot` | `u16` | Slot drawn from, below the number of slots. |
| `layer` | `u32` | Layer drawn into. |
| `dst_x`, `dst_y` | `u32` | Top-left corner, in the layer, where the tile goes, at its size. |

No pixels travel. Both messages apply in order with the other messages of the frame, so
a tile is kept from the pixels as they stand after what came before it. `src` and the
drawn area MUST lie inside their layers, which MUST NOT be video layers; a slot drawn
from MUST hold a tile; a slot or size beyond the limits above is a protocol error. A
sender draws a tile only where its pixels are exactly those of the area it replaces, so
the picture is the same as if the pixels had been sent.

### 5.7b `LayerBlend` (`0x17`)

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Layer to fade. |
| `rect` | `rect` | Area of the layer to fade. MUST lie inside the layer. |
| `alpha` | `u16` | Scale of every colour, in 256ths: 0 to 512. |
| `beta` | `i16` × 3 | Added to red, green and blue, after scaling: -255 to 255 each. |

Fades the pixels the receiver has, with no pixels travelling: a dialog's shadow dimming
what is behind it, a selection tinting a list, a screen fading to black. Each colour `v`
of each pixel of `rect` becomes `((v * alpha + 128) >> 8) + beta`, in integers, clamped
to 0..=255; the unused byte stays. Every peer computes the same result. `alpha` above
512, a `beta` outside -255..=255, an area outside the layer or a video layer is a
protocol error.

A sender may fade an area whose new pixels differ from the faded ones by a shade or two,
as a system's own blending often does, while the area changes; it then sends the exact
pixels as soon as the area settles, so that the picture is exact again a moment after
it stops moving.

### 5.8 `CursorImage` (`0x20`)

Each link has one cursor. When the link opens, it has no picture and no shape, and it
is hidden. `CursorImage` sets its picture, `CursorMove` its output, position and
visibility, and `CursorShape` asks for a cursor of the receiver's own. Picture and shape
are independent: a sender that wants only the receiver's own cursor hides the picture
with `CursorMove` and `visible = 0`.

| Field | Type | Description |
|-------|------|-------------|
| `width`, `height` | `u16` | Size, 1 to 256. |
| `hot_x`, `hot_y` | `u16` | Hotspot; MUST lie inside the image. |
| `pixels` | `u32` × `width × height` | ARGB8888 pixels. |

`CursorDensity` (`0x24`), only when `CURSOR_DENSITY` was negotiated:

| Field | Type | Description |
|-------|------|-------------|
| `density` | `u8` | Pixels of the cursor picture a side for each pixel of the output, 1 to 4. |

It applies to the `CursorImage` messages that follow, until the next `CursorDensity`;
until the first, the density is 1. A picture of density `d` covers `ceil(width / d)` by
`ceil(height / d)` pixels of the output, and its hot spot is at `(hot_x / d, hot_y / d)`
of the output's pixels, rounded down. A receiver that draws the cursor into the output
averages each `d` by `d` block, weighted by alpha; one that enlarges the cursor, where it
shows the output small, draws it from the fine pixels. A sender uses it for a cursor
finer than the screen it records, such as a system cursor read again at a larger size.
A receiver MUST close the link on `CursorDensity` when `CURSOR_DENSITY` was not
negotiated, or with a density outside 1 to 4.

### 5.9 `CursorMove` (`0x21`)

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | Output the cursor is on. |
| `x`, `y` | `i32` | Hotspot position on that output. |
| `visible` | `bool` | Whether the cursor is drawn. |

Cursor messages take effect immediately and do not wait for a `Commit`. The receiver
draws the cursor above all layers. Senders SHOULD send cursor messages ahead of pending
layer updates.

While the receiver's own pointer drives the sender's (section 5.13), a receiver MAY show
the last `CursorImage` as its own pointer, at the user's hand, instead of drawing it at
the position `CursorMove` gives: the cursor then moves without waiting for the link.

#### 5.9.1 Cursor datagrams: `CursorLane` (`0x25`)

On a WebTransport link (section 3.3) a `CursorMove` waits behind every frame QUIC has
queued before it, and behind any frame QUIC sends again after a loss. When
`CURSOR_DATAGRAMS` was negotiated, a sender MAY send its cursor moves as WebTransport
datagrams instead, which are neither ordered nor sent again: a lost one is replaced by
the next.

| Field | Type | Description |
|-------|------|-------------|
| `key` | 32 bytes | From a cryptographically secure random source, new for each `CursorLane`. |

The sender sends `CursorLane` on the link before its first datagram; the link is
encrypted (section 3.1), so the key travels only to the receiver. It MAY send another,
with a new key, which replaces the one before. A sender whose datagrams cannot be sent
sends its cursor moves on the link again; a link without datagrams works as before.

**A datagram** holds one `CursorMove`, 37 bytes:

| Field | Type | Description |
|-------|------|-------------|
| `seq` | `u64` | `1` for the first datagram under a key, one more for each after it. |
| `sealed` | 29 bytes | 13 bytes, `output` (`u16`), `x` and `y` (`i32`), `visible` (`u8`, `0` or `1`) and two zero bytes, sealed with ChaCha20-Poly1305 (RFC 8439) under the key of the last `CursorLane`, followed by the 16-byte tag. |

The nonce is the four bytes `CUR\0` (`43 55 52 00`) followed by `seq` (`u64`); the
associated data is the `seq` field, its eight bytes as sent. `seq` never wraps: a sender
sends a new `CursorLane` before it would.

**Receiving.** A receiver drops, without closing the link, a datagram that arrives
before any `CursorLane`, that is not 37 bytes long, whose `seq` is not greater than that
of the last datagram it accepted under the same key, that does not open, or whose
`visible` or last two bytes are out of range. It applies the others at once, as it
applies a `CursorMove` that arrived on the link, and drops one that would be a protocol
error there. A new `CursorLane` starts the count of `seq` again. A `CursorLane` when `CURSOR_DATAGRAMS` was not negotiated is a
protocol error.

**Test vector.** The key is the 32 bytes `0x00` to `0x1f`; the sender seals, as `seq` `1`,
a move to output `0` at (100, 200), visible, then, as `seq` `2`, a move to output `0` at
(−5, 7), hidden. The datagrams are (hexadecimal):

```
0100000000000000e9afb18815e7b1be55485d21dfb6200ea3ecaaed0b716a3e1a4101a363
0200000000000000a587a335d223ad202d3a6ded7cb5034889b3434af73c24d870ffc357c2
```

The reference implementation checks them in `crates/vitral-transport/src/cursor_lane.rs`.

### 5.10 `CursorShape` (`0x22`)

| Field | Type | Description |
|-------|------|-------------|
| `length` | `u8` | Length of `name`, 1 to 32. |
| `name` | bytes | Cursor name: lowercase ASCII letters, digits and `-`. |

Asks the receiver to show one of its own cursors instead of drawing one, which keeps the
cursor native and free of latency when the receiver's own pointer controls the sender
(section 5.13). Names are the CSS cursor keywords (`default`, `text`, `pointer`, `wait`,
`ew-resize`, ...); `none` hides the cursor. A receiver that does not know a name SHOULD
show its default cursor. Like other cursor messages, `CursorShape` takes effect
immediately. A receiver without a cursor of its own MAY ignore it.

`Caret` (`0x23`), only when `CARET` was negotiated:

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | Output the text cursor is on. |
| `x`, `y` | `i32` | Top-left corner of the text cursor, in that output's pixels. |
| `width`, `height` | `u16` | Its size; both `0` when there is no text cursor. |

Says where typed text goes, as the sender's system knows it, so that a receiver with a
small screen can bring the picture near it while the user types. A sender sends it
when the text cursor moves, appears or goes; like other cursor messages, it takes effect
immediately. A receiver MUST close the link on a `Caret` when `CARET` was not
negotiated, or on an unknown output.

### 5.11 `Commit` (`0x30`)

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | Output to present. |
| `seq` | `u64` | Frame number, increasing by one per output, starting at 1. |
| `sent_us` | `u64` | Sender timestamp in microseconds, on a clock of the sender's that does not go back. The receiver returns it unchanged in `Ack`. |

On `Commit`, the receiver composes the output from its visible layers and presents it.

Only differences between the `sent_us` of one link mean anything to a receiver. A
receiver MAY present a frame later than it arrives, to show the frames of a playing
video as far apart as their `sent_us` are through pauses of the link (a playout buffer).
It then applies and presents the frames in the order they were sent, each whole, and
does so only while nobody acts on the screen as far as it can tell: its user sends no
input, and the sender's cursor (section 5.9) and text cursor do not move.

### 5.12 `Ack` (`0x31`)

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | Output that was presented. |
| `seq` | `u64` | `seq` of the presented `Commit`. |
| `sent_us` | `u64` | `sent_us` of that `Commit`, unchanged. |

Sent by the receiver for every `Commit`, once it has composed that frame and handed it to
be shown. A receiver that holds a frame back in a playout buffer (section 5.11)
acknowledges that frame when it arrives instead: the time the frame waits there is no
delay of the link, and a sender would otherwise read it as one. A receiver acknowledges the commits of every output, also of outputs it does
not show. Acknowledgements are cumulative: acknowledging frame `seq` of an output
acknowledges every earlier frame of it. A sender ignores an acknowledgement older than
one it already has, and MUST treat an acknowledgement of an unknown output, or of a
frame not yet sent, as a protocol error. Senders use acknowledgements for flow control
(section 4.3) and to measure round-trip latency.

### 5.13 Input

Input messages travel from the receiver to the sender, only when `INPUT` was negotiated.
They describe what the user does on the receiving device; the sender decides what to do
with them, typically delivering them to the application under the pointer.

`PointerMotion` (`0x50`):

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | Output the pointer is over. |
| `x`, `y` | `i32` | Pointer position on that output, in its pixels. |

`PointerButton` (`0x51`):

| Field | Type | Description |
|-------|------|-------------|
| `button` | `u32` | Linux input event code: `0x110` left, `0x111` right, `0x112` middle. |
| `pressed` | `bool` | New state of the button. |

`PointerAxis` (`0x52`):

| Field | Type | Description |
|-------|------|-------------|
| `horizontal`, `vertical` | `i32` | Scrolling in 1/120 of a wheel step; positive values scroll right and down. |

`Key` (`0x53`):

| Field | Type | Description |
|-------|------|-------------|
| `key` | `u32` | Linux input event code of the key, which identifies its physical position, not the character it produces. The sender applies the keyboard layout. |
| `pressed` | `bool` | New state of the key. |

`Touch` (`0x54`), only when `TOUCH` was negotiated too:

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | Output the finger is on. |
| `id` | `u32` | The finger, the same from the moment it touches until it lifts or is taken away. |
| `phase` | `u8` | `0` it touches, `1` it moves, `2` it lifts, `3` it is taken away (the receiver's system took over the gesture: what it did should not take effect). |
| `x`, `y` | `i32` | Finger position on that output, in its pixels. Ignored when the phase is `3`. |
| `size` | `u16` | How many pixels of that output the finger touches across, `0` when unknown. A sender may aim the touch at the control under that area. |

A receiver sends `Touch` for fingers on a touch screen, instead of turning them into
pointer messages, when the sender can deliver them as touches: the sender's applications
then scroll, zoom and show their touch keyboards as on a tablet. A sender ignores a
finger that moves or lifts without having touched.

`FingerScroll` (`0x58`), only when `FINGER_SCROLL` of the second word (section 4.2.1)
was negotiated too:

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | Output the finger slides on. |
| `phase` | `u8` | `0` the finger moved, and the content moves with it; `1` the scrolling ends: the finger lifted, or touched again. |
| `horizontal`, `vertical` | `i32` | How far the content moves, in 1/256 of that output's pixels; positive values scroll right and down, so a finger that moves up scrolls down. `0` when the phase is `1`. |

A receiver sends `FingerScroll` for a finger that slides on a touch screen where the
sender takes no touches, instead of the wheel: the sender scrolls the application under
the pointer by that distance, as a touchpad's fingers would, so that its content moves
as far as the finger did. A slide is a run of phase `0` ended by one phase `1`, sent
when the finger lifts or is taken away; the application may then go on scrolling by
itself, slowing down, from the speed it saw (kinetic scrolling). A receiver also sends a
phase `1` alone when a finger touches while that may still go on: with no distance
before it, the application stops. A sender MUST NOT merge or drop a phase `1`; it MAY
add up phases `0` that wait to be applied. A sender converts the distance into the
units its applications scroll by; the reference implementation divides it by the
output's scale, and by how much the toolkit of the application under the pointer
multiplies a touchpad's scrolling (`docs/touch-linux.md`).

`Text` (`0x55`), only when `TEXT` was negotiated too:

| Field | Type | Description |
|-------|------|-------------|
| `length` | `u16` | Length of `text` in bytes, 1 to 256. |
| `text` | `length` bytes | UTF-8 text without control characters. |

A receiver sends `Text` for what is typed on a keyboard that gives characters rather
than keys, such as a phone's. The sender types the characters as they are, whatever its
keyboard layout. Keys such as Enter, Backspace or the arrows travel as `Key`.

`Report` (`0x56`), only when `REPORT` was negotiated:

| Field | Type | Description |
|-------|------|-------------|
| `length` | `u16` | Length of `text` in bytes, 1 to 256. |
| `text` | `length` bytes | UTF-8 text without control characters. |

A receiver sends `Report` to tell the sender, in words for a person, of something the
sender cannot see: that nothing arrived for a while, that data arrived but no frame was
applied, or why its previous link closed. A sender does not act on a report; it MAY
write it to its log. A sender MUST close the link on a `Report` that was not negotiated.

`Pen` (`0x5f`), only when `PEN` of the second word (section 4.2.1) was negotiated too:

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | Output the pen is over. |
| `phase` | `u8` | `0` it hovers, near the screen without touching it; `1` its tip touches; `2` it moves, or presses otherwise, while touching; `3` it lifts, and may still hover; `4` it goes out of range. |
| `x`, `y` | `i32` | Pen position on that output, in its pixels. Ignored when the phase is `4`. |
| `pressure` | `u16` | How hard the tip presses, from `0` to `65535`, the hardest the pen measures. `0` unless the phase is `1` or `2`. |
| `tilt_x`, `tilt_y` | `i8` | The angle between the pen and the normal of the screen, in degrees, from `-90` to `90`: in the plane of the X axis, positive when the pen leans towards the right, and in that of the Y axis, positive when it leans towards the bottom. `0` and `0` when upright or unknown. |
| `twist` | `u16` | The pen's rotation about its own axis, clockwise, in degrees, from `0` to `359`; `0` when unknown. |
| `buttons` | `u8` | Bit 0: the button on the pen's barrel is held. Bit 1: the pen is used by its eraser end. Other bits are zero. |

A receiver sends `Pen` for a tablet's stylus, instead of pointer or touch messages,
when the sender can deliver it as a pen: drawing applications then get its pressure and
tilt. There is one pen at a time. A receiver sends every phase that changes, in order:
a pen touches (`1`) and lifts (`3`) between hovering samples (`0`), or without them on
a device that does not see a pen hover, and goes out of range (`4`) when the device no
longer sees it. A sender MUST NOT merge or drop a `1`, `3` or `4`; it MAY apply only
the latest of several `0` or `2` that wait to be applied, so that it never falls
behind a pen that samples faster than it delivers. A sender puts what it receives in
order before delivering it: a pen that touches while out of range first hovers there,
one that hovers or goes out of range while touching first lifts, and a pen that moves
or lifts without touching is ignored. A sender ignores `pressure` when the pen does
not touch, and limits the position to the output.

Key and button codes are below `0x300`; a sender MUST close the link on any other. A
sender MAY limit how many keys and buttons are held at once (the reference implementation
allows 64), and how many fingers touch at once (it allows 10). When a link ends, the
sender MUST release every key and button its receiver still held, take away every
finger still touching, end a finger's scrolling, and lift its pen and take it out of
range, so that none stays pressed.

### 5.14 Video layers

A video layer is a layer whose pixels come from a compressed video stream, for areas
that change whole every frame, such as a film or a video call. Like other layers, it
belongs to one output, `LayerPlace` places, stacks, shows and hides it, and
`LayerDestroy` removes it; it shares the identifiers of other layers. It starts black
and hidden. `LayerUpdate` and `LayerCopy` on a video layer are protocol errors.

`VideoCreate` (`0x40`):

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Layer identifier, unique among live layers. |
| `output` | `u16` | Output the layer belongs to. |
| `width`, `height` | `u32` | Size in pixels, 2 to 16384, even. |
| `codec` | `u8` | Bits 0 to 6: `0` AV1, `1` VP9, `2` H.264, `3` HEVC. It MUST have been negotiated (section 4.2). Bit 7: the stream is 4:4:4 (see below); clear, it is 4:2:0. |

`VideoFrame` (`0x41`):

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Video layer the frame belongs to. |
| `keyframe` | `bool` | Whether decoding can start at this frame. |
| `length` | `u32` | Length of `data`, 1 or more. |
| `data` | bytes | One coded picture: for AV1, one temporal unit in the low-overhead bitstream format, every OBU with its size; for VP9, one frame or superframe; for H.264 and HEVC, one access unit in Annex B format, a key frame with its parameter sets (for HEVC, VPS, SPS and PPS) before it. |

A video layer's stream has 8 bits per sample. Its chroma is 4:2:0 unless bit 7 of
`codec` is set: the stream is then 4:4:4, an AV1 stream of the High profile
(`seq_profile` 1) or an HEVC stream of the Main 4:4:4 profile of the Range Extensions
(`general_profile_idc` 4, `chroma_format_idc` 3). Bit 7 MUST NOT be set with VP9 or
H.264, nor unless the codec's 4:4:4 bit was negotiated (section 4.2); a receiver treats
either as a protocol error. The chroma of the stream MUST match the bit: a sender whose
encoder codes the layer in 4:2:0, though 4:4:4 was negotiated, creates it with the bit
clear.

The coded size of the stream MUST equal the layer's size, unless `VideoScale` (below)
gave it another. A sender MAY make a video layer
larger than its output, for a size its encoder takes (for example the next multiples of 16),
and place it over the whole output: what lies past the output is clipped (section 5.5), so
that no strip at an edge stays outside the video. The first frame of a layer
MUST be a key frame. A receiver decodes the frames of a layer in order; each decoded
picture replaces the layer's pixels, and is shown with the first `Commit` of the layer's
output that follows its decoding. Until a video layer has a decoded picture, when it is
made and again each time `LayerPlace` shows it after it was hidden, a receiver shows what
lies below it instead: a sender that hid the layer and sent its area exactly below it
thus never has an older picture shown when the layer shows again. A sender MAY send
frames of a hidden video layer, to keep the receiver's decoder up to date so that the layer
can show again without a key frame; a receiver decodes them and shows nothing of them
while the layer is hidden. A receiver that decodes in the background may thus
show a picture one commit later than it arrived. Where no other layer covers any part of
a video layer, a receiver MAY instead show each picture as soon as it is decoded, without
waiting for a commit: nothing else is drawn over it, so no update can show out of order
with it. A receiver acknowledges a frame (`Ack`) once its other updates are shown,
without waiting for such pictures. A frame larger than a message allows is an error:
senders lower the bitrate instead.

`VideoKeyframeRequest` (`0x42`):

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Video layer the receiver cannot decode any further. |

A receiver sends it when it needs a key frame to decode the layer again, for example
after its decoder failed; until the key frame arrives, it keeps showing the last picture
it decoded. A sender SHOULD answer with a key frame soon, and MUST ignore requests for
layers it has destroyed.

`VideoMask` (`0x43`), only if `VIDEO_MASK` was negotiated:

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Video layer the mask belongs to. |
| `tile` | `u16` | Side of the mask's square tiles, in pixels, 1 or more. |
| `length` | `u32` | Length of `bits`. |
| `bits` | bytes | One bit for each tile of the layer, row by row from the top left; bit `i` is bit `i mod 8` of byte `i div 8`, the least significant first. |

A layer of `width` by `height` has `ceil(width / tile)` tiles across and
`ceil(height / tile)` down; `length` MUST be the number of tiles divided by 8, rounded
up. Where a tile's bit is set, the layer shows there; where it is clear, what lies below
the layer shows, as if the layer were not there. A video layer with no mask shows
whole. The mask applies from the next `Commit` of the layer's output, with the other
updates of that frame, and stays until another replaces it. A sender can so send as
video only the tiles where something moves, keep the rest of the screen exact on a layer
below, and return a tile to exact by sending its exact pixels below and clearing its bit
in the same frame. A mask for a layer that is not a video layer, or of the wrong length,
is a protocol error. A receiver that draws a layer's pictures straight (above) draws
them only in the tiles the mask names.

`VideoScale` (`0x44`), only if `VIDEO_SCALE` was negotiated:

| Field | Type | Description |
|-------|------|-------------|
| `layer` | `u32` | Video layer whose stream changes size. |
| `width`, `height` | `u32` | The stream's new coded size in pixels: even, 2 or more, and at most the layer's width and height. |

From the next frame of the layer, the stream is coded at `width` by `height`, and that
frame MUST be a key frame. The layer keeps its size, place and mask: a receiver scales
each decoded picture to the layer's size. A `VideoScale` to the layer's own size returns
it to one stream pixel for each layer pixel. A sender uses it to send fewer pixels while a
link stays crowded, without making the layer again. A `VideoScale` for a layer that is not
a video layer, or with a size out of the bounds above, is a protocol error.

### 5.15 `Goodbye` (`0x03`)

| Field | Type | Description |
|-------|------|-------------|
| `reason` | `u8` | `0` the sender stops; `1` another receiver took the sender's screen. |

A sender MAY send `Goodbye` just before it closes the link, to say why. It sends nothing
after it. A receiver treats unknown reasons as `0`.

A sender that serves browsers (section 3.2) gives its screen to the newest receiver
that completes the handshake: it sends `Goodbye` with reason `1` to the one it had, and
closes that link. A receiver told reason `1` SHOULD NOT reconnect by itself, or two
receivers would take the screen from each other without end; it reconnects when its
user asks. After reason `0`, or a link that closed without `Goodbye`, a receiver may
reconnect by itself.

### 5.16 `ScreenSize` (`0x04`)

| Field | Type | Description |
|-------|------|-------------|
| `width` | `u32` | Width of the receiver's screen, in pixels, 1 to 16384. |
| `height` | `u32` | Height, 1 to 16384. |

When `SCREEN_SIZE` was negotiated, a receiver MAY send `ScreenSize` right after the
handshake, and again when its screen changes, such as when a tablet turns. A sender that
makes a screen for each receiver, such as a new monitor of its desktop, uses it for that
screen's size; others ignore it. Such a sender MAY make that screen landscape, its longer
side as its width, whichever way the receiver is held, and keep that size when the
receiver turns: a phone is often held upright to connect, and a desktop's windows suit a
wide screen. The receiver then fits the picture to its screen. The reference senders do
so. A receiver should give the size it can show without scaling, within what it can
receive comfortably. A sender MUST close the link on
`ScreenSize` when `SCREEN_SIZE` was not negotiated. A receiver with several screens
announces them with `Screens` (section 5.19) where `SCREENS` was negotiated, and
`ScreenSize` of its main screen where only `SCREEN_SIZE` was.

### 5.17 `Check` (`0x57`)

| Field | Type | Description |
|-------|------|-------------|
| `output` | `u16` | The output whose picture is summed. |
| `seq` | `u64` | The last frame of that output the receiver applied (section 5.11). |
| `hash` | `u64` | The sum of the picture once that frame was applied. |

The sum is FNV-1a with 64 bits over the output's composed picture, without the cursor:
starting from `0xcbf29ce484222325`, for each pixel, row by row and left to right, the
sum is XORed with the pixel's `0x00RRGGBB` value (its alpha byte left out) as a `u64`,
then multiplied by `0x00000100000001b3`, modulo 2^64. It is not a cryptographic hash:
it tells the peers whether two pictures are the same, not whether anyone altered one.

When `CHECK` was negotiated, a receiver MAY send `Check` now and then, so that the
sender can tell whether the receiver shows exactly what it sent. A sender compares it
only when it knows what the receiver should show after frame `seq`: for example when the
frames up to `seq` hold the whole picture exactly and nothing changed since. It MAY
write what it finds to its log and MAY send the picture again when they differ; it
otherwise ignores the check. A receiver should send it only while no video layer is
shown over the picture. A sender MUST close the link on `Check` when `CHECK` was not
negotiated.

### 5.18 Audio

When `AUDIO_OPUS` was negotiated, a sender MAY send the sound it plays, as one stream
of Opus packets ([RFC 6716](https://www.rfc-editor.org/rfc/rfc6716)) at 48 kHz, to the
device its user chose.

`AudioWant` (`0x62`), receiver to sender:

| Field | Type | Description |
|-------|------|-------------|
| `play` | `bool` | `1` the user asked for the sound on this receiver; `0` the user muted it here. |

`AudioOwner` (`0x63`), sender to receiver:

| Field | Type | Description |
|-------|------|-------------|
| `state` | `u8` | `0` the sound is on another device, or on none; `1` it is on this one; `2` it is on this one, muted; `3` it is never on this one (the sender's user switched its sound off). |
| `length` | `u8` | Length of `name` in bytes, 0 to 64. |
| `name` | `length` bytes | UTF-8, without control characters: the name of the device the sound is on, as it gave it when it paired; empty when it is on none. |

The sound is on one device at a time, its **owner**, the one its user chose: two
devices playing the same sound a few tens of milliseconds apart echo, and sending it
twice doubles its bytes. A device is known by its static key (section 3.1), so it is
the same device across its links.

- At first no device is the owner, and no sound is sent.
- A receiver sends `AudioWant` with `play` `1` when its user asks for the sound on it.
  Its device becomes the owner at once, unmuted, and the device that had the sound
  stops at once: its user need not reach it.
- A receiver sends `AudioWant` with `play` `0` when its user mutes it. If its device
  is the owner, it stays the owner, muted, and gets no sound until it asks again.
  Otherwise the sender ignores it.
- Nothing else moves the sound: not input, not a new receiver, not a link that
  closes. When the owner's link closes the sound stops; when a link of the same
  device opens again, it gets the sound again, muted or not as it was.
- A device whose sound the sender's user switched off is never the owner: it is told
  state `3`, and the sender ignores its `AudioWant`. Switching off the owner's sound
  leaves no owner.

A sender sends `AudioStart` and `AudioPacket` only to the owner's link, and only while
it is not muted; a device with several links at once gets them on the newest. It sends
`AudioOwner` to every receiver with which `AUDIO_OPUS` was negotiated as soon as its
link starts and each time the owner, its name or its muting changes, so that each can
say where the sound is. When a link stops getting sound while it is open, the sender
SHOULD first send it a packet that says silence begins (below), so that it stops
playing without concealing packets that will not come.

`AudioStart` (`0x60`):

| Field | Type | Description |
|-------|------|-------------|
| `codec` | `u8` | `0` Opus. |
| `channels` | `u8` | `1` mono or `2` stereo (Opus channel mapping family 0). |
| `frame_us` | `u32` | The sound each packet holds, in microseconds: `2500`, `5000`, `10000`, `20000`, `40000` or `60000`. |
| `key` | 32 bytes, optional | Present only when the packets of this stream travel on the audio lane (section 5.18.1): the key that seals them. Absent, they travel on the link. The length of the frame tells whether it is present. |

`AudioPacket` (`0x61`):

| Field | Type | Description |
|-------|------|-------------|
| `seq` | `u32` | Packet number: one more than that of the packet before, modulo 2^32. |
| `captured_us` | `u64` | When the first sample of the packet was captured, in microseconds, on a clock of the sender's. |
| `length` | `u16` | Length of `data`, 1 to 1500. |
| `data` | bytes | One Opus packet (RFC 6716, section 3) of `frame_us` of sound and `channels` channels. |

A sender sends `AudioStart` before the first `AudioPacket` it sends a link, and again
each time that link starts getting sound after it got none. It MAY
send it again at any time to start a new stream; a receiver then starts its decoder
again. `seq` may start
at any value. `captured_us` comes from a clock that increases steadily for the whole
link; only differences between the timestamps of one link mean anything.

**Timing.** Audio is never part of a frame:

- A sender sends each packet as soon as it is coded, between any two messages, and
  never waits for a `Commit` or for the frames in flight (section 4.3) to send it.
- A receiver hands each packet to its player as it arrives, and never waits for a
  `Commit` to play it, nor holds it back behind frames it is still applying, such as
  a video frame being decoded (section 5.14).
- A receiver plays the packets in `seq` order, one after another, each `frame_us`
  long, after a buffer of its choosing that absorbs the variation in the packets'
  arrival. It measures that variation from the difference between each packet's
  arrival and its `captured_us`, and SHOULD keep the buffer as short as that
  variation allows: tens of milliseconds where the link is steady.
- The protocol does not synchronize sound and pictures: each is played or shown as soon
  as it can. A receiver that holds a video's frames back in a playout buffer (section
  5.11) SHOULD hold them about as long as its sound buffer holds the sound.

**Losses.** A packet the sender could not send in time, because the link was full, it
drops; its number is then missing. A receiver SHOULD conceal a missing packet, and one
that has not arrived when its turn comes, with the decoder's packet loss concealment
(RFC 6716, section 4.4), not with a gap: the reference decoder conceals one frame when
given a packet of the TOC byte alone, whose frame is empty. A packet that arrives
after its turn is played late or dropped, never out of order.

**Silence.** An Opus packet of 2 bytes or less carries no sound (discontinuous
transmission). A sender sends the first of a run of such packets, which tells the
receiver that silence begins, and drops the others; those dropped take no number. A
receiver plays that packet and then silence until the next packet, and does not count
the wait as lateness.

A sender MUST close the link on `AudioWant` when `AUDIO_OPUS` was not negotiated. A
receiver MUST close the link on `AudioStart` or `AudioPacket` when `AUDIO_OPUS` was not
negotiated, on `AudioOwner` when it was not, on an `AudioPacket` before the first
`AudioStart`, on an `AudioStart` with a `key` when `AUDIO_LANE` was not negotiated,
and on a codec, a channel count, a `frame_us`, a `length` or a `name`
other than those above. A packet that fails
to decode is not a protocol error: the receiver conceals it.

#### 5.18.1 The audio lane

On a WebTransport link (section 3.3) every message travels on one stream, in order, and
QUIC sends it only when it has sent everything queued before it. While the link carries
large frames, a sender may hold up to its whole QUIC send window of them; an audio packet
written then waits behind them, arrives late, and the receiver's buffer grows to cover
it. When `AUDIO_OPUS` and `AUDIO_LANE` were both negotiated, the sender MAY send its
`AudioPacket`s on a stream of their own instead, the **audio lane**:

- The sender opens one QUIC unidirectional stream to the receiver, at most one per link,
  when it first sends a stream on the lane. It SHOULD give it a higher send priority
  than the link's stream, so that QUIC sends its data first.
- `AudioStart`, `AudioOwner` and `AudioWant` stay on the link. An `AudioStart` whose
  packets travel on the lane carries a `key`: 32 bytes from a cryptographically secure
  random source, new for each `AudioStart`. The link is encrypted (section 3.1), so the
  key travels only to the receiver.
- The packets of a stream whose `AudioStart` has a key travel on the lane only; those of
  a stream whose `AudioStart` has none travel on the link only.
- A sender that cannot open the lane, or whose lane fails, sends an `AudioStart` without
  a key on the link and the following packets there. A sender MAY keep its sound on the
  link for any reason; a link without the lane works as before it.

**The lane's stream.** The 8 bytes `VTRLAUD1`, then records, each preceded by its length
(`u16`), 36 to 1 535:

| Field | Type | Description |
|-------|------|-------------|
| `start` | `u32` | Which `AudioStart` with a key sealed this record: `0` for the first the sender sent on this link, one more for each after it. It never decreases along the lane. |
| `sealed` | bytes | One `AudioPacket` message (type byte and fields, section 5.18, without the frame's length) sealed with ChaCha20-Poly1305 (RFC 8439) under the key of `AudioStart` number `start`, followed by the 16-byte tag. |

The nonce is four zero bytes followed by a counter (`u64`), as Noise forms the nonces of
ChaChaPoly (section 3.1): the counter is `0` for the first record that names a `start`
and increases by one with each record after it that names the same `start`. The stream
is reliable and ordered, so the counter is not sent. The associated data is the record's
`start` field, its four bytes as sent. A key seals at most 2^64 records.

**Receiving.** The lane and the link are not ordered with each other: the first records
of a new stream may arrive before its `AudioStart`, and records of a stream may arrive
after the `AudioStart` that replaced it. A receiver counts the `AudioStart`s with a key
it received on the link, and the records of each `start` it read on the lane, opened or
not. For each record:

- if `start` is lower than that of the record before it, it closes the link;
- if `start` names the last `AudioStart` it received and that `AudioStart` has a key, it
  opens the record with that key and the counter of `start`, and closes the link if the
  record does not open or does not hold an `AudioPacket`;
- otherwise the record belongs to a stream that ended or whose `AudioStart` has not
  arrived yet, and it drops it.

A receiver hands each packet it opens to its player as if it had arrived on the link,
then, and checks it as such. It also closes the link on a lane that does not begin with
`VTRLAUD1`, or on a record whose length is out of range.

**Test vector.** The key is the 32 bytes `0x00` to `0x1f`; the sender seals, as `start`
`0`, the packets `seq` `1` then `2`, each with `captured_us` `10000` × `seq` and the data
`fc ff fe`. The lane carries, after its preamble, these two records with their lengths
(hexadecimal):

```
26000000000079b94231adf681d113615c61af404edb074f36ed5a142a7fa32e887a0dc96c022425
260000000000fe55f35fb50ae11829b6ae5c5296997b3a832a1e720080fd83a39a3c0f9156336764
```

The reference implementation checks them in `crates/vitral-transport/src/lane/tests.rs`.

### 5.19 `Screens` (`0x06`)

A receiver may have several screens, such as a board with a monitor on each of its
HDMI ports. When `SCREENS` was negotiated, it MAY announce them all, right after the
handshake, and again whenever they change, such as when a monitor is plugged in or out:

| Field | Type | Description |
|-------|------|-------------|
| `count` | `u8` | Number of screens, 1 to 16. |
| `screens` | `count` × screen | The screens, the receiver's main one first. |

Each screen:

| Field | Type | Description |
|-------|------|-------------|
| `id` | `u16` | The receiver's identifier for it, unique among these screens. |
| `width`, `height` | `u32` | Its size in pixels, 1 to 16384. |
| `scale` | `u16` | How much the receiver's own desktop enlarges what it draws there, in percent, 50 to 400: 100 for none, 200 for twice. |
| `x`, `y` | `i32` | Its top left corner among the receiver's screens, in pixels. |

`Screens` takes the place of `ScreenSize` (section 5.16): a receiver that sends it
need not send `ScreenSize`, and a sender takes the first screen's size as the
receiver's screen size.

- A sender that makes a screen for each announced screen, such as one new monitor of
  its desktop per screen, sends each as the output whose identifier is the screen's
  `id`, with the screen's size. It places them beside each other: the first where it
  would place a receiver's only screen, the others to its right, left to right in the
  order of their `x`, then `y`, then `id`. It SHOULD remember them for the device
  (section 3.1), so that a device that comes back with the same screens gets the same
  monitors.
- A sender that makes one screen, or shows one it has, sends its outputs as before;
  a receiver shows on its main screen an output whose identifier is no screen's.
- A receiver shows each output on the screen of the same identifier, and an output
  that matches none on its main screen if no output matches the main screen. It shows
  nothing on a screen that has no output. It acknowledges the frames of every output
  (section 5.12), shown or not.
- When a receiver's screens change, it sends `Screens` again. A sender that made a
  screen for each MAY close the link without `Goodbye` and make the screens anew when
  the receiver comes back, as after any cut (section 5.15); version 0 has no way to
  remove an output from a link.

Messages of different outputs may come between the messages of one frame: a receiver
applies each message as it comes and composes an output only on its own `Commit`
(section 5.11). Each link still has one cursor (section 5.8): a sender with several
outputs on one link moves it to the output it is on.

A sender MUST close the link on `Screens` when `SCREENS` was not negotiated, or with a
count, a size, a scale or an identifier other than those above.

### 5.20 `DisplayRate` (`0x07`)

| Field | Type | Description |
|-------|------|-------------|
| `hz` | `u16` | How many pictures a second the receiver's screen shows, 1 to 1000. |

When `DISPLAY_RATE` was negotiated, a receiver MAY send `DisplayRate` once it knows the
rate, as right after the handshake, before `ScreenSize`, and again when it changes. A
sender that makes a screen for the receiver MAY run that screen at the rate given, or
below it; it MUST NOT take it as a reason to send more frames than its own settings
allow. Others ignore it. A receiver that measures the rate, as a web page does from the
frames its browser draws, gives the nearest whole number. A sender MUST close the link
on `DisplayRate` when `DISPLAY_RATE` was not negotiated, or with a rate of 0 or above
1000.

### 5.21 The window list and the device's screen: `WindowList` (`0x70`), `WindowRequest` (`0x71`), `TextFocus` (`0x72`), `ScreenOptions` (`0x73`), `ScreenRequest` (`0x74`)

A device used as one more screen of a computer may show the computer's windows and
bring one to its own screen, or send one to another of the computer's screens, without
anyone at the computer's desk; it may open its own keyboard when a text field takes the
focus on the screen it shows; and it may change for itself how it shows the desktop.
These messages are part of no frame: each is applied as it arrives, only when `WINDOWS`
of the second word was negotiated (section 4.2.1).

`WindowList` (`0x70`), sender to receiver:

| Field | Type | Description |
|-------|------|-------------|
| `screen_count` | `u8` | Number of screens, 0 to 16. |
| `screens` | `screen_count` × screen | The sender's screens, in an order of its choosing. |
| `window_count` | `u8` | Number of windows, 0 to 64. |
| `windows` | `window_count` × window | The windows, topmost or most recently used first. |

Each screen:

| Field | Type | Description |
|-------|------|-------------|
| `flags` | `u8` | Bit 0: it is the screen this receiver shows (at most one screen has it). Bit 1: it is the sender's main display. Bit 2: it was made for a device, which extends the desktop onto it, rather than being one of the sender's own monitors. Other bits 0. |
| `name_length` | `u8` | Length of `name` in bytes, 0 to 64. |
| `name` | bytes | The screen's name on the sender, such as its monitor's model or connector. |
| `shown_on_length` | `u8` | Length of `shown_on` in bytes, 0 to 64. |
| `shown_on` | bytes | The names of the devices that show it, as they gave them when they paired; empty for none. |

Each window:

| Field | Type | Description |
|-------|------|-------------|
| `id` | `u32` | The sender's identifier for the window, the same while it lives, unique in the list. It is never a handle of the sender's system. |
| `screen` | `u8` | The index of its screen among those listed, or `0xff` for none of them. |
| `flags` | `u8` | Bit 0: it is minimised. Bit 1: it runs with higher privileges than the sender and cannot be moved. Other bits 0. |
| `title_length` | `u8` | Length of `title` in bytes, 0 to 128. |
| `title` | bytes | Its title. |
| `app_length` | `u8` | Length of `app` in bytes, 0 to 64. |
| `app` | bytes | Its application's name, or empty where unknown. |

Every text is UTF-8 without control characters; a sender cuts longer ones at a
character's boundary and turns control characters into spaces. A sender lists the
windows a user would switch between (not tool windows, menus, the desktop or its own),
at most 64. It sends `WindowList` soon after the handshake, again when the list
changes, no more often than its own pace allows (the reference implementation looks
every 300 ms and sends a change once it held for one look, or after 2 s), and when
asked. Each list replaces the one before.

`WindowRequest` (`0x71`), receiver to sender:

| Field | Type | Description |
|-------|------|-------------|
| `action` | `u8` | `0` list the windows now; `1` bring window `id` to the screen this receiver shows; `2` move window `id` to screen `screen` of the last list. |
| `id` | `u32` | The window, as the last list named it; `0` for action `0`. |
| `screen` | `u8` | For action `2`, the index of a screen of the last list, 0 to 15; `0` otherwise. |

A sender acts only on windows of its own list, by their identifiers, and only on
screens it listed: it ignores, and MAY log, a request for a window or screen it does not
know, such as one closed meanwhile. To move a window it shows it again if it was
minimised, places it on that screen within the screen's usable area, centred unless
the screen gives it its own place, and brings it to the front. It then sends a new
list. A sender serving several screens of one receiver (section 5.19) lists and moves
from the receiver's main screen.

`TextFocus` (`0x72`), sender to receiver:

| Field | Type | Description |
|-------|------|-------------|
| `focused` | `bool` | A text field has the keyboard's focus on the screen this receiver shows. |

A sender sends `TextFocus` when this changes, as far as it knows (from the system's
text cursor, or the field its input method serves), and `false` when the focus goes
to another screen. A receiver MAY open an on-screen keyboard while it is `true`.

`ScreenOptions` (`0x73`), sender to receiver:

| Field | Type | Description |
|-------|------|-------------|
| `mode` | `u8` | How this receiver shows the desktop: `0` it extends it onto a screen of its own; `1` it mirrors one of the sender's screens. |
| `screen` | `u8` | The index, in the last `WindowList`, of the screen it shows (its own, or the one it mirrors), or `0xff` where none is known. |
| `width`, `height` | `u32` | The size of the picture it is shown, 0 to 16384, `0` where unknown. Mirroring, the size of the mirrored screen, which the receiver fits into its own, bars and all: a sender does not change its own screens' modes to suit a mirror. |
| `scale` | `u16` | The scale chosen for its own screen, in percent, 50 to 400, or `0` for the sender's choice for its kind of device. |
| `flags` | `u8` | Bit 0: its own screen is the sender's main display. Bit 1: it may ask for its screen's scale. Bit 2: it may ask for its screen to be the main display. Bit 3: the sender's desktop scales its screen by whole numbers only (`100`, `200`), set only with bit 1 and only where `INTEGER_SCALE` of the second word (section 4.2.1) was negotiated. Other bits 0. Bits 1, 2 and 3 are set only while it extends the desktop. |

A sender sends `ScreenOptions` after the `WindowList` it refers to, and again when any
field changes.

Bit 3 of `flags` (`8`) tells a receiver that a fractional scale (`125`, `150`, `175`)
would not be applied: the sender's desktop offers whole scales only, as GNOME does
without its fractional scaling. A sender sets it only where `INTEGER_SCALE` was
negotiated. Where it was not, the sender leaves the bit clear, the receiver offers every
scale of `ScreenRequest`, and the sender treats a fractional request as any other scale
request. A receiver that did not announce `INTEGER_SCALE` closes the link on the bit, as
on any flag out of bounds.

`ScreenRequest` (`0x74`), receiver to sender:

| Field | Type | Description |
|-------|------|-------------|
| `action` | `u8` | `0` extend the desktop onto a screen of its own; `1` mirror screen `value` of the last list; `2` give its own screen the scale `value`; `3` make its own screen the main display (`value` `1`) or no longer (`0`). |
| `value` | `u16` | For action `0`, `0`; for `1`, a screen index, 0 to 15; for `2`, `100`, `125`, `150`, `175` or `200`, or `0` for the sender's choice; for `3`, `0` or `1`. |

A receiver asks only for itself. A sender does it as its own user would have it done
for that device, and remembers it for the device as such a choice is; it ignores, and
MAY log, a screen not of the last list, a request that changes nothing, a scale or main
display it does not offer (flags of `ScreenOptions`) or for a receiver that mirrors.
A receiver that changes from extending to mirroring, or back, is let go and connects
again (section 5.15). When a device whose screen is the main display leaves, the
sender SHOULD give the main display back to the one it was before.

A sender whose desktop will list its windows only once its user logs in again
announces `WINDOWS_AFTER_LOGIN` instead of `WINDOWS` (section 4.2.1). Where that was
negotiated without `WINDOWS`, it sends none of the messages above; a receiver MAY tell
its user, where it would show the list, that the list comes once they log in again,
and sends a `WindowRequest` of action `0`, `id` `0` and `screen` `0` when its user asks
for the list. The sender answers with no list: it MAY tell its own user that a device
asked for the windows, and how to have them. A receiver that does not announce
`WINDOWS_AFTER_LOGIN`, or a sender that does not, sees no change: the window list is
not offered.

A receiver MUST close the link on `WindowList`, `TextFocus` or `ScreenOptions` when
`WINDOWS` was not negotiated, or on one out of the bounds above: a count, a length, a
flag, a mode, a screen index, a size, a scale or a repeated identifier. A sender MUST
close the link on `WindowRequest` or `ScreenRequest` when `WINDOWS` was not negotiated,
except on a `WindowRequest` of action `0` where `WINDOWS_AFTER_LOGIN` was, or on one
out of its bounds: a `WindowRequest` `action` above `2` or `screen` above 15, or a
`ScreenRequest` `action` above `3` or a `value` its action does not take.

## 6. Error handling

Either peer closes the link on a protocol error. Version 0 sends no reason: the peer
sees the link close.

A receiver MUST close the link, and SHOULD report the reason locally, if it receives:

- a malformed message (truncated, trailing bytes, invalid field values);
- a reference to an unknown output or layer, or a duplicate layer identifier;
- a rectangle outside its layer;
- pixel data that does not decode to exactly the declared size;
- a message that would exceed its resource limits (memory, number of layers or outputs);
- a first message other than `Hello`, a second `Hello`, or a `Hello` with another
  version or an unexpected role (section 4.1);
- a feature that was not negotiated (section 4.2);
- a `VideoFrame` for a layer that is not a video layer, a first frame that is not a key
  frame (or a first frame after `VideoScale`), or a `LayerUpdate` or `LayerCopy` on a
  video layer (section 5.14);
- a `Packed` update of an unknown form, or a form `5` frame that names another
  dictionary (section 5.6.1);
- a `Delta` update of an unknown inner encoding, or whose inner encoding is `Delta`
  (section 5.6.2);
- an `AudioPacket` before the first `AudioStart` (section 5.18);
- an `AudioStart` with a key when `AUDIO_LANE` was not negotiated, or a record of the
  audio lane that does not open, is not an `AudioPacket`, or names a lower `start` than
  the record before it (section 5.18.1);
- a `Features` when `MORE` was not negotiated, or a second one (section 4.2.1);
- a `WindowList`, `TextFocus` or `ScreenOptions` when `WINDOWS` was not negotiated, or
  one out of its bounds (section 5.21).

A frame that fails to decode is not a protocol error: the receiver asks for a key frame
(section 5.14).

Receivers MUST NOT trust any length or size field before checking it.

Receivers choose their own limits and cannot announce them. They SHOULD accept at least
4 outputs, 1 024 layers and 256 MiB of cached pixels; a sender that needs more should
expect some receivers to close the link.

A sender MUST close the link, and SHOULD report the reason locally, if it receives:

- a malformed message, or a message only a sender sends;
- an `Ack` of an unknown output or of a frame not yet sent (section 5.12);
- a `VideoKeyframeRequest` when no video codec was negotiated;
- an `AudioWant` when `AUDIO_OPUS` was not negotiated (section 5.18);
- a `Screens` when `SCREENS` was not negotiated, or one out of its bounds (section
  5.19);
- a `Features` when `MORE` was not negotiated, or a second one (section 4.2.1);
- a `WindowRequest` or `ScreenRequest` when `WINDOWS` was not negotiated (but for a
  `WindowRequest` of action `0` where `WINDOWS_AFTER_LOGIN` was), or one out of its
  bounds (section 5.21);
- input that was not negotiated, a `PointerMotion`, `Touch`, `FingerScroll` or `Pen`
  on an unknown output, a `Touch` phase above `3`, a `FingerScroll` phase above `1`, a
  `Pen` phase above `4`, tilt beyond ±90, twist
  above 359 or unknown button bit, a `Text` that is empty, longer than 256 bytes, not UTF-8 or
  with a control character, a key or button code of `0x300` or more, or more keys and
  buttons held, or fingers touching, at once than it allows (section 5.13).

## 7. Design rationale and prior art

Vitral combines established techniques; none of them is new in isolation.

- **Sending only changed regions** of a display is how the X Window System (1987) and
  the RFB protocol used by VNC (1998) update remote screens.
- **Keeping pixel data on the display side** and referring to it later follows X11
  server-side pixmaps and the bitmap caches of remote-desktop protocols.
- **A separate hardware cursor**, drawn above the picture and moved without redrawing
  it, dates from the graphics hardware of the 1980s.
- **Composing several layers in display hardware** is the overlay-plane model of
  display controllers and of the Linux kernel mode-setting (KMS) API.
- **Lossless compression** uses LZ4, an LZ77-family algorithm.
- **A post-quantum key exchange in a classical handshake**: the secret of a key
  encapsulation mechanism mixed in as the handshake's pre-shared key, so that the keys
  depend on both, is how hybrid designs protect against recordings broken later, as
  TLS does with its `X25519MLKEM768` group and as the pre-shared key of WireGuard is
  used for.
- **Audio** is Opus (RFC 6716), with sequence numbers and capture timestamps as in RTP
  (RFC 3550), played after an adaptive jitter buffer, as in voice over IP.

Vitral's contribution is to apply these techniques together to locally attached
displays, with a protocol designed for low latency and for implementation in small
receivers.

## Appendix A. Test vectors

### A.1 Handshake

The handshake of section 3.1, step 3, with fixed keys and randomness instead of random
ones. Every byte below is the same in hexadecimal, repeated: the sender's static
private key is 32 bytes of `01` and its ephemeral one 32 of `03`; the receiver's static
private key is 32 of `02` and its ephemeral one 32 of `04`. The sender's ML-KEM-768
key pair is `ML-KEM.KeyGen_internal(d, z)` with `d` 32 bytes of `05` and `z` 32 of
`06`; the receiver encapsulates with `ML-KEM.Encaps_internal(ek, m)`, `m` 32 bytes of
`07`. Long values are given by their SHA-256.

| Value | Bytes (hexadecimal) |
|-------|---------------------|
| `ek`, first 16 bytes | `eda2cc597740bd8c41dc903da59323bc` |
| SHA-256 of `ek` | `120bc5fb90583af2dc7046c2aba38df128d8d683ffdc1d98c84d840d42ed6afa` |
| SHA-256 of `c` | `2424e0cd65e4e2921e707e2b72a299bd90f6b408f2bde6307bf08b43b48c2db2` |
| `K`, the pre-shared key | `f65b1d039885d4af30c30879767d8c9046aa7f1441676b4708f11c810a6c864d` |
| SHA-256 of message 1 (1 232 bytes) | `772f32328a574b05eaab8f62a7baabaf0107bc4e7c36f1c5a0ed044e419024d2` |
| SHA-256 of message 2 (1 184 bytes) | `c006a7962d563cd04c5a54d56339a7bdfe86454d3258264a38f4f95604bd09c6` |
| Message 3 | `fa687cc9b18c33bb46eacb8f44d144e01beef36f744f6dd97cf2b0b694dafc76c61cb9ac712f5b9dee629eaafbedb4e2881e6e2fc34d9f8440fa2049fc35a90b` |
| `h` | `4c0c46e31a94e579fdbab8e0f555a22feeacd79bc67c0f939aa28809fef71b32` |
| First record of the sender, nonce 0: the trust message `00 70 63` (`0`, then `pc`) | `abae96a2382dca36b2d088b5a6c201cb6aad5e` |

The reference implementation checks these values in
`crates/vitral-transport/tests/ml_kem_vector.rs`; independent implementations of
ML-KEM and Noise in another language give the same.

### A.2 Pairing

SPAKE2 (section 3.1, step 5) with the password `123456`. The secret scalars are fixed
here instead of random: `x` is 64 bytes of `0x01`, and `y` 64 bytes of `0x02`, each
read as a little-endian integer modulo `ℓ`.

| Value | Bytes (hexadecimal) |
|-------|---------------------|
| SPAKE2 message of side A (sender) | `4184e9372ffa14b4c3a5d8b1dbb86da69dbd72888b7c39dac0f69d5bc7042cba67` |
| SPAKE2 message of side B (receiver) | `4201ec92963795d4563e7a5e071185fb20b1b8b3e855d5c79cf0518e40797a80a3` |
| `K` | `1d3d9f02a3b5ae71993916a9dd6b296118d2bdfe0d2b28bfcfed8495dfde5e88` |

The reference implementation checks these values in
`crates/vitral-transport/tests/spake2_vector.rs`.

## Appendix B. An example exchange

A sender with one 1920 × 1080 output connects to a receiver it has not met. `S` is the
sender, `R` the receiver; nonces count per direction.

| From | Record | Contents |
|------|--------|----------|
| S, R | preamble | `VTRLSEC2`, each way, unencrypted |
| S | Noise 1 | `e`, and the sender's new ML-KEM-768 key `ek` (1 232 bytes in all) |
| R | Noise 2 | `e, ee, s, es`, and the ciphertext `c` encapsulated to `ek` (1 184 bytes) |
| S | Noise 3 | `s, se, psk`, with the shared secret of `c` as the psk (64 bytes): the handshake ends for both |
| S | nonce 0 | trust: `0`, then the sender's name |
| R | nonce 0 | trust: `0`, then the receiver's name. The receiver shows a code, say `123456` |
| R | nonce 1 | SPAKE2 message `B` |
| S | nonce 1 | SPAKE2 message `A`, once the user typed `123456` on the sender |
| S | nonce 2 | confirmation of the sender |
| R | nonce 2 | confirmation of the receiver. Both store the other's key as trusted |
| S | nonce 3 | frame: `Hello` (version 0, sender, capabilities) |
| R | nonce 3 | frame: `Hello` (version 0, receiver, capabilities) |
| S | nonce 4 | frames: `OutputConfig` (output 0, 1920 × 1080), `LayerCreate` (layer 1), `LayerUpdate` (layer 1, its pixels, in as many records as they need) |
| S | next | frames: `LayerPlace` (layer 1 visible at 0, 0), `Commit` (output 0, `seq` 1) |
| R | nonce 4 | frame: `Ack` (output 0, `seq` 1, the commit's `sent_us`) |

The next time the two meet, both send `1` in their trust messages and the pairing
records are skipped: the first frame in each direction then uses nonce 1.
