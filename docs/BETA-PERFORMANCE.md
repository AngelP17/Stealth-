# Beta native benchmark

Build a release binary from a checked-out commit and run the benchmark offline. Python 3.10 or newer and Pillow are required. Record the tool versions for comparisons; the harness records the Pillow version, OS, logical CPU count, and actual binary SHA-256.

```sh
cargo build --release --locked -p stealth-cli
python benchmarks/beta_native.py --binary target/release/stealth \
  --revision "$(git rev-parse HEAD)" --output artifacts/beta-native.json
```

Use the executable produced by your build (the existing executable may instead be named `stealth-cli` on some build paths; append `.exe` on Windows). On PowerShell, use `(git rev-parse HEAD)` for the revision. The revision argument must describe the binary under test, not merely the checkout containing the script. Use a new output filename for each run; existing results are never overwritten. Run `--include-large` separately to add a synthetic 4096×3072 JPEG stress case, optionally with a larger bounded per-trial `--timeout`. Default runs use 10 measured trials with one warm-up per case; 20–30 trials per case are preferable for a coarse p95.

## What the harness measures

- Fresh native CLI process per invocation. Wall time includes startup, input/output, and file publication; fixture generation and separate Pillow verification are outside the measured interval.
- p50 median and nearest-rank p95 of valid success or expected-unreachable samples. Raw samples include timings, sizes, output/fixture hashes, report fields, and failure verdicts. Compare the same fixture hashes, binary revision, operating environment, budgets and CLI flags.
- Peak RSS per invocation when GNU time is available at `/usr/bin/time` on Linux; otherwise recorded as null. It is not an allocator profile or hard memory limit.
- Synthetic original RGB/RGBA fixtures only, generated inside a temporary directory; no third-party images. JPEG, PNG and WebP cases check output byte ceiling, decoding and report consistency. Default lossless modes also require decoded pixel equality. An impossible JPEG target must fail explicitly without publishing a file.
- Nonzero exit on any violated case, unexpected codec error or timeout. Compare latency only for matched, passing configurations. Do not use synthetic inputs as evidence of perceptual quality on photos.

## Validation scope

The default protocol was exercised against the historical Linux CI v0.1.0 binary from [release dry run 46939550761](https://github.com/AngelP17/Stealth-/actions/runs/46939550761). That verifies the harness can run real CLI invocations and detect the expected budget, decoding, report, and failure contracts. Those smoke trials are not a new beta performance baseline. The current beta binary, GNU-time RSS path, competitor comparisons, and hardware/device performance are not reported here.
