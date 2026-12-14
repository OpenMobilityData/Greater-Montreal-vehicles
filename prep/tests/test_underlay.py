#!/usr/bin/env python
"""The optional satellite image of static/data/underlay/, checked with this file's own code against underlay.json,
outlines.json and outlines_fine.json, and, when they are given, against the images it was made from.

    python prep/tests/test_underlay.py
    python prep/tests/test_underlay.py --tci PATH/TO/first_TCI.tif PATH/TO/second_TCI.tif

--tci: the images given to prep_underlay.py (not in this repository). Without them the check that every point of
the 82 lies inside an image's footprint is not run, and the output says so. Limits stated here:
  u40                      at most U40_LIMIT bytes
  the 20 m tiles           at most T20_LIMIT bytes together
  the 10 m tiles           at most T10_LIMIT bytes together
  the rectangle            holds the bounds of the 82 (both outline files) and MARGIN_M around them
  a pixel « with image »   in the 40 m image, no pixel of the territory is darker than the lightening allows
                           (a pixel never written would be black; a lightened pixel is at least 255 x lightening,
                           less TOLERANCE for the lossy coding)

Needs numpy, shapely and Pillow with WebP; with --tci also rasterio.
"""
import argparse
import json
import sys
from pathlib import Path

import numpy as np
import shapely
from PIL import Image

REPO = Path(__file__).resolve().parents[2]
U40_LIMIT = 2_000_000
T20_LIMIT = 6_000_000
T10_LIMIT = 10_000_000
MARGIN_M = 5000
TOLERANCE = 12
CREDIT = "Contains modified Copernicus Sentinel data 2026"
TERMS = "Legal Notice on the use of Copernicus Sentinel Data and Service Information"
FIELDS = ["format", "signature", "what", "credit", "terms", "source", "scenes", "date", "crs", "units", "rectangle", "orientation",
          "image_format", "quality", "lightening", "lightening_rule", "resampling", "pixels_without_image", "u40", "t20", "t10"]

n_pass = 0


def ok(what):
    global n_pass
    n_pass += 1
    print(f"PASS  {what}", flush=True)


def fail(why):
    sys.exit(f"FAIL  {why}")


def decode_points(flat):
    return np.cumsum(np.asarray(flat, dtype=np.int64).reshape(-1, 2), axis=0)


