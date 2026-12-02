# Stealth

A Rust image-compression library and CLI with a strict target-size contract. Phase 1 prototype, not yet validated.

## Quick start

```sh
cargo run -p stealth-cli -- photo.jpg --target-size 200KB
cargo run -p stealth-cli -- ./images --target-size 100KiB --allow-resize --jobs 2 --json
```

- [Usage and CLI contract](docs/USAGE.md)
- [Claude handoff and verification plan](docs/HANDOFF.md)
- [Review notes](docs/REVIEW.md)

JPEG quality search, optional chroma subsampling and downscaling, lossless PNG/WebP encoders, typed failures, bounded batch processing, tests, fuzz target and release automation.

Private development repository. No license or public release has been selected. Do not infer production readiness from the presence of a test suite or workflow.
