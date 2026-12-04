# Stealth beta readiness

The beta is an experimental pre-release. Repository visibility and public distribution are separate owner decisions; see [public readiness](PUBLIC-READINESS.md). The existing native v0.1.0 release remains historical.

## Gates

1. Build and test the exact candidate revision on Linux x64, macOS ARM64, and Windows x64. Record archived binaries, SHA256SUMS, and workflow evidence.
2. Build the locked WASM adapter. Run the Chromium, Firefox, and WebKit desktop/mobile viewport jobs on the same revision, including real downloads, mixed-batch reporting, and failure cases.
3. Verify the strict byte ceiling, actual decoding, report consistency, and explicit unreachable failures. Any new lossy codec mode must be opt-in and must preserve lossless defaults. Do not claim new codec support or performance changes until its exact revision has evidence.
4. Publish only the beta assets that correspond to the verified revision. A beta does not imply public deployment, signed binaries, or a stable release.
5. Keep physical-device testing open as a beta limitation. A simulated mobile viewport does not count as passing on Android Chrome or iOS Safari. Both remain pending until a real device log exists. Measured peak RSS, codec comparisons, and the Linux gate record are in [BETA-EVIDENCE.md](BETA-EVIDENCE.md).

**Publication blocker:** the archived comparison contains a successful experimental lossy WebP command whose output an independent decoder rejected. Keep publication on hold until this mode rejects undecodable output with a clear failure and emits no file, or explicitly exclude it from the distributed candidate and its support claims. Passing CI for the normal modes alone does not resolve this blocker.

## Physical device contributions

Test on your actual phone or tablet, using the exact beta preview or the matching CI preview artifact hosted over HTTP(S). Use only fixtures you are allowed to share. Start with small synthetic JPEG, PNG, and WebP files.

- Compress and download one output. Open the downloaded file and compare its actual byte count with the requested cap and the report.
- Export a small mixed batch containing both successful and deliberately unsupported/corrupt input. Open the ZIP and verify its report accounts for completed and failed inputs.
- Cancel while work is in progress; verify controls recover and the next small compression succeeds. Try a larger permitted fixture only after the basic checks pass. Report any tab reload, download failure, freeze, or slow recovery without attempting to crash a device.
- Record the device model, OS and browser versions, candidate commit or artifact link, fixture dimensions and byte size, exact steps, and observed result. Do not attach private images or personal information.

## Before a public launch

Complete the owner-approved [public readiness checklist](PUBLIC-READINESS.md), check dependency and fixture terms, generate a current software bill of materials and signed provenance where supported, and review hosting/distribution access. Keep any performance claims tied to reproducible data, hardware and codec settings.
