"""Writes tiny images with EXIF (orientation 6), an ICC profile and an XMP packet into tests/metadata (needs Pillow).
Run: python3 -I scripts/make_metadata_fixtures.py"""

from pathlib import Path

from PIL import Image, ImageCms, PngImagePlugin

out = Path(__file__).resolve().parent.parent / "tests" / "metadata"
out.mkdir(exist_ok=True)
icc = ImageCms.ImageCmsProfile(ImageCms.createProfile("sRGB")).tobytes()
xmp = b'<?xpacket begin="\xef\xbb\xbf" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/></x:xmpmeta><?xpacket end="w"?>'
im = Image.new("RGB", (8, 4), (10, 120, 200))
exif = Image.Exif()
exif[0x0112] = 6
(out / "icc.bin").write_bytes(icc)
(out / "xmp.bin").write_bytes(xmp)
info = PngImagePlugin.PngInfo()
info.add_itxt("XML:com.adobe.xmp", xmp.decode("utf-8"))
for ext, kw in [
    ("jpg", {}),
    ("png", {"pnginfo": info}),
    ("webp", {}),
    ("tif", {"compression": "raw", "tiffinfo": {274: 6, 700: xmp}}),
]:
    extra = {"xmp": xmp} if ext in ("jpg", "webp") else {}
    if ext != "tif":
        extra["exif"] = exif
    im.save(out / f"tagged.{ext}", icc_profile=icc, **extra, **kw)

import shutil
import subprocess
import tempfile

if shutil.which("cjxl") and shutil.which("exiftool"):
    with tempfile.TemporaryDirectory() as d:
        im.save(Path(d) / "a.png")
        target = out / "tagged.jxl"
        subprocess.run(["cjxl", str(Path(d) / "a.png"), str(target), "-d", "0", "--quiet"], check=True)
        subprocess.run(
            ["exiftool", "-overwrite_original", "-m", "-q", "-Orientation#=6", "-XMP-dc:Title=hello", str(target)],
            check=False,
        )

if shutil.which("exiftool"):
    root = Path(__file__).resolve().parent.parent / "tests" / "corpus"
    for ext, folder in [("heic", "heif"), ("avif", "avif")]:
        source = next(iter(sorted((root / folder).glob(f"*420*.{ext}"))), None)
        if source is not None:
            target = out / f"tagged.{ext}"
            shutil.copy(source, target)
            subprocess.run(
                ["exiftool", "-overwrite_original", "-m", "-q", "-Orientation#=6", "-XMP-dc:Title=hello", str(target)],
                check=False,
            )
