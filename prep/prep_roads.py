#!/usr/bin/env python
"""prep_roads.py: the main roads with their names, and place names, for the close zoom: static/data/roads.json.

Roads: the OpenStreetMap ways tagged highway = trunk, primary, secondary or tertiary (not motorway, and no « _link »
way) that lie inside the 82 municipalities of the Communauté métropolitaine de Montréal. The autoroutes are in
highways.json and are not repeated: a trunk way that runs along a line of highways.json (within --near metres of it
and in its direction, over more than half of its length) is left out. Ways are cut at the outline of the 82 (the
territory of outlines_fine.json); ways of the same name and class that touch are merged into one road; a way without
a name is kept only if it is trunk or primary; a road shorter than the tolerance once cut is left out. Lines are simplified (Douglas–Peucker, --tolerance metres), rounded
to whole metres and delta-encoded (prep/FORMAT.md). Names are OpenStreetMap's « name » tag, copied unchanged.

Places: a label point for each of the 82 municipalities (name, code and part as in outlines.json) and for each of
the 19 boroughs of the City of Montréal (kept by the City file's own TYPE field). A borough has two spellings in the
file written here: « name_source », the City file's field NOM unchanged, and « name », the same except for six
compound names, which the City's file joins with a plain hyphen and which are given here in the usual spelling, with
an en dash between the parts (the table COMPOUND_BOROUGHS). A
label point is the centre of the largest circle that fits inside the largest land part of the polygon (the polygon
less the water of outlines.json), in whole metres.

  --osm        an OpenStreetMap extract (.osm.pbf) that covers the 82 (© OpenStreetMap contributors, ODbL); it is not
               in this repository
  --boroughs   the Ville de Montréal's file « Limites administratives de l'agglomération de Montréal » (GeoJSON,
               CC BY 4.0); it is not in this repository

    python prep/prep_roads.py --osm PATH/TO/extract.osm.pbf --boroughs PATH/TO/limadmin.json
    python prep/prep_roads.py --check-image PATH/TO/check_roads.png        (draws from the JSON files alone)

Signed « OpenMobilityData MTL ».
"""
import argparse
import gzip
import json
import math
import sys
from pathlib import Path

import numpy as np
import shapely

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
EPSG = 32188
CLASSES = ["trunk", "primary", "secondary", "tertiary"]        # the order of the file
UNNAMED_KEPT = ("trunk", "primary")                             # a way without a name is kept only in these classes
MONTREAL = "66023"                                              # the municipality of Montréal
BOROUGH_TYPE = "Arrondissement"                                 # the value of the City file's TYPE field for a borough
CREDIT_ROADS = "map data © OpenStreetMap contributors (ODbL)"
CREDIT_BOROUGHS = "Ville de Montréal, Limites administratives de l'agglomération de Montréal (CC BY 4.0)"
# The six boroughs with a compound name: the City's file joins the parts with a plain hyphen (the key, the file's own
# spelling); the usual spelling has an en dash between the parts (the value). Every other borough keeps the file's name.
COMPOUND_BOROUGHS = {
    "Côte-des-Neiges-Notre-Dame-de-Grâce": "Côte-des-Neiges–Notre-Dame-de-Grâce",
    "Rosemont-La Petite-Patrie": "Rosemont–La Petite-Patrie",
    "Villeray-Saint-Michel-Parc-Extension": "Villeray–Saint-Michel–Parc-Extension",
    "Mercier-Hochelaga-Maisonneuve": "Mercier–Hochelaga-Maisonneuve",
    "Rivière-des-Prairies-Pointe-aux-Trembles": "Rivière-des-Prairies–Pointe-aux-Trembles",
    "L'Île-Bizard-Sainte-Geneviève": "L'Île-Bizard–Sainte-Geneviève",
}


# ---------------------------------------------------------------- decoding the app's own files
def points(flat):
    return np.cumsum(np.asarray(flat, dtype=np.int64).reshape(-1, 2), axis=0)


def polygon(rings):
    r = [points(f) for f in rings]
    return shapely.Polygon(r[0], r[1:])


def multipolygon(polys):
    g = shapely.MultiPolygon([polygon(p) for p in polys])
    return g if shapely.is_valid(g) else shapely.make_valid(g)


def polygonal(g):
    """The polygons of a geometry (a difference or a repair can leave lines or points behind)."""
    parts = [p for p in shapely.get_parts(g) if p.geom_type == "Polygon" and not p.is_empty]
    return shapely.MultiPolygon(parts)


def delta(coords):
    """[[x0, y0], [x1, y1], ...] in whole metres -> [x0, y0, x1-x0, y1-y0, x2-x1, y2-y1, ...]"""
    c = np.asarray(coords, dtype=np.int64)
    d = np.vstack([c[:1], np.diff(c, axis=0)])
    return d.ravel().tolist()


