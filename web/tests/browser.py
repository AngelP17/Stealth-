"""Real WASM/browser smoke tests. Run after building the static dist directory."""
import functools
import http.server
import pathlib
import struct
import threading
import zlib
from playwright.sync_api import sync_playwright, expect

ROOT = pathlib.Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"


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


def run(page):
    requests, errors = [], []
    page.on("request", lambda request: requests.append((request.method, request.url)))
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto(URL)
    expect(page.locator("#start")).to_be_disabled()
    choose(page, ("valid.png", png()), ("broken.png", b"invalid image"))
    page.locator("#size").fill("10")
    # Cancel synchronously before the first asynchronous file read finishes.
    page.evaluate("document.getElementById('start').click();document.getElementById('cancel').click()")
    expect(page.locator("#status")).to_contain_text("Cancelled")
    expect(page.locator("#results article")).to_have_count(0)
    page.locator("#start").click()
    expect(page.locator("#status")).to_have_text("1 of 2 compressed successfully.", timeout=90000)
    expect(page.locator("[data-state=ok]")).to_have_count(1)
    expect(page.locator("[data-state=error]")).to_have_count(1)
    with page.expect_download() as event:
        page.get_by_role("link", name="Download").click()
    download = event.value
    path = pathlib.Path(download.path())
    assert path.stat().st_size <= 10000
    assert path.read_bytes().startswith(b"\xff\xd8")
    # Alpha is rejected by default, but explicitly flattening it is supported.
    choose(page, ("alpha.png", png(True)))
    page.locator("#start").click()
    expect(page.locator("#status")).to_have_text("0 of 1 compressed successfully.", timeout=90000)
    expect(page.locator("[data-state=error]")).to_contain_text("transparency")
    page.locator("#alpha").check()
    page.locator("#start").click()
    expect(page.locator("#status")).to_have_text("1 of 1 compressed successfully.", timeout=90000)
    for fmt in ("png", "webp"):
        page.locator("#format").select_option(fmt)
        page.locator("#start").click()
        expect(page.locator("#status")).to_have_text("1 of 1 compressed successfully.", timeout=90000)
        with page.expect_download() as event:
            page.get_by_role("link", name="Download").click()
        output = pathlib.Path(event.value.path()).read_bytes()
        assert len(output) <= 10000
        assert output.startswith(b"\x89PNG") if fmt == "png" else output[:4] == b"RIFF" and output[8:12] == b"WEBP"
    # Impossible output on a valid file, with a strict 1 KB budget.
    page.locator("#format").select_option("jpeg")
    choose(page, ("noise.png", noisy_png()))
    page.locator("#alpha").uncheck()
    page.locator("#size").fill("1")
    page.locator("#quality").fill("95")
    page.locator("#start").click()
    expect(page.locator("#status")).to_have_text("0 of 1 compressed successfully.", timeout=90000)
    expect(page.locator("[data-state=error]")).to_contain_text("infeasible")
    page.locator("#clear").click()
    expect(page.locator("#start")).to_be_disabled()
    expect(page.locator("#results article")).to_have_count(0)
    assert not errors, errors
    assert all(method == "GET" and (url.startswith(URL) or url.startswith("blob:")) for method, url in requests), requests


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
            for name in ("chromium", "firefox", "webkit"):
                browser = getattr(playwright, name).launch()
                try:
                    page = browser.new_page(viewport={"width": 390, "height": 844}, accept_downloads=True)
                    run(page)
                    print(f"{name}: browser compression and privacy smoke tests passed")
                finally:
                    browser.close()
    finally:
        server.shutdown()
