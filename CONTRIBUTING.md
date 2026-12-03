# Contributing to Stealth

Contributions are welcome once the repository is public. By submitting a contribution, you agree to license your original contribution under the project's [MIT License](LICENSE). Only submit material you have permission to share.

## Start here

Read [README](README.md), [usage contract](docs/USAGE.md), [performance evidence](docs/PERFORMANCE.md) and [browser setup](web/README.md). Open an issue describing the observed behavior, intended change and reproduction before a broad feature change. Small, reviewable PRs are preferred.

## Verify

```sh
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --release --locked -p stealth-cli
```

Browser changes: follow web/README.md, run web/tests/browser.py with Playwright browsers installed. Codec changes: run the fuzz and benchmark workflows described in docs/PHASE1-FINAL.md. Include links to the exact run and commit. Do not commit personal images or unpublished customer data.

## Good first tasks

- Add a permissioned fixture and a regression test for a codec edge case.
- Test browser downloads on physical Android/iOS devices; include browser version, OS and observed result.
- Improve error messages without changing the byte-budget contract.
- Expand the reproducible photo corpus with clear source and license metadata.

## Review standard

A successful output must never exceed its target, must decode, and must agree with the report. Failures must be explicit. Avoid unbounded concurrency, silent format changes, unnecessary dependencies and unverified performance claims. For a UI change attach actual before/after screenshots; for performance changes include raw samples and environment. Never present a synthetic benchmark as production usage.
