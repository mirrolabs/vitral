# Contributing to Vitral

Thank you for your interest in Vitral. This document explains how to propose changes and
what every contribution must meet before it is merged.

Everyone taking part follows the [code of conduct](CODE_OF_CONDUCT.md). For questions
rather than changes, see [SUPPORT.md](SUPPORT.md).

## Before you start

- For anything larger than a small fix, open an issue first so the design can be agreed
  before code is written.
- Protocol changes start as a change to [`spec/`](spec), reviewed before the
  implementation.

## Development workflow

1. Fork the repository and create a branch from `main` named after the change, for
   example `engine/split-large-updates` or `docs/fix-typo`.
2. Make focused commits (see [Commit messages](#commit-messages)).
3. Run the checks below locally.
4. Open a pull request against `main` and fill in the template. The checks below must
   pass locally; a maintainer runs CI by hand where needed, and at least one maintainer
   must approve. `main` is never pushed to directly. On your first pull request you are
   asked to accept the [Contributor License Agreement](#contributor-license-agreement).

## Required checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace       # unit, integration and documentation tests
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
scripts/check-sizes.sh       # source files of 500 lines or fewer
```

Changes to the JavaScript of `crates/vitral-web/www` or `website/scripts` also pass
ESLint, at the versions CI pins (see `eslint.config.mjs`):

```sh
npm install --no-save --no-package-lock eslint@10.15.0 @eslint/js@10.0.1 globals@17.14.0
npx eslint
```

The lints are configured once, in `[workspace.lints]` of the root `Cargo.toml`. The
workspace supports the Rust version in its `rust-version` field and later ones; CI
checks that version too.

## Coding standards

- **Rust**, edition 2021, formatted with `rustfmt` defaults. `unsafe` code is forbidden
  in all crates unless a maintainer agrees to an exception for a documented reason. The
  one exception is `crates/vitral-win32`, which calls Windows where no safe library
  does: each unsafe block holds one call and a `SAFETY:` comment (Clippy denies it
  otherwise), and the crate never handles input from a peer, except positions the
  sender clamps to the monitor shown: the pointer's (`pointer`), two integers passed to
  a call that touches no memory; the fingers' (`touch`), under identifiers the sender
  gives, in contacts the crate builds in its own memory, which the call only reads; and
  a pen's (`pen`), its pressure, tilt and rotation clamped to their ranges too, with two
  button flags, in one pen's information the crate builds in its own memory, which the
  call only reads; and, as a device asks for itself, a window the crate listed itself
  (`windows`), named by the sender's own number for it, moved to one of the crate's own
  monitors, chosen from a peer's screen index once checked against the sender's list,
  or that device's own monitor made the main display (`primary`) or given back.
- **Untrusted input.** Receivers treat every byte from the peer as hostile: check every
  length and index, never allocate based on an unchecked size, never panic on bad input.
- **Tests.** New behaviour comes with tests. Bugs are fixed together with a test that
  reproduces them.
- **Documentation.** Public items have doc comments, written as
  [Comments and documentation](#comments-and-documentation) describes. User-visible
  changes are recorded in [`CHANGELOG.md`](CHANGELOG.md) under *Unreleased*.
- **README translations.** [`README.md`](README.md) is the reference; its translations
  are in [`docs/readme/`](docs/readme), one `README.<lang>.md` per language the product
  uses. When you change `README.md`, update the translations, or open an issue for those
  you cannot, and run `scripts/check-readmes.py`: it checks that every translation exists,
  carries the language bar, has the same sections and resolves all its links. The
  support button, whose text is translated, is drawn by
  `scripts/readme-assets/generate.py`, from the texts listed in it; the Features image
  and its still version by `scripts/readme-assets/features.py`, from
  `scripts/readme-assets/feature_texts.py`, which also holds the list under it; the "How
  it works" diagram by `scripts/readme-assets/diagram.py`, from `diagram_texts.py`; and
  the banner, one per language, by `scripts/readme-assets/banner.py`, from
  `banner_texts.py` and the Features titles; `scripts/readme-assets/banner-check.cjs`
  checks in Chromium that its texts fit and keep clear of the devices.
- **Dependencies.** Prefer the standard library. A new dependency needs a reason in the
  pull request and a license compatible with the crate it is added to.
- **SPDX headers.** Every source file starts with an `SPDX-License-Identifier` line
  matching its crate (see [`LICENSING.md`](LICENSING.md)).

## Comments and documentation

Doc comments are read in an editor's hover and on rustdoc pages, often without the
surrounding code. Comments in Rust, JavaScript and scripts follow these rules:

1. **First line.** One sentence of about 100 characters at most, subject first, saying
   what the item is or does. It must make sense on its own, as a rustdoc summary.
2. **Then the why.** After a blank line: constraints, invariants, units, ranges, and
   the reason for any constant's value.
3. **One idea per sentence.** At most one colon per sentence, and no parenthesis inside
   a parenthesis.
4. **Name things.** Repeat the noun rather than write "it", "those of" or "the same"
   when more than one antecedent is in reach.
5. **Use the established term** where one exists (acknowledge, negotiate, queue,
   coalesce, stale, timeout, backpressure) and the protocol's own nouns (sender,
   receiver, layer, output, frame). Plain English is welcome; a paraphrase of a term
   of art is not.
6. **Describe the present.** Say what the code does and why it must. How it came to be
   so belongs in the commit message. A measurement stays only as the justification of
   a value.
7. **Do not restate the signature.** A private field or helper gets a comment only when
   its meaning or invariant is not evident from its name and type.
8. **Write lists as lists.** Priorities, fallbacks and steps are numbered Markdown
   lists.
9. **One reference form.** `spec §5.18` for the specification, `docs/usb.md` for
   documents, intra-doc links for items. Document what a function returns, including
   what `None` and `Err` mean.

For example:

```rust
/// Queued bytes above which the link is considered lost.
///
/// Flow control keeps a healthy link's queue to about one frame beyond a
/// few hundred kilobytes, so only a peer that has stopped reading gets here.
```

## Commit messages

Commits follow [Conventional Commits](https://www.conventionalcommits.org):

```
<type>(<scope>): <summary in the imperative, at most 72 characters>

<body: what changed and why, wrapped at 72 columns>
```

Types: `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `build`, `ci`, `chore`.
Scopes are crate or directory names without the `vitral-` prefix: `proto`, `codec`,
`transport`, `engine`, `receiver-core`, `receiver`, `compositor`, `tools`, `web`, `display`,
`windows`, `win32`, `sender`, `video`, `audio`, `app`, `fuzz`, `spec`.

## Provenance of contributions

Vitral is an independent design. Every contribution must be the contributor's own work
or come from a source whose license allows it to be included here.

- Do not contribute code, documentation or data derived from proprietary drivers,
  firmware, SDKs or protocol documentation, including traffic captures or disassembly
  of such software.
- Do not contribute material obtained under a non-disclosure agreement.
- Code copied from open-source projects must keep its copyright notice and be listed in
  `THIRD_PARTY_NOTICES.md`.
- AI-assisted contributions follow the same rules; the contributor is responsible for
  reviewing and understanding every line they submit.

## Contributor License Agreement

Every contributor accepts the [Contributor License Agreement](CLA.md) once, before
their first pull request is merged. It is derived from the standard Individual
Contributor License Agreement V2.2 of the Apache Software Foundation, a widely used
template, and differs from it only as the end of `CLA.md` lists: mainly, Mirrolabs takes
the Foundation's place. It names no country's law and no court. It grants Mirrolabs
a broad license to your contribution, with the right to sublicense, so that the project
can distribute it under the AGPL and, as
[LICENSING.md](LICENSING.md#commercial-licensing) describes, under commercial terms;
you keep the copyright in your work.

Plain-language summaries of the agreement are in [`docs/cla`](docs/cla/README.md), in
English and in the 17 other languages of the product. They are only an aid: the binding
agreement is the English text of `CLA.md`, and where a summary differs, the English
text applies. `scripts/check-cla-summaries.py` checks that every summary exists and
holds the signing sentence below word for word.

Signing takes one comment, once:

1. Open your pull request. A bot (the *CLA* workflow) comments with a link to
   [`CLA.md`](CLA.md), and its check fails until every author of the pull request's
   commits has accepted it.
2. Read the agreement, then reply on the pull request with exactly:

   ```text
   I have read the CLA Document and I hereby sign the CLA
   ```

3. The bot records your acceptance and the check passes. Later pull requests are not
   asked again. Comment `recheck` to run the check again, for example after adding a
   commit authored by someone else.

The bot identifies authors by the GitHub account linked to each commit's e-mail
address: commit with an address that is on your GitHub account (or your GitHub
`noreply` address), or the check cannot match you. Acceptances are recorded publicly in
`signatures/version1/cla.json` on the `cla-signatures` branch: your GitHub user name and
ID, the pull request, the comment and the date. Dependabot and the repository's own
automation need no agreement.

## Repository scope

The repository contains technical material only: code, tests, the specification,
technical documentation and project governance files. Business plans, pricing,
competitive analysis and internal discussions are kept elsewhere.

## Reporting security issues

Do not open public issues for vulnerabilities. Follow [`SECURITY.md`](SECURITY.md).
