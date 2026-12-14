#!/usr/bin/env python3
"""The picture shown with a link to the application on a social network.

1200 x 630 pixels: a band with the title and the signature, and under it the
map of the application's own saved picture.

The input is a picture saved by the application itself (the button « Save
image » of the Map tab), in English, at the end of 2025, at the view the
application opens with, the satellite image OFF, from a window about 2.2
times as wide as the map is high (the picture this file was made for: a
window of 1760 x 680 at two device pixels a point, which gives a map of
2788 x 1254 pixels). This program finds the map in that picture (the part
between the two white strips of text), reduces it to the width of the
preview, and sets the band above it.

  python3 scripts/make_preview.py SAVED_PICTURE.png
  python3 scripts/make_preview.py SAVED_PICTURE.png --font A_BOLD_FONT.ttf --font-regular A_FONT.ttf

Writes static/preview.png and prints its size. It stops if the file is over
300,000 bytes or if the map found does not have the shape expected.

Needs Pillow.
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "static" / "preview.png"

WIDTH, HEIGHT = 1200, 630
BAND = 90  # the band of the title; the map takes the rest
TITLE = "Cars in Greater Montréal, 1899–2025"
SIGNATURE = "OpenMobilityData MTL"
INK = "#222222"
MUTED = "#555555"
RULE = "#cfcfcf"
MAX_BYTES = 300_000

# fonts looked for when none is named: a bold sans serif and its regular
BOLD_FONTS = (
    "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
)
REGULAR_FONTS = (
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
)


def font(named, candidates, size):
    for path in ([named] if named else candidates):
        if Path(path).is_file():
            return ImageFont.truetype(path, size)
    sys.exit("No font found: name one with --font and --font-regular")


def map_window(picture):
    """The rows of the map in a saved picture: between the white strips of text.

    A row of a strip is almost all white (its text is short); a row of the
    map is not (the ground outside the 82 municipalities is tinted).
    """
    grey = picture.convert("L")
    width, height = grey.size
    data = grey.tobytes()

    def is_strip(y):
        row = data[y * width:(y + 1) * width]
        return row.count(255) > 0.80 * width

    rows = [y for y in range(height) if not is_strip(y)]
    # the longest run of rows that are not strip rows
    best, start, previous = (0, 0), None, None
    for y in rows + [None]:
        if start is None:
            start = y
        elif y is None or y != previous + 1:
            if previous - start + 1 > best[1] - best[0]:
                best = (start, previous + 1)
            start = y
        previous = y
    return best


def main(argv):
    args = {"--font": None, "--font-regular": None}
    rest = []
    i = 0
    while i < len(argv):
        if argv[i] in args and i + 1 < len(argv):
            args[argv[i]] = argv[i + 1]
            i += 2
        else:
            rest.append(argv[i])
            i += 1
    if len(rest) != 1:
        sys.exit(__doc__)
    picture = Image.open(rest[0]).convert("RGB")
    top, bottom = map_window(picture)
    window = picture.crop((0, top, picture.width, bottom))
    print(f"the saved picture: {picture.width} x {picture.height}; the map found: rows {top} to {bottom} ({window.width} x {window.height})")

    # the map, reduced to the width of the preview; its height must be the room under the band (a few pixels apart)
    room = HEIGHT - BAND
    scaled_h = round(window.height * WIDTH / window.width)
    if abs(scaled_h - room) > 8:
        sys.exit(f"The map would be {WIDTH} x {scaled_h}: {room} pixels of height are wanted (see the window named at the top of this file)")
    scaled = window.resize((WIDTH, scaled_h), Image.LANCZOS)

    preview = Image.new("RGB", (WIDTH, HEIGHT), "#ffffff")
    # a map a little too high is cut evenly; one a little too low is set at the bottom, the band grows
    cut = max(0, scaled_h - room) // 2
    scaled = scaled.crop((0, cut, WIDTH, min(scaled_h, cut + room)))
    preview.paste(scaled, (0, HEIGHT - scaled.height))
    draw = ImageDraw.Draw(preview)
    band = HEIGHT - scaled.height
    draw.line((0, band - 1, WIDTH, band - 1), fill=RULE, width=1)
    bold = font(args["--font"], BOLD_FONTS, 40)
    regular = font(args["--font-regular"], REGULAR_FONTS, 24)
    draw.text((28, band / 2), TITLE, font=bold, fill=INK, anchor="lm")
    draw.text((WIDTH - 28, band / 2 + 4), SIGNATURE, font=regular, fill=MUTED, anchor="rm")
    if draw.textlength(TITLE, font=bold) + draw.textlength(SIGNATURE, font=regular) + 28 * 3 > WIDTH:
        sys.exit("The title and the signature do not fit the band")

    preview.save(OUT, optimize=True)
    if OUT.stat().st_size > MAX_BYTES:
        # fewer colours: the picture has few (a ground, a grey, a navy, the text)
        preview.quantize(colors=128, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).save(OUT, optimize=True)
        print("written with 128 colours (the full-colour file was over the limit)")
    size = OUT.stat().st_size
    print(f"static/preview.png: {WIDTH} x {HEIGHT}, {size} bytes")
    if size > MAX_BYTES:
        sys.exit(f"Over {MAX_BYTES} bytes")


if __name__ == "__main__":
    main(sys.argv[1:])