def territory(outlines):
    polys = []
    for polygon in outlines["territory"]:
        rings = [decode_points(r) for r in polygon]
        polys.append(shapely.Polygon(rings[0], rings[1:]))
    return shapely.union_all(polys)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--data-dir", default=str(REPO / "static" / "data"))
    p.add_argument("--tci", nargs="+")
    args = p.parse_args()
    data = Path(args.data_dir)
    folder = data / "underlay"
    raw = (folder / "underlay.json").read_text(encoding="utf-8")
    u = json.loads(raw)

    # ---- the json's fields
    missing = [k for k in FIELDS if k not in u]
    if missing:
        fail(f"underlay.json lacks {missing}")
    if u["format"] != "greater-montreal-vehicles/underlay/1" or u["signature"] != "OpenMobilityData MTL":
        fail("format or signature")
    if u["credit"] != CREDIT or u["terms"] != TERMS:
        fail(f"credit or terms: {u['credit']!r}, {u['terms']!r}")
    if u["crs"] != "EPSG:32188" or u["units"] != "metre":
        fail("crs or units")
    if not (isinstance(u["scenes"], list) and u["scenes"] and all(u["date"].replace("-", "") in s for s in u["scenes"])):
        fail(f"the scenes {u['scenes']} and the date {u['date']}")
    if u["credit"][-4:] != u["date"][:4]:
        fail("the year of the credit is not the year of the image")
    if not 0 <= u["lightening"] < 1:
        fail("lightening")
    if not raw.endswith("\n") or ": " in raw.split('"what"')[0] or "/Users/" in raw or "/Volumes/" in raw or "/home/" in raw:
        fail("underlay.json: not compact, or an absolute path in it")
    ok(f"underlay.json: its {len(FIELDS)} fields, format, signature, credit « {u['credit']} », terms, scenes {u['scenes']} of {u['date']}; no absolute path")

    x0, y0, x1, y1 = u["rectangle"]
    ext = {"webp": "webp", "jpeg": "jpg"}[u["image_format"]]
    kind = {"webp": "WEBP", "jpeg": "JPEG"}[u["image_format"]]

    # ---- the rectangle covers the 82's bounds, with the margin
    for name in ("outlines.json", "outlines_fine.json"):
        o = json.loads((data / name).read_text(encoding="utf-8"))
        pts = np.vstack([decode_points(r) for polygon in o["territory"] for r in polygon])
        bx0, by0, bx1, by1 = pts[:, 0].min(), pts[:, 1].min(), pts[:, 0].max(), pts[:, 1].max()
        if not (bx0 - x0 >= MARGIN_M and by0 - y0 >= MARGIN_M and x1 - bx1 >= MARGIN_M and y1 - by1 >= MARGIN_M):
            fail(f"the rectangle {u['rectangle']} does not hold the 82 of {name} ({bx0}, {by0}, {bx1}, {by1}) and {MARGIN_M} m around them")
    ok(f"the rectangle {u['rectangle']} ({(x1 - x0) / 1000:g} x {(y1 - y0) / 1000:g} km) holds the bounds of the 82 (both outline files) and {MARGIN_M / 1000:g} km around them")

    # ---- the 40 m image
    w40 = u["u40"]
    path = folder / w40["file"]
    if w40["file"] != f"u40.{ext}" or not path.is_file():
        fail(f"no {w40['file']}")
    size40 = path.stat().st_size
    with Image.open(path) as im:
        if im.format != kind or im.mode != "RGB" or im.size != (w40["width"], w40["height"]):
            fail(f"{w40['file']}: {im.format}, {im.mode}, {im.size}")
        wide = np.asarray(im.convert("RGB"))
    m = w40["metres_per_pixel"]
    if (w40["width"] * m, w40["height"] * m) != (x1 - x0, y1 - y0) or m != 40 or size40 != w40["bytes"]:
        fail("the 40 m image does not cover the rectangle exactly, or its size is not the one stated")
    if size40 > U40_LIMIT:
        fail(f"{w40['file']}: {size40:,} bytes, over {U40_LIMIT:,}")
    ok(f"{w40['file']}: decodes ({kind}, RGB) at {w40['width']} x {w40['height']}, covers the rectangle at {m} m a pixel; {size40:,} bytes (limit {U40_LIMIT:,})")

    # ---- the tiles: 20 m, then 10 m
    def level(key, metres, limit):
        t = u[key]
        tp, tm = t["tile_pixels"], t["metres_per_pixel"]
        if tp != 512 or tm != metres or (t["width"] * tm, t["height"] * tm) != (x1 - x0, y1 - y0):
            fail(f"the grid of tiles does not cover the rectangle at {metres} m")
        if t["columns"] != -(-t["width"] // tp) or t["rows"] != -(-t["height"] // tp):
            fail(f"{key}: columns or rows")
        if t["name"] != f"{key}/{{col}}_{{row}}.{ext}":
            fail(f"{key}: the tiles' name {t['name']!r}")
        listed = {(c, r) for c, r, _, _ in t["tiles"]}
        if len(listed) != len(t["tiles"]) or listed != {(c, r) for c in range(t["columns"]) for r in range(t["rows"])}:
            fail(f"{key}: the list of tiles is not the whole grid, each tile once")
        on_disk = {f.name for f in (folder / key).iterdir()}
        total = 0
        mosaic = np.zeros((t["height"], t["width"], 3), np.uint8)
        for c, r, tw, th in t["tiles"]:
            name = t["name"].replace("{col}", str(c)).replace("{row}", str(r))
            f = folder / name
            if not f.is_file():
                fail(f"no file {name}")
            want = (min(tp, t["width"] - c * tp), min(tp, t["height"] - r * tp))
            with Image.open(f) as im:
                if im.format != kind or im.mode != "RGB" or im.size != (tw, th) or (tw, th) != want:
                    fail(f"{name}: {im.format}, {im.mode}, {im.size}; stated {tw} x {th}; the grid wants {want}")
                a = np.asarray(im.convert("RGB"))
            mosaic[r * tp:r * tp + th, c * tp:c * tp + tw] = a
            total += f.stat().st_size
            on_disk.discard(Path(name).name)
        if on_disk:
            fail(f"files in {key}/ that the json does not list: {sorted(on_disk)[:5]}")
        if total != t["bytes"]:
            fail(f"{key}: the tiles' bytes are not the number stated")
        if total > limit:
            fail(f"the {metres} m tiles: {total:,} bytes together, over {limit:,}")
        full = sum(1 for _, _, tw, th in t["tiles"] if (tw, th) == (tp, tp))
        ok(f"{key}: {len(t['tiles'])} tiles listed ({t['columns']} x {t['rows']}), each exists and decodes at its stated size ({full} of 512 x 512, {len(t['tiles']) - full} narrower on the last column or row), none unlisted; {total:,} bytes together (limit {limit:,})")
        return t, mosaic

    def halved(a):
        h2, w2 = a.shape[0] // 2, a.shape[1] // 2
        return a[:h2 * 2, :w2 * 2].reshape(h2, 2, w2, 2, 3).astype(np.float32).mean(axis=(1, 3))

    t, mosaic = level("t20", 20, T20_LIMIT)
    t10, mosaic10 = level("t10", 10, T10_LIMIT)
    if (t10["width"], t10["height"]) != (2 * t["width"], 2 * t["height"]) or not 1 <= t10.get("quality", 0) <= 100:
        fail("the 10 m level is not twice the 20 m level in pixels, or states no quality")
    if sorted(f.name for f in folder.iterdir()) != sorted(["underlay.json", w40["file"], "t20", "t10"]):
        fail(f"the folder holds something else: {sorted(f.name for f in folder.iterdir())}")
    diff10 = np.abs(halved(mosaic10) - mosaic.astype(np.float32))
    if diff10.mean() > 2.5 or mosaic10.max(axis=2).min() < 255 * u["lightening"] - TOLERANCE:
        fail(f"the 10 m tiles, averaged to 20 m, differ from the 20 m tiles by {diff10.mean():.2f} levels on average, or a pixel of them is darker than a lightened pixel can be ({mosaic10.max(axis=2).min()})")
    ok(f"the 10 m tiles put together and averaged to 20 m are the 20 m tiles (mean difference {diff10.mean():.2f} of 255 levels, lossy coding); their darkest pixel: {mosaic10.max(axis=2).min()}; the folder holds nothing else")

    # ---- the tiles and the 40 m image are the same picture
    half = halved(mosaic)
    diff = np.abs(half - wide.astype(np.float32))
    if diff.mean() > 2.5:
        fail(f"the 20 m tiles, averaged to 40 m, differ from the 40 m image by {diff.mean():.2f} levels on average")
    ok(f"the 20 m tiles put together and averaged to 40 m are the 40 m image (mean difference {diff.mean():.2f} of 255 levels, lossy coding)")

    # ---- no pixel of the 82's territory is without image
    if u["pixels_without_image"] != 0:
        fail(f"underlay.json states {u['pixels_without_image']} pixels without image")
    fine = json.loads((data / "outlines_fine.json").read_text(encoding="utf-8"))
    land = territory(fine)
    yy, xx = np.mgrid[0:w40["height"], 0:w40["width"]]
    cx, cy = x0 + (xx + 0.5) * m, y1 - (yy + 0.5) * m
    inside = shapely.contains_xy(land, cx.ravel(), cy.ravel()).reshape(cx.shape)
    floor = 255 * u["lightening"] - TOLERANCE
    darkest = wide.max(axis=2)[inside]
    if darkest.min() < floor:
        fail(f"{int((darkest < floor).sum())} pixels of the territory are darker than a lightened pixel can be ({darkest.min()} < {floor:.0f}): no image there?")
    everywhere = wide.max(axis=2).min()
    if everywhere < floor:
        fail(f"a pixel of the rectangle is darker than a lightened pixel can be ({everywhere} < {floor:.0f})")
    ok(f"no pixel of the 82's territory is without image: {int(inside.sum()):,} pixels of 40 m inside the territory, the darkest at {darkest.min()} (a lightened pixel is at least {255 * u['lightening']:.0f}); the whole rectangle: {everywhere}; the json states 0 pixels without image")

    # ---- with the images: every point of the territory's outline lies inside an image's footprint
    if args.tci:
        import rasterio
        from rasterio.warp import transform
        ring_pts = np.vstack([decode_points(r) for polygon in fine["territory"] for r in polygon])
        corners = np.array([[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
        pts = np.vstack([ring_pts, corners])
        covered = np.zeros(len(pts), bool)
        names = []
        for f in args.tci:
            with rasterio.open(f) as src:
                names.append(Path(f).name)
                if not any(s in Path(f).name for s in u["scenes"]):
                    fail(f"{Path(f).name} is not one of the scenes of underlay.json")
                sx, sy = transform("EPSG:32188", src.crs, pts[:, 0].tolist(), pts[:, 1].tolist())
                b = src.bounds
                covered |= (np.array(sx) >= b.left) & (np.array(sx) <= b.right) & (np.array(sy) >= b.bottom) & (np.array(sy) <= b.top)
        if not covered.all():
            fail(f"{int((~covered).sum())} points of the territory's outline or corners of the rectangle lie outside the images {names}")
        ok(f"with the images: the {len(ring_pts):,} points of the territory's outline and the rectangle's four corners lie inside the footprint of one of {names}")
    else:
        print("NOT RUN  every point of the territory inside an image's footprint (give --tci)", flush=True)

    print(f"{n_pass} checks passed")


if __name__ == "__main__":
    main()
