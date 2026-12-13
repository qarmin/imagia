"""Writes tests/animation/{keep,clear}.{gif,png,webp}: five 16x12 frames, frame i has a 4x4 square at x = 3*i, either
drawn on top of the previous squares ("keep") or alone ("clear"); the files are saved with disposal none and background. Needs Pillow."""

from pathlib import Path

from PIL import Image, ImageDraw

out = Path(__file__).resolve().parent.parent / "tests" / "animation"
out.mkdir(exist_ok=True)
frames = []
for i in range(5):
    im = Image.new("RGBA", (16, 12), (0, 0, 0, 0))
    ImageDraw.Draw(im).rectangle((3 * i, 2, 3 * i + 3, 5), fill=(255, 40 * i, 0, 255))
    frames.append(im)
delays = [100, 150, 80, 200, 50]
for name, disposal in (("keep", 0), ("clear", 2)):
    stack = frames
    if name == "keep":
        stack = [frames[0]]
        for frame in frames[1:]:
            stack.append(Image.alpha_composite(stack[-1], frame))
    stack[0].save(
        out / f"{name}.gif",
        save_all=True,
        append_images=stack[1:],
        duration=delays,
        loop=0,
        disposal=disposal,
        transparency=0,
    )
    stack[0].save(
        out / f"{name}.png", save_all=True, append_images=stack[1:], duration=delays, loop=0, disposal=disposal, blend=0
    )
    stack[0].save(out / f"{name}.webp", save_all=True, append_images=stack[1:], duration=delays, loop=0, lossless=True)
