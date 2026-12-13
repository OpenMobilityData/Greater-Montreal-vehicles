#!/usr/bin/env python
"""prep_outlines.py: the outlines of the map, static/data/outlines.json (coarse, first load) and
static/data/outlines_fine.json (loaded on zooming in).

Each file holds, in EPSG:32188 (metres), whole metres, delta-encoded (prep/FORMAT.md):
  municipalities  the 82 municipalities of the Communauté métropolitaine de Montréal, with code, name and part
                  (island = the island of Montréal, laval = Laval, ring = the 65 others). Their polygons include
                  the water inside their limits: the water is drawn over them.
  territory       the union of the 82 (its boundary is the outline of the territory drawn by the video)
  outside         the frame less the 82: what lies outside the territory. Drawn under the water, it is the land
                  outside the 82 that the video tints in its close views.
  water           water polygons inside the frame

None of the three input files is in this repository:
  --municipalities  GeoParquet of the 82 municipal polygons (columns muni_code, muni_name, part, geometry):
                    Statistics Canada's 2021 census subdivisions (digital boundary file), the 82 matched by code
  --water-coarse    GeoParquet of OpenStreetMap water bodies of 20,000 m2 or more (the video's rule for its land)
  --water-fine      GeoParquet of every OpenStreetMap water polygon (© OpenStreetMap contributors, ODbL)

    python prep/prep_outlines.py --municipalities M.parquet --water-coarse W1.parquet --water-fine W2.parquet

Neighbouring municipalities keep one shared border: the 82 polygons and the outside are simplified together as
one coverage (shapely.coverage_simplify, GEOS's coverage simplifier, a Visvalingam–Whyatt rule: the tolerance is
roughly the square root of the area of the triangles removed). The water is simplified with the Douglas–Peucker
rule, topology preserved. Signed « OpenMobilityData MTL ».
"""
import argparse
import gzip
import json
import sys
from pathlib import Path

import geopandas as gpd
import numpy as np
import shapely

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
EPSG = 32188
PARTS = {"island": "the island of Montréal", "laval": "Laval", "ring": "the ring"}


def polygons_of(geoms):
    """Every polygon inside an array of geometries (multi-polygons and collections opened; lines and points left out)."""
    p = shapely.get_parts(np.atleast_1d(geoms))
    while (shapely.get_type_id(p) >= 4).any():
        p = shapely.get_parts(p)
    return p[shapely.get_type_id(p) == 3]


def clean_ring(coords):
    """A ring's coordinates rounded to whole metres, without its closing point and without a point equal to the one
    before it; None when fewer than three points are left."""
    c = np.rint(np.asarray(coords)[:, :2]).astype(np.int64)
    if len(c) > 1 and (c[0] == c[-1]).all():
        c = c[:-1]
    keep = np.ones(len(c), dtype=bool)
    keep[1:] = (np.diff(c, axis=0) != 0).any(axis=1)
    c = c[keep]
    while len(c) > 1 and (c[0] == c[-1]).all():
        c = c[:-1]
    return c if len(c) >= 3 else None


def rounded(poly):
    """One polygon on whole metres, exterior counter-clockwise and holes clockwise; None if it collapses."""
    ext = clean_ring(poly.exterior.coords)
    if ext is None:
        return None
    holes = [h for h in (clean_ring(r.coords) for r in poly.interiors) if h is not None]
    holes = [h for h in holes if shapely.Polygon(h).area > 0]
    q = shapely.Polygon(ext, holes)
    if q.area == 0:
        return None
    return shapely.geometry.polygon.orient(q, sign=1.0)


