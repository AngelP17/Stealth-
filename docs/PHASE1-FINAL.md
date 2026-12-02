# Phase 1 closure: evidence checklist

This branch adds the remaining validation machinery and a memory optimization. No new performance or test results are asserted until the Actions artifacts are reviewed. Existing measurements are in [VALIDATION.md](VALIDATION.md).

## Code changes
- Normalize JPEG/WebP pixel buffers once; consume existing native buffers and borrow matching frame buffers rather than allocating a full copy at every probe. PNG retains its native pixel layout. JPEG 16-bit/alpha conversion is performed before resize in this revision; this may change pixels after resizing relative to the baseline. Validate quality and memory instead of assuming equivalence.
- Fuzz target varies format, target, minimum quality and resize/alpha flags. Asserts successful output is independently decodable, within budget and consistent with the report. Seed corpus covers RGB/RGBA and all static input/output formats.
- Release pipeline now builds, runs each native executable, packages all three targets, checks ZIP integrity and SHA-256, extracts the Linux binary, and smoke-tests the extracted binary. It executes on PRs without a tag or release. Only a pushed v* tag can create a draft release.
- Benchmarks compare the previous merged commit and this revision on the same Linux runner, plus Pillow JPEG and OxiPNG lossless PNG. Record per-run wall time, GNU time peak RSS, actual file bytes, dimensions, success/failure and SSIM for equal-resolution output. The 16 MP stress case is an upscaled photo, not a native 16 MP photograph.

## Corpus and licenses

Four public-domain/CC0 images distributed through scikit-image 0.25.2. See https://scikit-image.org/docs/0.25.x/api/skimage.data.html and the individual dataset notes. Astronaut: NASA (public domain); Chelsea: Stefan van der Walt (CC0); coffee: Rachel Michetti (CC0, courtesy of Pikolo Espresso Bar); rocket: SpaceX (public domain). Images are generated from the package at run time, not committed. Source PNG and raw pixel hashes are recorded. No private photos are used.

## Interpretation

JPEG is compared at equal byte budgets and no resize, not equal encoder-quality values. Pillow uses eight descending probes per chroma setting and is a reference algorithm, not the same optimizer. SSIM is measured against the same decoded RGB reference and not used by the search. Lossless PNG compares output size at a generous ceiling and verifies pixel equality; OxiPNG is a PNG optimizer, not a JPEG competitor. Memory and wall times include process startup and file I/O. Report unsuccessful cases as such; do not compare quality on outputs of different dimensions. The four photos are a small corpus, not representative of all images. Libcaesium is not included; no competitive superiority claim is warranted.

## Acceptance gates

1. Existing Rust CI green on Linux, macOS and Windows.
2. Coverage-guided fuzz workflow green; inspect sanitizer logs and retained artifacts. A bounded run is evidence, not proof of safety. Resolve and regress any crash. The separate fuzz lockfile is generated on runner and uploaded for review; commit it if maintaining reproducibility.
3. Release dry-run green including package job and checksums. Inspect all three binaries and verify extracted Linux executable. No tag or GitHub release created by a PR run.
4. Benchmark workflow green; inspect samples.csv, summary.json and environment metadata. Compare before/after on the same host. Treat memory optimization as unverified until measurements are available; compare success rate and quality, not merely timing.
5. Review code and merge only when appropriate. Actual tagged draft release creation still requires explicit release approval.

## Local commands (Linux)

    cargo test --workspace --locked
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo fmt --all --check
    cargo build --release --locked -p stealth-cli
    python -m pip install Pillow==11.3.0 scikit-image==0.25.2
    cargo install oxipng --version 9.1.5 --locked
    python scripts/benchmark.py --stealth target/release/stealth --output validation
    rustup toolchain install nightly
    cargo install cargo-fuzz --locked
    python scripts/seed_fuzz.py
    cargo +nightly fuzz run compress -- -max_total_time=90 -max_len=65536 -timeout=15 -rss_limit_mb=4096 -seed=12345

No public release, frontend or new codec was added. The private repository and existing main branch remain intact pending review.

## CI correction

The first benchmark run failed during tool installation because OxiPNG 9.1.0 was not available in crates.io. Pin 9.1.5 instead (published crate: https://docs.rs/crate/oxipng/9.1.5). No benchmark measurements were produced by the failed run. Retain the comparison and all validation assertions.
