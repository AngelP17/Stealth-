#!/bin/sh
# Run the experimental dual-signature proof inside the pinned container.
# This is not a production signing environment. See docs/PQC-EXPERIMENT.md.
set -eu
cd "$(dirname "$0")/.."
lock=scripts/pqc-environment.lock
image=$(awk -F= '$1 == "image" { print substr($0, index($0, "=") + 1); exit }' "$lock")
test -n "$image"
docker run --rm -v "$PWD/scripts:/proof:ro" "$image" sh /proof/pqc_inside.sh
