#!/usr/bin/env python3
"""Draws the app icon: the prototype's mark, a white bold "O" on a square with rounded corners
filled with a 135° gradient from #6E5BF0 to #C45BD8 (the sign-in screen's logo; prototype
app.css `.ws .logo`: 7 px corners on 26 px, a 13 px letter).

Writes, beside this script, in icons/:
  icon-1024.png   the macOS picture: the square on Apple's grid (824 px in 1024) with Apple's
                  continuous corners (0.225 of the side), no shadow or outline. macOS 26 shows
                  such an icon as it is and puts others in a gray box (the Mac app found this:
                  Sources/OpenBoard/AppIconArt.swift, AppIconBundleArt).
  AppIcon.icns    macOS, 16 to 1024 px, from that picture
  app.ico         Windows, 16 to 256 px, the prototype's square filling each size

Each size is drawn at 4x and scaled down, so small sizes stay sharp. Needs Pillow:
  python3 -m pip install pillow && python3 packaging/make-icons.py
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
FONT = HERE.parent / "crates/ob-app/assets/fonts/IBMPlexSansArabic-Bold.ttf"
OUT = HERE / "icons"
FROM, TO = (0x6E, 0x5B, 0xF0), (0xC4, 0x5B, 0xD8)
CORNER = 7 / 26  # of the square's side
LETTER = 13 / 26  # font size, of the square's side
SCALE = 4


def gradient(side: int) -> Image.Image:
    """CSS linear-gradient(135deg, FROM, TO) on a side x side square: FROM at the top left
    corner, TO at the bottom right, even along the diagonal."""
    ramp = Image.new("RGB", (2 * side - 1, 1))
    for i in range(2 * side - 1):
        t = i / (2 * side - 2)
        ramp.putpixel((i, 0), tuple(round(a + (b - a) * t) for a, b in zip(FROM, TO)))
    # Pixel (x, y) takes the ramp at x + y.
    out = Image.new("RGB", (side, side))
    for y in range(side):
        out.paste(ramp.crop((y, 0, y + side, 1)).resize((side, 1)), (0, y))
    return out


# Apple's continuous corner (as UIBezierPath and SwiftUI draw it): one corner from the top edge to
# the right edge, in units of the corner radius measured from the corner, as Bezier segments
# (control, control, end). The curve starts 1.52866483 radii from the corner.
CONTINUOUS = [
    ((1.08849323, 0.0), (0.86840689, 0.0), (0.66993427, 0.06549600)),
    ((0.43057451, 0.12730200), (0.12730129, 0.43057528), (0.06549569, 0.66993493)),
    ((0.0, 0.86840689), (0.0, 1.08849323), (0.0, 1.52866483)),
]


def continuous_square(side: float, radius: float, steps: int = 24) -> list:
    """The outline of a side x side square with continuous corners, clockwise from the top left."""
    def bezier(p0, p1, p2, p3):
        return [
            tuple((1 - t) ** 3 * a + 3 * (1 - t) ** 2 * t * b + 3 * (1 - t) * t**2 * c + t**3 * d
                  for a, b, c, d in zip(p0, p1, p2, p3))
            for t in (i / steps for i in range(1, steps + 1))
        ]

    # The top right corner with the corner at (0, 0), x to the left and y down, in radii.
    corner = [(1.52866483, 0.0)]
    for c1, c2, end in CONTINUOUS:
        corner += bezier(corner[-1], c1, c2, end)
    points = []
    # Turn it for each corner: (x, y) from the corner, with the edge directions of that corner.
    for cx, cy, dx, dy, swap in [
        (side, 0, -1, 1, False),  # top right: along the top edge, then down the right edge
        (side, side, -1, -1, True),  # bottom right
        (0, side, 1, -1, False),  # bottom left
        (0, 0, 1, 1, True),  # top left
    ]:
        for x, y in corner:
            if swap:
                x, y = y, x
            points.append((cx + dx * x * radius, cy + dy * y * radius))
    return points


def mark(side: int, apple: bool = False) -> Image.Image:
    """The mark alone, side x side, drawn at SCALE x and scaled down: the prototype's square, or
    with Apple's continuous corners for macOS."""
    big = side * SCALE
    tile = gradient(big).convert("RGBA")
    shape = Image.new("L", (big, big), 0)
    if apple:
        ImageDraw.Draw(shape).polygon(continuous_square(big, big * 0.225), fill=255)
    else:
        ImageDraw.Draw(shape).rounded_rectangle((0, 0, big - 1, big - 1), radius=round(big * CORNER), fill=255)
    tile.putalpha(shape)
    draw = ImageDraw.Draw(tile)
    font = ImageFont.truetype(str(FONT), round(big * LETTER))
    left, top, right, bottom = draw.textbbox((0, 0), "O", font=font)
    # The letter's ink in the middle of the square.
    draw.text(((big - (right - left)) / 2 - left, (big - (bottom - top)) / 2 - top), "O", font=font, fill="white")
    return tile.resize((side, side), Image.LANCZOS)


def mac_picture(side: int = 1024) -> Image.Image:
    """Apple's grid: the square is 824/1024 of the picture, centred, with nothing around it."""
    body = round(side * 824 / 1024)
    out = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    out.alpha_composite(mark(body, apple=True), ((side - body) // 2, (side - body) // 2))
    return out


def main() -> None:
    OUT.mkdir(exist_ok=True)
    big = mac_picture(1024)
    big.save(OUT / "icon-1024.png", optimize=True)
    mac_sizes = [16, 32, 64, 128, 256, 512, 1024]
    big.save(OUT / "AppIcon.icns", append_images=[mac_picture(s) for s in mac_sizes if s != 1024])
    win_sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
    windows = [mark(s) for s in win_sizes]
    windows[-1].save(OUT / "app.ico", sizes=[(s, s) for s in win_sizes], append_images=windows[:-1])


if __name__ == "__main__":
    main()
