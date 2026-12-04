# Stealth beta evidence

Run the native CLI proof with stable Rust/Cargo and Python 3:

```sh
python3 scripts/beta_proof.py
```

Use `py -3 scripts/beta_proof.py` on Windows. The proof uses the locked
workspace and generates its own small fixtures. Cargo output goes to stderr;
stdout is one versioned JSON verdict. Exit 0 means both suites passed. Exit 1
means at least one suite failed or could not run. The first Cargo run may need
network access to download the locked dependencies.

| Claim | Executable evidence | Boundary |
| --- | --- | --- |
| Native success respects the exact byte ceiling | [Beta CLI proof](../crates/stealth-cli/tests/beta_proof.rs) checks file length against the budget, including an exact-size success and a one-byte-smaller failure. | Not a promise that every requested target is feasible. |
| Output decodes and matches the native JSON report | The beta proof identifies and decodes JPEG, PNG, and WebP, then compares byte counts and dimensions with the report. | Small generated fixtures; not an independent codec conformance suite. |
| Default lossless paths preserve decoded pixels | The beta proof compares RGB samples for PNG/WebP and RGBA samples for PNG. | Does not establish 16-bit WebP fidelity, ICC color management or metadata preservation. |
| Bad input and unreachable targets do not publish output | The beta proof checks truncated PNG, refused JPEG alpha loss and the impossible PNG target. [CLI integration tests](../crates/stealth-cli/tests/cli.rs) check no-clobber, mixed batches and invalid options. | No universal malformed-file guarantee. |
| JPEG EXIF orientation is applied before the output is encoded | The beta proof injects a clockwise orientation into a rectangular JPEG and checks the resulting PNG dimensions and pixel placement. | One EXIF orientation fixture; does not assert metadata retention. |
| The CLI can publish from a nested Unicode path longer than 260 units | Windows runs a dedicated long-path fixture through the real CLI and reads the actual path returned by its JSON report. | Does not establish behavior for reserved device names or all Windows filesystems. |
| The browser can compress locally and download results | [Browser workspace](../web/README.md) documents the separately tested WASM app. | Browser CI is not physical Android/iOS testing. |
| Native and WASM adapters agree on the checked contract | [beta_wasm_parity.cjs](../scripts/beta_wasm_parity.cjs) builds both locked workspaces and checks the cases listed below. | Not byte-identical codec output, and not a browser-worker or physical-device test. |
| Peak process RSS is measured separately from the input byte cap | [measure_peak_rss.py](../scripts/measure_peak_rss.py) records GNU time VmHWM for the release CLI. [peak_rss.rs](../crates/stealth-cli/tests/peak_rss.rs) checks a small image and a hostile header on Linux. | One host and the fixtures in [BETA-EVIDENCE.md](BETA-EVIDENCE.md). Not a sandbox or a universal RSS limit. |
| Hostile dimension claims are rejected without expanding them | [resource_exhaustion.rs](../crates/stealth-core/tests/resource_exhaustion.rs) and the `exhaust` fuzz target. | Not a proof about every malformed file. |
| Size and SSIM were compared with oxipng, pngquant, mozjpeg, and cwebp | Raw rows in [codec-compare](../benchmarks/evidence/codec-compare). | Four scikit-image images and the settings in that metadata. Not a general quality ranking. Experimental lossy WebP produced undecodable and very low-SSIM outputs on this corpus. |
| Physical Android Chrome | Pending. No device record. | A mobile viewport is not this device. |
| Physical iOS Safari | Pending. No device record. | A mobile viewport is not this device. |

[Performance evidence](PERFORMANCE.md) describes historical results and their
limits. Current peak-RSS and codec rows are in [BETA-EVIDENCE.md](BETA-EVIDENCE.md).
Windows reserved device names are not covered by this matrix.

## Native/WASM contract parity

With Node.js, the `wasm32-unknown-unknown` Rust target and the matching
`wasm-bindgen` CLI installed (see the [web build guide](../web/README.md)):

```sh
node scripts/beta_wasm_parity.cjs
```

This builds both locked workspaces and runs the shipped CLI and compiled
WASM adapter over the same generated inputs. It checks JPEG, default PNG/WebP, indexed PNG and experimental lossy WebP success, transparent JPEG refusal, and unreachable default/indexed PNG and lossy WebP failures. Each
response is checked against the same size ceiling, dimensions, format and
report invariants. It does not require byte-identical codec output, exercise
browser workers/downloads, or replace physical-device testing. Build and
test failures exit nonzero and emit a versioned stdout JSON verdict.
