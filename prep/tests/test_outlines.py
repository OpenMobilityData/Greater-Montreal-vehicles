#!/usr/bin/env python
"""The outlines of static/data/outlines.json (coarse) and static/data/outlines_fine.json (fine), decoded here by
this file's own code and compared with the original polygons of the 82 municipalities.

    python prep/tests/test_outlines.py --municipalities PATH/TO/the_82_polygons.parquet

--municipalities is the GeoParquet given to prep_outlines.py (not in this repository). Limits stated here:
  area of each municipality     within 3 % of the original (coarse), within 1 % (fine)
  overlap between two neighbours at most OVERLAP_M2 = 1 m2
  gaps                          the 82 and the outside fill the frame to within GAP_M2 = 1 m2
"""
import argparse
import gzip
import json
import sys
from pathlib import Path

import geopandas as gpd
import numpy as np
import shapely

REPO = Path(__file__).resolve().parents[2]
AREA_LIMIT_PCT = {"coarse": 3.0, "fine": 1.0}
SIZE_LIMIT_GZIP = {"coarse": 300_000, "fine": 2_000_000}       # bytes, gzip-compressed
OVERLAP_M2 = 1.0
GAP_M2 = 1.0
N = {"checks": 0}


def passed(what):
    N["checks"] += 1
    print(f"PASS  {what}")


def ring(flat):
    assert len(flat) >= 6 and len(flat) % 2 == 0, "a ring of fewer than three points"
    assert all(type(v) is int for v in flat), "a coordinate is not a whole number"
    d = np.asarray(flat, dtype=np.int64).reshape(-1, 2)
    return np.cumsum(d, axis=0)


def polygon(rings):
    r = [ring(f) for f in rings]
    return shapely.Polygon(r[0], r[1:])


def multi(polys):
    return shapely.MultiPolygon([polygon(p) for p in polys])


