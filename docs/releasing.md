# Releasing

<!-- SPDX-License-Identifier: CC-BY-4.0 -->

A release is a version tag pushed to GitHub. The *Release* workflow
([`.github/workflows/release.yml`](../.github/workflows/release.yml)) then builds the
application from that tag, signs it and publishes the GitHub release that the
one-command installers download (`https://vitral.sh/install.ps1` and `install.sh`,
from [`website/public/`](../website/public)). Nobody uploads files by hand.

## What the workflow produces

| File | What it is |
| --- | --- |
| `vitral-windows-x86_64.zip` | The application for Windows, with the display driver and the web receiver |
| `vitral-linux-x86_64.tar.gz` | The application for Linux, with `vitral-display` and the web receiver |
| `<package>.sha256` | The package's SHA-256, in `sha256sum` format |
| `SHA256SUMS` | The SHA-256 of both packages |
| `<file>.sigstore.json` | Sigstore bundle (keyless cosign signature) of each package and of `SHA256SUMS` |
| `<file>.asc` | Detached, armored GPG signature of each package and of `SHA256SUMS` (only with a GPG key configured) |

The packages are made by [`scripts/package-downloads.sh`](../scripts/package-downloads.sh);
the *Pages* workflow copies them, as they are, to the website's downloads, and the
installers depend on their names. The packages and `SHA256SUMS` also get GitHub's build provenance
attestation (`gh attestation verify <package> --repo mirrolabs/vitral`), and the programs
inside them get one from the *Binaries* workflow.

The jobs, in order:

1. **Check the tag**: the tag must look like `v0.1.0` or `v0.1.0-beta`, and the run must
   come from that tag (the Sigstore certificate names the ref the workflow runs from).
2. **Build the application**: the *Binaries* workflow (reusable) builds the Windows and
   Linux programs from the tag, with the display driver from the *Display driver*
   workflow, and signs the Windows programs with Authenticode if
   `WINDOWS_SIGNING_CERTIFICATE` is set. The Linux programs are built on Ubuntu 24.04
   and checked to need glibc 2.39 at most (`scripts/check-glibc.sh`), so they run on
   Ubuntu 24.04, Linux Mint 22, Debian 13 and newer systems.
3. **Pack, sign and attest**: packs, writes the checksums, signs with cosign (and checks
   each signature as users will), attests the provenance, and signs with GPG if
   `GPG_PRIVATE_KEY` is set. Permissions: `contents: read`, `id-token: write`,
   `attestations: write`.
4. **Publish the release**: creates the release as a draft with every file, then
   publishes it, so that installers never see a release without its files. The notes are
   the section of `CHANGELOG.md` for the version (`## [0.1.0-beta] - 2026-12-15` or
   `## 0.1.0-beta`), or a one-line note pointing to `CHANGELOG.md`, followed by how to
   install and verify. A tag with a hyphen (`v0.1.0-beta`) is published as a
   pre-release. Permissions: `contents: write` only.

While the repository is private, the Sigstore signatures and the attestations are
skipped (a notice in the run says so): Sigstore's transparency log is public, and
attestations need a public repository. The release then has the checksums and, if
configured, the GPG signatures only.

## Cutting a release

1. In a pull request, move the entries under `## [Unreleased]` in `CHANGELOG.md` into a
   new section `## [0.1.0-beta] - YYYY-MM-DD` (the version without the `v`), and merge
   it.
2. Tag the merge commit on `main` and push the tag:

   ```sh
   git switch main && git pull
   git tag -a v0.1.0-beta -m "Vitral 0.1.0-beta"
   git push origin v0.1.0-beta
   ```

3. Follow the run under *Actions > Release*. It takes about as long as the *Binaries*
   workflow (the Windows build is most of it).
