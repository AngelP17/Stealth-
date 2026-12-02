# Static review notes

These are known items to resolve during the first local Rust build, not claimed test failures.

- Run rustfmt before expecting the formatting job to pass. The search helper `probe` has eight arguments and may trigger Clippy's `too_many_arguments`; consider a `SearchState` struct to hold attempts, closest and best. Review other Clippy findings.
- The deterministic JPEG test uses a small fixed target; if that is infeasible with the fixture/quality floor, choose a validated feasible target rather than weakening the target invariant.
- `cargo test --workspace --all-targets` may execute the custom benchmark in debug mode; use `cargo test --workspace` for ordinary tests and `cargo bench` separately if CI is too slow.
- Review image decoder allocation behavior, 16-bit alpha conversion and color profile handling. Limits are not a sandbox. Keep resize opt-in.
- Add CLI integration tests for existing destination, same-name collisions, failure exit codes, mixed batches, and non-UTF-8 paths. Validate real image fixtures and EXIF rotation. No user photos are committed.
- Search optimizes sampled quality per stage, not perceptual similarity or global optimum. Full chroma takes priority over subsampled higher numeric quality by design. If the floor fails and no coarse sample fits, a narrow feasible island may be missed; document or improve after benchmarks.
- Generate and commit Cargo.lock, then add --locked to CI and release commands. Confirm workflow permission and Actions results before tagging.
