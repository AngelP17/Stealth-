# Validation report: Phase 1

Everything below was run, not assumed. Anything not run is listed under "Not verified".

## Environment

| Item | Value |
| --- | --- |
| Base commit | `3738139` (ChatGPT prototype) |
| Toolchain | stable rustc 1.97.0 (2d8144b78 2026-07-07), cargo 1.97.0 |
| Machine | Linux x86_64 VM, 2 vCPU Intel Xeon @ 2.10 GHz, 8 GB RAM |
| OS coverage | Linux locally. macOS and Windows through GitHub Actions: fmt, tests, Clippy and release build were green on all three at commit `547fa26`. |

## Gate results

| Check | Result |
| --- | --- |
| `cargo fmt --all --check` | pass (formatting was applied once; the original code was not rustfmt-clean) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass (after fixing one `too_many_arguments` finding) |
| `cargo test --workspace --locked` | **35 tests, 0 failures** (about 7.5 s wall time) |
| `cargo build --release -p stealth-cli --locked` | pass |
| `Cargo.lock` | generated and committed; CI and release now use `--locked` |

The prototype compiled on the first attempt. One of its nine original tests failed (see bug 1).

### Test inventory

| Binary | Tests | Covers |
| --- | --- | --- |
| core unit | 2 | non-monotonic search stage, resize floor |
| `contract.rs` | 6 | ceiling, decodability, determinism, transparency, invalid options |
| `validation.rs` | 13 | EXIF, 16-bit, APNG, animated WebP, hostile headers, size/pixel caps, truncation and corruption, resize fallback and floor, bounded attempts, alpha layouts |
| `mutation_stress.rs` | 1 | seeded mutation stress (see below) |
| CLI unit | 1 | size parsing |
| `cli.rs` | 12 | exit codes, no-clobber, failure hygiene, batch order, non-recursive scan, symlinks, non-UTF-8 paths, umask, resize opt-in |

### Do the tests have teeth?

- **Size ceiling mutant.** Loosening the ceiling in `probe` to `target + 5000` made 7 tests fail across all three core test binaries. The mutant was reverted.
- **CLI regressions.** Running the new CLI tests against the original `main.rs` makes 6 of 12 fail (existing-output message, JSON-quoted human output, exit code for `--min-short-edge 0`, non-UTF-8 panic, umask, symlink). The other 6 pass on both versions because that behavior was already correct.

## Bugs found and fixed

1. **Failing test, infeasible fixture.** `repeated_runs_are_deterministic` asked for 1200 bytes; the smallest reachable at the quality floor is 1569. The target was raised to a feasible 3000 (the invariant was not weakened) and the test now also asserts the search actually had to lower quality.
2. **Clippy `too_many_arguments`** on `probe` (8 args). Counters moved into a small `Stats` struct.
3. **Every CLI output file was created with mode 0600** because `NamedTempFile` defaults to private. Outputs now follow the process umask like any new file.
4. **Panic on non-UTF-8 paths in `--json` mode** (exit 101, after the output file had already been written). Reports now use lossy path strings. Non-UTF-8 file stems no longer abort the whole batch.
5. **Explicit symlink arguments aborted the batch (exit 2).** Named symlinks are now followed. Directory scans still skip symlinks.
6. **Existing output** gave a cryptic persist error after the compression work was done. It is now detected up front with `output already exists: <path>`; `persist_noclobber` remains the authority under races.
7. **Invalid options such as `--min-short-edge 0`** were reported per file (exit 1). They now fail the whole run up front (exit 2) via the now-public `Options::validate`.
8. **Transparency check allocated a full 16-bit RGBA copy** (up to 128 MiB at the pixel cap). It now inspects the native pixel type with no allocation.
9. **CI:** `cargo test --all-targets` runs the custom benchmark in debug mode (about 60 s per OS). Switched to `cargo test --workspace`. Release packaging also restores the executable bit that `upload-artifact` strips.
10. **macOS CI failure (found by the first Actions run):** the non-UTF-8 path test could not create its fixture, because APFS rejects non-UTF-8 file names (`Illegal byte sequence`). The test now runs on Linux only; the behavior it covers is unchanged.
11. **Windows CI failure (found by the first Actions run):** `unused_mut` under `-D warnings` in `new_temp`, introduced by the umask fix, because the only use of the mutable builder was in the Unix-only branch. `new_temp` is now split into `cfg(unix)` and `cfg(not(unix))` versions. Before pushing the fix I reproduced the exact error by simulating the non-Unix branch on Linux, and confirmed the fixed code is clean.

## Contract validation

