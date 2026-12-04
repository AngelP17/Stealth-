#!/usr/bin/env python3
"""Compare Stealth with oxipng, pngquant, mozjpeg, and cwebp on a fixed corpus.

Raw rows are measurements for the recorded revision and settings. They are not
a ranking and not a claim about photographic quality outside this corpus.
"""
import argparse
import csv
import hashlib
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
from PIL import Image, __version__ as pillow_version
from skimage.metrics import structural_similarity


QUALITIES = (95, 87, 79, 71, 63, 55, 47, 40)
JPEG_TARGETS = (20_000, 50_000, 100_000)
LOSSY_WEBP_TARGETS = (20_000, 50_000, 100_000)


def sha256_file(path):
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def version_text(command):
    run = subprocess.run(command, check=False, capture_output=True, text=True, timeout=30)
    text = (run.stdout or run.stderr).strip()
    if run.returncode != 0 and not text:
        raise SystemExit(f"version probe failed: {command}")
    return text.splitlines()[0]


def gnu_run(command, env, timeout):
    fd, name = tempfile.mkstemp(prefix="stealth-rss-")
    os.close(fd)
    rss_path = Path(name)
    started = time.perf_counter()
    try:
        run = subprocess.run(
            ["/usr/bin/time", "-f", "%M", "-o", str(rss_path), "--", *map(str, command)],
            check=False, capture_output=True, timeout=timeout,
            env={**os.environ, **env, "LC_ALL": "C"},
        )
        elapsed = round((time.perf_counter() - started) * 1000, 3)
        text = rss_path.read_text(encoding="utf-8").strip().splitlines()
        if not text or not text[-1].isdigit():
            raise SystemExit(f"GNU time missing RSS for {command[0]}: {text!r}")
        return run, elapsed, int(text[-1])
    finally:
        rss_path.unlink(missing_ok=True)


def pixels(path):
    with Image.open(path) as image:
        image.load()
        return np.asarray(image.convert("RGB"))


def quality_metrics(reference, path):
    decoded = pixels(path)
    same = decoded.shape == reference.shape
    ssim = None
    psnr = None
    if same:
        ssim = float(structural_similarity(reference, decoded, channel_axis=2, data_range=255))
        mse = float(np.mean((reference.astype(np.float64) - decoded.astype(np.float64)) ** 2))
        psnr = 99.0 if mse == 0 else float(10 * np.log10((255.0 ** 2) / mse))
    return {
        "bytes": path.stat().st_size,
        "width": int(decoded.shape[1]),
        "height": int(decoded.shape[0]),
        "ssim": ssim,
        "psnr_db": psnr,
        "pixel_equal": bool(same and np.array_equal(reference, decoded)),
        "sha256": sha256_file(path),
    }


def stealth(binary, source, out_dir, target, fmt, extra):
    return [
        binary, str(source), "--target-size", str(target), "--format", fmt,
        "--out-dir", str(out_dir), "--json", *extra,
    ]


