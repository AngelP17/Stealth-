"""Linux-only end-to-end benchmark; results are evidence, not a performance claim."""
import argparse
import csv
import hashlib
import io
import json
import os
import platform
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time


def pillow_jpeg(source, destination, target):
    from PIL import Image

    with Image.open(source) as image:
        image = image.convert("RGB")
    # Bounded eight-point grid per chroma setting, no resize.
    for subsampling in (0, 2):
        for quality in (95, 87, 79, 71, 63, 55, 47, 40):
            stream = io.BytesIO()
            image.save(stream, format="JPEG", quality=quality, subsampling=subsampling)
            if stream.tell() <= target:
                Path(destination).write_bytes(stream.getvalue())
                print(json.dumps({"quality": quality, "subsampling": subsampling}))
                return 0
    print("target unreachable", file=sys.stderr)
    return 1


def measure(command, timefile):
    started = time.perf_counter()
    result = subprocess.run(
        ["/usr/bin/time", "-f", "%M", "-o", str(timefile), *map(str, command)],
        capture_output=True, text=True, timeout=180,
        env={**os.environ, "LC_ALL": "C"},
    )
    elapsed = (time.perf_counter() - started) * 1000
    # GNU time includes a diagnostic line on nonzero exit.
    rss = int(timefile.read_text().strip().splitlines()[-1])
    return result, elapsed, rss


def evaluate(path, reference, target, fmt, may_resize, tool):
    import numpy as np
    from PIL import Image
    from skimage.metrics import structural_similarity

    size = path.stat().st_size
    with Image.open(path) as decoded:
        actual_format = decoded.format
        pixels = np.asarray(decoded.convert("RGB"))
    assert actual_format == fmt.upper(), (actual_format, fmt)
    same_shape = pixels.shape == reference.shape
    if not may_resize:
        assert same_shape, (tool, pixels.shape, reference.shape)
    if tool.startswith("stealth") or tool == "pillow-jpeg":
        assert size <= target, (tool, size, target)
    if fmt == "png":
        assert same_shape and np.array_equal(reference, pixels), "lossless PNG mismatch"
    ssim = float(structural_similarity(reference, pixels, channel_axis=2, data_range=255)) if same_shape else None
    return {"bytes": size, "width": pixels.shape[1], "height": pixels.shape[0], "ssim": ssim}


def run_case(case, source, reference, fmt, target, tools, repeats, work, resize=False):
    rows = []
    for tool, binary in tools:
        for iteration in range(repeats + 1):
            with tempfile.TemporaryDirectory(dir=work) as directory:
                out = Path(directory)
                output = out / ("result.jpg" if fmt == "jpeg" else "result.png")
                if tool.startswith("stealth"):
                    command = [binary, source, "--target-size", str(target), "--format", fmt,
                               "--out-dir", out, "--jobs", "1", "--json"]
                    if resize:
                        command.append("--allow-resize")
                    output = out / (source.stem + ".stealth." + ("jpg" if fmt == "jpeg" else "png"))
                elif tool == "pillow-jpeg":
                    command = [sys.executable, Path(__file__).resolve(), "pillow-jpeg", source, output, target]
                else:
                    command = [binary, "-o", "4", "--threads", "1", "--strip", "all", "--force", "--out", output, source]
                result, elapsed, rss = measure(command, out / "time.txt")
                metrics = {}
                if result.returncode == 0:
                    metrics = evaluate(output, reference, target, fmt, resize, tool)
                    if tool.startswith("stealth"):
                        report = json.loads(result.stdout)["report"]
                        assert report["output_bytes"] == metrics["bytes"]
                        metrics.update(attempts=report["attempts"], quality=report["quality"])
                else:
                    assert result.returncode == 1, (tool, result.returncode, result.stderr)
                    if tool.startswith("stealth"):
                        assert "infeasible" in json.loads(result.stdout)["error"], result.stdout
                    elif tool != "pillow-jpeg":
                        raise RuntimeError(result.stderr)
                    assert not output.exists(), (tool, "unexpected output on failure")
                if iteration:
                    rows.append({
                        "case": case, "tool": tool, "format": fmt, "target": target,
                        "source_bytes": source.stat().st_size, "iteration": iteration,
                        "status": "ok" if metrics else "unreachable",
                        "elapsed_ms": round(elapsed, 3), "peak_rss_kib": rss, **metrics,
                    })
    return rows


