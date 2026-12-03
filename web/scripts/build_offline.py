"""Generate a versioned app-shell worker from the exact shipped asset bytes."""
import hashlib
import json
import sys
from pathlib import Path

ASSETS = (
    "index.html", "style.css", "app.js", "worker.js", "favicon.svg", "zip.mjs",
    "offline.mjs", "site.webmanifest", "pkg/stealth_web.js", "pkg/stealth_web_bg.wasm",
)
MARKER = '"__STEALTH_OFFLINE_MANIFEST__"'


def main() -> None:
    template_path, directory = map(Path, sys.argv[1:])
    template = template_path.read_text(encoding="utf-8")
    if template.count(MARKER) != 1:
        raise SystemExit("Offline worker template must contain exactly one manifest marker")
    files = {path: hashlib.sha256((directory / path).read_bytes()).hexdigest() for path in ASSETS}
    version = hashlib.sha256((template + json.dumps(files, sort_keys=True)).encode()).hexdigest()
    manifest = json.dumps({"version": version, "assets": files}, sort_keys=True)
    (directory / "offline-worker.js").write_text(template.replace(MARKER, manifest), encoding="utf-8")


if __name__ == "__main__":
    main()