def encode_lines(geom, tol):
    """Lines merged where they join, simplified, rounded to whole metres, delta-encoded (as prep_highways.py)."""
    g = shapely.line_merge(geom) if geom.geom_type == "MultiLineString" else geom
    g = shapely.simplify(g, tol, preserve_topology=False)
    lines, dropped = [], 0
    for part in shapely.get_parts(g):
        assert part.geom_type == "LineString", part.geom_type
        c = np.rint(shapely.get_coordinates(part)).astype(np.int64)
        keep = np.ones(len(c), dtype=bool)
        keep[1:] = (np.diff(c, axis=0) != 0).any(axis=1)        # a point equal to the one before it, once rounded
        c = c[keep]
        if len(c) < 2:
            dropped += 1
            continue
        lines.append(delta(c))
    return lines, dropped


def line_parts(g):
    """The lines of a geometry (cutting a way at the outline can leave a point where it only touches)."""
    return [p for p in shapely.get_parts(g) if p.geom_type == "LineString" and not p.is_empty]


# ---------------------------------------------------------------- the autoroutes already drawn
def along_autoroute(ways, hw_lines, near, max_angle_deg, step=5.0):
    """For each way: the share of its length within « near » metres of an autoroute line (plain), and the share
    that is also within max_angle_deg of that line's direction (along)."""
    seg_a, seg_b = [], []
    for ln in hw_lines:
        seg_a.append(ln[:-1])
        seg_b.append(ln[1:])
    seg_a, seg_b = np.vstack(seg_a).astype(float), np.vstack(seg_b).astype(float)
    seg_angle = np.arctan2(seg_b[:, 1] - seg_a[:, 1], seg_b[:, 0] - seg_a[:, 0]) % math.pi
    tree = shapely.STRtree(shapely.linestrings(np.stack([seg_a, seg_b], axis=1)))
    plain, along = np.zeros(len(ways)), np.zeros(len(ways))
    for i, way in enumerate(ways):
        c = shapely.get_coordinates(shapely.segmentize(way, step))
        d = np.diff(c, axis=0)
        length = np.hypot(d[:, 0], d[:, 1])
        angle = np.arctan2(d[:, 1], d[:, 0]) % math.pi
        mid = shapely.points((c[:-1] + c[1:]) / 2)
        a, b = tree.query(mid, predicate="dwithin", distance=near)
        is_near = np.zeros(len(mid), dtype=bool)
        is_along = np.zeros(len(mid), dtype=bool)
        is_near[a] = True
        diff = np.abs(angle[a] - seg_angle[b])
        diff = np.minimum(diff, math.pi - diff)
        is_along[a[diff <= math.radians(max_angle_deg)]] = True
        total = length.sum()
        plain[i] = length[is_near].sum() / total
        along[i] = length[is_along].sum() / total
    return plain, along


# ---------------------------------------------------------------- label points
def label_point(land):
    """The centre of the largest circle inside the largest part of « land », in whole metres, and its radius."""
    parts = [p for p in shapely.get_parts(land) if p.geom_type == "Polygon" and not p.is_empty]
    assert parts, "no land"
    largest = max(parts, key=lambda p: p.area)
    c = shapely.get_coordinates(shapely.maximum_inscribed_circle(largest, tolerance=1.0))
    x, y = int(round(c[0, 0])), int(round(c[0, 1]))
    assert largest.contains(shapely.Point(x, y)), "the rounded label point is not inside the land part"
    return [x, y], float(np.hypot(*(c[1] - c[0])))


def place_point(poly, waters, checks):
    """A label point in « poly » less the first water layer; if it falls in a water polygon of the second, less both."""
    for k, w in enumerate(waters):
        pt, radius = label_point(shapely.difference(poly, w))
        p = shapely.Point(pt)
        if all(c.contains(p) for c in checks) and not any(x.contains(p) for x in waters):
            return pt, radius, k
    raise AssertionError("no label point found")


