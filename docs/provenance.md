# Provenance of the design

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

This document records where the design and implementation of Vitral come from. It
complements the contribution rules in [CONTRIBUTING.md](../CONTRIBUTING.md#provenance-of-contributions)
and the licensing rules in [LICENSING.md](../LICENSING.md).

## Independent design

Vitral was designed from general, publicly documented concepts. It is not derived from
any existing display product.

- **No proprietary material.** No proprietary driver, firmware, SDK, binary, protocol
  capture, disassembly or confidential document was consulted, and none was given as
  input to any tool used in development.
- **Public inputs only.** The protocol builds on concepts and specifications that are
  openly documented:
  - compositing a screen from separate layers, as display compositors and hardware
    display planes do (Linux DRM/KMS documentation);
  - damage tracking and buffer handling as defined by the Wayland protocol and its
    `xdg-shell` extension;
  - sending only changed regions and reusing pixels the receiver already holds, as in
    the RFB protocol (RFC 6143);
  - the LZ4 block format, the Noise Protocol Framework, SPAKE2 (Abdalla and Pointcheval, 2005, in the form of the `spake2` libraries; RFC 9382
    describes a related variant) and HMAC
    (RFC 2104).
- **Specification first.** The wire format is defined in [`spec/`](../spec), and the
  implementation follows it. Every protocol change updates the specification in the same
  pull request.

## How the code is written

Code is written by the project's contributors, with the assistance of AI coding tools.
The same rules apply in both cases:

- The tools work from this repository, public documentation and the contributors'
  instructions. They are never given proprietary code, binaries, disassembly or
  confidential documents.
- Every change is reviewed, tested and merged through a pull request, so the history of
  the repository records how each part came to be from the public release on.
- Third-party open-source code is used only as declared dependencies, under the licenses
  checked by `scripts/check-licenses.py`, or copied with its notice and listed in a
  third-party notices file.

## The Windows display driver

The display driver for Windows (`drivers/windows`) is an indirect display driver, built
on Microsoft's IddCx interface.

- **Clean-room rewrite.** Its swapchain worker (`frames.cpp`) and its mode descriptions
  (`MonitorMode` and `TargetMode` in `modes.cpp`) were rewritten from Microsoft's public
  IddCx, DXGI and Direct3D 11 reference documentation in a clean-room process: a separate
  session, given only short functional notes and that documentation, wrote them without
  access to the previous code, to sample drivers or to other IddCx drivers.
- **Vitral's own.** The EDID, the mode list, the management of displays, the control
  interface (`control.h`), the INF and the scripts were written for Vitral.
- **Dictated by the interface.** IddCx defines the callbacks a driver implements, the
  structures it fills and the order of the calls it makes, so parts of the structure of
  every such driver, Vitral's included, follow from the API itself.

## Audit trail

- The public Git history starts at the first public release, made as one commit from
  the work before it; from then on it shows the specification and the implementation
  changing together.
- Pull requests describe what changed, why and how it was verified.
- Formatting, lints, tests and licenses are checked locally before every commit
  (`CONTRIBUTING.md`, Required checks), and in continuous integration, with fuzzing,
  when a maintainer runs it.
