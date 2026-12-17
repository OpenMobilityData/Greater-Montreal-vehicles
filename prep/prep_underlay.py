#!/usr/bin/env python
"""The optional satellite image under the map: static/data/underlay/ (see prep/FORMAT.md, section 6).

    python prep/prep_underlay.py --tci PATH/TO/first_TCI.tif PATH/TO/second_TCI.tif

--tci: the Sentinel-2 Level-2A true-colour images (bands 4, 3, 2; 8 bits; 10 m; cloud-optimized GeoTIFF) that
together cover the 82 municipalities. They are not in this repository. Where two images overlap the first one given
is used. A file's scene identifier is its name less « _TCI.tif » (or give --scene-ids), and the date of the image is
read from the identifier.

What it writes, all north up in EPSG:32188 (the app turns the map itself), over the rectangle « the 82 plus
--margin-km », grown to whole multiples of 80 m:
  u40.<ext>              one image at 40 m a pixel
  t20/<col>_<row>.<ext>  tiles of 512 pixels at 20 m a pixel (the last column and the last row are narrower)
  t10/<col>_<row>.<ext>  tiles of 512 pixels at 10 m a pixel, the images' own pixel (the same; --quality-t10)
  underlay.json          the rectangle, the pixel sizes, the tile grid, the tiles that exist, the scenes, the credit

The image is lightened toward white before it is written (--lighten, 0.7: value + (255 - value) x 0.7), so that the
dots keep the contrast they have on the plain ground; the files hold the lightened image.

The program stops if a pixel of the rectangle lies outside every image (the app feathers the image at the rectangle's edge with a
rule of its own, and the files carry no transparency). It downloads nothing. Needs rasterio, numpy and Pillow with
WebP. The images are read once and held in memory; nothing else is written.
"""
import argparse
import io
import json
import re
import sys
from pathlib import Path

import numpy as np

REPO = Path(__file__).resolve().parents[1]
FORMAT = "greater-montreal-vehicles/underlay/1"
SIGNATURE = "OpenMobilityData MTL"
CRS = "EPSG:32188"
TERMS = "Legal Notice on the use of Copernicus Sentinel Data and Service Information"
SOURCE_M = 10          # the images' own pixel, and the size of the mosaic
WIDE_M = 40
TILE_M = 20
FINE_M = 10            # the second level of tiles: the mosaic itself, lightened
TILE_PX = 512
SNAP_M = 80            # the rectangle's sides are whole multiples of this (so 10, 20 and 40 m pixels share their edges)


def decode_points(flat):
    return np.cumsum(np.asarray(flat, dtype=np.int64).reshape(-1, 2), axis=0)


def territory_bounds(outlines):
    pts = np.vstack([decode_points(ring) for polygon in outlines["territory"] for ring in polygon])
    return int(pts[:, 0].min()), int(pts[:, 1].min()), int(pts[:, 0].max()), int(pts[:, 1].max())


