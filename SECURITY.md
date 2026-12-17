# Security policy

Vitral shows a computer's screen on other devices and can take their input, so a flaw
in it can expose what is on the screen or give control of the computer. Reports of
vulnerabilities are welcome and are handled privately until a fix is available.

## Supported versions

Vitral is in beta. Security fixes are made for the **latest release** only; until the
first release is published, for the latest commit on `main`. Fixes are not backported:
update to the latest release to receive them.

## Reporting a vulnerability

Report vulnerabilities privately through GitHub's private vulnerability reporting:
open the repository's **Security** tab and choose **Report a vulnerability**
([direct link](https://github.com/mirrolabs/vitral/security/advisories/new)). The
report is visible only to you and the maintainers. Do not open a public issue, pull
request or discussion about a vulnerability.

Include as much of the following as you can:

- the affected component (crate, program, page or driver) and the Vitral version or
  commit;
- the operating systems, devices and browsers involved, and how they were connected
  (Wi-Fi or another network, USB cable);
- a description of the issue and its impact: what an attacker needs (for example, a
  position on the same network, a paired device) and what they gain;
- steps, input or a proof of concept that reproduce it;
- a problem report (*Report a problem* in the application) if it helps, after
  reading it: see [Problem reports](#problem-reports).

## What to expect

- **Acknowledgement** within 7 days.
- **An assessment** of whether the report is accepted as a vulnerability, and its
  severity, as soon as it has been reproduced.
- **A fix or a mitigation** within 90 days of the report, sooner for severe issues. If
  more time is needed, we explain why and agree a new date with you.
- **Coordinated disclosure.** The issue is published as a GitHub security advisory once
  a fixed release is available, on a date agreed with you, and credits you unless you
  prefer otherwise. Please keep the issue private until then.

## Scope

Vitral's threat model is the local network: other devices on the same network, or on
the path between the computer and a device, that try to see the screen, inject input or
crash a peer. In scope:

- the protocol and its implementation: the encrypted link, pairing, the handling of
  every message a peer sends ([`spec/`](spec/protocol-v0.md));
- the senders, the receivers (native and in a browser) and the application;
- the receiver page as served by a sender or published on the website, and the checks a
  sender applies to browsers (origin, host name, WebTransport certificates);
- the Windows display driver and its installation, the problem report's redaction, and
  the build and release workflows in `.github/`.

Out of scope:

- a computer or device that is already compromised, or an attacker with the user's
  account on the computer (they can read Vitral's keys and settings like any of the
  user's files);
- a device the user paired: a paired device is trusted completely;
- denial of service by flooding the network, or slowing the pairing of new devices,
  within the limits described in [docs/security.md](docs/security.md#limitations);
- the limitations documented in [docs/security.md](docs/security.md#limitations), unless
  the report shows they are worse than described;
- vulnerabilities in third-party dependencies that do not affect Vitral (report those
  upstream; tell us if Vitral is affected).

## How Vitral protects you

A summary; [docs/security.md](docs/security.md) explains each point, and section 3 of
the [protocol specification](spec/protocol-v0.md) is the normative reference.

- **Pairing with a one-time code, then trust on first use.** The first time a device
  connects, it shows a six-digit code that the user types on the computer. The code is
  used once, through SPAKE2 bound to the handshake, so an attacker in the middle gets
  one guess per attempt; repeated failures pause pairing. From then on each side keeps
  the other's key, in the role it paired in, and only paired devices can see the
  screen or send input. A device is forgotten from the application (*Forget this
  device*).
- **An encrypted, authenticated link.** Every network link (TCP, WebSocket,
  WebTransport) runs the Noise handshake `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s`, made
  hybrid with ML-KEM-768: the keys depend on X25519 and ML-KEM-768 together, so traffic
  recorded today stays protected even if X25519 is broken later. Each device proves
  its long-term key in the handshake. There is no fallback to a classical handshake.
- **TLS for the browser page.** The page that runs in a browser is published over
  HTTPS on the project's website. It reaches the computer over WebTransport, TLS 1.3
  with the hybrid `X25519MLKEM768` key exchange where the browser offers it, and accepts
  the computer's own certificate because the QR code carries its SHA-256 fingerprint.
  The QR code is an address, not a key: it grants nothing without pairing, and the
  Noise link inside does not depend on TLS. A sender can instead serve the page itself
  (the application's *Receiver page: This computer*): the page then comes over plain
  HTTP on the local network, and the link is still encrypted by Noise, over WebSocket.
- **Nothing leaves the local network.** The picture, the sound and the input travel
  only between the computer and its devices. There are no accounts, no cloud service
  and no telemetry. The only download from the internet is the browser page itself; the
  computer's address is in the part of the link that browsers never send to the website.
- **Problem reports stay with you.** *Report a problem* writes a plain-text file
  (`vitral-report-*.txt`) on the computer and sends nothing: see
  [Problem reports](#problem-reports).
- **A driver signed on your computer only.** On Windows, the display driver that adds
  extra screens is signed at install time with a certificate made on that computer.
  Its private key is deleted right after signing, so nothing else can ever be signed
  with it, on that computer or elsewhere.
- **User space only.** Vitral installs no kernel module and runs as the user, without
  administrator rights. The Windows display driver is a user-mode (IddCx) driver. The
  application asks for administrator rights only when the user accepts one of three
  steps: installing that driver, opening the system's firewall to Vitral's programs, or
  removing Vitral from the computer.
- **Defensive parsing.** Every message from a peer is validated, with size limits and
  without panics. The only crate with `unsafe` code (`vitral-win32`, which calls
  Windows) never parses peer input; it receives values the sender has already checked
  and clamped, and coded video, which it hands to the system's decoder (Media
  Foundation) as data. The decoder, the receiver and whole sessions are fuzzed.

### Problem reports

*Report a problem* writes `vitral-report-YYYYMMDD-HHMMSS.txt` in Vitral's folder
(`%APPDATA%\Vitral` on Windows, `~/.config/vitral` on Linux), shows it in the file
manager and opens a new GitHub issue in the browser, to which you attach the file
yourself. Nothing is uploaded by the application. The file holds the Vitral version,
the operating system and its version, how links are secured, what the application was
doing (its settings, and counts and kinds of devices, never their names), and the last
lines of Vitral's own logs (2 000 lines and 512 KiB at most). Before it is written,
network addresses, keys, certificate hashes and fingerprints, pairing codes, the user's
name, the home folder and the computer's name are replaced by placeholders such as
`<ip-1>`. The logs may still name devices (for example a browser and its model). The
file is plain text: read it before attaching it.

## Verifying downloads

Every [GitHub release](https://github.com/mirrolabs/vitral/releases) is built and
published by the *Release* workflow ([`.github/workflows/release.yml`](.github/workflows/release.yml),
[docs/releasing.md](docs/releasing.md)) from its tag, with no one's hands on the files.
Beside each package (`vitral-windows-x86_64.zip`, `vitral-linux-x86_64.tar.gz`) it
publishes:

- **SHA-256:** `<package>.sha256`, and `SHA256SUMS` for both;
- **a Sigstore signature:** `<file>.sigstore.json`, for each package and for
  `SHA256SUMS`. It is keyless: the signing certificate names the workflow and the tag
  (`https://github.com/mirrolabs/vitral/.github/workflows/release.yml@refs/tags/<tag>`),
  and the signature is recorded in Sigstore's public transparency log;
- **build provenance:** GitHub's attestation that the package was built by this
  repository's workflows from the tag's commit;
- **a GPG signature:** `<file>.asc`, for each package and for `SHA256SUMS`, once the
  project's release key exists (below).

To check a package (Linux shown; on Windows, the same commands with `cosign.exe`,
`gh` and `gpg` from Gpg4win, and `Get-FileHash` for the SHA-256):

```sh
sha256sum -c SHA256SUMS --ignore-missing
cosign verify-blob --bundle vitral-linux-x86_64.tar.gz.sigstore.json \
  --certificate-identity-regexp '^https://github\.com/mirrolabs/vitral/\.github/workflows/release\.yml@refs/tags/v' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  vitral-linux-x86_64.tar.gz
gh attestation verify vitral-linux-x86_64.tar.gz --repo mirrolabs/vitral
gpg --import vitral-release-key.asc      # once, from https://vitral.sh/vitral-release-key.asc
gpg --verify vitral-linux-x86_64.tar.gz.asc vitral-linux-x86_64.tar.gz
```

`cosign` is Sigstore's command-line tool (version 2.4 or later reads these bundles);
`gh` is GitHub CLI. To check a specific release rather than any of Vitral's, give its
tag exactly: `--certificate-identity https://github.com/mirrolabs/vitral/.github/workflows/release.yml@refs/tags/v0.1.0`.
The one-command installers (`install.sh` and `install.ps1` on vitral.sh) check the
SHA-256 always, and the Sigstore signature for the release's tag whenever `cosign` is
installed; they stop, changing nothing, if either does not match.

**Release key.** Not created yet. Once it is, its public key is published at
`https://vitral.sh/vitral-release-key.asc` (`website/public/vitral-release-key.asc`)
and its fingerprint here; compare the fingerprint `gpg --import` shows with this one
before trusting a signature.

The packages on vitral.sh (`/download/`) are the newest release's, copied as they are
by the *Pages* workflow with their `SHA256SUMS`: the release's signatures and
attestation verify them, though the site does not offer the signature files.
