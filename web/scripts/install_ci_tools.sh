#!/usr/bin/env bash
# Install exact release-tool versions from checksum-pinned upstream assets.
set -euo pipefail

[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || {
  echo "This installer is for the x86-64 Linux release runners only." >&2
  exit 2
}
case "${1:-}" in
  browser|evidence) ;;
  *) echo "Usage: $0 browser|evidence" >&2; exit 2 ;;
esac
bin="${CARGO_HOME:-$HOME/.cargo}/bin"
mkdir -p "$bin"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

install_tool() {
  local name=$1 url=$2 sha=$3 archive member
  archive="$work/$name.archive"
  curl -fsSL --retry 3 --max-time 120 "$url" -o "$archive"
  printf '%s  %s\n' "$sha" "$archive" | sha256sum -c
  member=$(tar -tf "$archive" | awk -F/ -v name="$name" '$NF == name && !seen++ { print }')
  [[ -n "$member" ]]
  tar -xOf "$archive" "$member" > "$work/$name"
  install -m 0755 "$work/$name" "$bin/$name"
}

install_tool wasm-bindgen \
  https://github.com/wasm-bindgen/wasm-bindgen/releases/download/0.2.127/wasm-bindgen-0.2.127-x86_64-unknown-linux-musl.tar.gz \
  61d4a7dc85acfa0d2354ccc0b8361928c7e52a746d17f28ebaa795ed3dc1614a

if [[ "$1" == evidence ]]; then
  install_tool cargo-audit \
    https://github.com/rustsec/rustsec/releases/download/cargo-audit/v0.22.2/cargo-audit-x86_64-unknown-linux-musl-v0.22.2.tgz \
    7fb9497f8594b389e5fce5ef9b92db08432996895b2e0c5a0167a69ed445c428
  install_tool cargo-cyclonedx \
    https://github.com/CycloneDX/cyclonedx-rust-cargo/releases/download/cargo-cyclonedx-0.5.9/cargo-cyclonedx-x86_64-unknown-linux-musl.tar.xz \
    9bd3e599314f50810c9d98b8b68a617ff9d3cc20873968d90b29d121f6b226ff
fi
