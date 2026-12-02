# Phase 1 measured validation

Source: PR #2 head 5a002ce6aa04a650f2586a0cf589457011afcb52 (merged as fad4282). GitHub Actions run conclusions, job logs and artifact inventory were independently inspected on 2026-12-02. These are measurements of that code, not claims about untested future revisions.

## Gates

| Workflow | Result |
|---|---|
| [Rust CI](https://github.com/AngelP17/Stealth-/actions/runs/46939550551) | success |
| [Main Rust CI](https://github.com/AngelP17/Stealth-/actions/runs/46940386035) | success |
| [Coverage-guided fuzzing](https://github.com/AngelP17/Stealth-/actions/runs/46939550588) | success |
| [Photo benchmarks](https://github.com/AngelP17/Stealth-/actions/runs/46939550776) | success |
| [Release dry run](https://github.com/AngelP17/Stealth-/actions/runs/46939550761) | three native builds + package passed; publication skipped |

Fuzz log: 49,369 executions in 91 seconds, cov 9,143, ft 29,807, final corpus 1,613, RSS 350 MB (libFuzzer-reported). No sanitizer or invariant failure reported by this bounded run. Coverage counters are instrumentation counters, not line-coverage percentages. Earlier seeded mutation stress is separately reported in VALIDATION.md.

Release dry run: all three ZIP integrity tests and SHA256SUMS verification passed. Artifact names match target triples. This proves packaging, not signing, notarization or every end-user environment.

## Real-photo JPEG results

Four scikit-image photos; 3 measured trials per case after warm-up. No resizing, 40–95 quality range. Time includes startup and I/O. All successful before/after cases had identical reported bytes and SSIM; this does not prove identical encoded bytes. RSS is maximum across trials.

| Photo | Budget (bytes) | Output bytes | SSIM | Before ms | After ms | Before KiB | After KiB |
|---|---:|---:|---:|---:|---:|---:|---:|
| Astronaut | 50000 | 49724 | .9512 | 48.063 | 37.984 | 6164 | 5480 |
| Astronaut | 100000 | 90885 | .9704 | 40.551 | 41.092 | 6212 | 5472 |
| Chelsea | 20000 | 19782 | .9381 | 21.597 | 21.845 | 5124 | 4748 |
| Chelsea | 50000 | 45405 | .9784 | 27.884 | 23.682 | 5144 | 4732 |
| Chelsea | 100000 | 63306 | .9871 | 10.543 | 10.193 | 5064 | 4804 |
| Coffee | 50000 | 48273 | .9152 | 42.411 | 40.615 | 6056 | 5408 |
| Coffee | 100000 | 99591 | .9601 | 40.455 | 37.404 | 6232 | 5428 |
| Rocket | 20000 | 19852 | .8875 | 44.526 | 44.099 | 6124 | 5288 |
| Rocket | 50000 | 49009 | .9449 | 38.818 | 37.329 | 6020 | 5376 |
| Rocket | 100000 | 77485 | .9733 | 44.343 | 39.656 | 6260 | 5288 |

Astronaut and coffee at 20,000 bytes were unreachable for Stealth and Pillow under the configured search constraints. This is not proof that no encoder or different settings could meet those targets.

Pillow succeeded on the same 10/12 cases. It uses a different bounded grid and includes Python process startup. Stealth's SSIM was higher in 8, equal in 1, and lower in 1 of those cases; output byte sizes also differ. No claim of codec superiority is supported.

## Lossless PNG comparison

All four cases verified decoded RGB equality. OxiPNG optimized smaller files at a higher elapsed time on this runner. The comparison is not a claim about all settings or inputs.

| Photo | Stealth bytes | OxiPNG bytes | Stealth ms | OxiPNG ms |
|---|---:|---:|---:|---:|
| Astronaut | 445925 | 421978 | 65.116 | 535.036 |
| Chelsea | 223926 | 213300 | 65.769 | 271.200 |
| Coffee | 456355 | 439503 | 66.890 | 412.563 |
| Rocket | 317469 | 289826 | 172.763 | 1166.659 |

## 16 MP upscaled stress photo

100,000-byte target with resize enabled: both produced 99,734 bytes. Median 5,791.166 ms before, 5,445.960 ms after; peak 291,740 KiB before, 291,896 KiB after. Large-image peak memory did not improve. SSIM was not evaluated because dimensions differed.

## Interpretation and reproducibility

Four photos and a stress case are a small corpus. The benchmark is end-to-end, not isolated codec throughput. Reported differences can reflect OS noise; three repeats cannot establish statistical significance. No perceptual optimization, native 16 MP photo corpus, libcaesium comparison or security guarantee. Full measurements and environment metadata are in the benchmark-evidence artifact linked from the run (temporary retention); the table above preserves key observations.

CI now keeps Rust checks on PRs and pushes, runs fuzz/bench on relevant changes, nightly and manually. Nightly runs do not substitute for release checks.
