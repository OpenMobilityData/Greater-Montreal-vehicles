#!/usr/bin/env python
"""prep_highways.py: the autoroute sections with their opening years, static/data/highways.json.

The 98 pieces of prep/sources/highway_sections_public.csv (the motorway lines inside the 82 municipalities of the
Communauté métropolitaine de Montréal, each cut where its opening year changes). The attributes are copied from the
table; nothing is computed but the simplification of the lines.

  --table      the public table of the 98 pieces (default: prep/sources/highway_sections_public.csv)
  --geometry   a GeoParquet file with the same 98 rows and a « geometry » column (lines, EPSG:32188, metres), built
               from OpenStreetMap ways (© OpenStreetMap contributors, ODbL); it is not in this repository. It is the
               videos' file and carries their years: the table's year may differ from it only where the table's
               conflict_note reads « the videos draw this piece from <that year> » (pieces P005 to P008, the
               Métropolitaine: 1960 in the application, 1959 in the videos; region protocol section 56)

    python prep/prep_highways.py --geometry PATH/TO/highway_sections_32188.parquet

The last key of the file, « fr », gives the French of the statuses, of the sources of the years and of the notes
on realignment (the English text → its French, from the public table prep/sources/texts_fr.csv); a text without
approved French is not in it and is shown as the file gives it. The names of the sections numbered by the Répertoire
(ids « A », the route, « - », a number) are the Répertoire's own French words and are not in it; the names of the
other sections (the table's own descriptions, in English: W16, December 17, 2026) are.

Lines: merged where they join, simplified with the Douglas–Peucker rule at a tolerance of 3 m (--tolerance),
rounded to whole metres, delta-encoded (prep/FORMAT.md). Signed « OpenMobilityData MTL ».
"""
import argparse
import json
import re
import sys
from pathlib import Path

import geopandas as gpd
import numpy as np
import pandas as pd
import shapely

import textslib

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
EPSG = 32188
# the id of a section of the Répertoire des autoroutes du Québec: « A », the route, « - », a number (its name is in French)
REPERTOIRE_ID = re.compile(r"A\d+-\d+")


def number(cell):
    s = str(cell).strip()
    return int(s) if re.fullmatch(r"[+-]?\d+", s) else float(s)


def split(cell, sep):
    return [x.strip() for x in cell.split(sep)] if cell != "" else []


def delta(coords):
    """[[x0, y0], [x1, y1], ...] in whole metres -> [x0, y0, x1-x0, y1-y0, x2-x1, y2-y1, ...]"""
    c = np.asarray(coords, dtype=np.int64)
    d = np.vstack([c[:1], np.diff(c, axis=0)])
    return d.ravel().tolist()


