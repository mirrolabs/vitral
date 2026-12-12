# Licensing

Each source file carries an [SPDX](https://spdx.dev) identifier, and every crate declares
its license in its `Cargo.toml`. The full license texts are in [`LICENSES/`](LICENSES).
[`LICENSE`](LICENSE), at the root, is the same text as
[`LICENSES/AGPL-3.0-only.txt`](LICENSES/AGPL-3.0-only.txt), the license of the code,
where tools that detect a repository's license look for it.

| Component | License | Rationale |
|-----------|---------|-----------|
| Protocol specification (`spec/`) and documentation (`docs/`) | [CC-BY-4.0](LICENSES/CC-BY-4.0.txt) | The protocol is public, so anyone can study and audit how it works. |
| All crates (`vitral-proto`, `vitral-codec`, `vitral-transport`, `vitral-receiver-core`, `vitral-engine`, `vitral-receiver`, `vitral-compositor`, `vitral-tools`, `vitral-web`, `vitral-display`, `vitral-sender`, `vitral-video`, `vitral-audio`, `vitral-app`, `vitral-windows`, `vitral-win32`, `vitral-fuzz`), the Windows display driver (`drivers/windows`) and the scripts, including the installers the website serves (`website/public/install.ps1`, `install.sh`) | [AGPL-3.0-only](LICENSES/AGPL-3.0-only.txt) | The code is free software, and works based on it stay free software, also when they are offered to users over a network. |
| Website content (`website/`, except its installers) | [CC-BY-4.0](LICENSES/CC-BY-4.0.txt) | Like the documentation; its fonts keep their own license (see below). |

## Commercial licensing

Vitral is free under the AGPL-3.0. Mirrolabs (Yonathan Stiven Avendaño Diaz, who
maintains Vitral under that name, or a legal entity to which he transfers Vitral)
also offers the code under commercial terms, as an alternative to the AGPL, to
companies that want to use it without the AGPL's obligations: in proprietary products,
in SaaS or cloud services, in AI-agent and computer-use platforms, or in OEM devices
and firmware. This covers the sender engine (`vitral-engine`), the protocol
implementation (`vitral-proto`, `vitral-transport`), the receivers
(`vitral-receiver-core` and the browser receiver `vitral-web`) and the rest of the
code. The protocol itself is specified openly in [`spec/`](spec) under CC-BY-4.0.
[docs/embedding.md](docs/embedding.md) describes how the crates fit into another
program. Contact: hola@mirrolabs.com.

To keep this possible, contributions are accepted under the
[Contributor License Agreement](CLA.md), as described in
[CONTRIBUTING.md](CONTRIBUTING.md#contributor-license-agreement).

## Trademarks

The licenses above cover the code and the documents, not the Vitral name or logo. See
[TRADEMARKS.md](TRADEMARKS.md).

## Rules checked

`scripts/check-licenses.py` runs with the other checks, locally and in continuous
integration, and fails if:

1. a crate does not declare `AGPL-3.0-only`;
2. a third-party dependency cannot be used under a permissive license (MIT, Apache-2.0,
   BSD, ISC, Zlib and similar). This keeps the project free of third-party copyleft code,
   so that it can be offered under both the AGPL and commercial terms.

## Third-party code

Dependencies are fetched by Cargo and keep their own licenses. Files copied into this
repository from other projects are listed, with their license and origin, in
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md): at present the Geist fonts the
application embeds (SIL Open Font License 1.1). No code of other projects is copied.

Every package of the programs (the Binaries workflow, the GitHub releases and the
downloads on the website) carries `LICENSING.md`, the license texts in `LICENSES/` (with
the OFL of the Geist fonts the application shows) and `THIRD_PARTY_LICENSES.txt`: the
name, version, license and license files of every third-party crate compiled into its
programs, written by `scripts/third-party-licenses.py` for the package's platform. Where
a package carries the browser receiver (`web/`), the file also lists, in a section of
its own, the crates compiled into its WebAssembly module (`vitral-web`, for
`wasm32-unknown-unknown`), among them `wasm-bindgen`, which writes the module's
JavaScript glue. The rest of `web/` (its pages, scripts, styles and icons) is Vitral's
own, under the AGPL-3.0-only; it bundles no fonts.

Windows packages also carry Vitral's own display driver (`drivers/windows`, AGPL-3.0-only
like the crates), built by the Display driver workflow, in a `driver` folder
(`scripts/windows-driver.sh`, `docs/windows.md`). It is written from Microsoft's public
IddCx and DXGI reference documentation and copies no code of sample or third-party
drivers (see [docs/provenance.md](docs/provenance.md#the-windows-display-driver)).

## Origin of the code

How the design and the code were produced, from public sources only, is described in
[docs/provenance.md](docs/provenance.md).
