# Stealth engineering roadmap

Phases 1 and 2 delivered the strict-byte-budget Rust engine and local WASM preview. The first beta is an integration checkpoint, not completion of phases 3 through 8. Read [the executable claims map](CLAIMS.md) and [beta gates](BETA.md) before marking a deliverable complete. Always attach evidence from the exact revision.

| Phase | Beta work staged | Still open |
| --- | --- | --- |
| 3. Engineering hardening | Executable claims; JSON native proof and WASM parity harness; EXIF, alpha, malformed input and Windows long-path tests; release audit, SBOM and evidence gates | Run exact integrated proof; broaden property/fuzz coverage, metadata fidelity and OS fixture coverage; signed provenance where supported |
| 4. Compression | Opt-in indexed PNG with separate browser control, unchanged lossless defaults; codec regression checks | Independently land lossy WebP; optional dithering; perceptual and adaptive quality/resolution search; AVIF/WASM evaluation; comparative quality evidence |
| 5. Performance | Reproducible synthetic matrix and raw measurements with latency, byte-budget verdicts and RSS where supported | Profile allocations and CPU; fewer copies/re-encodes; resource-aware scheduling and active cancellation; larger licensed corpus; comparable runs against Pillow, MozJPEG, OxiPNG, pngquant, libwebp and Caesium |
| 6. Product | Keyboard and browser viewport tests, screenshots in CI, opt-in offline static shell | Physical Android and iOS, assistive tech, memory pressure, native install validation, PWA installability, WASM size and startup work |
| 7. OSS launch | Scoped contributor issues; private beta release procedure and documentation | Owner's license and visibility decision; dependency/fixture and repository-history audit; public static demo; architecture/API docs; verified stable distro and package registries |
| 8. Adoption | Feedback/reproduction checklist for authorized beta testers | Collect real feedback; public contribution/release workflow; bindings/mobile based on demand; continuing compatibility, security and performance gates |

Do not substitute mobile emulation for physical-device results, synthetic fixtures for workloads we did not test, or measured sample quality for a claim of global optimality. Keep public distribution and licensing separate from the private beta.