def main():
    import numpy as np
    import PIL
    from PIL import Image
    import skimage
    from skimage import data

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stealth", type=Path, required=True)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--oxipng", default="oxipng")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repeats", type=int, default=3, choices=range(1, 11))
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    stealth = str(args.stealth.resolve())
    tools = [("stealth-after", stealth)]
    if args.before:
        tools.insert(0, ("stealth-before", str(args.before.resolve())))
    versions = {name: subprocess.check_output([binary, "--version"], text=True).strip()
                for name, binary in tools}
    versions["oxipng"] = subprocess.check_output([args.oxipng, "--version"], text=True).strip()
    metadata = {
        "platform": platform.platform(), "cpu_count": os.cpu_count(),
        "python": sys.version, "pillow": PIL.__version__, "skimage": skimage.__version__,
        "versions": versions, "repeats": args.repeats, "inputs": {},
        "commit": os.environ.get("GITHUB_SHA"), "baseline_commit": os.environ.get("BASELINE_SHA"),
    }
    rows = []
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        for name in ("astronaut", "chelsea", "coffee", "rocket"):
            reference = getattr(data, name)()
            source = work / (name + ".png")
            Image.fromarray(reference).save(source, format="PNG")
            metadata["inputs"][name] = {
                "sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
                "pixel_sha256": hashlib.sha256(reference.tobytes()).hexdigest(),
                "dimensions": list(reference.shape),
            }
            for target in (20_000, 50_000, 100_000):
                rows += run_case(name, source, reference, "jpeg", target,
                                 tools + [("pillow-jpeg", None)], args.repeats, work)
            # A generous common ceiling measures actual lossless encoded size, not target search.
            rows += run_case(name, source, reference, "png", source.stat().st_size * 2,
                             tools + [("oxipng", args.oxipng)], args.repeats, work)
        # A deliberately upscaled photo stresses allocation at the 16 MP cap; not a native photo.
        source = work / "stress.png"
        big = Image.fromarray(data.astronaut()).resize((4000, 4000), Image.Resampling.LANCZOS)
        big.save(source)
        reference = np.asarray(big)
        metadata["inputs"]["stress-upscaled"] = {
            "sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
            "pixel_sha256": hashlib.sha256(reference.tobytes()).hexdigest(),
            "dimensions": list(reference.shape),
        }
        rows += run_case("stress-upscaled", source, reference, "jpeg", 100_000,
                         tools, args.repeats, work, resize=True)
    (args.output / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n")
    keys = ["case", "tool", "format", "target", "source_bytes", "iteration", "status",
            "elapsed_ms", "peak_rss_kib", "bytes", "width", "height", "ssim", "attempts", "quality"]
    with (args.output / "samples.csv").open("w", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=keys)
        writer.writeheader()
        writer.writerows(rows)
    groups = {}
    for row in rows:
        key = tuple(row[field] for field in ("case", "tool", "format", "target"))
        groups.setdefault(key, []).append(row)
    summary = []
    for key, group in groups.items():
        successes = [row for row in group if row["status"] == "ok"]
        item = dict(zip(("case", "tool", "format", "target"), key))
        item.update(successes=len(successes), trials=len(group),
                    median_ms=statistics.median(row["elapsed_ms"] for row in group),
                    max_rss_kib=max(row["peak_rss_kib"] for row in group))
        if successes:
            item.update(median_bytes=statistics.median(row["bytes"] for row in successes))
            scores = [row["ssim"] for row in successes if row["ssim"] is not None]
            if scores:
                item["median_ssim"] = statistics.median(scores)
        summary.append(item)
    (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "pillow-jpeg":
        sys.exit(pillow_jpeg(sys.argv[2], sys.argv[3], int(sys.argv[4])))
    main()