def rectangle(bounds, margin_m):
    x0, y0, x1, y1 = bounds
    down = lambda v: int((v - margin_m) // SNAP_M * SNAP_M)
    up = lambda v: int(-((-(v + margin_m)) // SNAP_M) * SNAP_M)
    return down(x0), down(y0), up(x1), up(y1)


def mosaic(paths, rect):
    """The images warped to EPSG:32188 at 10 m over the rectangle (cubic), the first image first; the pixels that
    lie inside an image's footprint; and how many of those are 0 in all three colours (in these files 0 also
    means « no data »: such a pixel stays black)."""
    import rasterio
    from rasterio.features import rasterize
    from rasterio.transform import from_origin
    from rasterio.warp import Resampling, reproject, transform

    x0, y0, x1, y1 = rect
    w, h = (x1 - x0) // SOURCE_M, (y1 - y0) // SOURCE_M
    grid = from_origin(x0, y1, SOURCE_M, SOURCE_M)
    out = np.zeros((3, h, w), np.uint8)
    valid = np.zeros((h, w), bool)
    for path in paths:
        with rasterio.open(path) as src:
            if src.count < 3 or src.dtypes[0] != "uint8":
                sys.exit(f"{Path(path).name}: not a three-band 8-bit image")
            print(f"  {Path(path).name}: {src.crs}, {src.res[0]:g} m, {src.width} x {src.height}", flush=True)
            dst = np.zeros((3, h, w), np.uint8)
            # the open bands are warped (not an array in memory: with some builds of GDAL that returns nothing)
            reproject(rasterio.band(src, [1, 2, 3]), dst, dst_transform=grid, dst_crs=CRS,
                      resampling=Resampling.cubic, src_nodata=0, dst_nodata=0)
            # the image's footprint: its frame less two of its pixels, its sides cut into 200 pieces, in EPSG:32188
            b, inset = src.bounds, 2 * src.res[0]
            t = np.linspace(0.0, 1.0, 201)[:-1]
            left, right, bottom, top = b.left + inset, b.right - inset, b.bottom + inset, b.top - inset
            xs = np.concatenate([left + (right - left) * t, np.full(200, right), right - (right - left) * t, np.full(200, left)])
            ys = np.concatenate([np.full(200, top), top - (top - bottom) * t, np.full(200, bottom), bottom + (top - bottom) * t])
            fx, fy = transform(src.crs, CRS, xs.tolist(), ys.tolist())
        ring = list(zip(fx, fy))
        inside = rasterize([{"type": "Polygon", "coordinates": [ring + ring[:1]]}], out_shape=(h, w), transform=grid, fill=0, dtype="uint8").astype(bool)
        take = inside & ~valid
        out[:, take] = dst[:, take]
        valid |= inside
        print(f"    pixels taken from it: {int(take.sum()):,}", flush=True)
    black = int((valid & (out.max(axis=0) == 0)).sum())
    return np.moveaxis(out, 0, -1), valid, black


def lighten_and_shrink(img10, factor, lighten):
    """The mean of each block of factor x factor pixels, lightened toward white, in 8 bits."""
    h, w = img10.shape[0] // factor, img10.shape[1] // factor
    a = img10[: h * factor, : w * factor].reshape(h, factor, w, factor, 3).astype(np.float32).mean(axis=(1, 3))
    a += (255.0 - a) * lighten
    return np.clip(np.rint(a), 0, 255).astype(np.uint8)


def tile_level(level, m, out, sub, ext, fmt, quality):
    """Write a level's tiles of TILE_PX pixels in out/sub/ and return its entry of underlay.json."""
    h, w = level.shape[:2]
    cols, rows = -(-w // TILE_PX), -(-h // TILE_PX)
    tiles, total = [], 0
    for row in range(rows):
        for col in range(cols):
            part = level[row * TILE_PX:(row + 1) * TILE_PX, col * TILE_PX:(col + 1) * TILE_PX]
            blob = encode(np.ascontiguousarray(part), fmt, quality)
            (out / sub / f"{col}_{row}.{ext}").write_bytes(blob)
            tiles.append([col, row, int(part.shape[1]), int(part.shape[0])])
            total += len(blob)
    print(f"{sub}: {len(tiles)} tiles ({cols} x {rows}), {total:,} bytes", flush=True)
    return {
        "name": f"{sub}/{{col}}_{{row}}.{ext}",
        "metres_per_pixel": m,
        "tile_pixels": TILE_PX,
        "width": int(w),
        "height": int(h),
        "columns": cols,
        "rows": rows,
        "origin": "column 0 is the western edge of the rectangle, row 0 its northern edge",
        "tiles": tiles,
        "bytes": total,
    }


def encode(a, fmt, quality):
    from PIL import Image

    b = io.BytesIO()
    if fmt == "webp":
        Image.fromarray(a).save(b, "WEBP", quality=quality, method=6)
    else:
        Image.fromarray(a).save(b, "JPEG", quality=quality, optimize=True, progressive=True, subsampling=0 if quality >= 90 else 2)
    return b.getvalue()


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--tci", nargs="+", required=True, help="the true-colour images, the preferred one first")
    p.add_argument("--scene-ids", nargs="+", help="the scenes' identifiers, if the file names do not give them")
    p.add_argument("--data-dir", default=str(REPO / "static" / "data"), help="where outlines_fine.json is")
    p.add_argument("--out", default=None, help="the folder to write (by default DATA_DIR/underlay)")
    p.add_argument("--margin-km", type=float, default=5.0)
    p.add_argument("--lighten", type=float, default=0.7, help="the share of the way to white (0: the image as it is)")
    p.add_argument("--format", choices=["webp", "jpeg"], default="webp")
    p.add_argument("--quality", type=int, default=90)
    p.add_argument("--quality-t10", type=int, default=None, help="the quality of the 10 m tiles (by default, --quality)")
    p.add_argument("--sizes-only", action="store_true", help="print what the files would weigh in both formats at a few qualities, lightened and not; write nothing")
    args = p.parse_args()

    data = Path(args.data_dir)
    out = Path(args.out) if args.out else data / "underlay"
    outlines = json.loads((data / "outlines_fine.json").read_text(encoding="utf-8"))
    bounds = territory_bounds(outlines)
    rect = rectangle(bounds, args.margin_km * 1000.0)
    x0, y0, x1, y1 = rect
    print(f"the 82: {bounds}; the rectangle: {rect} = {(x1 - x0) / 1000:.2f} x {(y1 - y0) / 1000:.2f} km", flush=True)

    ids = args.scene_ids or [re.sub(r"_TCI\.tif$", "", Path(f).name) for f in args.tci]
    if len(ids) != len(args.tci):
        sys.exit("--scene-ids: one identifier for each image")
    dates = set()
    for i in ids:
        m = re.search(r"_(20\d{2})(\d{2})(\d{2})_", i)
        if not m:
            sys.exit(f"no date in the scene identifier {i!r}: give --scene-ids")
        dates.add("-".join(m.groups()))
    if len(dates) != 1:
        sys.exit(f"the images are of different dates: {sorted(dates)}")
    date = dates.pop()
    satellites = sorted({{"S2A": "Sentinel-2A", "S2B": "Sentinel-2B", "S2C": "Sentinel-2C"}.get(i[:3], "Sentinel-2") for i in ids})

    img10, valid, black = mosaic(args.tci, rect)
    missing = int((~valid).sum())
    print(f"mosaic at {SOURCE_M} m: {img10.shape[1]} x {img10.shape[0]}; pixels outside every image: {missing}; pixels inside an image that are 0 in all three colours: {black}", flush=True)
    if missing:
        sys.exit("the images do not cover the rectangle: the files carry no transparency (use a smaller --margin-km, or other images)")

    if args.sizes_only:
        for lighten in (0.0, args.lighten):
            wide, fine = lighten_and_shrink(img10, WIDE_M // SOURCE_M, lighten), lighten_and_shrink(img10, TILE_M // SOURCE_M, lighten)
            own = lighten_and_shrink(img10, FINE_M // SOURCE_M, lighten)
            for fmt, q in (("jpeg", 70), ("jpeg", 85), ("jpeg", 92), ("webp", 70), ("webp", 82), ("webp", 85), ("webp", 90)):
                n40 = len(encode(wide, fmt, q))
                n20 = sum(len(encode(fine[r:r + TILE_PX, c:c + TILE_PX], fmt, q)) for r in range(0, fine.shape[0], TILE_PX) for c in range(0, fine.shape[1], TILE_PX))
                n10 = sum(len(encode(np.ascontiguousarray(own[r:r + TILE_PX, c:c + TILE_PX]), fmt, q)) for r in range(0, own.shape[0], TILE_PX) for c in range(0, own.shape[1], TILE_PX))
                print(f"lightening {lighten:g}  {fmt:4} quality {q}: u40 {n40:>9,} bytes; the 20 m tiles {n20:>10,} bytes; the 10 m tiles {n10:>10,} bytes", flush=True)
        return

    ext = "webp" if args.format == "webp" else "jpg"
    quality10 = args.quality if args.quality_t10 is None else args.quality_t10
    (out / "t20").mkdir(parents=True, exist_ok=True)
    (out / "t10").mkdir(parents=True, exist_ok=True)
    for old in list(out.glob("u40.*")) + list((out / "t20").glob("*")) + list((out / "t10").glob("*")):
        old.unlink()

    wide = lighten_and_shrink(img10, WIDE_M // SOURCE_M, args.lighten)
    blob = encode(wide, args.format, args.quality)
    (out / f"u40.{ext}").write_bytes(blob)
    u40 = {"file": f"u40.{ext}", "metres_per_pixel": WIDE_M, "width": int(wide.shape[1]), "height": int(wide.shape[0]), "bytes": len(blob)}
    print(f"u40.{ext}: {wide.shape[1]} x {wide.shape[0]}, {len(blob):,} bytes", flush=True)

    t20 = tile_level(lighten_and_shrink(img10, TILE_M // SOURCE_M, args.lighten), TILE_M, out, "t20", ext, args.format, args.quality)
    t10 = tile_level(lighten_and_shrink(img10, FINE_M // SOURCE_M, args.lighten), FINE_M, out, "t10", ext, args.format, quality10)
    t10["quality"] = quality10

    doc = {
        "format": FORMAT,
        "signature": SIGNATURE,
        "what": "an optional image of the ground for the map of dots, on by default (a switch on the map): one image at 40 m a pixel and tiles of 512 pixels at 20 m and at 10 m a pixel, "
                "north up, lightened toward white; made from Copernicus Sentinel-2 true-colour images",
        "credit": f"Contains modified Copernicus Sentinel data {date[:4]}",
        "terms": TERMS,
        "source": f"Copernicus Sentinel-2 ({', '.join(satellites)}), Level-2A true-colour image (bands 4, 3, 2), 10 m a pixel; the images are not in this repository",
        "scenes": ids,
        "date": date,
        "crs": CRS,
        "units": "metre",
        "rectangle": [x0, y0, x1, y1],
        "rectangle_rule": f"the bounds of the 82 together (outlines_fine.json) plus {args.margin_km:g} km, grown to whole multiples of {SNAP_M} m",
        "orientation": "north up: the first row of pixels is the northern edge, the first column the western edge",
        "image_format": args.format,
        "quality": args.quality,
        "lightening": args.lighten,
        "lightening_rule": "each of the three colour values v (0 to 255) is written as v + (255 - v) x lightening, after the pixels are averaged",
        "resampling": f"warped to {CRS} at {SOURCE_M} m (cubic); a 20 m or 40 m pixel is the mean of its 4 or 16 pixels of {SOURCE_M} m, a 10 m pixel is the warped pixel",
        "pixels_without_image": missing,
        "pixels_black_in_the_images": black,
        "u40": u40,
        "t20": t20,
        "t10": t10,
    }
    (out / "underlay.json").write_text(json.dumps(doc, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8")
    print(f"underlay.json written in {out.name}/", flush=True)


if __name__ == "__main__":
    main()
