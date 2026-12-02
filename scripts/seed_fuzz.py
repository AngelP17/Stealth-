"""Create small valid deterministic inputs for each input/output codec and policy."""
from pathlib import Path
from io import BytesIO

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
CORPUS = ROOT / "fuzz" / "corpus" / "compress"


def main():
    CORPUS.mkdir(parents=True, exist_ok=True)
    for mode in ("RGB", "RGBA"):
        image = Image.new(mode, (48, 32))
        pixels = []
        for y in range(32):
            for x in range(48):
                rgb = ((x * 7 + y * 11) % 256, (x * y) % 256, y * 8 % 256)
                pixels.append(rgb + ((x * 5 % 256),) if mode == "RGBA" else rgb)
        image.putdata(pixels)
        for source in ("JPEG", "PNG", "WEBP"):
            if source == "JPEG" and mode == "RGBA":
                continue
            stream = BytesIO()
            image.save(stream, format=source)
            payload = stream.getvalue()
            for destination in range(3):
                for flags in (0, 3):
                    prefix = bytes([destination, 0xFF, 0x0F, 39, flags])
                    path = CORPUS / f"{mode}-{source}-{destination}-{flags}"
                    path.write_bytes(prefix + payload)
    print(f"Seed corpus: {len(list(CORPUS.iterdir()))} files")


if __name__ == "__main__":
    main()
