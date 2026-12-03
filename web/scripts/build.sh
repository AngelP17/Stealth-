#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --manifest-path wasm/Cargo.toml --release --target wasm32-unknown-unknown --target-dir wasm/target
wasm-bindgen wasm/target/wasm32-unknown-unknown/release/stealth_web.wasm --target web --out-dir public/pkg --out-name stealth_web
mkdir -p dist
cp public/index.html public/style.css public/app.js public/worker.js public/favicon.svg public/zip.mjs public/offline.mjs public/site.webmanifest dist/
mkdir -p dist/pkg
cp public/pkg/stealth_web.js public/pkg/stealth_web_bg.wasm dist/pkg/
python3 scripts/build_offline.py public/offline-worker.js dist
