#!/usr/bin/env python
"""check_image.py: a picture for checking the map files by eye, drawn from the JSON files alone.

Reads static/data/outlines.json, outlines_fine.json and highways.json, decodes them with its own code, and draws:
the coarse outlines of the 82 municipalities (three parts), the outside, the water and the autoroutes coloured by
decade of opening; one small map per decade; and one close view from the fine file.

    python prep/check_image.py --out PATH/TO/check.png
"""
import argparse
import json
import sys
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from matplotlib.collections import LineCollection, PatchCollection
from matplotlib.lines import Line2D
from matplotlib.patches import Patch, PathPatch
from matplotlib.path import Path as MPath

REPO = Path(__file__).resolve().parents[1]
INK, GREY = "#191919", "#666666"
PART_FILL = {"island": "#e2dcef", "laval": "#d9e8d2", "ring": "#eeeeee"}
PART_NAME = {"island": "the island of Montréal (16 municipalities)", "laval": "Laval (1)", "ring": "the ring (65)"}
OUTSIDE, WATER, EDGE, OUTLINE = "#f4ecdc", "#cfe0ee", "#a6a6a6", "#6a6a6a"
# one colour a decade, a fixed order (checked for neighbouring pairs; the small maps separate the decades without colour)
DECADES = [1950, 1960, 1970, 1980, 1990, 2000, 2010]
DECADE_COLOUR = dict(zip(DECADES, ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2"]))


def points(flat):
    return np.cumsum(np.asarray(flat, dtype=np.int64).reshape(-1, 2), axis=0)


def patch(polygon_rings, **kw):
    verts, codes = [], []
    for flat in polygon_rings:
        p = points(flat)
        verts.extend(p.tolist() + [p[0].tolist()])
        codes.extend([MPath.MOVETO] + [MPath.LINETO] * (len(p) - 1) + [MPath.CLOSEPOLY])
    return PathPatch(MPath(np.asarray(verts, dtype=float), codes), **kw)


def base(ax, out, frame, lw_edge=0.35, part_fill=True):
    ax.add_collection(PatchCollection([patch(p) for p in out["outside"]], facecolor=OUTSIDE, edgecolor="none", zorder=1))
    for m in out["municipalities"]:
        ax.add_collection(PatchCollection([patch(p) for p in m["polygons"]], facecolor=PART_FILL[m["part"]] if part_fill else "#eeeeee",
                                          edgecolor=EDGE, linewidth=lw_edge, zorder=2))
    ax.add_collection(PatchCollection([patch(p) for p in out["water"]], facecolor=WATER, edgecolor="none", zorder=3))
    for m in out["municipalities"]:        # the limits again over the water, thin
        ax.add_collection(PatchCollection([patch(p) for p in m["polygons"]], facecolor="none", edgecolor=EDGE, linewidth=lw_edge * 0.6,
                                          alpha=0.6, zorder=4))
    ax.add_collection(PatchCollection([patch(p) for p in out["territory"]], facecolor="none", edgecolor=OUTLINE, linewidth=0.9, zorder=5))
    ax.set_xlim(frame[0], frame[2]); ax.set_ylim(frame[1], frame[3])
    ax.set_aspect("equal"); ax.set_xticks([]); ax.set_yticks([])
    for s in ax.spines.values():
        s.set_color("#bbbbbb"); s.set_linewidth(0.6)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--data-dir", type=Path, default=REPO / "static" / "data")
    a = ap.parse_args()
    load = lambda n: json.loads((a.data_dir / n).read_text(encoding="utf-8"))
    coarse, fine, hw = load("outlines.json"), load("outlines_fine.json"), load("highways.json")
    frame = coarse["frame"]
    lines = {d: [] for d in DECADES}
    km = {d: 0.0 for d in DECADES}
    for p in hw["pieces"]:
        d = p["year"] // 10 * 10
        lines[d].extend(points(f) for f in p["lines"])
        km[d] += p["length_km"]

    fig = plt.figure(figsize=(22, 13.2), dpi=100, facecolor="white")
    gs = fig.add_gridspec(4, 4, width_ratios=[2.35, 2.35, 1, 1], left=0.012, right=0.988, top=0.93, bottom=0.03, wspace=0.03, hspace=0.12)
    ax = fig.add_subplot(gs[:, :2])
    base(ax, coarse, frame)
    for d in DECADES:
        ax.add_collection(LineCollection(lines[d], colors=DECADE_COLOUR[d], linewidths=2.0, capstyle="round", zorder=6))
    h1 = [Line2D([], [], color=DECADE_COLOUR[d], lw=3, label=f"{d}s: {km[d]:.1f} km") for d in DECADES]
    h2 = [Patch(facecolor=PART_FILL[k], edgecolor=EDGE, label=PART_NAME[k]) for k in ("island", "laval", "ring")] + \
         [Patch(facecolor=WATER, edgecolor="none", label="water"), Patch(facecolor=OUTSIDE, edgecolor="none", label="outside the 82"),
          Line2D([], [], color=OUTLINE, lw=1.2, label="outline of the 82 together")]
    leg = ax.legend(handles=h1, title="autoroutes by decade of opening\n(sum of length_km, highways.json)", loc="upper left", fontsize=11,
                    title_fontsize=11, frameon=True, framealpha=0.95, edgecolor="#bbbbbb", labelcolor=INK)
    ax.add_artist(leg)
    ax.legend(handles=h2, loc="lower right", fontsize=11, frameon=True, framealpha=0.95, edgecolor="#bbbbbb", labelcolor=INK)
    n_w = len(coarse["water"])
    ax.set_title(f"outlines.json (coarse, tolerance {coarse['simplification']['water']['tolerance_m']:g} m): 82 municipalities, {n_w} water polygons; "
                 f"highways.json: {len(hw['pieces'])} pieces, {sum(km.values()):.1f} km", fontsize=13, color=INK, loc="left")
    bar = 20_000                                                       # a 20 km scale bar
    x0, y0 = frame[0] + 4000, frame[1] + 4000
    ax.plot([x0, x0 + bar], [y0, y0], color=INK, lw=2, solid_capstyle="butt", zorder=9)
    ax.text(x0 + bar / 2, y0 + 1200, "20 km", ha="center", va="bottom", fontsize=11, color=INK, zorder=9)

    cells = [(r, c) for r in range(4) for c in (2, 3)]
    b = hw["bounds"]
    pad = 6000
    small = [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad]
    for d, (r, c) in zip(DECADES, cells):
        sx = fig.add_subplot(gs[r, c])
        base(sx, coarse, small, lw_edge=0.2, part_fill=False)
        earlier = [ln for e in DECADES if e < d for ln in lines[e]]
        sx.add_collection(LineCollection(earlier, colors="#9a9a9a", linewidths=1.0, zorder=6))
        sx.add_collection(LineCollection(lines[d], colors=DECADE_COLOUR[d], linewidths=2.2, capstyle="round", zorder=7))
        sx.set_title(f"{d}s: {km[d]:.1f} km (grey: earlier)", fontsize=10.5, color=INK, loc="left", pad=3)
    r, c = cells[7]
    zx = fig.add_subplot(gs[r, c])
    cx, cy, half = 297_000, 5_038_500, 6000                              # a close view, 12 km wide, from the fine file
    base(zx, fine, [cx - half, cy - half, cx + half, cy + half], lw_edge=0.5)
    for d in DECADES:
        zx.add_collection(LineCollection(lines[d], colors=DECADE_COLOUR[d], linewidths=1.8, zorder=6))
    zx.set_title(f"fine file ({fine['simplification']['water']['tolerance_m']:g} m), 12 km wide", fontsize=10.5, color=INK, loc="left", pad=3)
    fig.suptitle("Check image, decoded from the JSON files of static/data/ only (EPSG:32188, north up) · OpenMobilityData MTL",
                 fontsize=15, color=INK, x=0.012, ha="left", y=0.975)
    a.out.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(a.out, dpi=100, facecolor="white")
    print(f"wrote {a.out.name}: decades " + ", ".join(f"{d}s {km[d]:.1f} km" for d in DECADES))
    return 0


if __name__ == "__main__":
    sys.exit(main())
