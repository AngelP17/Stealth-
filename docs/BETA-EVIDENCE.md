# Beta candidate evidence

Crate sources and the measured `stealth` binary are commit `9abb2bae855a93af6f15aebc4eee6b52d133006b` (`stealth-cli 0.2.0-beta.1`, binary SHA-256 `2a603fc5a27e628d69dd0ba952ac9f06662860f5dc3537cf196df13c061d6c00`). Raw rows live under [benchmarks/evidence](../benchmarks/evidence). This commit records those rows and does not retune codecs. Confirm the crate tree with:

```sh
git diff 9abb2bae855a93af6f15aebc4eee6b52d133006b HEAD -- crates web/wasm Cargo.toml Cargo.lock
```

The release workflow on the pull-request head rebuilds Linux x64, macOS ARM64, and Windows x64, checksums each archive, and runs the packaged binary again on that platform's runner. Those CI archives are the publishable bytes. A local Linux dry-run is not a substitute for them, and this change does not create a tag or a GitHub release.

## Gates run on this crate tree

| Gate | Result | Record |
| --- | --- | --- |
| Native CLI contract (`python3 scripts/beta_proof.py`) | pass | [native-proof.json](../benchmarks/evidence/gates/native-proof.json) |
| WASM adapter parity (`node scripts/beta_wasm_parity.cjs`) | pass, including experimental lossy WebP on the small synthetic fixtures | [wasm-parity.json](../benchmarks/evidence/gates/wasm-parity.json) |
| Linux release zip, checksum, then a second process that only verifies the zip and runs it | pass | [linux-pack.json](../benchmarks/evidence/gates/linux-pack.json), [linux-verify.json](../benchmarks/evidence/gates/linux-verify.json) |
| libFuzzer `exhaust` and `compress` | exit 0 | [local-fuzz.json](../benchmarks/evidence/gates/local-fuzz.json) |
| macOS ARM64 and Windows x64 packaged binaries | not run on this machine | release workflow `verify` job on the pull-request head |
| Physical Android Chrome | pending | no device log |
| Physical iOS Safari | pending | no device log |

The local Linux archive SHA-256 was `c0786ff3e1215b2efa7c7cd58b51fca09f3c221a78201224d6195ec40b6c2c99`. Rebuilds are not byte-identical; use the checksum file from the release-dry-run artifact of the candidate workflow run.

## Peak process memory

[peak-rss.json](../benchmarks/evidence/peak-rss.json) is GNU time `%M` (kernel max resident set, KiB) for one fresh release process per case on this 4-vCPU Linux host. It is not an allocator profile or a hard cap.

| Case | Input bytes | Peak RSS |
| --- | ---: | ---: |
| 64×48 PNG, lossless PNG | 3,517 | 4,032 KiB |
| 640×480 PNG to JPEG, 150,000-byte ceiling | 131,942 | 5,300 KiB |
| 1600×1200 PNG to JPEG, 400,000-byte ceiling | 1,057,246 | 12,304 KiB |
| 2048×1536 PNG, lossless PNG | 1,406,386 | 16,736 KiB |
| PNG header claiming 100000×100000, rejected, no output | 69 | 3,524 KiB |

The hostile header's claimed bitmap would be tens of gigabytes. The process RSS stayed near the small-image baseline, and the 2.4 ms rejection did not publish a file. A Linux CLI test checks the same distinction on the debug binary.

## Codec size and SSIM

[codec-compare](../benchmarks/evidence/codec-compare) compares one release binary with oxipng 9.1.5, pngquant 2.18.0, mozjpeg 4.1.5, and cwebp 1.3.2 on four scikit-image images (astronaut, chelsea, coffee, rocket), three measured trials. The checked-in CSV and summary are **historical v1 evidence** for bytes, decoded quality and reachability. Do not compare v1 budgeted latency or RSS across tools: Stealth was measured for its whole budget search, while MozJPEG and cwebp were measured only for one encode after untimed candidate selection.

The v2 CI artifact measures each whole serial budget search from a fresh state, with one additional unrecorded warm-up per tool, input and budget. MozJPEG and cwebp stop at the first in-budget output in their documented candidate order, or exhaust the grid on failure. Stealth runs its normal search in one CLI process. Elapsed time is wall-clock milliseconds, including encoder process startup and output writes, but excluding corpus preparation and decoded quality analysis. RSS is the highest GNU time KiB value among individual encoder processes, not the memory footprint of the full harness. Attempt counts are encoder subprocess counts, not Stealth-internal iterations. MozJPEG consumes a prepared PPM; the others use the corresponding PNG. These are process-and-search timings on the recorded host and settings, not pure encoder-core timings or a general ranking. SSIM and PSNR are decoded RGB. Default lossless PNG and WebP rows required exact pixels and held that on all four images. OxiPNG and `cwebp -lossless -z 6` produced smaller lossless files than Stealth's default encoders on every image. pngquant at 128 colors was smaller and higher-SSIM than `--palette-colors 128` on every image. Those are observations about this corpus and these settings, not a ranking.

JPEG and lossy WebP use the same byte ceilings (20,000, 50,000, 100,000). Stealth's search missed some ceilings that mozjpeg or cwebp met, including astronaut and coffee JPEG at 20,000 bytes. Where both met a ceiling, SSIM differed in both directions; see `summary.json`.

Experimental lossy WebP is not a quality result on this corpus:

- Astronaut at 20,000 bytes published a file `dwebp` rejected (`NOT_ENOUGH_DATA`) on all three trials. The row status is `undecodable`.
- Chelsea at 50,000 and 100,000 bytes decoded with median SSIM about 0.159. Coffee at 100,000 bytes decoded with median SSIM about 0.042. cwebp on those same ceilings stayed above 0.92.

Do not describe experimental lossy WebP as perceptually comparable to cwebp.

## Still pending

Physical Android Chrome and physical iOS Safari are pending. A desktop browser engine and a mobile viewport are not those devices. No device model, OS build, or on-device capture is claimed here. Assistive-technology checks are also still open.
