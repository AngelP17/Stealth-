#!/usr/bin/env python3
"""Measure peak RSS of the Stealth CLI process.

GNU time's %M is the kernel max resident set (VmHWM), in kibibytes. That is
process memory, not the input byte cap. Requires Linux and /usr/bin/time.
"""
import argparse
import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
import zlib
from pathlib import Path

from PIL import Image, __version__ as pillow_version


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def synthetic_png(width, height):
    image = Image.new("RGB", (width, height))
    pixels = []
    for y in range(height):
        for x in range(width):
            grain = ((x * 29 + y * 17) ^ ((x // 6) * 31)) & 31
            pixels.append(((x // 4 + grain) & 255, (y // 3 + grain) & 255, ((x + y) // 5 + grain) & 255))
    image.putdata(pixels)
    import io
    stream = io.BytesIO()
    image.save(stream, format="PNG", compress_level=3)
    path_bytes = stream.getvalue()
    return path_bytes


def hostile_png():
    """1×1 PNG with IHDR rewritten to 100000×100000 and a corrected CRC."""
    payload = synthetic_png(1, 1)
    file = bytearray(payload)
    if file[12:16] != b"IHDR":
        raise SystemExit("Pillow PNG layout did not start with IHDR")
    file[16:20] = (100_000).to_bytes(4, "big")
    file[20:24] = (100_000).to_bytes(4, "big")
    crc = zlib.crc32(file[12:29]) & 0xFFFFFFFF
    file[29:33] = crc.to_bytes(4, "big")
    return bytes(file)


def gnu_time(binary, args, work, timeout):
    rss_path = work / "rss.txt"
    started = time.perf_counter()
    run = subprocess.run(
        ["/usr/bin/time", "-f", "%M", "-o", str(rss_path), "--", str(binary), *args],
        cwd=work, check=False, capture_output=True, text=True, timeout=timeout,
        env={**os.environ, "LC_ALL": "C"},
    )
    elapsed_ms = round((time.perf_counter() - started) * 1000, 3)
    text = rss_path.read_text(encoding="utf-8") if rss_path.is_file() else ""
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    if not lines or not lines[-1].isdigit():
        raise SystemExit(f"GNU time did not report RSS: {text!r} stderr={run.stderr!r}")
    return run, int(lines[-1]), elapsed_ms


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    if platform.system() != "Linux" or not Path("/usr/bin/time").is_file():
        parser.error("peak RSS measurement requires Linux GNU time at /usr/bin/time")
    timer = subprocess.run(["/usr/bin/time", "--version"], check=False, capture_output=True, text=True)
    if "GNU" not in timer.stdout + timer.stderr:
        parser.error("/usr/bin/time is not GNU time")
    binary = args.binary.resolve()
    version = subprocess.run([str(binary), "--version"], check=True, capture_output=True, text=True, timeout=30)
    cases = [
        ("png-64x48", 64, 48, "png", 500_000, False),
        ("jpeg-640x480", 640, 480, "jpeg", 150_000, False),
        ("jpeg-1600x1200", 1600, 1200, "jpeg", 400_000, False),
        ("png-2048x1536", 2048, 1536, "png", 8_000_000, False),
    ]
    results = []
    with tempfile.TemporaryDirectory(prefix="stealth-peak-rss-") as directory:
        work = Path(directory)
        for name, width, height, fmt, budget, _resize in cases:
            source = work / f"{name}.png"
            payload = synthetic_png(width, height)
            source.write_bytes(payload)
            out = work / name
            if out.exists():
                shutil.rmtree(out)
            run, rss, elapsed = gnu_time(
                binary,
                [str(source), "--target-size", str(budget), "--format", fmt, "--out-dir", str(out), "--json"],
                work,
                args.timeout,
            )
            row = {
                "case": name,
                "input_bytes": len(payload),
                "input_sha256": sha256_bytes(payload),
                "dimensions": [width, height],
                "format": fmt,
                "target_bytes": budget,
                "elapsed_ms": elapsed,
                "peak_rss_kib": rss,
                "exit_code": run.returncode,
            }
            if run.returncode != 0:
                raise SystemExit(f"{name} failed: {run.stdout}\n{run.stderr}")
            report = json.loads(run.stdout)
            output = Path(report["output"])
            size = output.stat().st_size
            if not (0 < size == report["report"]["output_bytes"] <= budget):
                raise SystemExit(f"{name} byte ceiling disagreed: {size} {report}")
            if rss * 1024 <= len(payload):
                raise SystemExit(f"{name} peak RSS {rss} KiB is not larger than the input")
            row.update(output_bytes=size, output_sha256=sha256_bytes(output.read_bytes()), status=report["status"])
            results.append(row)

        bomb = hostile_png()
        source = work / "hostile.png"
        source.write_bytes(bomb)
        out = work / "hostile-out"
        run, rss, elapsed = gnu_time(
            binary,
            [str(source), "--target-size", "100000", "--format", "png", "--out-dir", str(out), "--json"],
            work,
            args.timeout,
        )
        if run.returncode != 1:
            raise SystemExit(f"hostile header should fail, got {run.returncode}: {run.stdout}")
        if any(out.glob("*")):
            raise SystemExit("hostile header published an output")
        if not (512 < rss < 64 * 1024):
            raise SystemExit(f"hostile header peak RSS {rss} KiB is outside the rejection band")
        results.append({
            "case": "hostile-100000x100000",
            "input_bytes": len(bomb),
            "input_sha256": sha256_bytes(bomb),
            "dimensions_claimed": [100_000, 100_000],
            "format": "png",
            "target_bytes": 100_000,
            "elapsed_ms": elapsed,
            "peak_rss_kib": rss,
            "exit_code": run.returncode,
            "status": "rejected",
            "published_output": False,
        })

    document = {
        "schema": "stealth-peak-rss-v1",
        "revision": args.revision,
        "binary_sha256": sha256_bytes(binary.read_bytes()),
        "binary_version": version.stdout.strip(),
        "rss_method": "GNU time %M, kernel max resident set in KiB (VmHWM)",
        "environment": {
            "platform": platform.platform(),
            "python": platform.python_version(),
            "pillow": pillow_version,
            "logical_cpus": os.cpu_count(),
            "gnu_time": (timer.stdout + timer.stderr).strip().splitlines()[0],
        },
        "note": "Peak RSS is one run on this machine. It is not an allocator profile, a sandbox limit, or a cross-platform budget.",
        "cases": results,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    if args.output.exists():
        raise SystemExit(f"refusing to overwrite {args.output}")
    args.output.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"output": str(args.output), "cases": [{k: row[k] for k in ("case", "input_bytes", "peak_rss_kib", "exit_code")} for row in results]}, indent=2))


if __name__ == "__main__":
    sys.exit(main())
