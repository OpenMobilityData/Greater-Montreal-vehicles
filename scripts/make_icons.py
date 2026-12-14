#!/usr/bin/env python3
"""The application's icon: nine dots on the map's light ground.

Seven dots in the navy of the dots of the map, one in the orange of the
hybrids and one in the green of the battery-electric vehicles, on the grey
of the land of the map. No letter, no place.

Writes, from one description of the drawing:

  static/favicon.svg            the icon of the browser's tab
  static/apple-touch-icon.png   180 x 180, for a phone's home screen

  python3 scripts/make_icons.py            writes the two files
  python3 scripts/make_icons.py --look DIR also writes the drawing at 16, 32
                                           and 180 pixels into DIR, to look at

Needs Pillow for the PNG files.
"""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# the colours of the application (src/map/gl.rs and the fuel classes of values.json)
GROUND = "#eeeeee"
NAVY = "#1b3a6b"
ORANGE = "#f47230"
GREEN = "#00b894"

# the drawing, on a square of 32 units: three rows of three dots
SIZE = 32
RADIUS = 3.7
CENTRES = (7.0, 16.0, 25.0)
# (row, column) of the two dots that are not navy
COLOURED = {(0, 2): ORANGE, (2, 1): GREEN}


def dots():
    """The nine dots: (x, y, colour), row by row."""
    return [(CENTRES[c], CENTRES[r], COLOURED.get((r, c), NAVY)) for r in range(3) for c in range(3)]


def svg():
    """The icon as an SVG document, with rounded corners."""
    lines = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {SIZE} {SIZE}">',
        f'  <rect width="{SIZE}" height="{SIZE}" rx="6" fill="{GROUND}"/>',
    ]
    for x, y, colour in dots():
        lines.append(f'  <circle cx="{x:g}" cy="{y:g}" r="{RADIUS:g}" fill="{colour}"/>')
    lines.append("</svg>")
    return "\n".join(lines) + "\n"


def png(pixels, rounded):
    """The same drawing as an image `pixels` wide (drawn four times larger, then reduced)."""
    from PIL import Image, ImageDraw

    over = 4
    n = pixels * over
    k = n / SIZE
    image = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    if rounded:
        draw.rounded_rectangle((0, 0, n - 1, n - 1), radius=6 * k, fill=GROUND)
    else:
        # a home-screen icon: the phone cuts the corners itself
        draw.rectangle((0, 0, n, n), fill=GROUND)
    for x, y, colour in dots():
        draw.ellipse(((x - RADIUS) * k, (y - RADIUS) * k, (x + RADIUS) * k, (y + RADIUS) * k), fill=colour)
    image = image.resize((pixels, pixels), Image.LANCZOS)
    return image if rounded else image.convert("RGB")


def main(argv):
    look = None
    if len(argv) == 2 and argv[0] == "--look":
        look = Path(argv[1])
    elif argv:
        sys.exit(__doc__)
    static = ROOT / "static"
    (static / "favicon.svg").write_text(svg(), encoding="utf-8")
    png(180, rounded=False).save(static / "apple-touch-icon.png", optimize=True)
    for name in ("favicon.svg", "apple-touch-icon.png"):
        print(f"static/{name}: {(static / name).stat().st_size} bytes")
    if look is not None:
        look.mkdir(parents=True, exist_ok=True)
        for pixels in (16, 32, 180):
            png(pixels, rounded=True).save(look / f"icon_{pixels}.png")
        print(f"the drawing at 16, 32 and 180 pixels: {look}")


if __name__ == "__main__":
    main(sys.argv[1:])