| Contract item | Evidence |
| --- | --- |
| Output never exceeds target and decodes | property test over targets and quality floors, all-format tests, CLI tests, 4.15 M mutation iterations |
| Search is bounded | `search_budget_is_bounded_even_when_everything_fails` (ceiling of 9 resize stages x 2 chroma x 8 probes) and the core unit test |
| Non-monotonic size vs quality | unit test with a synthetic codec where only q=80 and q=90 fit; the search returns 90 |
| Fallback ladder (full chroma, subsampled, resize) | `resize_fallback_*` tests; resize is off by default and respects the short-edge floor and aspect ratio |
| Transparency | refused for JPEG unless `--flatten-alpha`; preserved for PNG and WebP; 16-bit and gray+alpha layouts covered |
| Malformed input | truncation at every 13th byte, bit corruption at every 17th byte for JPEG, PNG and WebP; hostile 100000 x 100000 PNG header fails fast; APNG and animated WebP rejected |
| Errors leave no output; no overwrite | CLI tests assert empty output dir after failure and unchanged bytes of an existing file |
| EXIF orientation | JPEG tagged orientation 6 comes out upright in all three formats |

## Mutation stress (not a fuzz run)

`cargo +nightly fuzz run compress` **was not run**: the nightly toolchain could not be downloaded here because the sandbox egress policy blocks `static.rust-lang.org`. As a stand-in, `tests/mutation_stress.rs` applies seeded random mutations (bit flips, truncation, range deletion and duplication, random insertion, boundary values written over 4-byte fields) to six small valid files and checks the fuzz target's invariants, plus a 5 s per-input time limit.

| Seed | Iterations | Compressed | Rejected | Panics / violations | Slowest input |
| --- | --- | --- | --- | --- | --- |
| default | 150,000 | 24,757 | 125,243 | 0 | 38.6 ms |
| 7 | 2,000,000 | 329,256 | 1,670,744 | 0 | 49.2 ms |
| 99991 | 2,000,000 | 329,770 | 1,670,230 | 0 | 30.5 ms |

This is not coverage-guided and the seed files are tiny, so it says little about deep decoder states. The real fuzz target in `fuzz/` still needs a nightly run.

## Benchmark

`cargo bench -p stealth-core --bench compression`, release profile. Fixture: a 1024 x 768 deterministic **synthetic noise** image (nearly incompressible, so harsher than a typical photo). Median of 5 runs after one warm-up, single machine, no variance reported.

| Target | Median | Output bytes | Attempts | Result size |
| --- | --- | --- | --- | --- |
| 100,000 | 430.7 ms | 99,914 | 33 | 654 x 491 (resize enabled) |
| 200,000 | 237.7 ms | 194,335 | 13 | 1024 x 768 |
| 500,000 | 173.8 ms | 479,193 | 8 | 1024 x 768 |

No comparison against oxipng, libcaesium or other encoders was made. That needs a permissioned photo corpus.

## Memory

Peak RSS of the release CLI, one run each, measured with `wait4`. Inputs are 4000 x 4000 (16 MP, the pixel cap) **synthetic** images (gradient plus Gaussian noise, or a pure gradient).

| Case | Peak RSS | Wall | Result |
| --- | --- | --- | --- |
| noisy RGB PNG (31 MB) to JPEG 500 KB | 137 MiB | 3.2 s | ok, 13 attempts |
| noisy RGB JPEG (3.9 MB) to JPEG 300 KB | 113 MiB | 2.4 s | unreachable at default floor, no resize |
| noisy RGB PNG (31 MB) to PNG | 172 MiB | 1.9 s | ok, output 32.3 MB (larger than the 31 MB input) |
| RGBA16 PNG (0.7 MB) to JPEG 200 KB, flatten | 174 MiB | 2.6 s | unreachable at default floor, no resize |
| RGBA16 PNG (0.7 MB) to PNG | 250 MiB | 0.9 s | ok |
| RGBA16 PNG (0.7 MB) to WebP lossless | 311 MiB | 0.4 s | ok |
| noisy RGB PNG to JPEG 100 KB, resize on | 350 MiB | 8.3 s | ok, 43 attempts, 2048 x 2048 |

Observed memory stays under about 350 MiB at the caps, but the limits are input and decode-size caps, not a hard process memory limit.

## Not verified

- **Platform test coverage is uneven.** The CI test job passes on Linux, macOS and Windows, but some CLI tests are platform-gated: Linux runs all 12, macOS 11 (no non-UTF-8 test), Windows 9 (no umask, symlink or non-UTF-8 tests). Windows path edge cases such as reserved names and long paths are untested.
- **`cargo-fuzz`** was not run (see above).
- **Minimum supported Rust version** is unknown; only 1.97.0 was used (the code uses `Option::is_none_or`, which needs 1.82 or newer).
- **Release workflow** (tag, build matrix, zip, draft release) was not exercised; only the CI workflow has run. Action versions are not pinned to commit SHAs.
- **Photo-quality behavior.** All fixtures are synthetic. Quality is an encoder setting, not a perceptual score.
- **Color management.** ICC profiles are neither read nor written; metadata is dropped by design.
- **Search limitation (known, by design).** If no coarse sample fits the target, a narrow feasible quality island between samples can be missed. The result is still safe (never over target); it can only report unreachable when a candidate might exist.