def encode_lines(geom, tol):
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


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--geometry", required=True, type=Path, help="GeoParquet of the 98 pieces with their lines (EPSG:32188)")
    ap.add_argument("--table", type=Path, default=HERE / "sources" / "highway_sections_public.csv", help="the public table of the 98 pieces (CSV)")
    ap.add_argument("--tolerance", type=float, default=3.0, help="simplification tolerance in metres (default 3)")
    ap.add_argument("--out", type=Path, default=REPO / "static" / "data" / "highways.json")
    a = ap.parse_args()
    t = pd.read_csv(a.table.expanduser(), dtype=str, keep_default_na=False, encoding="utf-8")
    g = gpd.read_parquet(a.geometry.expanduser())
    assert g.crs is not None and g.crs.to_epsg() == EPSG, f"the geometry is not in EPSG:{EPSG}"
    assert len(t) == len(g) == 98, (len(t), len(g))
    # the geometry file holds the same rows as the table: the same pieces, in the same order, with the same year and length
    assert t.piece_id.tolist() == g.piece_id.tolist(), "the table and the geometry file do not hold the same pieces"
    # The geometry file is the videos' own (it carries their years). The public table may give a piece another year only
    # where its conflict_note says so in these words: « the videos draw this piece from <the geometry file's year> »
    # (the Métropolitaine, pieces P005 to P008: 1960 in the application, 1959 in the videos; region protocol section 56).
    app_only = []
    for r, gy in zip(t.itertuples(), g.year):
        if int(r.year) != int(gy):
            assert f"the videos draw this piece from {int(gy)}" in r.conflict_note, \
                f"{r.piece_id}: year {r.year} in the table, {int(gy)} in the geometry file, and no note says the videos differ"
            app_only.append(f"{r.piece_id} {r.year} (videos {int(gy)})")
    assert np.abs(t.length_km.astype(float).to_numpy() - g.length_km.to_numpy()).max() < 1e-9
    assert t.piece_id.is_unique and (t.year != "").all() and (t.status != "").all()
    assert all(re.fullmatch(r"P\d{3}", p) for p in t.piece_id)

    pieces, n_in, n_out, n_lines, n_dropped = [], 0, 0, 0, 0
    xmin = ymin = np.inf
    xmax = ymax = -np.inf
    for r, geom in zip(t.itertuples(), g.geometry.values):
        lines, dropped = encode_lines(geom, a.tolerance)
        assert lines, f"{r.piece_id}: no line left"
        n_in += int(shapely.get_num_coordinates(geom))
        n_out += sum(len(ln) // 2 for ln in lines)
        n_lines += len(lines)
        n_dropped += dropped
        b = shapely.bounds(geom)
        xmin, ymin, xmax, ymax = min(xmin, b[0]), min(ymin, b[1]), max(xmax, b[2]), max(ymax, b[3])
        piece = {"piece_id": r.piece_id,
                 "autoroutes": split(r.autoroutes, ";"),
                 "section_ids": split(r.section_ids, "|"),
                 "sections": split(r.sections, "||"),
                 "year": number(r.year),
                 "year_source": r.year_source,
                 "status": r.status,
                 "length_km": number(r.length_km)}
        if r.flag != "":
            piece["flag"] = r.flag
        piece["lines"] = lines
        pieces.append(piece)
    doc = {"format": "greater-montreal-vehicles/highways/1",
           "signature": "OpenMobilityData MTL",
           "what": "the motorway lines inside the 82 municipalities of the Communauté métropolitaine de Montréal, in 98 pieces, "
                   "each with the year from which it is drawn",
           "crs": f"EPSG:{EPSG}", "units": "metre",
           "simplification": {"rule": "Douglas–Peucker", "tolerance_m": a.tolerance, "rounding": "whole metres"},
           "encoding": "lines: a list of lines; each line is a flat list of whole numbers [x0, y0, dx1, dy1, dx2, dy2, ...]: "
                       "the first point, then for each later point its difference from the point before it",
           "bounds": [int(np.floor(xmin)), int(np.floor(ymin)), int(np.ceil(xmax)), int(np.ceil(ymax))],
           "length_note": "length_km is the table's length of the piece (half the sum of the two carriageways where the road is "
                          "divided, the full length where one way carries both directions); it is not the length of the lines drawn",
           "flag_note": "flag is the table's column « flag »; it is present only on the pieces that have one (a realigned structure: "
                        "today's alignment is drawn from the first opening)",
           "sources": {"table": "prep/sources/" + a.table.name,
                       "columns": "piece_id, autoroutes (split at « ; »), section_ids (split at « | »), sections (split at « || »), "
                                  "year, year_source, status, length_km, flag (where not empty)",
                       "lines": "© OpenStreetMap contributors (ODbL); the file of lines is not in this repository"},
           "pieces": pieces}
    # the names of the sections that are not the Répertoire's (each name begins with its id in brackets)
    for p in pieces:
        assert len(p["section_ids"]) == len(p["sections"]), p["piece_id"]
        assert all(s.startswith(f"[{i}] ") for i, s in zip(p["section_ids"], p["sections"])), p["piece_id"]
    own_sections = [s for p in pieces for i, s in zip(p["section_ids"], p["sections"]) if not REPERTOIRE_ID.fullmatch(i)]
    # the French of the texts the app shows: the last key, so that nothing before it moves
    doc["fr"], without = textslib.french([p["status"] for p in pieces] + [p["flag"] for p in pieces if "flag" in p]
                                         + [p["year_source"] for p in pieces] + own_sections)
    a.out.parent.mkdir(parents=True, exist_ok=True)
    s = json.dumps(doc, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n"
    a.out.write_text(s, encoding="utf-8")
    print(f"wrote {a.out.name}: {len(s.encode('utf-8')):,} bytes; {len(pieces)} pieces ({sum('flag' in p for p in pieces)} with a flag), "
          f"{n_lines} lines, {n_out:,} points (from {n_in:,}; tolerance {a.tolerance:g} m); lines of fewer than two points once rounded, "
          f"left out: {n_dropped}; sum of length_km {sum(p['length_km'] for p in pieces):.2f}")
    print(f"French (key « fr »): {len(doc['fr'])} texts; shown without French in the table: {without or 'none'}")
    print(f"years of the application's own, where the videos' geometry file has another: {', '.join(app_only) or 'none'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