def parse_stealth(run, out_dir):
    if run.returncode == 1:
        row = json.loads(run.stdout)
        if row.get("status") != "error":
            raise SystemExit(f"stealth failure was not a JSON error: {run.stdout}")
        if any(out_dir.iterdir()):
            raise SystemExit("stealth published a file after failure")
        return None
    if run.returncode != 0:
        raise SystemExit(f"stealth crashed ({run.returncode}): {run.stderr.decode(errors='replace')}")
    row = json.loads(run.stdout)
    output = Path(row["output"])
    if output.stat().st_size != row["report"]["output_bytes"] or output.stat().st_size > row["report"]["target_bytes"]:
        raise SystemExit(f"stealth report disagreed: {row}")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stealth", required=True, type=Path)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--oxipng", default="oxipng")
    parser.add_argument("--pngquant", default="pngquant")
    parser.add_argument("--cwebp", default="cwebp")
    parser.add_argument("--mozjpeg", default="/usr/local/mozjpeg/bin/cjpeg")
    parser.add_argument("--mozjpeg-lib", default="/usr/local/mozjpeg/lib")
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()
    if args.output.exists():
        parser.error(f"refusing to overwrite {args.output}")
    if not (1 <= args.repeats <= 5):
        parser.error("repeats must be 1..5")
    stealth_bin = str(args.stealth.resolve())
    tools = {
        "stealth": version_text([stealth_bin, "--version"]),
        "oxipng": version_text([args.oxipng, "--version"]),
        "pngquant": version_text([args.pngquant, "--version"]),
        "cwebp": version_text([args.cwebp, "-version"]),
        "mozjpeg": version_text([args.mozjpeg, "-version"]),
    }
    from skimage import data
    import skimage
    names = ("astronaut", "chelsea", "coffee", "rocket")
    rows = []
    metadata = {
        "schema": "stealth-codec-compare-v1",
        "revision": args.revision,
        "repeats": args.repeats,
        "qualities": list(QUALITIES),
        "jpeg_targets": list(JPEG_TARGETS),
        "webp_targets": list(LOSSY_WEBP_TARGETS),
        "tools": tools,
        "binary_sha256": sha256_file(args.stealth.resolve()),
        "environment": {
            "platform": platform.platform(),
            "python": platform.python_version(),
            "pillow": pillow_version,
            "skimage": skimage.__version__,
            "numpy": np.__version__,
            "logical_cpus": os.cpu_count(),
        },
        "settings": {
            "stealth_png": "default lossless encoder, target = max(2×PNG, 2_000_000), no resize",
            "oxipng": "-o 4 --threads 1 --strip all, lossless optimizer, no byte target",
            "pngquant": "128 colors, --quality=0-100 --speed 1",
            "stealth_palette": "--palette-colors 128, generous byte ceiling",
            "mozjpeg": "cjpeg -optimize, qualities high-to-low, 1x1 then 2x2, first candidate at or under the ceiling",
            "cwebp_lossless": "-lossless -z 6",
            "cwebp_lossy": "-q from the same grid, -m 4, first candidate at or under the ceiling",
            "stealth_lossy_webp": "--lossy-webp, same byte ceilings, default quality range 40..=95",
        },
        "inputs": {},
        "boundary": "scikit-image sample images only. SSIM and PSNR use decoded RGB. Equal pixels are required for the default lossless PNG and WebP rows. Experimental lossy WebP that the decoder rejects is recorded as undecodable and is not a quality score. This is not a general quality ranking.",
    }
    with tempfile.TemporaryDirectory(prefix="stealth-compare-") as directory:
        work = Path(directory)
        for name in names:
            reference = getattr(data, name)()
            source = work / f"{name}.png"
            Image.fromarray(reference).save(source, format="PNG")
            ppm = work / f"{name}.ppm"
            Image.fromarray(reference).save(ppm, format="PPM")
            metadata["inputs"][name] = {
                "sha256": sha256_file(source),
                "pixel_sha256": hashlib.sha256(reference.tobytes()).hexdigest(),
                "dimensions": list(reference.shape),
                "png_bytes": source.stat().st_size,
            }
            generous = max(source.stat().st_size * 2, 2_000_000)

            def add_row(case, tool, fmt, target, iteration, status, elapsed, rss, metrics):
                rows.append({
                    "case": case, "tool": tool, "format": fmt, "target": target,
                    "iteration": iteration, "status": status, "elapsed_ms": elapsed,
                    "peak_rss_kib": rss, "source_bytes": source.stat().st_size, **metrics,
                })

            def run_tool(case, tool, fmt, target, command, env, expect_equal):
                for iteration in range(args.repeats + 1):
                    trial = work / f"trial-{case}-{tool}-{iteration}"
                    trial.mkdir()
                    run, elapsed, rss = gnu_run(command(trial), env, 180)
                    output = None
                    if tool.startswith("stealth"):
                        output = parse_stealth(run, trial)
                    elif run.returncode != 0:
                        raise SystemExit(f"{tool} failed on {case}: {run.stderr.decode(errors='replace')}")
                    else:
                        produced = [path for path in trial.iterdir() if path.is_file()]
                        if len(produced) != 1:
                            raise SystemExit(f"{tool} did not write one file for {case}: {produced}")
                        output = produced[0]
                    metrics = {}
                    status = "unreachable" if output is None else "ok"
                    if output is not None:
                        try:
                            metrics = quality_metrics(reference, output)
                        except OSError as error:
                            # Experimental lossy WebP can emit a VP8 payload the reference
                            # decoder rejects. Record it; do not treat it as a quality score.
                            if tool != "stealth-lossy-webp":
                                raise
                            status = "undecodable"
                            metrics = {"bytes": output.stat().st_size, "decode_error": str(error)}
                        else:
                            if expect_equal and not metrics["pixel_equal"]:
                                raise SystemExit(f"{tool} changed pixels on lossless {case}")
                            if target is not None and tool.startswith("stealth") and metrics["bytes"] > target:
                                raise SystemExit(f"{tool} exceeded {target} on {case}")
                    if iteration:
                        add_row(case, tool, fmt, target, iteration, status, elapsed, rss, metrics)
                    shutil.rmtree(trial)

            run_tool(
                name, "stealth", "png", generous,
                lambda trial: stealth(stealth_bin, source, trial, generous, "png", []),
                {}, True,
            )
            run_tool(
                name, "oxipng", "png", None,
                lambda trial: [args.oxipng, "-o", "4", "--threads", "1", "--strip", "all", "--force",
                               "--out", str(trial / "out.png"), str(source)],
                {}, True,
            )
            run_tool(
                name, "stealth-palette", "png", generous,
                lambda trial: stealth(stealth_bin, source, trial, generous, "png", ["--palette-colors", "128"]),
                {}, False,
            )
            run_tool(
                name, "pngquant", "png", None,
                lambda trial: [args.pngquant, "128", "--quality=0-100", "--speed", "1", "--force",
                               "--output", str(trial / "out.png"), str(source)],
                {}, False,
            )
            run_tool(
                name, "stealth", "webp", generous,
                lambda trial: stealth(stealth_bin, source, trial, generous, "webp", []),
                {}, True,
            )
            run_tool(
                name, "cwebp-lossless", "webp", None,
                lambda trial, source=source: _cwebp_write(args.cwebp, source, trial / "out.webp", lossless=True),
                {}, True,
            )

            jpeg_cache = {}
            webp_cache = {}
            for target in JPEG_TARGETS:
                run_tool(
                    name, "stealth", "jpeg", target,
                    lambda trial, target=target: stealth(stealth_bin, source, trial, target, "jpeg", []),
                    {}, False,
                )
                choice = mozjpeg_choice(jpeg_cache, args.mozjpeg, args.mozjpeg_lib, ppm, target)
                for iteration in range(1, args.repeats + 1):
                    sample, quality, payload, elapsed, rss = time_mozjpeg(
                        args.mozjpeg, args.mozjpeg_lib, ppm, choice,
                    )
                    metrics = {}
                    status = "unreachable"
                    if payload is not None:
                        dest = work / f"{name}-mozjpeg-{target}-{iteration}.jpg"
                        dest.write_bytes(payload)
                        metrics = quality_metrics(reference, dest)
                        metrics["quality"] = quality
                        metrics["sample"] = sample
                        status = "ok"
                        dest.unlink()
                    add_row(name, "mozjpeg", "jpeg", target, iteration, status, elapsed, rss, metrics)
            for target in LOSSY_WEBP_TARGETS:
                run_tool(
                    name, "stealth-lossy-webp", "webp", target,
                    lambda trial, target=target: stealth(stealth_bin, source, trial, target, "webp", ["--lossy-webp"]),
                    {}, False,
                )
                choice = cwebp_choice(webp_cache, args.cwebp, source, target)
                for iteration in range(1, args.repeats + 1):
                    quality, payload, elapsed, rss = time_cwebp(args.cwebp, source, choice)
                    metrics = {}
                    status = "unreachable"
                    if payload is not None:
                        dest = work / f"{name}-cwebp-{target}-{iteration}.webp"
                        dest.write_bytes(payload)
                        metrics = quality_metrics(reference, dest)
                        metrics["quality"] = quality
                        status = "ok"
                        dest.unlink()
                    add_row(name, "cwebp", "webp", target, iteration, status, elapsed, rss, metrics)

    args.output.mkdir(parents=True)
    (args.output / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    keys = ["case", "tool", "format", "target", "iteration", "status", "elapsed_ms", "peak_rss_kib",
            "source_bytes", "bytes", "width", "height", "ssim", "psnr_db", "pixel_equal", "sha256",
            "quality", "sample", "decode_error"]
    with (args.output / "samples.csv").open("w", newline="", encoding="utf-8") as handle:
        writer = csv.DictWriter(handle, fieldnames=keys, extrasaction="ignore")
        writer.writeheader()
        for row in rows:
            writer.writerow(row)
    summary = []
    groups = {}
    for row in rows:
        groups.setdefault((row["case"], row["tool"], row["format"], row["target"]), []).append(row)
    for key, group in groups.items():
        successes = [row for row in group if row["status"] == "ok"]
        item = dict(zip(("case", "tool", "format", "target"), key))
        item.update(
            successes=len(successes),
            undecodable=sum(row["status"] == "undecodable" for row in group),
            unreachable=sum(row["status"] == "unreachable" for row in group),
            trials=len(group),
            median_ms=statistics.median(row["elapsed_ms"] for row in group),
            max_rss_kib=max(row["peak_rss_kib"] for row in group),
        )
        if successes:
            item["median_bytes"] = statistics.median(row["bytes"] for row in successes)
            scores = [row["ssim"] for row in successes if row.get("ssim") is not None]
            if scores:
                item["median_ssim"] = statistics.median(scores)
            item["pixel_equal"] = all(row.get("pixel_equal") for row in successes)
        summary.append(item)
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary, indent=2))