def rounded_all(geoms, what, stats):
    """Polygons on whole metres; one that is no longer valid once rounded is repaired (its polygon parts kept)."""
    out = []
    for p in polygons_of(geoms):
        q = rounded(p)
        if q is None:
            stats[f"{what}: polygons that collapse once rounded, left out"] = stats.get(f"{what}: polygons that collapse once rounded, left out", 0) + 1
            continue
        if not q.is_valid:
            stats[f"{what}: polygons repaired once rounded"] = stats.get(f"{what}: polygons repaired once rounded", 0) + 1
            fixed = [rounded(r) for r in polygons_of(shapely.make_valid(q))]
            fixed = [r for r in fixed if r is not None]
            assert all(r.is_valid for r in fixed), f"{what}: a polygon cannot be repaired on whole metres"
            out.extend(fixed)
        else:
            out.append(q)
    return out


def delta(c):
    d = np.vstack([c[:1], np.diff(c, axis=0)])
    return d.ravel().tolist()


def encode(poly):
    """[exterior, hole, hole, ...], each ring [x0, y0, dx1, dy1, ...] without its closing point."""
    rings = [np.asarray(poly.exterior.coords)[:-1]] + [np.asarray(r.coords)[:-1] for r in poly.interiors]
    out = []
    for r in rings:
        c = np.rint(r).astype(np.int64)
        assert np.abs(c - r).max() == 0, "a coordinate is not a whole metre"
        out.append(delta(c))
    return out


