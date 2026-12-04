# Stealth

A Rust image-compression library and CLI with a strict byte-budget contract. Local processing, explicit failures, no silent overwrites.

## Install

Download the matching ZIP from [Releases](https://github.com/AngelP17/Stealth-/releases) when available, verify its SHA-256 against SHA256SUMS, and extract it. Targets: Linux x86_64, macOS Apple Silicon, Windows x86_64. On macOS, the binary is unsigned; use only a trusted build and verify its provenance before running it.

Or build from source:

```sh
cargo build --release --locked -p stealth-cli
```

## Usage

```sh
stealth photo.jpg --target-size 200KB
stealth ./images --target-size 100KiB --allow-resize --jobs 2 --json
stealth screenshot.png --format png --target-size 500KB
stealth image.png --format webp --target-size 1MB
stealth image.png --format png --palette-colors 128 --target-size 200KB
stealth image.png --format webp --lossy-webp --target-size 200KB
```

Use the extracted binary (./stealth or .\stealth.exe if not on PATH). Decimal KB = 1000 bytes; KiB = 1024 bytes. Outputs default to compressed/. Downscaling and alpha flattening are opt-in. Successful files never exceed the requested byte ceiling; failure reports the smallest sampled size. An output may be larger than its input if the target permits it.

## Architecture

- stealth-core: decode, validate, normalize pixels, sample quality/chroma candidates, optionally resize, return bytes and a typed report.
- stealth-cli: non-recursive batch processing, bounded worker pool, atomic no-clobber publication, JSON reports.
- JPEG: bounded quality sampling with chroma fallback. PNG and WebP: lossless by default (WebP uses 8-bit pixels), with explicit indexed PNG and experimental lossy WebP modes.
- Validation: unit/property/integration tests, cross-platform Clippy and builds, coverage-guided fuzzing, photo benchmarks, checksummed release archives.

## Evidence

[Phase 1 benchmark and release validation](docs/PERFORMANCE.md): 49,369 coverage-guided fuzz executions, successful Linux/macOS/Windows packaging, 10 of 12 photo JPEG target cases succeeded without resizing, and 4/4 lossless PNG fixtures retained pixel equality. Results are bounded to the tested corpus and configuration.

[Usage contract](docs/USAGE.md) | [Initial validation](docs/VALIDATION.md) | [Methodology](docs/PHASE1-FINAL.md) | [Release notes](release/v0.1.0.md)

## Limitations

Not a global optimizer; narrow feasible quality ranges may be missed. No ICC color management, animated input, or guarantee of perceptual quality. Input byte caps are not a process-memory cap; measured peak RSS for specific fixtures is in [beta evidence](docs/BETA-EVIDENCE.md). Benchmark timing includes process startup and I/O. Fuzzing is not proof of safety. Experimental lossy WebP on the scikit-image corpus included an undecodable file and very low SSIM. Windows reserved names and long paths have regression coverage; see [claims and limitations](docs/CLAIMS.md). No macOS Intel or Linux ARM binary in this release.

## License

Stealth's original source is available under the [MIT License](LICENSE). Third-party dependencies and fixtures retain their own license terms. Stealth is under active development; the beta is not a stable or security-certified release. See [public readiness](docs/PUBLIC-READINESS.md) and [security guidance](SECURITY.md).

## Browser and beta status

The source is a v0.2.0-beta.1 candidate, not a published or validated beta until the release gates pass. Lossy WebP is experimental and limits encoding frames to 4 million pixels; downscaling remains opt-in.

The independent [web workspace](web/README.md) uses the same engine through WebAssembly in a dedicated worker. Build and browser validation are separate from the native v0.1.0 release. Chromium, Firefox and WebKit desktop/mobile viewport jobs passed on an earlier tested revision; physical Android Chrome and physical iOS Safari are still pending. See [beta gates](docs/BETA.md) and [candidate evidence](docs/BETA-EVIDENCE.md). No public deployment is configured.
