#!/usr/bin/env python
"""The roads and place names of static/data/roads.json, decoded here by this file's own code and checked against
outlines.json, outlines_fine.json and highways.json, and, when they are given, against the two outside sources.

    python prep/tests/test_roads.py
    python prep/tests/test_roads.py --osm PATH/TO/extract.osm.pbf --boroughs PATH/TO/limadmin.json

--osm and --boroughs are the files given to prep_roads.py (not in this repository). Without them the two checks that
need them are not run, and the output says so. Limits stated here:
  size                      at most SIZE_LIMIT_GZIP bytes, gzip-compressed
  outside the 82            no point of a road farther outside the territory of outlines_fine.json than the
                            simplification tolerance plus ROUNDING_M (whole metres)
  autoroutes not repeated   no trunk road of ALONG_MIN_M or more lies within NEAR_M of the lines of highways.json over
                            more than half of its length
  length                    the lines drawn are within LENGTH_PCT % (and 2 m a point, for the rounding) of length_m
"""
import argparse
import gzip
import json
import math
import re
import sys
from pathlib import Path

import numpy as np
import shapely

REPO = Path(__file__).resolve().parents[2]
CLASSES = ["trunk", "primary", "secondary", "tertiary"]
SIZE_LIMIT_GZIP = 1_200_000
ROUNDING_M = 1.0
NEAR_M = 15.0
ALONG_MIN_M = 150.0
LENGTH_PCT = 3.0
MONTREAL = "66023"
CREDIT = {"roads": "map data © OpenStreetMap contributors (ODbL)",
          "boroughs": "Ville de Montréal, Limites administratives de l'agglomération de Montréal (CC BY 4.0)"}
# ten names as OpenStreetMap writes them (its « name » tag): each must be found, by name, among the roads
SPOT = ["Avenue du Parc", "Boulevard Saint-Laurent", "Rue Sherbrooke Est", "Rue Sherbrooke Ouest", "Chemin de la Côte-des-Neiges",
        "Boulevard Taschereau", "Boulevard des Laurentides", "Boulevard Curé-Labelle", "Boulevard Pie-IX", "Rue Saint-Denis"]
# the six boroughs with a compound name, in the usual spelling (an en dash between the parts): the test's own list
COMPOUND = ["Côte-des-Neiges–Notre-Dame-de-Grâce", "Rosemont–La Petite-Patrie", "Villeray–Saint-Michel–Parc-Extension",
            "Mercier–Hochelaga-Maisonneuve", "Rivière-des-Prairies–Pointe-aux-Trembles", "L'Île-Bizard–Sainte-Geneviève"]
# avenue du Parc at avenue du Mont-Royal (EPSG:32188): both names must pass there
CROSSING = (297_822, 5_041_878)
N = {"checks": 0}


def passed(what):
    N["checks"] += 1
    print(f"PASS  {what}")


def decode(flat, least):
    assert len(flat) >= 2 * least and len(flat) % 2 == 0, "too few numbers, or an odd count"
    assert all(type(v) is int for v in flat), "a coordinate is not a whole number"
    return np.cumsum(np.asarray(flat, dtype=np.int64).reshape(-1, 2), axis=0)


def polygon(rings):
    r = [decode(f, 3) for f in rings]
    return shapely.Polygon(r[0], r[1:])


def multi(polys):
    g = shapely.MultiPolygon([polygon(p) for p in polys])
    return g if shapely.is_valid(g) else shapely.make_valid(g)


def strings(o, path=""):
    """Every string of a JSON value, with where it is (keys are texts too)."""
    if isinstance(o, str):
        yield path, o
    elif isinstance(o, dict):
        for k, v in o.items():
            yield path + "/(key)", k
            yield from strings(v, f"{path}/{k}")
    elif isinstance(o, list):
        for i, v in enumerate(o):
            yield from strings(v, f"{path}[{i}]")


# an absolute path: a home folder, a drive letter, a file address, or a text that begins with « / » or « ~ »
ABSOLUTE = re.compile(r"/Users/|/home/|/Volumes/|/private/|/tmp/|/var/|/opt/|file:|^[/~]|\s[/~][A-Za-z]|[A-Za-z]:\\|\\\\")


def farthest_outside(lines, area):
    """The greatest distance of a point of the lines from the area, in metres (0 if every line is inside it)."""
    arr = np.array(lines)
    out = arr[~shapely.covered_by(arr, area)]
    worst = 0.0
    for part in shapely.segmentize(shapely.difference(out, area), 1.0):
        if not shapely.is_empty(part):
            worst = max(worst, float(shapely.distance(shapely.points(shapely.get_coordinates(part)), area).max()))
    return worst, len(out)

