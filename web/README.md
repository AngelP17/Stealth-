# Stealth Web (Phase 2 preview)

An offline-capable processing model (not an installed offline PWA): the host serves static HTML, CSS, JS and WASM. The browser performs all image processing in a dedicated worker. There is no image upload endpoint, analytics, tracking, account, backend, or external runtime asset. Initial page loading still requires the host.

## Build and run

    rustup target add wasm32-unknown-unknown
    cargo install wasm-bindgen-cli --version 0.2.127 --locked
    bash web/scripts/build.sh
    python -m http.server 8000 --directory web/dist

Open http://localhost:8000. Serve over HTTP(S), not file://. The wasm-bindgen CLI and crate versions must match. The independent browser workspace avoids changing the native CLI lockfile; its own lockfile should be generated and committed after the first successful build. No generated binaries are committed. CI builds the preview artifact.

## Features
- JPEG, PNG, WebP static images; batch file selection and drag/drop.
- Exact target-size ceiling from the Rust core, with explicit unreachable errors.
- JPEG quality floor, opt-in downscaling and alpha flattening.
- Sequential background-worker processing, per-file progress, cancellation, timeout and individual error reports.
- Output previews, actual byte sizes, dimensions and downloads.
- Local batch ZIP export of successful outputs with a versioned JSON report (including failures). ZIP uses STORE, UTF-8 filenames, CRC32 and a bounded archive size. The target applies to each image, not the archive. Preparing an archive can consume additional browser memory; clearing results invalidates pending archive generation. Browser and independent ZIP checks verify the generated archive.
- Input caps: 32 MiB per file, 20 files, 128 MiB aggregate input and aggregate output budget. Device memory is not hard-capped. Worker termination releases its WASM heap, subject to browser GC.
- Content Security Policy blocks third-party scripts and cross-origin network calls from the document. Same-origin static asset fetches are required. The implementation contains no upload requests; deployment host and response headers remain part of the trust boundary.

## Acceptance and remaining work

WASM compilation and Chromium smoke tests passed in run [46975326129](https://github.com/AngelP17/Stealth-/actions/runs/46975326129). Firefox timed out after clicking a WebP download while waiting for a navigation; WebKit was not reached. The follow-up tests await actual downloads via pointer interaction and exercise both desktop and mobile viewports. Cross-browser validation is not complete until the new run passes. Tests exercise real compression, download size, mixed valid/corrupt input, alpha policy, output formats, unreachable target, early cancellation and no external network requests. Manual testing is still required for Android and iOS browsers, cancellation during an active encode, resource pressure, screen readers and large images. WASM may use more memory than native, and browser support for WebAssembly CSP varies. Existing engine limitations still apply.

No hosting, public repository, licensing change, analytics, monetization, PWA cache, lossy WebP, PNG palette quantization, or mobile native wrapper is included. Next steps: verify and commit the browser lockfile; test actual device performance; then consider those extensions separately. Keep v0.1.0 native release untouched.

### Evidence

The `browser-evidence` artifact contains actual full-page captures of the running application, a commit-linked JSON result report and diagnostic traces for failed cases. Fixtures are synthetic; screenshots are not mockups. See [Actions](https://github.com/AngelP17/Stealth-/actions/workflows/web.yml). A mobile viewport is not a physical-device test.

### Batch export browser verification

[Run 46989592520](https://github.com/AngelP17/Stealth-/actions/runs/46989592520) passed Chromium and WebKit at both mobile and desktop viewports, including ZIP extraction, report validation and no external network traffic. Firefox still timed out during a download. The follow-up uses separate binary download URLs and runs each browser independently. This is a compatibility candidate; do not claim Firefox passes before the new test succeeds.