def _cwebp_write(cwebp, source, dest, lossless):
    """Return a command list. The caller runs it inside the trial directory."""
    if lossless:
        return [cwebp, "-lossless", "-z", "6", "-quiet", str(source), "-o", str(dest)]
    raise AssertionError("lossy cwebp is handled by the quality search")


def mozjpeg_encode(cjpeg, lib, ppm, sample, quality):
    fd, name = tempfile.mkstemp(prefix="mj-")
    os.close(fd)
    rss_path = Path(name)
    started = time.perf_counter()
    with tempfile.TemporaryDirectory() as directory:
        dest = Path(directory) / "out.jpg"
        run = subprocess.run(
            ["/usr/bin/time", "-f", "%M", "-o", str(rss_path), "--", cjpeg,
             "-quality", str(quality), "-sample", sample, "-optimize", "-outfile", str(dest), str(ppm)],
            check=False, capture_output=True, timeout=60,
            env={**os.environ, "LD_LIBRARY_PATH": lib, "LC_ALL": "C"},
        )
        elapsed = round((time.perf_counter() - started) * 1000, 3)
        text = rss_path.read_text(encoding="utf-8").strip().splitlines()
        rss_path.unlink(missing_ok=True)
        if run.returncode != 0 or not text or not text[-1].isdigit():
            raise SystemExit(f"mozjpeg failed: {run.stderr.decode(errors='replace')}")
        return dest.read_bytes(), elapsed, int(text[-1])


