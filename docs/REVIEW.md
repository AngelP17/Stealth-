# Review notes

Status of the items from the original static review. Measured evidence is in [VALIDATION.md](VALIDATION.md).

## Resolved

- rustfmt: applied. The format job passes locally.
- `probe` had eight arguments and tripped Clippy `too_many_arguments`: counters moved into a `Stats` struct.
- Deterministic JPEG test used an infeasible target: replaced with a validated feasible target; the invariant was not weakened.
- `cargo test --all-targets` ran the custom benchmark in debug mode (about 60 s): CI now uses `cargo test --workspace`.
- CLI integration tests added for existing destination, name collisions, failure exit codes, mixed batches, non-UTF-8 paths, symlinks, umask, transparency and resize opt-in.
- Real fixtures for EXIF rotation, 16-bit PNG, APNG, animated WebP, hostile headers and truncation are generated in code; no user photos are committed.
- `Cargo.lock` committed; `--locked` added to CI and release commands.
- 16-bit alpha handling inspected: the transparency check no longer allocates a converted copy.

## Still open

- Decoder allocation behavior: dimension and size caps are enforced before decoding, and peak RSS stayed under about 350 MiB on 16 MP inputs, but limits are not a sandbox. Isolate or harden further if untrusted input becomes a product requirement.
- Color profiles: ICC data is neither read nor written.
- The search optimizes sampled encoder quality per stage, not perceptual similarity or a global optimum. Full chroma takes priority over a higher numeric quality with subsampling, by design. If the floor fails and no coarse sample fits, a narrow feasible island can be missed.
- CI results on Linux, macOS and Windows; real `cargo-fuzz` run; photo-corpus benchmark and comparison against other encoders; action SHA pinning; MSRV.
