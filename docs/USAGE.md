# Usage (prototype)

From a checkout with stable Rust:

    cargo run -p stealth-cli -- photo.jpg --target-size 200KB
    cargo run -p stealth-cli -- ./images --target-size 100KiB --jobs 2 --allow-resize --json
    cargo run -p stealth-cli -- photo.png --format webp --target-size 250KB
    cargo run -p stealth-cli -- transparent.png --target-size 200KB --flatten-alpha

Output defaults to compressed/<stem>.stealth.<extension>. Existing files are never overwritten (the run reports `output already exists`). Directory input is non-recursive and skips symlinks; a symlink named explicitly on the command line is followed. Output files get the normal umask-based permissions. Non-UTF-8 file names are processed (reports show a lossy form), and output-name collisions, compared case-insensitively, abort the run before anything is written. The format is JPEG by default. Decimal KB means 1000 bytes; binary KiB means 1024 bytes. Downscaling is opt-in. JPEG transparency flattening is opt-in. Output PNG/WebP use lossless encoders by default (WebP converts to 8-bit). Opt in to lossy indexed PNG with `--format png --palette-colors 128` (2–256 colors), or experimental VP8 with `--format webp --lossy-webp`. The latter limits encoding frames to 4 million pixels; `--allow-resize` is required to reduce larger images. Both retain the strict byte ceiling and explicit failure contract.

Exit codes: 0 all succeeded; 1 at least one input failed; 2 argument or batch setup failure (including invalid option values, a missing input, no images found, or an output-name collision). JSON mode reports one JSON object per processed input, in sorted input order. Setup errors go to stderr. Failed inputs do not create a new final output; successful inputs from the same batch remain.

The target is a ceiling, not a requested exact size or guarantee of reduction compared with the source. Quality is an encoder setting, not a perceptual quality score.

See [VALIDATION.md](VALIDATION.md) and [CLAIMS.md](CLAIMS.md) for what was tested and the limits.
