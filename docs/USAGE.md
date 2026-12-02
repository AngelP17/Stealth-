# Usage (prototype)

From a checkout with stable Rust:

    cargo run -p stealth-cli -- photo.jpg --target-size 200KB
    cargo run -p stealth-cli -- ./images --target-size 100KiB --jobs 2 --allow-resize --json
    cargo run -p stealth-cli -- photo.png --format webp --target-size 250KB
    cargo run -p stealth-cli -- transparent.png --target-size 200KB --flatten-alpha

Output defaults to compressed/<stem>.stealth.<extension>. Existing files are not overwritten. Directory input is non-recursive. The format is JPEG by default. Decimal KB means 1000 bytes; binary KiB means 1024 bytes. Downscaling is opt-in. JPEG transparency flattening is opt-in. Output PNG/WebP use lossless encoders (WebP converts to 8-bit).

Exit codes: 0 all succeeded; 1 at least one input failed; 2 argument or batch setup failure. JSON mode reports one JSON object per processed input, in sorted input order. Setup errors go to stderr. Failed inputs do not create a new final output; successful inputs from the same batch remain.

The target is a ceiling, not a requested exact size or guarantee of reduction compared with the source. Quality is an encoder setting, not a perceptual quality score.

See HANDOFF.md for validation steps and limitations.