def check(level, path, src, values):
    raw = path.read_bytes()
    gz = len(gzip.compress(raw, 9))
    doc = json.loads(raw.decode("utf-8"))
    assert doc["level"] == level and doc["crs"] == "EPSG:32188"
    tag = f"{path.name} ({level})"
    assert gz <= SIZE_LIMIT_GZIP[level]
    passed(f"{tag}: {len(raw):,} bytes, {gz:,} gzip-compressed (limit {SIZE_LIMIT_GZIP[level]:,})")

    ms = doc["municipalities"]
    codes = [m["code"] for m in ms]
    parts = [m["part"] for m in ms]
    assert len(ms) == 82 and len(set(codes)) == 82
    assert (parts.count("island"), parts.count("laval"), parts.count("ring")) == (16, 1, 65)
    assert doc["parts"] == {"island": "the island of Montréal", "laval": "Laval", "ring": "the ring"}
    passed(f"{tag}: 82 municipalities; the three parts hold 16 (the island of Montréal), 1 (Laval) and 65 (the ring)")

    by_code = src.set_index("muni_code")
    assert set(codes) == set(by_code.index)
    for m in ms:
        assert m["name"] == by_code.muni_name[m["code"]] and m["part"] == by_code.part[m["code"]], m["code"]
    if values is not None:
        ref = {v["code"]: (v["name"], v["part"]) for v in values["municipalities"]["list"]}
        assert {m["code"]: (m["name"], m["part"]) for m in ms} == ref, "codes, names or parts differ from values.json"
    passed(f"{tag}: codes, names and parts equal the source polygons' table" + (" and the list of values.json" if values is not None else ""))

    geoms = [multi(m["polygons"]) for m in ms]
    assert all(g.is_valid for g in geoms), [m["code"] for m, g in zip(ms, geoms) if not g.is_valid]
    fx0, fy0, fx1, fy1 = doc["frame"]
    frame = shapely.box(fx0, fy0, fx1, fy1)
    assert all(frame.contains(g) for g in geoms)
    passed(f"{tag}: every municipal polygon decodes to whole metres, is valid and lies inside the frame")

    worst = (0.0, "")
    for m, g in zip(ms, geoms):
        a0 = by_code.geometry[m["code"]].area
        d = 100 * abs(g.area / a0 - 1)
        assert d <= AREA_LIMIT_PCT[level], f"{m['code']} {m['name']}: area {d:.2f} % from the original"
        if d > worst[0]:
            worst = (d, f"{m['name']} ({m['code']})")
    tot0, tot1 = float(src.geometry.area.sum()), sum(g.area for g in geoms)
    passed(f"{tag}: each of the 82 areas within {AREA_LIMIT_PCT[level]:g} % of the original; largest difference {worst[0]:.3f} %, {worst[1]}; "
           f"the 82 together {tot1 / 1e6:,.2f} km2 against {tot0 / 1e6:,.2f} km2")

    tree = shapely.STRtree(geoms)
    pairs = tree.query(geoms, predicate="intersects")
    n_pairs, worst_o, sum_o = 0, (0.0, ""), 0.0
    for i, j in zip(*pairs):
        if i < j:
            n_pairs += 1
            o = geoms[i].intersection(geoms[j]).area
            sum_o += o
            assert o <= OVERLAP_M2, f"{ms[i]['name']} and {ms[j]['name']} overlap by {o:.1f} m2"
            if o > worst_o[0]:
                worst_o = (o, f"{ms[i]['name']} / {ms[j]['name']}")
    passed(f"{tag}: no overlap between neighbours above {OVERLAP_M2:g} m2: {n_pairs} pairs that touch, largest overlap {worst_o[0]:.3f} m2"
           + (f" ({worst_o[1]})" if worst_o[0] > 0 else "") + f", all overlaps together {sum_o:.3f} m2")

    union = shapely.union_all(geoms)
    outside = multi(doc["outside"])
    territory = multi(doc["territory"])
    assert outside.is_valid and territory.is_valid
    gap = frame.area - (sum(g.area for g in geoms) - sum_o) - outside.area
    assert abs(gap) <= GAP_M2, f"the 82 and the outside leave {gap:.1f} m2 of the frame uncovered"
    assert union.intersection(outside).area <= OVERLAP_M2
    passed(f"{tag}: no gap: the 82 and the outside fill the frame to within {GAP_M2:g} m2 (difference {gap:.3f} m2 of {frame.area / 1e6:,.0f} km2); "
           f"the outside overlaps the 82 by {union.intersection(outside).area:.3f} m2")

    sd = union.symmetric_difference(territory).area
    assert sd <= OVERLAP_M2
    passed(f"{tag}: the territory equals the union of the 82 (difference {sd:.3f} m2); {len(doc['territory'])} polygons, "
           f"{sum(len(p) - 1 for p in doc['territory'])} holes")

    water = [polygon(p) for p in doc["water"]]
    assert all(w.is_valid and w.area > 0 for w in water)
    wb = shapely.bounds(shapely.MultiPolygon(water))
    assert fx0 <= wb[0] and fy0 <= wb[1] and wb[2] <= fx1 and wb[3] <= fy1
    wu = shapely.union_all(water)
    passed(f"{tag}: {len(water):,} water polygons, each valid and inside the frame; water {wu.area / 1e6:,.1f} km2 in the frame, "
           f"{wu.intersection(union).area / 1e6:,.1f} km2 of it inside the 82")
    return doc


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--municipalities", required=True, type=Path, help="the GeoParquet of the 82 polygons given to prep_outlines.py")
    ap.add_argument("--coarse", type=Path, default=REPO / "static" / "data" / "outlines.json")
    ap.add_argument("--fine", type=Path, default=REPO / "static" / "data" / "outlines_fine.json")
    ap.add_argument("--values", type=Path, default=REPO / "static" / "data" / "values.json")
    a = ap.parse_args()
    src = gpd.read_parquet(a.municipalities.expanduser())
    assert len(src) == 82 and src.crs.to_epsg() == 32188
    values = json.loads(a.values.read_text(encoding="utf-8")) if a.values.is_file() else None
    c = check("coarse", a.coarse, src, values)
    f = check("fine", a.fine, src, values)
    assert c["frame"] == f["frame"] and [m["code"] for m in c["municipalities"]] == [m["code"] for m in f["municipalities"]]
    passed("the two files have the same frame and the same municipalities in the same order")
    print(f"{N['checks']} checks passed, 0 failed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
