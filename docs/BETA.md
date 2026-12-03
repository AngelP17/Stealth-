# Stealth beta readiness

The beta is a pre-release for authorized collaborators. Do not change repository visibility or distribute a private build outside the authorized group. The existing native v0.1.0 release remains historical.

## Gates

1. Build and test the exact candidate revision on Linux x64, macOS ARM64, and Windows x64. Record archived binaries, SHA256SUMS, and workflow evidence.
2. Build the locked WASM adapter. Run the Chromium, Firefox, and WebKit desktop/mobile viewport jobs on the same revision, including real downloads, mixed-batch reporting, and failure cases.
3. Verify the strict byte ceiling, actual decoding, report consistency, and explicit unreachable failures. Any new lossy codec mode must be opt-in and must preserve lossless defaults. Do not claim new codec support or performance changes until its exact revision has evidence.
4. Publish only the beta assets that correspond to the verified revision. A private beta does not imply a public license, public deployment, signed binaries, or a stable release.
5. Keep physical-device testing open as a beta limitation. A simulated mobile viewport does not count as passing on Android Chrome or iOS Safari.

## Physical device contributions

Test on your actual phone or tablet, using the exact beta preview or the matching CI preview artifact hosted over HTTP(S). Use only fixtures you are allowed to share. Start with small synthetic JPEG, PNG, and WebP files.

- Compress and download one output. Open the downloaded file and compare its actual byte count with the requested cap and the report.
- Export a small mixed batch containing both successful and deliberately unsupported/corrupt input. Open the ZIP and verify its report accounts for completed and failed inputs.
- Cancel while work is in progress; verify controls recover and the next small compression succeeds. Try a larger permitted fixture only after the basic checks pass. Report any tab reload, download failure, freeze, or slow recovery without attempting to crash a device.
- Record the device model, OS and browser versions, candidate commit or artifact link, fixture dimensions and byte size, exact steps, and observed result. Do not attach private images or personal information.

## Before a public launch

Choose a license with the owner, check dependency and fixture terms, audit history for private material, generate a current software bill of materials and signed provenance where supported, and review hosting/distribution access. Keep any performance claims tied to reproducible data, hardware and codec settings.

## Single CI run for the first beta

Use the **Release binaries** workflow already available on the default branch. Select `release/stealth-v0.2.0-beta.1`, paste the full reviewed candidate SHA as `candidate_sha`, and select `publish_beta` only when ready to publish. Without that explicit publish input, the manual run will not create a release. The workflow validates native archives, compiles the web preview once and runs the three browser engines against that same build. It publishes those archives and checksums from the same run only when every beta gate passes. It does not need a subsequent tag build of the candidate.

Do local checks first. Avoid repeating full CI matrices for unrelated edits, and do not run a hosted candidate build if the remaining included budget cannot cover it. Keep the account spending cap in place.
