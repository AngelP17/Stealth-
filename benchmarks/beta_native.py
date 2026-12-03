"""Bounded native CLI benchmark and contract verifier. Requires Python 3.10+ and Pillow."""
import argparse
import hashlib
import json
import math
import os
import platform
import re
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

from PIL import Image, __version__ as pillow_version


def file_hash(path):
    with path.open("rb") as handle:
        digest = hashlib.sha256()
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def synthetic_image(path, width, height, alpha):
    """Original deterministic gradient/texture; no external fixtures or photos."""
    mode = "RGBA" if alpha else "RGB"
    block = bytearray()
    for y in range(height):
        for x in range(width):
            grain = ((x * 29 + y * 17) ^ ((x // 6) * 31)) & 31
            block.extend(((x // 4 + grain) & 255, (y // 3 + grain) & 255, ((x + y) // 5 + grain) & 255))
            if alpha:
                block.append((x // 8 + y // 16) & 255)
    Image.frombytes(mode, (width, height), bytes(block)).save(path, compress_level=3)


def checked_sample(binary, case, fixture, out, timeout, gnu_time):
    wall_start = time.perf_counter_ns()
    rss_path = out.with_suffix(".rss")
    cmd = [
        str(binary), str(fixture), "--target-size", str(case["budget"]), "--format",
        case["format"], "--out-dir", str(out), "--json",
    ]
    if case["resize"]:
        cmd.append("--allow-resize")
    if gnu_time:
        cmd = [gnu_time, "-f", "%M", "-o", str(rss_path), "--"] + cmd
    try:
        run = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, check=False)
    except subprocess.TimeoutExpired:
        return {"outcome": "invalid", "reason": "timeout", "elapsed_ms": None, "rss_kib": None}
    sample = {
        "elapsed_ms": round((time.perf_counter_ns() - wall_start) / 1e6, 3),
        "rss_kib": None,
        "return_code": run.returncode,
    }
    if rss_path.is_file():
        rss = rss_path.read_text(encoding="utf-8").strip().splitlines()
        if rss and rss[-1].isdigit():
            sample["rss_kib"] = int(rss[-1])
    outputs = list(out.iterdir()) if out.is_dir() else []
    try:
        records = [json.loads(line) for line in run.stdout.splitlines() if line.strip()]
        if len(records) != 1 or not isinstance(records[0], dict):
            raise ValueError("expected exactly one JSON-line record")
        report = records[0]
        if run.returncode == 1:
            if report.get("status") != "error" or not report.get("error") or outputs:
                raise ValueError("failure did not report an error cleanly")
            reason = report["error"]
            infeasible = isinstance(reason, str) and re.fullmatch(
                rf"target {case['budget']} bytes is infeasible within the search budget; smallest observed [0-9]+ bytes",
                reason,
            )
            if not infeasible:
                raise ValueError(f"unexpected CLI failure: {reason!r}")
            sample.update(outcome="expected_failure" if case["expect_failure"] else "unreachable", reason=reason)
            return sample
        if run.returncode != 0 or report.get("status") != "ok" or len(outputs) != 1:
            raise ValueError("CLI success status or output count disagreed")
        if case["expect_failure"]:
            raise ValueError("impossible budget unexpectedly succeeded")
        artifact = outputs[0]
        if Path(report["output"]).resolve() != artifact.resolve():
            raise ValueError("reported path did not match published output")
        size = artifact.stat().st_size
        details = report["report"]
        if not (0 < size == details["output_bytes"] <= case["budget"] == details["target_bytes"]):
            raise ValueError("file size, requested ceiling or report disagreed")
        with Image.open(artifact) as decoded:
            decoded.load()
            if decoded.format != case["format"].upper() or decoded.size != (details["width"], details["height"]):
                raise ValueError("decoded format or dimensions disagreed")
            if not case["resize"] and decoded.size != tuple(case["dimensions"]):
                raise ValueError("dimensions changed despite resize being disabled")
            if case["format"] in {"png", "webp"} and not case["resize"]:
                with Image.open(fixture) as original:
                    if original.convert("RGBA").tobytes() != decoded.convert("RGBA").tobytes():
                        raise ValueError("default lossless mode changed decoded pixels")
        sample.update(outcome="ok", output_bytes=size, output_sha256=file_hash(artifact), report=details)
    except (AttributeError, KeyError, OSError, TypeError, ValueError) as error:
        sample.update(outcome="invalid", reason=str(error))
    return sample


def stats(samples):
    times = sorted(s["elapsed_ms"] for s in samples if s["elapsed_ms"] is not None and s["outcome"] in {"ok", "expected_failure"})
    rss = [s["rss_kib"] for s in samples if s["rss_kib"] is not None]
    return {
        "measured_trials": len(samples),
        "verified_successes": sum(s["outcome"] == "ok" for s in samples),
        "verified_expected_failures": sum(s["outcome"] == "expected_failure" for s in samples),
        "measured_success_or_expected_failure_trials": len(times),
        "p50_ms": statistics.median(times) if times else None,
        "p95_ms": times[math.ceil(0.95 * len(times)) - 1] if times else None,
        "peak_rss_kib": max(rss, default=None),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--revision", required=True, help="Full commit of the binary, not merely the benchmark script")
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--repeats", type=int, default=10)
    parser.add_argument("--timeout", type=int, default=30, help="Per invocation, in seconds")
    parser.add_argument("--gnu-time", type=Path, help="Path to GNU Time on Linux (default: /usr/bin/time when available)")
    parser.add_argument("--include-large", action="store_true", help="Include 4096×3072 RGB stress")
    args = parser.parse_args()
    binary = args.binary.resolve()
    if not re.fullmatch(r"[0-9a-f]{40}", args.revision) or not 1 <= args.repeats <= 30 or not 1 <= args.timeout <= 180:
        parser.error("require a full lowercase revision, 1–30 repeats and a 1–180 second timeout")
    if not binary.is_file():
        parser.error("benchmark binary does not exist")
    version = subprocess.run([str(binary), "--version"], timeout=args.timeout, capture_output=True, text=True, check=True)
    gnu_time = None
    timer_path = (args.gnu_time or Path("/usr/bin/time")).resolve()
    if platform.system() == "Linux" and timer_path.is_file():
        timer = subprocess.run([str(timer_path), "--version"], timeout=5, check=False, capture_output=True, text=True)
        if "GNU" in (timer.stdout + timer.stderr):
            gnu_time = str(timer_path)
    if args.gnu_time and not gnu_time:
        parser.error("--gnu-time must point to GNU Time on Linux")
    cases = [
        ("jpeg-default", 640, 480, False, "jpeg", 150_000, False, False),
        ("png-lossless", 512, 384, True, "png", 1_048_576, False, False),
        ("webp-lossless", 512, 384, True, "webp", 1_048_576, False, False),
        ("impossible-jpeg", 640, 480, False, "jpeg", 1, False, True),
    ]
    if args.include_large:
        cases.append(("large-jpeg-resize", 4096, 3072, False, "jpeg", 100_000, True, False))
    result = {
        "schema_version": 1,
        "binary_revision_claimed": args.revision,
        "binary_sha256": file_hash(binary),
        "binary_version": version.stdout.strip(),
        "environment": {
            "platform": platform.platform(),
            "processor": platform.processor() or None,
            "logical_cpus": os.cpu_count(),
            "python": platform.python_version(),
            "pillow": pillow_version,
            "rss_method": "GNU time: per subprocess peak RSS in KiB" if gnu_time else None,
        },
        "settings": {"warmups": 1, "repeats": args.repeats, "timeout_s": args.timeout},
        "cases": [],
    }
    with tempfile.TemporaryDirectory(prefix="stealth-beta-bench-") as directory:
        work = Path(directory)
        for name, width, height, alpha, fmt, budget, resize, expect_failure in cases:
            case = {"name": name, "dimensions": [width, height], "alpha": alpha, "format": fmt,
                    "budget": budget, "resize": resize, "expect_failure": expect_failure}
            fixture = work / (name + ".png")
            synthetic_image(fixture, width, height, alpha)
            case["fixture_sha256"] = file_hash(fixture)
            case["warmup"] = checked_sample(binary, case, fixture, work / (name + "-warmup"), args.timeout, gnu_time)
            samples = [
                checked_sample(binary, case, fixture, work / f"{name}-{index}", args.timeout, gnu_time)
                for index in range(args.repeats)
            ]
            case.update(samples=samples, summary=stats(samples))
            result["cases"].append(case)
            print(name, case["summary"], flush=True)
    result["verdict"] = "pass" if all(
        s["outcome"] == ("expected_failure" if c["expect_failure"] else "ok")
        for c in result["cases"] for s in [c["warmup"], *c["samples"]]
    ) else "fail"
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("x", encoding="utf-8") as handle:
        json.dump(result, handle, indent=2, allow_nan=False)
        handle.write("\n")
    return 0 if result["verdict"] == "pass" else 1


if __name__ == "__main__":
    raise SystemExit(main())