def build(level, munis, frame, outside_parts, water_src, tol, water_rule):
    stats = {}
    g = munis.geometry.values
    cover = np.concatenate([g, outside_parts])
    assert shapely.coverage_is_valid(cover), "the municipalities and the outside do not form a valid coverage"
    simp = shapely.coverage_simplify(cover, tol)
    assert shapely.is_valid(simp).all()

    muni_out, muni_geoms = [], []
    for r, s in zip(munis.itertuples(), simp[:len(g)]):
        polys = rounded_all(s, f"municipality {r.muni_code}", stats)
        assert polys, f"{r.muni_code}: no polygon left"
        polys.sort(key=lambda p: -p.area)
        muni_geoms.append(shapely.MultiPolygon(polys))
        muni_out.append({"code": r.muni_code, "name": r.muni_name, "part": r.part, "polygons": [encode(p) for p in polys]})
    outside = rounded_all(simp[len(g):], "outside", stats)
    outside.sort(key=lambda p: -p.area)
    territory = rounded_all(shapely.union_all(muni_geoms), "territory", stats)
    territory.sort(key=lambda p: -p.area)

    w = polygons_of(water_src.geometry.values)
    w = w[shapely.intersects(w, frame)]
    wu = shapely.intersection(shapely.union_all(w), frame)
    ws = shapely.simplify(wu, tol, preserve_topology=True)
    water = rounded_all(ws, "water", stats)
    water.sort(key=lambda p: -p.area)

    x0, y0, x1, y1 = (int(v) for v in frame.bounds)
    doc = {"format": "greater-montreal-vehicles/outlines/1",
           "signature": "OpenMobilityData MTL",
           "level": level,
           "crs": f"EPSG:{EPSG}", "units": "metre",
           "frame": [x0, y0, x1, y1],
           "simplification": {
               "municipalities_territory_outside": {"rule": "coverage simplification (Visvalingam–Whyatt): the 82 polygons and the outside simplified "
                                                            "together, so that neighbours keep one shared border", "tolerance_m": tol},
               "water": {"rule": "Douglas–Peucker, topology preserved", "tolerance_m": tol, "layer": water_rule},
               "rounding": "whole metres"},
           "encoding": "polygons: a list of polygons; a polygon is a list of rings, the exterior first (counter-clockwise), then its holes "
                       "(clockwise); a ring is a flat list of whole numbers [x0, y0, dx1, dy1, dx2, dy2, ...] without its closing point",
           "parts": PARTS,
           "sources": {"municipalities": "Statistics Canada, 2021 Census, boundary files: census subdivisions (digital boundary file "
                                         "lcsd000a21a_e); the 82 municipalities of the Communauté métropolitaine de Montréal matched by code; "
                                         "the polygons include water",
                       "territory": "the union of the 82 polygons of this file",
                       "outside": "the frame less the 82 polygons (the water is not taken out: draw the water over it)",
                       "water": "© OpenStreetMap contributors (ODbL), Geofabrik's Québec extract of November 11, 2026: " + water_rule},
           "municipalities": muni_out,
           "territory": [encode(p) for p in territory],
           "outside": [encode(p) for p in outside],
           "water": [encode(p) for p in water]}
    n_pts = lambda polys: sum(len(r) // 2 for p in polys for r in p)
    stats.update({"municipal polygons": sum(len(m["polygons"]) for m in muni_out),
                  "points: municipalities": sum(n_pts(m["polygons"]) for m in muni_out),
                  "points: territory": n_pts(doc["territory"]), "points: outside": n_pts(doc["outside"]),
                  "water polygons": len(water), "points: water": n_pts(doc["water"])})
    return doc, stats


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--municipalities", required=True, type=Path)
    ap.add_argument("--water-coarse", required=True, type=Path)
    ap.add_argument("--water-fine", required=True, type=Path)
    ap.add_argument("--coarse-tolerance", type=float, default=25.0, help="metres (default 25)")
    ap.add_argument("--fine-tolerance", type=float, default=5.0, help="metres (default 5)")
    ap.add_argument("--margin-km", type=float, default=15.0, help="the frame: the bounds of the 82 plus this margin, to whole kilometres (default 15)")
    ap.add_argument("--out-dir", type=Path, default=REPO / "static" / "data")
    a = ap.parse_args()

    munis = gpd.read_parquet(a.municipalities.expanduser())
    assert munis.crs is not None and munis.crs.to_epsg() == EPSG
    assert len(munis) == 82 and munis.muni_code.is_unique
    n = munis.part.value_counts().to_dict()
    assert n == {"ring": 65, "island": 16, "laval": 1}, n
    order = {"island": 0, "laval": 1, "ring": 2}
    munis = munis.assign(_o=munis.part.map(order)).sort_values(["_o", "muni_code"]).drop(columns="_o").reset_index(drop=True)
    g = munis.geometry.values
    assert shapely.is_valid(g).all() and shapely.coverage_is_valid(g), "the 82 polygons do not form a valid coverage"

    b = munis.total_bounds
    m = a.margin_km * 1000
    frame = shapely.box(np.floor((b[0] - m) / 1000) * 1000, np.floor((b[1] - m) / 1000) * 1000,
                        np.ceil((b[2] + m) / 1000) * 1000, np.ceil((b[3] + m) / 1000) * 1000)
    outside_parts = polygons_of(frame.difference(shapely.union_all(g)))
    print(f"the 82: {shapely.area(g).sum() / 1e6:,.1f} km2 (water included); frame {tuple(int(v) for v in frame.bounds)}, "
          f"{frame.area / 1e6:,.0f} km2; outside the 82: {len(outside_parts)} polygons, {shapely.area(outside_parts).sum() / 1e6:,.1f} km2")

    a.out_dir.mkdir(parents=True, exist_ok=True)
    for level, name, wpath, tol, rule in (
            ("coarse", "outlines.json", a.water_coarse, a.coarse_tolerance, "water bodies of 20,000 m2 or more"),
            ("fine", "outlines_fine.json", a.water_fine, a.fine_tolerance, "every water polygon of the extract")):
        water_src = gpd.read_parquet(wpath.expanduser())
        assert water_src.crs is not None and water_src.crs.to_epsg() == EPSG
        doc, stats = build(level, munis, frame, outside_parts, water_src, tol, rule)
        s = (json.dumps(doc, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n").encode("utf-8")
        (a.out_dir / name).write_bytes(s)
        print(f"wrote {name} ({level}, tolerance {tol:g} m): {len(s):,} bytes, {len(gzip.compress(s, 9)):,} gzip-compressed; "
              + "; ".join(f"{k} {v:,}" for k, v in stats.items()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