# ---------------------------------------------------------------- the data file
def build(a):
    import geopandas as gpd
    import pandas as pd
    import pyogrio
    from pyproj import Transformer
    from scipy.sparse import coo_matrix
    from scipy.sparse.csgraph import connected_components

    load = lambda n: json.loads((a.data_dir / n).read_text(encoding="utf-8"))
    coarse, fine, hw = load("outlines.json"), load("outlines_fine.json"), load("highways.json")
    assert coarse["crs"] == fine["crs"] == hw["crs"] == f"EPSG:{EPSG}"
    frame = coarse["frame"]
    territory = shapely.union_all([polygon(p) for p in fine["territory"]])
    assert shapely.is_valid(territory)
    shapely.prepare(territory)

    # ---- roads
    b = shapely.bounds(territory)
    tr = Transformer.from_crs(EPSG, 4326, always_xy=True)
    lon, lat = tr.transform([b[0], b[2], b[0], b[2]], [b[1], b[1], b[3], b[3]])
    bbox = (min(lon) - 0.02, min(lat) - 0.02, max(lon) + 0.02, max(lat) + 0.02)
    wanted = ", ".join(f"'{c}'" for c in ["motorway"] + CLASSES)
    g = pyogrio.read_dataframe(a.osm.expanduser(), layer="lines", bbox=bbox, where=f"highway IN ({wanted})",
                               columns=["osm_id", "name", "highway"])
    g = g.to_crs(EPSG)
    assert (g.geom_type == "LineString").all()
    read = g.highway.value_counts().to_dict()
    g = g[g.intersects(territory)].reset_index(drop=True)
    inside = g.highway.value_counts().to_dict()
    print("OpenStreetMap ways read in the box: " + ", ".join(f"{c} {read.get(c, 0):,}" for c in ["motorway"] + CLASSES))
    print("of which meeting the 82:            " + ", ".join(f"{c} {inside.get(c, 0):,}" for c in ["motorway"] + CLASSES))
    n_motorway = inside.get("motorway", 0)
    g = g[g.highway != "motorway"].reset_index(drop=True)
    # the name tag, unchanged; a way without the tag has the empty name (never the text of a missing value)
    g["name"] = [n if isinstance(n, str) else "" for n in g["name"]]
    assert not g.name.str.lower().isin(["nan", "none", "null"]).any()
    g["m"] = g.length

    # a trunk way that runs along an autoroute line of highways.json is left out
    hw_lines = [points(f) for p in hw["pieces"] for f in p["lines"]]
    is_trunk = (g.highway == "trunk").to_numpy()
    plain, along = along_autoroute(g.geometry.values[is_trunk], hw_lines, a.near, a.max_angle)
    tk = g[is_trunk].assign(plain=plain, along=along)
    out_trunk = tk[tk.along > 0.5]
    crossing = tk[(tk.plain > 0.5) & (tk.along <= 0.5)]
    print(f"trunk ways meeting the 82: {len(tk):,}; running along an autoroute line of highways.json (within {a.near:g} m and "
          f"{a.max_angle:g}° of its direction over more than half of their length), left out: {len(out_trunk):,} "
          f"({out_trunk.m.sum() / 1000:.2f} km): "
          + "; ".join(f"« {n} » {len(s)} ways, {s.m.sum() / 1000:.2f} km" for n, s in out_trunk.groupby("name")))
    print(f"  trunk ways within {a.near:g} m of an autoroute line over more than half of their length but not along it "
          f"(they cross it), kept: {len(crossing):,} ({crossing.m.sum() / 1000:.2f} km): "
          + "; ".join(f"« {n} » {len(s)}" for n, s in crossing.groupby("name")))
    g = g.drop(index=out_trunk.index).reset_index(drop=True)

    # a way without a name is kept only if it is trunk or primary
    unnamed = g[(g.name == "") & ~g.highway.isin(UNNAMED_KEPT)]
    print("ways without a name, left out: " + ", ".join(f"{c} {len(s):,} ({s.m.sum() / 1000:.2f} km)" for c, s in unnamed.groupby("highway")))
    kept_unnamed = g[(g.name == "") & g.highway.isin(UNNAMED_KEPT)]
    print("ways without a name, kept:     " + ", ".join(f"{c} {len(s):,} ({s.m.sum() / 1000:.2f} km)" for c, s in kept_unnamed.groupby("highway")))
    g = g.drop(index=unnamed.index).reset_index(drop=True)

    # cut at the outline of the 82
    g["geometry"] = g.geometry.intersection(territory)
    g["parts"] = [line_parts(x) for x in g.geometry.values]
    g = g[g.parts.map(len) > 0].reset_index(drop=True)

    # ways of the same name and class that touch are one road
    roads, n_dropped_lines, n_dropped_roads, n_short = [], 0, 0, 0
    for (name, cls), sub in g.groupby(["name", "highway"], sort=True):
        geoms = np.array([shapely.MultiLineString(p) if len(p) > 1 else p[0] for p in sub.parts])
        n = len(geoms)
        if n == 1:
            label = np.zeros(1, dtype=int)
        else:
            if a.join_m > 0:
                i, j = shapely.STRtree(geoms).query(geoms, predicate="dwithin", distance=a.join_m)
            else:
                i, j = shapely.STRtree(geoms).query(geoms, predicate="intersects")
            _, label = connected_components(coo_matrix((np.ones(len(i)), (i, j)), shape=(n, n)), directed=False)
        for k in range(label.max() + 1):
            merged = shapely.line_merge(shapely.MultiLineString([p for q in sub.parts.values[label == k] for p in q]))
            if shapely.length(merged) < a.tolerance:              # a sliver left by the cut at the outline
                n_short += 1
                continue
            lines, dropped = encode_lines(merged, a.tolerance)
            n_dropped_lines += dropped
            if not lines:
                n_dropped_roads += 1
                continue
            roads.append({"name": name, "class": cls, "length_m": int(round(shapely.length(merged))), "lines": lines,
                          "_ways": int((label == k).sum())})
    if a.min_tertiary_m > 0:
        short = [r for r in roads if r["class"] == "tertiary" and r["length_m"] < a.min_tertiary_m]
        print(f"--min-tertiary-m {a.min_tertiary_m:g}: {len(short):,} tertiary roads left out ({sum(r['length_m'] for r in short) / 1000:.1f} km)")
        roads = [r for r in roads if not (r["class"] == "tertiary" and r["length_m"] < a.min_tertiary_m)]
    roads.sort(key=lambda r: (CLASSES.index(r["class"]), -r["length_m"], r["name"], r["lines"][0][:2]))
    n_ways = {c: sum(r.pop("_ways") for r in roads if r["class"] == c) for c in CLASSES}
    print(f"roads shorter than the tolerance ({a.tolerance:g} m) once cut at the outline, left out: {n_short}; lines of fewer than two "
          f"points once rounded, left out: {n_dropped_lines}; roads left with no line: {n_dropped_roads}")
    groups = {}
    for r in roads:
        if r["name"]:
            groups[(r["name"], r["class"])] = groups.get((r["name"], r["class"]), 0) + 1
    print(f"roads: {len(roads):,}; named: {sum(groups.values()):,} in {len(groups):,} pairs of name and class, {sum(v > 1 for v in groups.values()):,} "
          f"of them with more than one road (the same name in two places, or the two carriageways of a divided road that never touch); "
          f"distinct names: {len({k[0] for k in groups}):,}")

    # ---- places
    water_coarse = shapely.union_all([polygon(p) for p in coarse["water"]])
    water_fine = shapely.union_all([polygon(p) for p in fine["water"]])
    waters = [water_coarse, shapely.union(water_coarse, water_fine)]
    fine_by_code = {m["code"]: multipolygon(m["polygons"]) for m in fine["municipalities"]}
    municipalities, second = [], []
    for m in coarse["municipalities"]:
        c_poly, f_poly = multipolygon(m["polygons"]), fine_by_code[m["code"]]
        pt, radius, k = place_point(polygonal(shapely.intersection(c_poly, f_poly)), waters, [c_poly, f_poly])
        if k:
            second.append(m["name"])
        municipalities.append({"code": m["code"], "name": m["name"], "part": m["part"], "point": pt, "_r": radius})
    assert len(municipalities) == 82
    lim = gpd.read_file(a.boroughs.expanduser())
    assert {"NOM", "TYPE"} <= set(lim.columns), "the City's file has no NOM or TYPE field"
    bor = lim[lim["TYPE"] == BOROUGH_TYPE].to_crs(EPSG)
    assert len(bor) == 19, f"{len(bor)} rows of type « {BOROUGH_TYPE} », 19 expected"
    mtl = polygonal(shapely.intersection(multipolygon(next(m["polygons"] for m in coarse["municipalities"] if m["code"] == MONTREAL)),
                                         fine_by_code[MONTREAL]))
    boroughs = []
    for name, geom in zip(bor["NOM"], bor.geometry.values):
        assert isinstance(name, str) and name
        geom = geom if shapely.is_valid(geom) else shapely.make_valid(geom)
        inside_mtl = polygonal(shapely.intersection(geom, mtl))
        pt, radius, k = place_point(inside_mtl, waters, [mtl, geom])
        if k:
            second.append(name)
        # two spellings: the usual one (an en dash between the parts of a compound name) and the City file's own
        usual = COMPOUND_BOROUGHS.get(name, name)
        assert usual.replace("–", "-") == name, f"« {usual} » is not « {name} » with en dashes"
        boroughs.append({"name": usual, "name_source": name, "point": pt, "_r": radius, "_share": inside_mtl.area / geom.area})
    missing = sorted(set(COMPOUND_BOROUGHS) - {b["name_source"] for b in boroughs})
    assert not missing, f"compound names of the table that are not in the City's file: {missing}"
    assert not [b["name_source"] for b in boroughs if "–" in b["name_source"]], "the City's file has an en dash in a name"
    print("boroughs: " + str(sum(b["name"] != b["name_source"] for b in boroughs)) + " compound names written with an en dash: "
          + "; ".join(f"« {b['name_source']} » -> « {b['name']} »" for b in boroughs if b["name"] != b["name_source"]))
    print("label points: 82 municipalities, inscribed-circle radius from "
          + ", ".join(f"{m['_r']:.0f} m ({m['name']})" for m in sorted(municipalities, key=lambda m: m["_r"])[:3]) + " to "
          + ", ".join(f"{m['_r']:.0f} m ({m['name']})" for m in sorted(municipalities, key=lambda m: -m["_r"])[:1])
          + f"; placed with the fine file's water also taken out: {len(second)} {second}")
    print("label points: 19 boroughs, inscribed-circle radius from "
          + ", ".join(f"{m['_r']:.0f} m ({m['name']})" for m in sorted(boroughs, key=lambda m: m["_r"])[:2]) + " to "
          + ", ".join(f"{m['_r']:.0f} m ({m['name']})" for m in sorted(boroughs, key=lambda m: -m["_r"])[:1])
          + f"; smallest share of a borough's area inside the municipality of Montréal's polygon: {min(m['_share'] for m in boroughs):.4f}")
    for m in municipalities + boroughs:
        m.pop("_r")
        m.pop("_share", None)

    all_pts = np.vstack([points(f) for r in roads for f in r["lines"]])
    doc = {"format": "greater-montreal-vehicles/roads/1",
           "signature": "OpenMobilityData MTL",
           "what": "the main roads (OpenStreetMap ways tagged highway = trunk, primary, secondary or tertiary) inside the 82 "
                   "municipalities of the Communauté métropolitaine de Montréal, with their names, and a label point for each of "
                   "the 82 municipalities and for each of the 19 boroughs of the City of Montréal; the autoroutes are in "
                   "highways.json and are not repeated here",
           "credit": {"roads": CREDIT_ROADS, "boroughs": CREDIT_BOROUGHS},
           "crs": f"EPSG:{EPSG}", "units": "metre",
           "frame": frame,
           "simplification": {"rule": "Douglas–Peucker", "tolerance_m": a.tolerance, "rounding": "whole metres"},
           "encoding": "lines: a list of lines; each line is a flat list of whole numbers [x0, y0, dx1, dy1, dx2, dy2, ...]: "
                       "the first point, then for each later point its difference from the point before it; "
                       "point: [x, y]",
           "bounds": [int(all_pts[:, 0].min()), int(all_pts[:, 1].min()), int(all_pts[:, 0].max()), int(all_pts[:, 1].max())],
           "class_order": CLASSES,
           "rules": {"classes": "ways tagged highway = trunk, primary, secondary or tertiary; no motorway way and no « _link » way",
                     "autoroutes": f"a trunk way within {a.near:g} m of a line of highways.json and within {a.max_angle:g}° of its "
                                   f"direction over more than half of its length is left out ({len(out_trunk)} ways)",
                     "unnamed": "a way without a name tag is kept only if it is trunk or primary; its name is the empty string",
                     "clip": "ways are cut at the outline of the 82 (the territory of outlines_fine.json)",
                     "merge": "ways of the same name and class that touch are one road; two roads can have the same name"
                              + (f" (ways within {a.join_m:g} m of each other are taken as touching)" if a.join_m > 0 else ""),
                     "join_m": a.join_m,
                     "shortest": f"a road shorter than the tolerance ({a.tolerance:g} m) once cut at the outline is left out",
                     "tertiary_min_length_m": a.min_tertiary_m,
                     "length": "length_m is the length of the road's lines before simplification, in whole metres; where a road "
                               "is divided, both carriageways are drawn and both are counted",
                     "order": "by class (trunk, primary, secondary, tertiary), then by length, the longest first",
                     "label_points": "the centre of the largest circle inside the largest land part of the polygon (the polygon "
                                     "less the water of outlines.json), in whole metres"},
           "sources": {"roads": "OpenStreetMap, the « name » and « highway » tags of the ways of an extract for Québec "
                                "(© OpenStreetMap contributors, ODbL); the extract is not in this repository",
                       "autoroutes": "static/data/highways.json",
                       "municipalities": "static/data/outlines.json and outlines_fine.json: code, name and part unchanged",
                       "boroughs": "Ville de Montréal, « Limites administratives de l'agglomération de Montréal » (CC BY 4.0): "
                                   f"the 19 rows whose field TYPE is « {BOROUGH_TYPE} », in the file's order; name_source is the "
                                   "field NOM unchanged; name is the same except for six compound names, which the file joins "
                                   "with a plain hyphen and which are written here with an en dash between the parts; "
                                   "the file is not in this repository"},
           "roads": roads,
           "places": {"municipalities": municipalities, "boroughs": boroughs}}
    # the French of the credit of the roads (the City's title is French): the last key, so that nothing before it moves
    import textslib
    doc["fr"], _ = textslib.french([doc["credit"]["roads"]])
    a.out.parent.mkdir(parents=True, exist_ok=True)
    s = json.dumps(doc, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n"
    a.out.write_text(s, encoding="utf-8")
    raw = s.encode("utf-8")
    print(f"wrote {a.out.name}: {len(raw):,} bytes; gzip-compressed {len(gzip.compress(raw, 9)):,} (level 9), {len(gzip.compress(raw, 6)):,} (level 6)")
    print(f"{'class':<10} {'roads':>6} {'ways':>7} {'lines':>7} {'points':>8} {'km':>9} {'unnamed':>8} {'bytes':>10} {'gzip':>9}")
    for c in CLASSES + ["all"]:
        rs = [r for r in roads if c in ("all", r["class"])]
        part = json.dumps(rs, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        print(f"{c:<10} {len(rs):>6,} {(sum(n_ways.values()) if c == 'all' else n_ways[c]):>7,} {sum(len(r['lines']) for r in rs):>7,} "
              f"{sum(len(f) // 2 for r in rs for f in r['lines']):>8,} {sum(r['length_m'] for r in rs) / 1000:>9.1f} "
              f"{sum(r['name'] == '' for r in rs):>8,} {len(part):>10,} {len(gzip.compress(part, 9)):>9,}")
    part = json.dumps(doc["places"], ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    print(f"{'places':<10} {len(municipalities) + len(boroughs):>6,} {'':>7} {'':>7} {'':>8} {'':>9} {'':>8} {len(part):>10,} {len(gzip.compress(part, 9)):>9,}")
    print(f"motorway ways meeting the 82, not read into the file: {n_motorway:,}")
    return 0


# ---------------------------------------------------------------- the check image, from the JSON files alone
def check_image(a):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    from matplotlib.collections import LineCollection, PatchCollection
    from matplotlib.lines import Line2D
    from matplotlib.patches import PathPatch
    from matplotlib.path import Path as MPath

    INK, GREY, OUTSIDE, WATER, EDGE, OUTLINE, LAND = "#191919", "#666666", "#f4ecdc", "#cfe0ee", "#a6a6a6", "#6a6a6a", "#eeeeee"
    WEIGHT = {"trunk": 1.5, "primary": 1.5, "secondary": 0.8, "tertiary": 0.35}       # three line weights
    COLOUR = {"trunk": "#7a2e00", "primary": "#7a2e00", "secondary": "#3a3a3a", "tertiary": "#777777"}
    load = lambda n: json.loads((a.data_dir / n).read_text(encoding="utf-8"))
    out, doc = load("outlines.json"), json.loads(a.out.read_text(encoding="utf-8"))
    frame = out["frame"]

    def patch(rings):
        verts, codes = [], []
        for flat in rings:
            p = points(flat)
            verts.extend(p.tolist() + [p[0].tolist()])
            codes.extend([MPath.MOVETO] + [MPath.LINETO] * (len(p) - 1) + [MPath.CLOSEPOLY])
        return PathPatch(MPath(np.asarray(verts, dtype=float), codes))

    def base(ax, view, lw_edge):
        ax.add_collection(PatchCollection([patch(p) for p in out["outside"]], facecolor=OUTSIDE, edgecolor="none", zorder=1))
        for m in out["municipalities"]:
            ax.add_collection(PatchCollection([patch(p) for p in m["polygons"]], facecolor=LAND, edgecolor=EDGE, linewidth=lw_edge, zorder=2))
        ax.add_collection(PatchCollection([patch(p) for p in out["water"]], facecolor=WATER, edgecolor="none", zorder=3))
        ax.add_collection(PatchCollection([patch(p) for p in out["territory"]], facecolor="none", edgecolor=OUTLINE, linewidth=0.9, zorder=5))
        ax.set_xlim(view[0], view[2]); ax.set_ylim(view[1], view[3])
        ax.set_aspect("equal"); ax.set_xticks([]); ax.set_yticks([])
        for s in ax.spines.values():
            s.set_color("#bbbbbb"); s.set_linewidth(0.6)

    roads = doc["roads"]
    km = {c: sum(r["length_m"] for r in roads if r["class"] == c) / 1000 for c in doc["class_order"]}
    count = {c: sum(r["class"] == c for r in roads) for c in doc["class_order"]}
    fig = plt.figure(figsize=(26, 12.6), dpi=150, facecolor="white")
    ax = fig.add_axes([0.008, 0.02, 0.50, 0.90])
    zx = fig.add_axes([0.515, 0.02, 0.477, 0.90])

    # ---- the whole 82
    base(ax, frame, 0.3)
    for c in reversed(doc["class_order"]):
        ax.add_collection(LineCollection([points(f) for r in roads if r["class"] == c for f in r["lines"]], colors=COLOUR[c],
                                         linewidths=WEIGHT[c] * 0.55, zorder=6 + (3 - doc["class_order"].index(c))))
    for m in doc["places"]["municipalities"]:
        ax.plot(*m["point"], marker="o", ms=2.2, color="#0b4f9e", zorder=12)
        ax.text(m["point"][0], m["point"][1] + 350, m["name"], fontsize=4.6, color="#0b4f9e", ha="center", va="bottom", zorder=12)
    for m in doc["places"]["boroughs"]:
        ax.plot(*m["point"], marker="s", ms=1.8, color="#b3261e", zorder=12)
    ax.legend(handles=[Line2D([], [], color=COLOUR["primary"], lw=2.2, label=f"trunk: {count['trunk']:,} roads, {km['trunk']:,.0f} km; "
                                                                          f"primary: {count['primary']:,} roads, {km['primary']:,.0f} km"),
                       Line2D([], [], color=COLOUR["secondary"], lw=1.3, label=f"secondary: {count['secondary']:,} roads, {km['secondary']:,.0f} km"),
                       Line2D([], [], color=COLOUR["tertiary"], lw=0.7, label=f"tertiary: {count['tertiary']:,} roads, {km['tertiary']:,.0f} km"),
                       Line2D([], [], color="#0b4f9e", marker="o", ms=4, lw=0, label="label point of a municipality (82)"),
                       Line2D([], [], color="#b3261e", marker="s", ms=4, lw=0, label="label point of a borough of Montréal (19)")],
              loc="upper left", fontsize=10, frameon=True, framealpha=0.95, edgecolor="#bbbbbb", labelcolor=INK)
    ax.set_title(f"roads.json: {len(roads):,} roads inside the 82 (the autoroutes of highways.json are not in it) over outlines.json",
                 fontsize=12.5, color=INK, loc="left")
    x0, y0 = frame[0] + 4000, frame[1] + 4000
    ax.plot([x0, x0 + 20_000], [y0, y0], color=INK, lw=2, solid_capstyle="butt", zorder=13)
    ax.text(x0 + 10_000, y0 + 1200, "20 km", ha="center", va="bottom", fontsize=10, color=INK, zorder=13)

    # ---- the close view
    cx, cy, width = a.close_centre[0], a.close_centre[1], a.close_width
    pos = zx.get_position()
    height = width * (pos.height * 12.6) / (pos.width * 26)
    view = [cx - width / 2, cy - height / 2, cx + width / 2, cy + height / 2]
    base(zx, view, 0.8)
    rect = shapely.box(*view)
    for c in reversed(doc["class_order"]):
        zx.add_collection(LineCollection([points(f) for r in roads if r["class"] == c for f in r["lines"]], colors=COLOUR[c],
                                         linewidths=WEIGHT[c] * 2.0, capstyle="round", zorder=6 + (3 - doc["class_order"].index(c))))
    ax.plot([view[0], view[2], view[2], view[0], view[0]], [view[1], view[1], view[3], view[3], view[1]], color="#b3261e", lw=0.8, zorder=13)
    # road names along the lines: the roads in the file's order (by class, the longest first); a name is drawn at the middle
    # of the road's longest stretch inside the view, turned to the line's direction there, where no other name is too close
    # and the same name is not already drawn within 800 m (two roads can have one name: the carriageways of a divided road)
    fs = 6.2
    m_per_pt = height / (pos.height * 12.6 * 72)                    # metres of ground per typographic point
    placed, n_named, n_drawn = [], 0, 0
    for r in roads:
        if r["name"] == "":
            continue
        inside = [p for f in r["lines"] for p in line_parts(shapely.intersection(shapely.LineString(points(f)), rect))]
        if not inside:
            continue
        n_named += 1
        need = 0.52 * fs * len(r["name"]) * m_per_pt                 # the length of the text on the ground, about
        done = False
        for ln in sorted(inside, key=lambda p: -p.length):
            if ln.length < need * 0.8 or done:
                break
            for t in (0.5, 0.3, 0.7, 0.2, 0.8):
                p = ln.interpolate(t, normalized=True)
                if not (view[0] + need / 2 < p.x < view[2] - need / 2 and view[1] + 40 < p.y < view[3] - 40):
                    continue
                if any(math.hypot(p.x - q[0], p.y - q[1]) < max((need + q[2]) / 2, 800.0 if q[3] == r["name"] else 0.0) for q in placed):
                    continue
                p1 = ln.interpolate(max(ln.length * t - need / 2, 0)); p2 = ln.interpolate(min(ln.length * t + need / 2, ln.length))
                ang = math.degrees(math.atan2(p2.y - p1.y, p2.x - p1.x))
                ang = ang - 180 if ang > 90 else ang + 180 if ang < -90 else ang
                zx.text(p.x, p.y, r["name"], fontsize=fs, color=INK, rotation=ang, rotation_mode="anchor", ha="center", va="center",
                        zorder=14, bbox=dict(boxstyle="round,pad=0.08", facecolor="white", edgecolor="none", alpha=0.78))
                placed.append((p.x, p.y, need, r["name"]))
                n_drawn += 1
                done = True
                break
    n_b = 0
    for m in doc["places"]["boroughs"]:
        if rect.contains(shapely.Point(m["point"])):
            n_b += 1
            zx.plot(*m["point"], marker="s", ms=5, color="#b3261e", zorder=15)
            zx.text(m["point"][0], m["point"][1] + 45, m["name"], fontsize=13, color="#b3261e", va="bottom", zorder=15,
                    ha="left" if m["point"][0] < view[0] + 300 else "right" if m["point"][0] > view[2] - 300 else "center",
                    fontweight="bold", bbox=dict(boxstyle="round,pad=0.15", facecolor="white", edgecolor="none", alpha=0.7))
    n_m = 0
    for m in doc["places"]["municipalities"]:
        if rect.contains(shapely.Point(m["point"])):
            n_m += 1
            zx.plot(*m["point"], marker="o", ms=5, color="#0b4f9e", zorder=15)
            zx.text(m["point"][0], m["point"][1] + 45, m["name"], fontsize=13, color="#0b4f9e", ha="center", va="bottom", zorder=15,
                    fontweight="bold", bbox=dict(boxstyle="round,pad=0.15", facecolor="white", edgecolor="none", alpha=0.7))
    zx.plot([cx], [cy], marker="+", ms=12, color="#b3261e", zorder=15)
    zx.set_title(f"close view {width / 1000:g} km wide centred on x {cx:,}, y {cy:,} (red frame at left): {n_drawn} names drawn for "
                 f"{n_named} named roads in view; label points: {n_b} boroughs, {n_m} municipalities", fontsize=10.5, color=INK, loc="left")
    x0, y0 = view[0] + 120, view[1] + 100
    zx.plot([x0, x0 + 500], [y0, y0], color=INK, lw=2, solid_capstyle="butt", zorder=16)
    zx.text(x0 + 250, y0 + 35, "500 m", ha="center", va="bottom", fontsize=10, color=INK, zorder=16)
    fig.suptitle("Check image, decoded from roads.json and outlines.json only (EPSG:32188, north up) · " + doc["credit"]["roads"]
                 + " · boroughs: " + doc["credit"]["boroughs"] + " · OpenMobilityData MTL", fontsize=11.5, color=INK, x=0.008, ha="left", y=0.975)
    a.check_image.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(a.check_image, dpi=150, facecolor="white")
    print(f"wrote {a.check_image.name}: {len(roads):,} roads; close view: {n_drawn} road names drawn of {n_named} named roads in view, "
          f"{n_b} borough and {n_m} municipal label points in view")
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--osm", type=Path, help="an OpenStreetMap extract (.osm.pbf) that covers the 82")
    ap.add_argument("--boroughs", type=Path, help="the City of Montréal's administrative limits (GeoJSON)")
    ap.add_argument("--data-dir", type=Path, default=REPO / "static" / "data", help="where outlines.json, outlines_fine.json and highways.json are")
    ap.add_argument("--out", type=Path, default=None, help="the file written (default: roads.json in --data-dir)")
    ap.add_argument("--tolerance", type=float, default=3.0, help="simplification tolerance in metres (default 3)")
    ap.add_argument("--near", type=float, default=15.0, help="a trunk way this near an autoroute line, in metres (default 15)")
    ap.add_argument("--max-angle", type=float, default=30.0, help="and within this angle of its direction, in degrees (default 30)")
    ap.add_argument("--join-m", type=float, default=0.0, help="take ways of the same name and class this near each other, in metres, as "
                                                              "touching (default 0: they must touch)")
    ap.add_argument("--min-tertiary-m", type=float, default=0.0, help="leave out tertiary roads shorter than this, in metres (default 0: none)")
    ap.add_argument("--check-image", type=Path, default=None, help="draw a picture from roads.json and outlines.json for checking by eye")
    ap.add_argument("--close-centre", type=int, nargs=2, default=[297_822, 5_041_878], metavar=("X", "Y"), help="centre of the picture's close view")
    ap.add_argument("--close-width", type=float, default=3400.0, help="width of the picture's close view in metres (default 3400)")
    a = ap.parse_args()
    a.data_dir = a.data_dir.expanduser()
    a.out = a.out.expanduser() if a.out else a.data_dir / "roads.json"
    if a.osm is None and a.boroughs is None and a.check_image is None:
        ap.error("give --osm and --boroughs to write the file, or --check-image to draw from the files that exist")
    if (a.osm is None) != (a.boroughs is None):
        ap.error("--osm and --boroughs go together")
    if a.osm is not None:
        build(a)
    if a.check_image is not None:
        a.check_image = a.check_image.expanduser()
        check_image(a)
    return 0


if __name__ == "__main__":
    sys.exit(main())
