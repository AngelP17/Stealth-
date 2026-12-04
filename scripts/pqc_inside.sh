#!/bin/sh
# Runs inside the pinned Debian image. Invoked by scripts/run_pqc_proof.sh.
set -eu
lock=/proof/pqc-environment.lock
get() {
  awk -F= -v key="$1" '$1 == key { print substr($0, index($0, "=") + 1); exit }' "$lock"
}
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends \
  "openssl=$(get openssl)" \
  "libssl3t64=$(get libssl3t64)" \
  "python3=$(get python3)" \
  "python3-minimal=$(get python3_minimal)" \
  "python3.13=$(get python3_13)" >/dev/null
test "$(openssl version)" = "$(get openssl_version)"
test "$(python3 --version)" = "$(get python_version)"
python3 /proof/pqc_release_proof.py
python3 /proof/pqc_release_proof.py --artifact /proof/pqc_release_proof.py
rc=0
python3 /proof/pqc_release_proof.py --artifact /nonexistent-file || rc=$?
test "$rc" -eq 1
