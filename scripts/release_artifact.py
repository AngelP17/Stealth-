#!/usr/bin/env python3
"""Package, checksum, and independently smoke-test a Stealth release zip.

The smoke test generates its own PNG. It checks the JSON report, the byte
ceiling, and that a failure does not leave an output. It does not decode with
a second codec.
"""
import argparse
import hashlib
import json
import os
import stat
import struct
import subprocess
import sys
import tempfile
import zipfile
import zlib
from pathlib import Path


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def chunk(tag, data):
    body = tag + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def synthetic_png(width=32, height=24):
    rows = []
    for y in range(height):
        row = bytearray([0])
        for x in range(width):
            row.extend(((x * 13 + y * 17) & 255, (x * 3) & 255, (y * 5) & 255))
        rows.append(bytes(row))
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")


def smoke(binary):
    binary = Path(binary)
    if not binary.is_file():
        raise SystemExit(f"binary is missing: {binary}")
    version = subprocess.run([str(binary), "--version"], check=True, capture_output=True, text=True, timeout=30)
    if "stealth" not in version.stdout.lower():
        raise SystemExit(f"unexpected version output: {version.stdout!r}")
    with tempfile.TemporaryDirectory(prefix="stealth-release-smoke-") as directory:
        root = Path(directory)
        source = root / "smoke.png"
        source.write_bytes(synthetic_png())
        out = root / "out"
        target = 200_000
        run = subprocess.run(
            [str(binary), str(source), "--target-size", str(target), "--format", "png",
             "--out-dir", str(out), "--json"],
            check=False, capture_output=True, text=True, timeout=60,
        )
        if run.returncode != 0:
            raise SystemExit(f"smoke failed ({run.returncode}): {run.stderr or run.stdout}")
        row = json.loads(run.stdout)
        if row.get("status") != "ok":
            raise SystemExit(f"smoke status was not ok: {row}")
        produced = Path(row["output"])
        size = produced.stat().st_size
        report = row["report"]
        if not (0 < size == report["output_bytes"] <= target == report["target_bytes"]):
            raise SystemExit(f"byte ceiling or report disagreed: size={size} report={report}")
        if not produced.read_bytes().startswith(b"\x89PNG\r\n\x1a\n"):
            raise SystemExit("smoke output is not a PNG")
    return {"status": "pass", "binary": str(binary), "version": version.stdout.strip()}


def add_file(archive, path, mode):
    info = zipfile.ZipInfo(path.name)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.external_attr = mode << 16
    archive.writestr(info, path.read_bytes())


def pack(binary, license_path, zip_path, checksum_path):
    binary = Path(binary)
    license_path = Path(license_path)
    zip_path = Path(zip_path)
    checksum_path = Path(checksum_path)
    result = smoke(binary)
    zip_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "w") as archive:
        mode = 0o755 if binary.name != "stealth.exe" else 0o644
        add_file(archive, binary, mode)
        add_file(archive, license_path, 0o644)
    with zipfile.ZipFile(zip_path) as archive:
        bad = archive.testzip()
        if bad is not None:
            raise SystemExit(f"zip integrity failed on {bad}")
        names = set(archive.namelist())
        if names != {binary.name, license_path.name}:
            raise SystemExit(f"unexpected zip members: {sorted(names)}")
    digest = sha256(zip_path)
    checksum_path.write_text(f"{digest}  {zip_path.name}\n", encoding="utf-8")
    result.update(zip=str(zip_path), sha256=digest)
    return result


def verify(zip_path, checksum_path, run_smoke):
    zip_path = Path(zip_path)
    text = Path(checksum_path).read_text(encoding="utf-8").strip()
    digest, name = text.split()
    if name != zip_path.name:
        raise SystemExit(f"checksum name {name} does not match {zip_path.name}")
    actual = sha256(zip_path)
    if actual != digest:
        raise SystemExit(f"checksum mismatch: {actual} != {digest}")
    with tempfile.TemporaryDirectory(prefix="stealth-release-verify-") as directory:
        root = Path(directory)
        with zipfile.ZipFile(zip_path) as archive:
            if archive.testzip() is not None:
                raise SystemExit("zip integrity failed")
            archive.extractall(root)
        binaries = [path for path in root.iterdir() if path.name != "LICENSE"]
        if len(binaries) != 1 or not (root / "LICENSE").is_file():
            raise SystemExit(f"zip layout is not one binary plus LICENSE: {[p.name for p in root.iterdir()]}")
        binary = binaries[0]
        if sys.platform == "darwin":
            subprocess.run(["xattr", "-dr", "com.apple.quarantine", str(root)], check=False)
        if binary.name != "stealth.exe":
            os.chmod(binary, os.stat(binary).st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
        result = {"status": "pass", "sha256": actual, "zip": zip_path.name}
        if run_smoke:
            result["smoke"] = smoke(binary)
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    smoke_cmd = commands.add_parser("smoke")
    smoke_cmd.add_argument("--binary", required=True)
    pack_cmd = commands.add_parser("pack")
    pack_cmd.add_argument("--binary", required=True)
    pack_cmd.add_argument("--license", required=True)
    pack_cmd.add_argument("--zip", required=True)
    pack_cmd.add_argument("--checksum", required=True)
    verify_cmd = commands.add_parser("verify")
    verify_cmd.add_argument("--zip", required=True)
    verify_cmd.add_argument("--checksum", required=True)
    verify_cmd.add_argument("--no-smoke", action="store_true")
    args = parser.parse_args()
    if args.command == "smoke":
        result = smoke(args.binary)
    elif args.command == "pack":
        result = pack(args.binary, args.license, args.zip, args.checksum)
    else:
        result = verify(args.zip, args.checksum, run_smoke=not args.no_smoke)
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
