"""Real WASM/browser smoke tests. Run after building the static dist directory."""
import functools
import io
import zipfile
import json
import os
import time
import http.server
import pathlib
import struct
import threading
import zlib
from playwright.sync_api import sync_playwright, expect

ROOT = pathlib.Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
EVIDENCE = ROOT / "test-results"
EVIDENCE.mkdir(exist_ok=True)


def chunk(name, value):
    return struct.pack(">I", len(value)) + name + value + struct.pack(">I", zlib.crc32(name + value))


def png(alpha=False):
    width, height = 32, 24
    pixels = bytes([90, 100, 130, 100] if alpha else [90, 100, 130])
    raw = (b"\x00" + pixels * width) * height
    header = struct.pack(">IIBBBBB", width, height, 8, 6 if alpha else 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


def choose(page, *files):
    page.locator("#files").set_input_files([
        {"name": name, "mimeType": "image/png", "buffer": data} for name, data in files
    ])


def capture_download(page, name="Download"):
    # A download isn't a document navigation. Firefox can finish the pointer
    # action yet leave Playwright waiting for a navigation that never commits.
    # Use the real pointer and await the download event, not a DOM bypass.
    link = page.get_by_role("link", name=name, exact=True)
    expect(link).to_be_visible()
    link.scroll_into_view_if_needed()
    box = link.bounding_box()
    assert box is not None
    print(f"Download: {link.get_attribute('download')}", flush=True)
    with page.expect_download(timeout=30000) as event:
        page.mouse.click(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2)
    download = event.value
    assert download.failure() is None
    assert download.suggested_filename == link.get_attribute('download')
    return pathlib.Path(download.path()).read_bytes()


def run(page, name, layout):
    requests, errors = [], []
    page.on("request", lambda request: requests.append((request.method, request.url)))
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto(URL)
    skip = page.get_by_role("link", name="Skip to main content")
    skip.focus()
    skip.press("Enter")
    expect(page.get_by_role("main")).to_be_focused()
    files = page.get_by_label("Browse files")
    expect(files).to_have_accessible_description("JPEG, PNG, WebP · 32 MiB per file · 20 files maximum")
    expect(page.get_by_role("status").first).to_have_text("Choose images to begin.")
    expect(page.get_by_role("slider", name="Minimum JPEG quality", exact=True)).to_have_value("40")
    expect(page.locator("#start")).to_be_disabled()
    choose(page, ("valid.png", png()), ("broken.png", b"invalid image"))
    page.locator("#size").fill("10")
    # Cancel synchronously before the first asynchronous file read finishes.
    page.evaluate("document.getElementById('start').click();document.getElementById('cancel').click()")
    expect(page.locator("#status")).to_contain_text("Cancelled")
    expect(page.locator("#results article")).to_have_count(0)
    start = page.get_by_role("button", name="Compress images")
    start.focus()
    start.press("Enter")
    expect(page.locator("#status")).to_have_text("1 of 2 compressed successfully.", timeout=90000)
    expect(start).to_be_focused()
    expect(page.get_by_role("link", name="Download", exact=True)).to_have_accessible_description("valid.png")
    expect(page.locator("[data-state=ok]")).to_have_count(1)
    expect(page.locator("[data-state=error]")).to_have_count(1)
    output = capture_download(page)
    assert len(output) <= 10000
    assert output.startswith(b"\xff\xd8")
    page.screenshot(path=str(EVIDENCE / f"{name}-{layout}-mixed-results.png"), full_page=True)
    page.get_by_role("button", name="Prepare ZIP").click()
    expect(page.get_by_role("link", name="Download ZIP")).to_be_visible()
    archive = capture_download(page, "Download ZIP")
    with zipfile.ZipFile(io.BytesIO(archive)) as zipped:
        assert zipped.testzip() is None
        assert len(zipped.namelist()) == 2
        image = next(name for name in zipped.namelist() if name.endswith(".jpg"))
        assert zipped.read(image) == output
        report = json.loads(zipped.read("stealth-report.json"))
        assert [entry["status"] for entry in report["files"]] == ["ok", "error"]
    page.screenshot(path=str(EVIDENCE / f"{name}-{layout}-batch-export.png"), full_page=True)
    # Alpha is rejected by default, but explicitly flattening it is supported.
    choose(page, ("alpha.png", png(True)))
    page.locator("#start").click()
    expect(page.locator("#status")).to_have_text("0 of 1 compressed successfully.", timeout=90000)
    expect(page.locator("[data-state=error]")).to_contain_text("transparency")
    page.locator("#alpha").check()
    page.locator("#start").click()
    expect(page.locator("#status")).to_have_text("1 of 1 compressed successfully.", timeout=90000)
    for fmt in ("png", "webp", "webp-lossy"):
        page.locator("#format").select_option(fmt)
        page.locator("#start").click()
        expect(page.locator("#status")).to_have_text("1 of 1 compressed successfully.", timeout=90000)
        if fmt == "webp-lossy":
            expect(page.get_by_role("slider", name="Minimum WebP quality", exact=True)).to_be_visible()
            assert page.locator("#results img").evaluate("image => image.decode().then(() => image.naturalWidth)") == 32
        if fmt.startswith("webp") and name == "firefox":
            # Firefox may route WebP to its internal viewer instead of firing
            # a download event. Prove the user-visible ZIP fallback on the
            # unmodified browser profile, without treating it as direct save.
            expect(page.get_by_text("If your browser opens WebP", exact=False)).to_be_visible()
            page.get_by_role("button", name="Prepare ZIP").click()
            expect(page.get_by_role("link", name="Download ZIP")).to_be_visible()
            with zipfile.ZipFile(io.BytesIO(capture_download(page, "Download ZIP"))) as zipped:
                assert zipped.testzip() is None
                filename = next(n for n in zipped.namelist() if n.endswith(".webp"))
                assert filename == page.get_by_role("link", name="Download", exact=True).get_attribute("download")
                output = zipped.read(filename)
                report = json.loads(zipped.read("stealth-report.json"))
                assert report["files"][0]["status"] == "ok"
            print("Firefox WebP: ZIP fallback verified; direct save not asserted.", flush=True)
        else:
            output = capture_download(page)
        assert len(output) <= 10000
        if fmt == "png":
            assert output.startswith(b"\x89PNG")
        else:
            assert output[:4] == b"RIFF" and output[8:12] == b"WEBP"
            assert (b"VP8 " if fmt == "webp-lossy" else b"VP8L") in output
    page.screenshot(path=str(EVIDENCE / f"{name}-{layout}-webp.png"), full_page=True)
    # Opt-in palette output must be a real indexed PNG with a bounded palette.
    choose(page, ("palette.png", noisy_png()))
    page.locator("#format").select_option("png-palette")
    page.locator("#size").fill("64")
    page.locator("#start").click()
    expect(page.locator("#status")).to_have_text("1 of 1 compressed successfully.", timeout=90000)
    preview = page.locator("#results img")
    preview.scroll_into_view_if_needed()
    assert preview.evaluate("image => image.decode().then(() => image.naturalWidth)") == 128
    assert page.get_by_role("link", name="Download", exact=True).get_attribute("download").endswith(".png")
    indexed = capture_download(page)
    assert len(indexed) <= 64000 and indexed.startswith(b"\x89PNG\r\n\x1a\n")
    assert indexed[25] == 3
    offset = 8
    while indexed[offset + 4:offset + 8] != b"PLTE":
        assert offset + 12 <= len(indexed), "Indexed PNG is missing its palette"
        offset += 12 + int.from_bytes(indexed[offset:offset + 4], "big")
    palette_bytes = int.from_bytes(indexed[offset:offset + 4], "big")
    assert 0 < palette_bytes <= 128 * 3 and palette_bytes % 3 == 0
    # Impossible output on a valid file, with a strict 1 KB budget.
    page.locator("#format").select_option("jpeg")
    choose(page, ("noise.png", noisy_png()))
    page.locator("#alpha").uncheck()
    page.locator("#size").fill("1")
    page.locator("#quality").fill("95")
    page.locator("#start").click()
    expect(page.locator("#status")).to_have_text("0 of 1 compressed successfully.", timeout=90000)
    expect(page.locator("[data-state=error]")).to_contain_text("infeasible")
    clear = page.get_by_role("button", name="Clear selection")
    clear.focus()
    clear.press("Enter")
    expect(files).to_be_focused()
    expect(page.locator("#start")).to_be_disabled()
    expect(page.locator("#results article")).to_have_count(0)
    assert not errors, errors
    assert all(method == "GET" and (url.startswith(URL) or url.startswith("blob:")) for method, url in requests), requests
    assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth"), "Horizontal overflow"
    if name == "chromium":
        check_offline(page)
    return {"offline_app_shell": "pass" if name == "chromium" else "not_run",
            "requests": len(requests), "external_requests": 0, "page_errors": len(errors),
            "keyboard_flow": "pass",
            "png_palette_indexed": "pass",
            "webp_lossy": "pass",
            "webp_download_path": "zip_fallback" if name == "firefox" else "direct"}


def check_offline(page):
    # The app must never register a worker before a deliberate opt-in.
    assert page.evaluate("navigator.serviceWorker.getRegistrations().then(regs => regs.length)") == 0
    assert page.evaluate("caches.keys().then(names => names.length)") == 0
    page.evaluate("caches.open('other-app-unrelated')")
    page.get_by_role("button", name="Enable offline mode").click()
    expect(page.get_by_role("button", name="Disable offline mode")).to_be_enabled(timeout=25000)
    page.wait_for_function("Boolean(navigator.serviceWorker.controller)", timeout=25000)
    page.context.set_offline(True)
    try:
        # Open the app normally; a forced reload may intentionally bypass service workers.
        page.goto(URL)
        expect(page.get_by_role("button", name="Disable offline mode")).to_be_enabled()
        choose(page, ("offline-user-file.png", png()))
        page.locator("#start").click()
        expect(page.locator("#status")).to_have_text("1 of 1 compressed successfully.", timeout=90000)
        assert len(capture_download(page)) <= 200000
        cache_paths = page.evaluate("""async () => {
            const name = (await caches.keys()).find(key => key.startsWith('stealth-offline:'));
            return (await (await caches.open(name)).keys()).map(r => new URL(r.url).pathname).sort();
        }""")
        assert cache_paths == sorted(['/' + path for path in (
            'app.js', 'favicon.svg', 'index.html', 'offline.mjs', 'pkg/stealth_web.js',
            'pkg/stealth_web_bg.wasm', 'site.webmanifest', 'style.css', 'worker.js', 'zip.mjs',
        )])
    finally:
        page.context.set_offline(False)
    page.get_by_role("button", name="Disable offline mode").click()
    expect(page.get_by_role("button", name="Enable offline mode")).to_be_enabled()
    assert page.evaluate("caches.keys()") == ["other-app-unrelated"]


def noisy_png():
    import random
    rng = random.Random(73)
    width = height = 128
    raw = b"".join(b"\x00" + rng.randbytes(width * 3) for _ in range(height))
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


if __name__ == "__main__":
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(DIST))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    URL = f"http://127.0.0.1:{server.server_port}/"
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        with sync_playwright() as playwright:
            results = []
            failures = []
            for name in ([os.environ["BROWSER"]] if os.environ.get("BROWSER") else ("chromium", "firefox", "webkit")):
                browser = getattr(playwright, name).launch()
                try:
                    for layout, viewport in (
                        ("mobile", {"width": 390, "height": 844}),
                        ("desktop", {"width": 1440, "height": 1000}),
                    ):
                        context = browser.new_context(viewport=viewport, accept_downloads=True)
                        context.tracing.start(screenshots=True, snapshots=True, sources=True)
                        page = context.new_page()
                        start = time.monotonic()
                        try:
                            metrics = run(page, name, layout)
                            results.append({"browser": name, "layout": layout, "status": "pass",
                                            "seconds": round(time.monotonic() - start, 3), **metrics})
                            context.tracing.stop()
                            print(f"{name}/{layout}: passed", flush=True)
                        except Exception as error:
                            failures.append(f"{name}/{layout}: {error}")
                            results.append({"browser": name, "layout": layout, "status": "fail",
                                            "error": str(error)})
                            try:
                                page.screenshot(path=str(EVIDENCE / f"{name}-{layout}-failure.png"), full_page=True)
                                context.tracing.stop(path=str(EVIDENCE / f"{name}-{layout}-trace.zip"))
                            except Exception as diagnostic:
                                print(f"Diagnostic capture failed: {diagnostic}", flush=True)
                        finally:
                            context.close()
                finally:
                    browser.close()
            (EVIDENCE / "browser-results.json").write_text(json.dumps({
                "commit": os.environ.get("GITHUB_SHA"), "fixture": "deterministic synthetic PNG",
                "results": results,
            }, indent=2) + "\n")
            assert not failures, "\n".join(failures)
    finally:
        server.shutdown()