4. Check the release page: the files above (eleven with GPG, eight without; five
   while the repository is private, or eight with GPG), the notes, the pre-release
   flag. Then check the files as users would ([SECURITY.md](../SECURITY.md#verifying-downloads)),
   and run both installers on a clean computer.

Pre-releases and installers: GitHub's *latest release* leaves pre-releases out. The
installers ask for it first and, while every release is a pre-release (the beta), take
the newest release instead. Once a release without a hyphen exists, installers take the
newest of those.

To publish a tag again (a failed run, or files to replace): *Actions > Release > Run
workflow*, choose the tag under *Use workflow from* (*Tags*), and type the same tag in
*tag*. Or:

```sh
gh workflow run release.yml --ref v0.1.0-beta -f tag=v0.1.0-beta
```

An existing release keeps its page; its files are replaced and its notes rewritten. A
draft left by a run that failed while publishing is not found by the next run: delete
it on the releases page first.

## Secrets and settings

All secrets are optional and live in *Settings > Secrets and variables > Actions*;
none is ever committed.

| Secret | Used for |
| --- | --- |
| `GPG_PRIVATE_KEY` | The release key, armored (see below). Without it, no `.asc` files. |
| `GPG_PASSPHRASE` | Its passphrase, if it has one. |
| `WINDOWS_SIGNING_CERTIFICATE` | An Authenticode certificate and key, a `.pfx` file in base64 (the *Binaries* workflow). |
| `WINDOWS_SIGNING_PASSWORD` | The `.pfx` file's password. |

Settings worth making before the first public release:

- **Restrict who can create version tags.** Anyone who can push a `v*` tag gets a
  release signed by this workflow, so the signature proves "built by this workflow from
  a tag of this repository", no more. Add a tag ruleset (*Settings > Rules > Rulesets >
  New tag ruleset*, target `v*`) that restricts creation, update and deletion to the
  maintainers.
- **Make the repository public before tagging the launch release**, so that it gets its
  Sigstore signatures and attestations. The installers refuse a release without a
  Sigstore bundle when the user has cosign installed.
- **Immutable releases**, if turned on in the repository settings, forbid replacing the
  files of a published release: a second run for the same tag then fails at *Publish*.
  Cut a new version instead.

## The GPG release key

Sigstore needs no key. A GPG key is optional, for people who prefer to check
signatures with GPG. To create it, on a trusted computer:

1. Generate an Ed25519 signing key that expires (it can be extended later):

   ```sh
   gpg --full-generate-key
   # Kind: "ECC (sign only)"; curve: "Curve 25519"; expires: 2y;
   # name: "Vitral releases"; email: the project's release address;
   # a strong passphrase.
   ```

   or in one line: `gpg --quick-generate-key 'Vitral releases <address>' ed25519 sign 2y`.
2. Note its fingerprint (the 40-hexadecimal-digit line):

   ```sh
   gpg --list-secret-keys --keyid-format long 'Vitral releases'
   ```

3. Keep a backup of the private key and of the revocation certificate GnuPG wrote in
   `~/.gnupg/openpgp-revocs.d/<fingerprint>.rev` somewhere offline (an encrypted drive or
   a password manager). Never commit them.

   ```sh
   gpg --armor --export-secret-keys <fingerprint> > vitral-release-key.secret.asc
   ```

4. Give the private key to the workflow, as the secrets `GPG_PRIVATE_KEY` and
   `GPG_PASSPHRASE` (GitHub CLI reads the first from standard input and asks for the
   second):

   ```sh
   gpg --armor --export-secret-keys <fingerprint> | gh secret set GPG_PRIVATE_KEY --repo mirrolabs/vitral
   gh secret set GPG_PASSPHRASE --repo mirrolabs/vitral
   ```

   To keep the primary key offline, give the workflow a signing subkey only: add one
   with `gpg --quick-add-key <fingerprint> ed25519 sign 2y` and export it alone with
   `gpg --armor --export-secret-subkeys <subkey-fingerprint>!`.
5. Publish the public key, in a pull request: export it to
   `website/public/vitral-release-key.asc` (served at
   `https://vitral.sh/vitral-release-key.asc`), and replace "Not created yet" under
   *Release key* in [SECURITY.md](../SECURITY.md#verifying-downloads) with the
   fingerprint.

   ```sh
   gpg --armor --export <fingerprint> > website/public/vitral-release-key.asc
   ```

6. Before it expires: `gpg --quick-set-expire <fingerprint> 2y`, then export the public
   key again (step 5). If the private key leaks: revoke it with the revocation
   certificate, publish the revoked public key, remove the secrets and make a new key.

## Checklist

Before the first public release:

- [ ] The repository is public.
- [ ] A tag ruleset restricts `v*` tags to the maintainers.
- [ ] Optional: `GPG_PRIVATE_KEY` and `GPG_PASSPHRASE` set, the public key in
      `website/public/vitral-release-key.asc`, its fingerprint in `SECURITY.md`.
- [ ] Optional: `WINDOWS_SIGNING_CERTIFICATE` and `WINDOWS_SIGNING_PASSWORD` set.

For each release:

- [ ] `CHANGELOG.md` has a section for the version, merged to `main`.
- [ ] The tag is pushed from the merge commit on `main`.
- [ ] The run passed, with the Sigstore and attestation steps run, not skipped.
- [ ] The release has both packages, their `.sha256`, `SHA256SUMS`, a `.sigstore.json`
      for each package and for `SHA256SUMS`, and the `.asc` files if GPG is configured.
- [ ] `cosign verify-blob`, `gh attestation verify` and `gpg --verify` pass on the
      downloaded files ([SECURITY.md](../SECURITY.md#verifying-downloads)).
- [ ] `irm https://vitral.sh/install.ps1 | iex` and
      `curl -fsSL https://vitral.sh/install.sh | sh` install that version on clean
      computers, with and without cosign.
- [ ] Run the *Pages* workflow with *Publish the downloads*: the website's downloads
      become this release's packages, with the same SHA-256.
