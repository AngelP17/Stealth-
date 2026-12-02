# Stealth

A Rust image-compression library and CLI with a strict target-size contract. Phase 1: built, tested and reviewed (35 tests; CI green on Linux, macOS and Windows). The release workflow and coverage-guided fuzzing have not been run. See [VALIDATION.md](docs/VALIDATION.md).

## Quick start

```sh
cargo run -p stealth-cli -- photo.jpg --target-size 200KB
cargo run -p stealth-cli -- ./images --target-size 100KiB --allow-resize --jobs 2 --json
```

- [Usage and CLI contract](docs/USAGE.md)
- [Claude handoff and verification plan](docs/HANDOFF.md)
- [Review notes](docs/REVIEW.md)
- [Validation report](docs/VALIDATION.md)

JPEG quality search, optional chroma subsampling and downscaling, lossless PNG/WebP encoders, typed failures, bounded batch processing, tests, fuzz target and release automation.

Private development repository. No license or public release has been selected. Passing tests are evidence for the behavior they cover, not a claim of production readiness.
