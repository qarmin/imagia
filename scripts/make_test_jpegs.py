"""Generates the JPEG fixtures of crates/heif/tests/jpeg_items.rs (synthetic images, no third-party content).

Usage: python3 -I scripts/make_test_jpegs.py crates/heif/tests/fixtures
"""
import sys
from pathlib import Path

from PIL import Image

BLOCKS = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (200, 200, 50)]


def blocks(size: int) -> Image.Image:
    img = Image.new("RGB", (size * 2, size * 2))
    for i, colour in enumerate(BLOCKS):
        img.paste(colour, ((i % 2) * size, (i // 2) * size, (i % 2 + 1) * size, (i // 2 + 1) * size))
    return img


def main(out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    blocks(8).save(out / "blocks_444.jpg", quality=95, subsampling=0)
    blocks(16).save(out / "blocks_420.jpg", quality=95, subsampling=2)
    gradient = Image.new("L", (16, 8))
    gradient.putdata([x * 16 for y in range(8) for x in range(16)])
    gradient.save(out / "gradient_gray.jpg", quality=100)
    Image.new("CMYK", (8, 8), (0, 255, 255, 0)).save(out / "cmyk.jpg", quality=95)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