def french_table(path):
    """The public table of French texts, read here with the test's own code: the English text -> its French."""
    import csv as _csv
    with open(path, encoding="utf-8", newline="") as f:
        rows = list(_csv.DictReader(f))
    assert rows and list(rows[0]) == ["where", "en", "fr"]
    assert len({r["en"] for r in rows}) == len(rows), "an English text is given twice in the table"
    return {r["en"]: r["fr"] for r in rows}


def check_french(doc, shown, table, allowed_without=()):
    """Every English text shown has its French in the file's key « fr », equal to the table's; nothing else is there."""
    fr = doc["fr"]
    assert list(doc)[-1] == "fr", "« fr » is not the last key of the file"
    shown = list(dict.fromkeys(shown))
    assert all(type(k) is str and type(v) is str and v != "" for k, v in fr.items())
    without = [t for t in shown if t not in fr]
    for t in without:
        assert t in table and table[t] == "", f"a text shown has no French in the file: « {t} »"
    assert sorted(without) == sorted(allowed_without), f"texts shown without French: {without}"
    extra = [k for k in fr if k not in shown]
    assert not extra, f"« fr » holds texts the app does not show: {extra}"
    for en, french in fr.items():
        assert table.get(en) == french, f"the French of « {en} » is not the table's"
    # French punctuation as the table writes it: a space before : ; ? ! and inside guillemets (the app sets the narrow no-break space there)
    for french in fr.values():
        assert not re.search(r"\S[;?!»]|«\S|\S:(\s|$)|\d%", french), f"spacing: « {french} »"
    return len(fr), without


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data-dir", type=Path, default=REPO / "static" / "data")
    ap.add_argument("--osm", type=Path, help="the OpenStreetMap extract given to prep_roads.py (optional)")
    ap.add_argument("--boroughs", type=Path, help="the City of Montréal's file given to prep_roads.py (optional)")
    a = ap.parse_args()
    d = a.data_dir.expanduser()
    raw = (d / "roads.json").read_bytes()
    doc = json.loads(raw.decode("utf-8"))
    load = lambda n: json.loads((d / n).read_text(encoding="utf-8"))
    coarse, fine, hw = load("outlines.json"), load("outlines_fine.json"), load("highways.json")
    roads = doc["roads"]
    tol = doc["simplification"]["tolerance_m"]

    gz = len(gzip.compress(raw, 9))
    assert gz <= SIZE_LIMIT_GZIP
    passed(f"roads.json: {len(raw):,} bytes, {gz:,} gzip-compressed (limit {SIZE_LIMIT_GZIP:,})")
    assert doc["format"] == "greater-montreal-vehicles/roads/1" and doc["signature"] == "OpenMobilityData MTL"
    assert doc["crs"] == "EPSG:32188" == coarse["crs"] and doc["units"] == "metre" and tol == 3.0
    assert doc["credit"] == CREDIT, doc["credit"]
    assert doc["class_order"] == CLASSES and doc["frame"] == coarse["frame"] == fine["frame"]
    passed("format, signature, EPSG:32188, tolerance 3 m, the frame of outlines.json, and the two credits word for word: "
           f"« {doc['credit']['roads']} »; « {doc['credit']['boroughs']} »")

    # ---- the lines
    x0, y0, x1, y1 = doc["frame"]
    bx0, by0, bx1, by1 = doc["bounds"]
    lines, owner, n_pts = [], [], 0
    drawn = []
    for k, r in enumerate(roads):
        assert set(r) == {"name", "class", "length_m", "lines"}, f"road {k}: keys {sorted(r)}"
        assert type(r["name"]) is str and type(r["length_m"]) is int and r["length_m"] >= 1 and r["lines"], f"road {k}"
        m = 0.0
        for flat in r["lines"]:
            p = decode(flat, 2)
            assert (np.diff(p, axis=0) != 0).any(axis=1).all(), f"road {k} « {r['name']} »: a repeated point"
            assert (p[:, 0] >= x0).all() and (p[:, 0] <= x1).all() and (p[:, 1] >= y0).all() and (p[:, 1] <= y1).all(), \
                f"road {k} « {r['name']} »: a point outside the frame"
            assert (p[:, 0] >= bx0).all() and (p[:, 0] <= bx1).all() and (p[:, 1] >= by0).all() and (p[:, 1] <= by1).all()
            lines.append(shapely.LineString(p))
            owner.append(k)
            n_pts += len(p)
            m += float(np.hypot(*np.diff(p, axis=0).T).sum())
        drawn.append(m)
    owner = np.array(owner)
    passed(f"every line decodes, without a repeated point, inside the frame {doc['frame']} and inside the file's bounds {doc['bounds']}: "
           f"{len(roads):,} roads, {len(lines):,} lines, {n_pts:,} points")

    assert all(r["class"] in CLASSES for r in roads)
    key = [(CLASSES.index(r["class"]), -r["length_m"]) for r in roads]
    assert key == sorted(key), "the roads are not in the order class, then length (the longest first)"
    passed("every class is one of trunk, primary, secondary, tertiary; the roads are in that order of class, the longest first within each")
    for c in CLASSES:
        ks = [k for k, r in enumerate(roads) if r["class"] == c]
        print(f"      {c:<9} {len(ks):>5,} roads  {sum(len(roads[k]['lines']) for k in ks):>5,} lines  "
              f"{sum(roads[k]['length_m'] for k in ks) / 1000:>8.1f} km (length_m)  {sum(drawn[k] for k in ks) / 1000:>8.1f} km (lines as drawn)  "
              f"longest: « {roads[ks[0]]['name']} » {roads[ks[0]]['length_m'] / 1000:.1f} km")
    print(f"      {'all':<9} {len(roads):>5,} roads  {len(lines):>5,} lines  {sum(r['length_m'] for r in roads) / 1000:>8.1f} km (length_m)  "
          f"{sum(drawn) / 1000:>8.1f} km (lines as drawn)")

    worst = 0.0
    for k, r in enumerate(roads):
        pts = sum(len(f) // 2 for f in r["lines"])
        diff = abs(drawn[k] - r["length_m"])
        assert diff <= LENGTH_PCT / 100 * r["length_m"] + 2.0 * pts, f"« {r['name']} »: lines {drawn[k]:.0f} m for a length of {r['length_m']} m"
        worst = max(worst, diff / r["length_m"] if r["length_m"] >= 1000 else 0.0)
    passed(f"length_m is the length of the lines drawn to within {LENGTH_PCT:g} % and 2 m a point; for the roads of 1 km or more the "
           f"largest difference is {100 * worst:.2f} %; in all {100 * (sum(drawn) / sum(r['length_m'] for r in roads) - 1):+.3f} %")

    unnamed = [r for r in roads if r["name"] == ""]
    assert all(r["class"] in ("trunk", "primary") for r in unnamed)
    names = [r["name"] for r in roads if r["name"]]
    assert all(n == n.strip() and "  " not in n and "\n" not in n and "\t" not in n for n in names)
    assert not any(n.lower() in ("nan", "none", "null", "unnamed") for n in names)
    passed(f"names: {len(names):,} roads have one ({len(set(names)):,} distinct); {len(unnamed)} have none, all trunk or primary "
           f"({sum(r['class'] == 'trunk' for r in unnamed)} trunk, {sum(r['class'] == 'primary' for r in unnamed)} primary; "
           f"{sum(r['length_m'] for r in unnamed) / 1000:.2f} km); no name is « nan », « none » or « null »; none begins or ends with a space")

    # ---- inside the 82
    territory = shapely.union_all([polygon(p) for p in fine["territory"]])
    shapely.prepare(territory)
    far, n_out = farthest_outside(lines, territory)
    assert far <= tol + ROUNDING_M, f"a road reaches {far:.2f} m outside the 82"
    passed(f"no road outside the 82 (the territory of outlines_fine.json) by more than the tolerance of {tol:g} m plus {ROUNDING_M:g} m for "
           f"the rounding: {n_out:,} of {len(lines):,} lines pass the outline, the farthest point by {far:.2f} m")
    territory_c = shapely.union_all([polygon(p) for p in coarse["territory"]])
    far_c, n_out_c = farthest_outside(lines, territory_c)
    print(f"      for information, against the coarser territory of outlines.json (25 m): {n_out_c:,} lines pass it, the farthest point by {far_c:.1f} m")

    # ---- the autoroutes are not repeated
    near = shapely.buffer(shapely.union_all([shapely.LineString(decode(f, 2)) for p in hw["pieces"] for f in p["lines"]]), NEAR_M)
    shapely.prepare(near)
    shares = []
    for k, r in enumerate(roads):
        if r["class"] != "trunk":
            continue
        own = np.array(lines)[owner == k]
        share = float(shapely.length(shapely.intersection(own, near)).sum() / shapely.length(own).sum())
        shares.append((share, r["name"], r["length_m"]))
    over = [s for s in shares if s[0] > 0.5]
    assert all(s[2] < ALONG_MIN_M for s in over), f"a trunk road lies along an autoroute line: {over}"
    top = sorted(shares, reverse=True)[:3]
    passed(f"the autoroutes of highways.json are not repeated: of {len(shares)} trunk roads, none of {ALONG_MIN_M:g} m or more lies within "
           f"{NEAR_M:g} m of their lines over more than half of its length ({len(over)} shorter ones do: they cross an autoroute); the largest shares: "
           + "; ".join(f"« {n} » ({m:,} m) {100 * s:.0f} %" for s, n, m in top))
    assert not any("_link" in r["class"] or r["class"] == "motorway" for r in roads)

    # ---- places
    ms = doc["places"]["municipalities"]
    assert [(m["code"], m["name"], m["part"]) for m in ms] == [(m["code"], m["name"], m["part"]) for m in coarse["municipalities"]]
    assert len(ms) == 82 and [sum(m["part"] == p for m in ms) for p in ("island", "laval", "ring")] == [16, 1, 65]
    passed("82 municipalities, with the code, the name and the part of outlines.json, in its order (16 island, 1 Laval, 65 ring)")
    water = shapely.union_all([polygon(p) for p in coarse["water"]])
    water_f = shapely.union_all([polygon(p) for p in fine["water"]])
    fine_by_code = {m["code"]: multi(m["polygons"]) for m in fine["municipalities"]}
    coarse_by_code = {m["code"]: multi(m["polygons"]) for m in coarse["municipalities"]}
    edge = []
    for m in ms:
        assert set(m) == {"code", "name", "part", "point"} and len(m["point"]) == 2 and all(type(v) is int for v in m["point"])
        pt = shapely.Point(m["point"])
        own = coarse_by_code[m["code"]]
        assert own.contains(pt), f"{m['name']}: the label point is not inside its polygon of outlines.json"
        assert fine_by_code[m["code"]].contains(pt), f"{m['name']}: the label point is not inside its polygon of outlines_fine.json"
        assert not water.contains(pt) and not water_f.contains(pt), f"{m['name']}: the label point is in the water"
        edge.append((min(float(shapely.distance(pt, shapely.boundary(own))), float(shapely.distance(pt, water))), m["name"]))
    edge.sort()
    passed("82 municipal label points, each inside its own polygon of outlines.json (and of outlines_fine.json) and in no water polygon of "
           f"either file; distance to the limit or the water of outlines.json: from {edge[0][0]:.0f} m ({edge[0][1]}) and "
           f"{edge[1][0]:.0f} m ({edge[1][1]}) to {edge[-1][0]:.0f} m ({edge[-1][1]})")

    bs = doc["places"]["boroughs"]
    assert len(bs) == 19 and len({b["name"] for b in bs}) == 19
    montreal = coarse_by_code[MONTREAL]
    edge = []
    for b in bs:
        assert set(b) == {"name", "name_source", "point"} and b["name"] and b["name_source"] and len(b["point"]) == 2 and all(type(v) is int for v in b["point"])
        # the two spellings differ only by en dashes in place of plain hyphens
        assert b["name"].replace("–", "-") == b["name_source"] and "–" not in b["name_source"], (b["name"], b["name_source"])
        pt = shapely.Point(b["point"])
        assert montreal.contains(pt) and fine_by_code[MONTREAL].contains(pt), f"{b['name']}: the label point is not inside the municipality of Montréal"
        assert not water.contains(pt) and not water_f.contains(pt), f"{b['name']}: the label point is in the water"
        edge.append((min(float(shapely.distance(pt, shapely.boundary(montreal))), float(shapely.distance(pt, water))), b["name"]))
    assert len({tuple(b["point"]) for b in bs} | {tuple(m["point"]) for m in ms}) == 101
    edge.sort()
    dashed = sorted(b["name"] for b in bs if b["name"] != b["name_source"])
    assert dashed == sorted(COMPOUND), f"the names written with an en dash are not the six of the ruling: {dashed}"
    assert len({b["name_source"] for b in bs}) == 19
    passed("boroughs: two spellings; « name » has an en dash between the parts of the six compound names, and is « name_source » for "
           "the 13 others: " + "; ".join(f"« {n} »" for n in dashed))
    passed("19 boroughs, 19 distinct names, each label point inside the polygon of the municipality of Montréal (code 66023) of outlines.json "
           f"and in no water polygon; the nearest to Montréal's limit or the water: {edge[0][0]:.0f} m ({edge[0][1]}); the 101 points are distinct")

    # ---- names equal the sources'
    by_name = {}
    for k, r in enumerate(roads):
        by_name.setdefault(r["name"], []).append(k)
    for n in SPOT:
        assert n in by_name, f"« {n} » is not among the roads"
    passed(f"ten names found by name, as OpenStreetMap writes them ({len(SPOT)} of {len(SPOT)}):")
    for n in SPOT:
        ks = by_name[n]
        per = {c: [roads[k]["length_m"] for k in ks if roads[k]["class"] == c] for c in CLASSES}
        print(f"      « {n} »: " + "; ".join(f"{c} {len(v)} road{'s' if len(v) > 1 else ''}, {sum(v) / 1000:.1f} km" for c, v in per.items() if v))
    here = shapely.Point(CROSSING)
    got = sorted({roads[owner[i]]["name"] for i in np.flatnonzero(shapely.dwithin(np.array(lines), here, 30.0))})
    assert "Avenue du Parc" in got and any(n.startswith("Avenue du Mont-Royal") for n in got), got
    passed(f"the lines carry their names: within 30 m of x {CROSSING[0]:,}, y {CROSSING[1]:,} (avenue du Parc at avenue du Mont-Royal) pass "
           + ", ".join(f"« {n} »" for n in got))

    if a.osm is None:
        print("NOT RUN  the road names against the extract (no --osm)")
    else:
        import pyogrio
        from pyproj import Transformer
        tr = Transformer.from_crs(32188, 4326, always_xy=True)
        lon, lat = tr.transform([x0, x1, x0, x1], [y0, y0, y1, y1])
        osm = pyogrio.read_dataframe(a.osm.expanduser(), layer="lines", bbox=(min(lon), min(lat), max(lon), max(lat)),
                                     where="highway IN ('trunk', 'primary', 'secondary', 'tertiary')", columns=["name", "highway"], read_geometry=False)
        tags = {c: {n for n in osm.loc[osm.highway == c, "name"] if isinstance(n, str)} for c in CLASSES}
        for r in roads:
            assert r["name"] == "" or r["name"] in tags[r["class"]], f"« {r['name']} » ({r['class']}) is not a name tag of the extract"
        passed(f"names equal the source's: each of the {len(names):,} road names is, letter for letter, the « name » tag of a way of the same "
               f"class in the extract ({len(osm):,} ways of the four classes read in the frame; {sum(len(v) for v in tags.values()):,} "
               f"pairs of name and class)")

    if a.boroughs is None:
        print("NOT RUN  the borough names and polygons against the City's file (no --boroughs)")
    else:
        import geopandas as gpd
        lim = gpd.read_file(a.boroughs.expanduser())
        bor = lim[lim["TYPE"] == "Arrondissement"].to_crs(32188)
        assert len(bor) == 19 and [b["name_source"] for b in bs] == list(bor["NOM"])
        for b, geom in zip(bs, bor.geometry.values):
            assert shapely.contains(geom, shapely.Point(b["point"])), f"{b['name']}: the label point is not inside the borough's polygon"
        passed(f"boroughs: the 19 « name_source » are, letter for letter and in the file's order, the field NOM of the 19 rows of the City's file whose "
               f"TYPE is « Arrondissement » (of {len(lim)} rows; the other {len(lim) - 19}: {', '.join(sorted(set(lim['TYPE']) - {'Arrondissement'}))}); "
               f"each label point is inside its own borough's polygon")
        print("      " + "; ".join(b["name_source"] for b in bs))

    texts = list(strings(doc))
    for place, s in texts:
        assert ABSOLUTE.search(s) is None, f"{place}: an absolute path in « {s} »"
    for probe, want in (("/Users/someone/file", True), ("~/data/file.json", True), ("see C:\\data", True), ("static/data/highways.json", False),
                        ("Chemin du Bord-du-Lac - Lakeshore Drive", False), ("Desserte nord Laval Est (A-440)", False)):
        assert bool(ABSOLUTE.search(probe)) is want, probe
    passed(f"no absolute path in the file's {len(texts):,} strings (keys included); the check itself finds three invented paths and "
           f"nothing in a relative path or in two road names")

    n_fr, _ = check_french(doc, [doc["credit"]["roads"]], french_table(REPO / "prep" / "sources" / "texts_fr.csv"))
    passed(f"French: the credit of the roads has its French in « fr », the last key, equal to prep/sources/texts_fr.csv: « {doc['fr'][doc['credit']['roads']]} »")

    print(f"{N['checks']} checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
