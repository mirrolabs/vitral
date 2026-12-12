## Summary

<!-- What does this change do, and why? Link the issue it closes, if any. -->

## Testing

<!-- How was this verified? Include benchmark output for performance changes. -->

## Checklist

- [ ] `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass
- [ ] Tests cover the new behaviour (a fixed bug comes with a test that reproduces it)
- [ ] `spec/` is updated if the protocol changed
- [ ] `CHANGELOG.md` has an entry under *Unreleased* for user-visible changes
- [ ] Source files stay at 500 lines or fewer (`scripts/check-sizes.sh`) and start with their SPDX identifier
- [ ] The contribution follows the provenance rules in `CONTRIBUTING.md`
- [ ] I have accepted the Contributor License Agreement (`CLA.md`; the bot asks once, on your first pull request)
