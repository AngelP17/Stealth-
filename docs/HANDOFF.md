# Claude handoff: Phase 1 prototype

## Status
Phase 1 has been built, tested and reviewed on Linux with stable Rust 1.97.0; see [VALIDATION.md](VALIDATION.md) for every measured result and the list of things still not verified. The original prototype (commit `3738139`) was written without a compiler; the review pass fixed 9 issues found by actually running it. The CI workflow ran on Linux, macOS and Windows and is green (its first run found two platform bugs, now fixed); the release workflow has not run, and the real `cargo-fuzz` target has not run (nightly was unavailable). Repository is private. No license or public release has been selected.

### Review checklist (first review tasks below)
1. Lockfile generated and committed, `--locked` in CI: done.
2. fmt, tests, Clippy: done, all green on Linux.
3. Input validation list: done on Linux; macOS and Windows run the platform-applicable subset in CI. Windows reserved names and long paths are untested.
4. Color and alpha behavior verified; peak RSS profiled on 16 MP inputs. Decoder allocation hardening is still open for untrusted-input use.
5. Benchmark: run on a synthetic fixture only. Photo corpus and encoder comparisons still open.
6. Fuzzing: not run; a deterministic mutation stress test (4.15 M iterations, no failures) is the stand-in.
7. CI matrix: green on all three operating systems. Release artifacts: configured and syntax-checked, never executed. Do not tag a release until the release workflow has been exercised and you approve it.

## Architecture
- stealth-core: byte input -> validation and static image decoding -> bounded candidate search -> byte output plus report or typed error.
- stealth-cli: file/directory enumeration, size parsing, worker pool, no-clobber temporary-file publication, ordered JSONL or human reports, exit codes.
- Formats: JPEG (quality and explicit 4:4:4 / 4:2:0), PNG (lossless encoding of decoded pixels), WebP (lossless 8-bit encoding of decoded pixels).
- Search order: preserve resolution and prefer full chroma; if infeasible, subsample; if explicitly enabled, reduce dimensions by 20% steps from the original, at most eight steps. Each JPEG chroma stage samples five qualities across the range, then refines within a budget of eight unique probes. No assumption of monotonicity; no promise of globally optimal quality. Return only candidates at/below target; otherwise report smallest observed byte count.
- Metadata is not copied; orientation is applied. ICC/color management is not implemented. JPEG may be lossy and rejects transparent inputs unless explicit white flattening. WebP output converts to 8-bit. Animated input is rejected. PNG retains supported native pixel depth. File size can increase relative to input when the requested target permits it.
- Default limits: 32 MiB input, 8192 px dimension, 16 MP, decoder allocation limit where supported; these are not a hard process memory cap. CLI bounds concurrent jobs to four, default one.

## First review tasks (before further features)
1. Fetch main and record commit hash. Run rustup update stable; cargo generate-lockfile. Commit Cargo.lock (application workspace) after dependency review. Pin toolchain and action SHAs if desired.
2. Run cargo fmt --all; cargo test --workspace --all-targets; cargo clippy --workspace --all-targets -- -D warnings. Fix compiler/lint issues; review crate APIs against resolved versions. CI format check may initially fail until formatting is applied. Avoid inventing test results.
3. Validate the actual CLI with JPEG, PNG, transparent WebP, EXIF-rotated JPEG, 16-bit PNG, APNG and animated WebP, oversized headers, truncated files, impossible target, resize fallback, collision and existing output. Add integration tests for no-clobber and exit status. Check Windows paths.
4. Verify color/alpha and metadata behavior; profile peak RSS on large fixtures. Decoder constructors may allocate before explicit dimension checks; isolate or harden if untrusted input becomes a product requirement. Inspect 16-bit conversion and color profile semantics.
5. Run cargo bench -p stealth-core --bench compression. Record machine, toolchain, commit, fixtures, sizes, attempts and elapsed time. Use a photo corpus with permission before comparing oxipng, libcaesium or other codecs at comparable format/quality.
6. Install cargo-fuzz; run cargo +nightly fuzz run compress -- -max_total_time=60 from repo root, then seed valid small JPEG/PNG/WebP examples. No fuzz run has been performed.
7. Verify Actions matrix and release artifacts; tag only after CI passes and user approves a release. Keep repo private until requested otherwise.

## Deliberate non-goals
Perceptual metric (SSIM/Butteraugli), lossy WebP, PNG palette quantization, exact optimizer, native/mobile/WASM GUI, streaming, recursive directories, service/API, monetization, public releases. Add these only after the core contract is validated. This is not a claim that lossless WebP preserves original high-bit-depth input, or that metadata stripping preserves appearance.

## Acceptance gate
Successful output never exceeds target and is independently decodable. Errors do not create a final output file. Existing files are not overwritten. Budgeted search terminates, returns explicit failure if no sampled candidate fits, and reports attempts on success. All three CI platforms green, documented test evidence, reproducible benchmark, and at least a short seeded fuzz run before claiming Phase 1 complete.