def mozjpeg_choice(cache, cjpeg, lib, ppm, target):
    if "grid" not in cache:
        grid = []
        for sample in ("1x1", "2x2"):
            for quality in QUALITIES:
                payload, _elapsed, _rss = mozjpeg_encode(cjpeg, lib, ppm, sample, quality)
                grid.append((sample, quality, payload))
        cache["grid"] = grid
    for sample, quality, payload in cache["grid"]:
        if len(payload) <= target:
            return sample, quality
    return None, None


def time_mozjpeg(cjpeg, lib, ppm, choice):
    sample, quality = choice
    if sample is None:
        payload, elapsed, rss = mozjpeg_encode(cjpeg, lib, ppm, "2x2", QUALITIES[-1])
        return None, None, None, elapsed, rss
    payload, elapsed, rss = mozjpeg_encode(cjpeg, lib, ppm, sample, quality)
    return sample, quality, payload, elapsed, rss


def cwebp_encode(cwebp, source, quality):
    fd, name = tempfile.mkstemp(prefix="cw-")
    os.close(fd)
    rss_path = Path(name)
    started = time.perf_counter()
    with tempfile.TemporaryDirectory() as directory:
        dest = Path(directory) / "out.webp"
        run = subprocess.run(
            ["/usr/bin/time", "-f", "%M", "-o", str(rss_path), "--", cwebp,
             "-q", str(quality), "-m", "4", "-quiet", str(source), "-o", str(dest)],
            check=False, capture_output=True, timeout=60, env={**os.environ, "LC_ALL": "C"},
        )
        elapsed = round((time.perf_counter() - started) * 1000, 3)
        text = rss_path.read_text(encoding="utf-8").strip().splitlines()
        rss_path.unlink(missing_ok=True)
        if run.returncode != 0 or not text or not text[-1].isdigit():
            raise SystemExit(f"cwebp failed: {run.stderr.decode(errors='replace')}")
        return dest.read_bytes(), elapsed, int(text[-1])


def cwebp_choice(cache, cwebp, source, target):
    if "grid" not in cache:
        grid = []
        for quality in QUALITIES:
            payload, _elapsed, _rss = cwebp_encode(cwebp, source, quality)
            grid.append((quality, payload))
        cache["grid"] = grid
    for quality, payload in cache["grid"]:
        if len(payload) <= target:
            return quality
    return None


def time_cwebp(cwebp, source, quality):
    if quality is None:
        _payload, elapsed, rss = cwebp_encode(cwebp, source, QUALITIES[-1])
        return None, None, elapsed, rss
    payload, elapsed, rss = cwebp_encode(cwebp, source, quality)
    return quality, payload, elapsed, rss


if __name__ == "__main__":
    main()
