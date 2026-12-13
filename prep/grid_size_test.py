#!/usr/bin/env python
"""The grid-size test of the dot layer: file size and look at several cell sizes (50, 100 and 200 m by default).

The dot layer holds one row for each LIFE of a dot (a modelled position, the time the dot enters the picture, the
time it leaves). The web app must not receive the positions: it receives, for each cell of a square grid, the lives
of the cell's dots (entering year end, leaving year end, fuel class by year end) and scatters that many dots at
random inside the cell, on land. This script builds one trial grid file a cell size (format: FORMAT_GRID.md;
encoder and decoders: gridlib.py), checks each DECODED file against the published values by year, and draws stills
that compare the dot layer's own picture with the picture a browser would draw from each grid.

Every path is an argument; nothing is read or written elsewhere. Steps (--steps, comma separated):
  build    the trial grids (grid_<size>.bin.gz in --grids-dir) and the table grid_size_test_sizes.csv (--out-dir)
  check    from the decoded files: living lives at every year end by part against --values; classes 2011-2025
           against the two input tables read directly
  stills   1920 x 1080 stills (reference, and one a size) of the wide view and of three close views, two year ends
  sheets   a 2 x 2 contact sheet a scene and year, and 1:1 crop sheets of the close scenes of the last year
  estimate (optional, not in the default) the size of a file that would hold, for each cell and year end, only HOW
           MANY dots enter, leave and change class, without pairing them into lives: printed, nothing written

Definitions (fixed by the test's brief):
  cell (ix, iy) = (floor(x / s), floor(y / s)), x and y in metres of EPSG:32188;
  part: island (pools M and R), Laval (L), ring (C);
  a life ENTERS at year end E = ceil(birth) - 1 and LEAVES at year end D = ceil(death) - 1 (none when death is
  infinite): it lives at the year ends E .. D - 1; a life with D <= E lives at no year end and is left out;
  class: « other » from E; an event at time t gives the new class from year end ceil(t) - 1;
  land mask: for the cells that touch water or the outer edge of the territory, one bit a 25 m sub-cell, 1 where
  the sub-cell's centre is on land inside the territory (from the outline and water layers ONLY, never from the
  dots); a cell whose mask would be all zeros gets all ones.

Needs numpy, pandas, pyarrow, shapely 2, geopandas, matplotlib, Pillow.
"""
import argparse
import sys
import time
from pathlib import Path

import numpy as np
import pandas as pd
import geopandas as gpd
import shapely

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import gridlib as GL

YEAR0, YEAR1 = 1899, 2025
N_YEARS = YEAR1 - YEAR0 + 1
SUB_M = 25
PART_OF_POOL = {"M": 0, "R": 0, "L": 1, "C": 2}
CLASS_YEARS = range(2011, 2026)
NO_END = 10 ** 6

# the video's drawing of the dots (copied from its renderer)
W, H = 1920, 1080
ROT_DEG = 34.0                      # the map is turned 34 degrees clockwise
MAP_BOX = (1920, 754)               # the video's map box: its wide frame fits the territory in this box less 12 px a side
COLOURS = {"other": "#1b3a6b", "hybrid": "#f47230", "bev": "#00b894"}
FLOOR, N_LOW, N_HIGH = 0.03, 20_000, 2_577_078      # the wide frame's opacity rule
WIDE_RADIUS = 1.0                   # px
CLOSE_W = 3399.0                    # m across the frame in the closest view
CLOSE_RADIUS = 2.0                  # px: max(1, min(2, sqrt(18000 / width))) at that width
CLOSE_OPACITY = 1.0
LAND, LAND_EDGE, OUTLINE = "#eeeeee", "#a6a6a6", "#6a6a6a"
PARK, WATER, BUILDING = "#dde5d8", "#ffffff", "#d4d4d4"
ROAD_PX = {"motorway": 8.0, "trunk": 7.0, "primary": 6.0, "secondary": 5.0, "tertiary": 4.0, "residential": 2.5,
           "unclassified": 2.5, "living_street": 2.5, "motorway_link": 3.5, "trunk_link": 3.5, "primary_link": 3.0,
           "secondary_link": 3.0, "tertiary_link": 3.0}
STILL_YEARS = (1958, 2025)
# close views: centres in EPSG:32188 (taken from street crossings of the map layer; no dot or building position)
SCENES = [
    ("wide", "Wide view of the 82 municipalities", None),
    ("parc-mont-royal", "Dense city: avenue du Parc at avenue du Mont-Royal", (297822.0, 5041878.0)),       # 45.51679 N, 73.58932 W
    ("blainville", "A suburb of the ring: Blainville, boulevard du Curé-Labelle at boulevard de la Seigneurie",
     (275962.0, 5058645.0)),                                                                                 # 45.66709 N, 73.87010 W
    ("lachine-32e", "A shore: the Lachine waterfront at 32e Avenue", (289776.0, 5032646.0)),                 # 45.43359 N, 73.69202 W
]
PANELS = ["reference"]              # then one a size


def say(s=""):
    print(s, flush=True)


# ------------------------------------------------------------------ the lives
def load_lives(a):
    """Every life of the dot layer with its part, entering and leaving year ends and class timeline."""
    d = pd.read_parquet(a.dots, columns=["x", "y", "pool", "birth", "death"])
    L = argparse.Namespace()
    L.n_rows = len(d)
    L.x, L.y = d.x.to_numpy(dtype=np.float64), d.y.to_numpy(dtype=np.float64)
    L.birth, L.death = d.birth.to_numpy(), d.death.to_numpy()
    L.part = d.pool.astype(str).map(PART_OF_POOL).to_numpy(dtype=np.int64)
    L.E = np.ceil(L.birth).astype(np.int64) - 1
    fin = np.isfinite(L.death)
    L.D = np.where(fin, np.ceil(np.where(fin, L.death, 0.0)).astype(np.int64) - 1, NO_END)
    L.keep = L.D > L.E
    assert L.E.min() >= YEAR0 and L.E.max() <= YEAR1 and L.D[fin].max() <= YEAR1
    ev = pd.read_parquet(a.events, columns=["row", "t", "cls"])
    L.ev_row, L.ev_t = ev.row.to_numpy(dtype=np.int64), ev.t.to_numpy()
    L.ev_cls = ev.cls.astype(str).map({c: i for i, c in enumerate(GL.CLASSES)}).to_numpy(dtype=np.int64)
    assert (np.diff(L.ev_row) >= 0).all() and ((np.diff(L.ev_row) > 0) | (np.diff(L.ev_t) >= 0)).all(), "events not sorted by row, t"
    # the class timeline of each life: (year end, class) changes
    row, cls = L.ev_row, L.ev_cls
    Y = np.maximum(np.ceil(L.ev_t).astype(np.int64) - 1, L.E[row])
    ok = (Y < L.D[row]) & L.keep[row]                    # a change at or after the leaving year end shows at no year end
    row, cls, Y = row[ok], cls[ok], Y[ok]
    last = np.r_[(row[1:] != row[:-1]) | (Y[1:] != Y[:-1]), True]       # several events in one year: the last one holds
    row, cls, Y = row[last], cls[last], Y[last]
    prev = np.r_[0, cls[:-1]]
    prev[np.r_[True, row[1:] != row[:-1]]] = 0
    ch = cls != prev                                     # a change to the class already held is no change
    row, cls, Y = row[ch], cls[ch], Y[ch]
    code = (Y - YEAR0) * 4 + cls
    rows_u, start, cnt = np.unique(row, return_index=True, return_counts=True)
    keys = [tuple(code[s_:s_ + c_].tolist()) for s_, c_ in zip(start[cnt > 1], cnt[cnt > 1])]
    single_codes, inv, n_single = np.unique(code[start[cnt == 1]], return_inverse=True, return_counts=True)
    freq = {(int(c_),): int(n_) for c_, n_ in zip(single_codes, n_single)}
    for k_ in keys:
        freq[k_] = freq.get(k_, 0) + 1
    ordered = sorted(freq, key=lambda k_: (-freq[k_], k_))
    index = {k_: i + 1 for i, k_ in enumerate(ordered)}
    L.timelines = [tuple((YEAR0 + c_ // 4, c_ % 4) for c_ in k_) for k_ in ordered]
    L.tl = np.zeros(L.n_rows, dtype=np.int64)
    L.tl[rows_u[cnt == 1]] = np.array([index[(int(c_),)] for c_ in single_codes], dtype=np.int64)[inv]
    L.tl[rows_u[cnt > 1]] = [index[k_] for k_ in keys]
    L.n_multi = len(keys)
    return L


def direct_class_counts(L, year):
    """(3 parts, 3 classes): the living lives at the end of that year, straight from the two input tables: a life
    lives when birth <= year + 1 < death; its class is that of its last event with t <= year + 1."""
    T = year + 1.0
    alive = (L.birth <= T) & (L.death > T)
    sel = L.ev_t <= T
    r, c = L.ev_row[sel], L.ev_cls[sel]
    lastev = np.r_[r[1:] != r[:-1], True] if len(r) else np.zeros(0, dtype=bool)
    state = np.zeros(L.n_rows, dtype=np.int64)
    state[r[lastev]] = c[lastev]
    out = np.zeros((3, 3), dtype=np.int64)
    np.add.at(out, (L.part[alive], state[alive]), 1)
    return out, alive, state


# ------------------------------------------------------------------ land (outline and water layers only)
def load_land(a):
    csd = gpd.read_parquet(a.outline)
    wa = gpd.read_parquet(a.water)
    assert csd.crs.to_epsg() == 32188 and wa.crs.to_epsg() == 32188
    u82 = shapely.union_all(csd.geometry.values)
    parts = shapely.get_parts(shapely.get_parts(shapely.make_valid(wa.geometry.values)))
    water = shapely.union_all(parts[shapely.get_type_id(parts) == 3])
    land = shapely.difference(u82, water)
    shapely.prepare(land)
    return argparse.Namespace(u82=u82, water=water, land=land, n_muni=len(csd))


def cell_masks(land, cix, ciy, s):
    """For each cell: touches (water or the outer edge), bits (k, k) [row south to north, column west to east]."""
    k = s // SUB_M
    off = (np.arange(k) + 0.5) * SUB_M
    px = (cix * s)[:, None, None] + off[None, None, :] + np.zeros((1, k, 1))
    py = (ciy * s)[:, None, None] + off[None, :, None] + np.zeros((1, 1, k))
    bits = shapely.contains_xy(land, px.ravel(), py.ravel()).reshape(len(cix), k, k)
    boxes = shapely.box(cix * s, ciy * s, (cix + 1) * s, (ciy + 1) * s)
    touch = ~shapely.contains_properly(land, boxes)
    return touch, bits


# ------------------------------------------------------------------ build
def grid_path(a, s):
    return Path(a.grids_dir) / f"grid_{s}.bin.gz"


def build(a, L, land):
    rows = []
    k_ = L.keep
    for s in a.sizes:
        t0 = time.time()
        ix, iy = np.floor(L.x[k_] / s).astype(np.int64), np.floor(L.y[k_] / s).astype(np.int64)
        cells = np.unique(np.stack([iy, ix], axis=1), axis=0)
        ciy, cix = cells[:, 0], cells[:, 1]
        touch, bits = cell_masks(land.land, cix, ciy, s)
        assert bits[~touch].all(), "a cell wholly on land with a sub-cell centre off land"
        any_, all_ = bits.any(axis=(1, 2)), bits.all(axis=(1, 2))
        zero = touch & ~any_
        ship = touch & any_ & ~all_                       # all ones (and all zeros made all ones) = no mask needed
        dcode = np.where(L.D[k_] == NO_END, 0, L.D[k_] - L.E[k_])
        gz, raw, n = GL.encode_grid(s, SUB_M, YEAR0, N_YEARS, ix, iy, L.part[k_], L.E[k_] - YEAR0, dcode, L.tl[k_], L.timelines,
                                    mask_cells=(cix[ship], ciy[ship]), mask_bits=bits[ship])
        out = grid_path(a, s)
        with open(out, "wb") as f:
            f.write(gz)
        dt = time.time() - t0
        g = GL.decode_grid(gz)
        liv = GL.living_by_cell(g, YEAR1)
        row = dict(cell_m=s, occupied_cells=n["cells"], records=n["records"], runs=n["runs"], lives=n["lives"], timelines=n["timelines"],
                   bytes_raw=raw, bytes_gzip=len(gz), cells_touching_water_or_edge=int(touch.sum()), cells_with_mask=n["masks"],
                   cells_touching_mask_all_ones=int((touch & all_).sum()), cells_mask_all_zeros_made_all_ones=int(zero.sum()),
                   max_living_in_a_cell_2025=int(liv.max()), median_living_cells_with_a_living_dot_2025=float(np.median(liv[liv > 0])),
                   cells_with_a_living_dot_2025=int((liv > 0).sum()), median_living_all_occupied_cells_2025=float(np.median(liv)),
                   seconds_to_build=round(dt, 1))
        rows.append(row)
        say(f"build {s} m: {n['cells']:,} occupied cells, {n['records']:,} records, {n['runs']:,} runs, {n['lives']:,} lives, "
            f"{n['timelines']} timelines; {raw:,} bytes raw, {len(gz):,} gzip-compressed; sections (bytes) {n['section_bytes']}")
        say(f"   masks: {int(touch.sum()):,} cells touch water or the outer edge; {n['masks']:,} carry a mask; {int((touch & all_).sum()):,} "
            f"touch with every sub-cell centre on land (no mask needed); {int(zero.sum()):,} would be all zeros and are all ones (no mask)")
        say(f"   living dots in one cell at the end of {YEAR1}: largest {int(liv.max()):,}; median over the {int((liv > 0).sum()):,} cells "
            f"with a living dot {np.median(liv[liv > 0]):g}; median over all occupied cells {np.median(liv):g}; built in {dt:.1f} s -> {out.name}")
    T = pd.DataFrame(rows)
    T.to_csv(Path(a.out_dir) / "grid_size_test_sizes.csv", index=False)
    say(f"wrote grid_size_test_sizes.csv ({len(T)} rows)")


# ------------------------------------------------------------------ checks (from the decoded files)
def check(a, L):
    V = pd.read_csv(a.values).set_index("year")
    assert list(V.index) == list(range(YEAR0, YEAR1 + 1)) and (V.island + V.laval + V.ring == V.total).all()
    public = V[["island", "laval", "ring"]].to_numpy(dtype=np.int64)
    direct = {y: direct_class_counts(L, y) for y in CLASS_YEARS}
    all_ok = True
    for s in a.sizes:
        data = grid_path(a, s).read_bytes()
        t0 = time.time()
        g = GL.decode_grid(data)
        t1 = time.time()
        gref = GL.decode_grid_reference(data)
        t2 = time.time()
        same = GL.same_tables(g, gref)
        say(f"check {s} m: decoded {g.n_runs:,} runs, {g.n_lives:,} lives ({t1 - t0:.1f} s); the sequential reference decoder gives "
            f"{'the same tables' if same else 'DIFFERENT TABLES'} ({t2 - t1:.1f} s)")
        liv = GL.living_by_part(g)
        diff = liv - public
        dtot = liv.sum(axis=1) - V.total.to_numpy()
        nbad = int((diff != 0).any(axis=1).sum() + 0)
        say(f"   living lives at each year end against the published table: years compared {len(liv)} ({YEAR0}-{YEAR1}); years with a "
            f"difference: island {int((diff[:, 0] != 0).sum())}, Laval {int((diff[:, 1] != 0).sum())}, ring {int((diff[:, 2] != 0).sum())}, "
            f"total {int((dtot != 0).sum())}; end of {YEAR1}: island {liv[-1, 0]:,}, Laval {liv[-1, 1]:,}, ring {liv[-1, 2]:,}, "
            f"total {int(liv[-1].sum()):,} (published {int(V.total[YEAR1]):,})")
        for j in np.flatnonzero((diff != 0).any(axis=1) | (dtot != 0)):
            say(f"      DIFFERENCE {YEAR0 + j}: decoded {liv[j].tolist()} published {public[j].tolist()}")
        ncmp, nd = 0, 0
        for y in CLASS_YEARS:
            dec = GL.living_by_part_class(g, y)
            ncmp += dec.size
            nd += int((dec != direct[y][0]).sum())
            if (dec != direct[y][0]).any():
                say(f"      CLASS DIFFERENCE {y}: decoded {dec.tolist()} direct {direct[y][0].tolist()}")
        d25 = GL.living_by_part_class(g, YEAR1)
        say(f"   classes {CLASS_YEARS[0]}-{CLASS_YEARS[-1]} against the two input tables read directly: {ncmp} numbers compared (15 year "
            f"ends x 3 parts x 3 classes), {nd} differ; end of {YEAR1} decoded, other / hybrid / bev: island {d25[0].tolist()}, Laval "
            f"{d25[1].tolist()}, ring {d25[2].tolist()}")
        # the cells: living lives by cell from the decoded file against the dot layer binned directly
        ncell, ncd = 0, 0
        for y in STILL_YEARS:
            alive = (L.birth <= y + 1.0) & (L.death > y + 1.0)
            ix = np.floor(L.x[alive] / s).astype(np.int64) - g.ix0
            iy = np.floor(L.y[alive] / s).astype(np.int64) - g.iy0
            dirc = np.bincount(iy * g.ncols + ix, minlength=g.ncols * g.nrows)
            decc = np.zeros(g.ncols * g.nrows, dtype=np.int64)
            decc[(g.cell_iy - g.iy0) * g.ncols + (g.cell_ix - g.ix0)] = GL.living_by_cell(g, y)
            ncell += int((dirc > 0).sum())
            ncd += int((dirc != decc).sum())
        say(f"   living lives by cell at the ends of {' and '.join(map(str, STILL_YEARS))} against the dot layer binned directly: {ncell:,} "
            f"occupied cells compared, {ncd} differ")
        all_ok &= same and nbad == 0 and int((dtot != 0).sum()) == 0 and nd == 0 and ncd == 0
    say("CHECKS: " + ("every comparison equal" if all_ok else "AT LEAST ONE DIFFERENCE (see above)"))
    return all_ok


# ------------------------------------------------------------------ drawing (the video's rules)
def rot(xy, c):
    th = np.radians(ROT_DEG)
    d = np.asarray(xy, dtype=np.float64) - c
    return np.column_stack([d[:, 0] * np.cos(th) + d[:, 1] * np.sin(th), -d[:, 0] * np.sin(th) + d[:, 1] * np.cos(th)])


def unrot(xy, c):
    th = np.radians(ROT_DEG)
    xy = np.asarray(xy, dtype=np.float64)
    return np.column_stack([xy[:, 0] * np.cos(th) - xy[:, 1] * np.sin(th), xy[:, 0] * np.sin(th) + xy[:, 1] * np.cos(th)]) + c


def opacity_for(n):
    f = float(np.clip(np.log(max(n or 1, 1) / N_LOW) / np.log(N_HIGH / N_LOW), 0.0, 1.0))
    return FLOOR ** f


def disc_kernel(radius):
    """The share of each pixel covered by a disc of that radius centred on the middle pixel (8 x 8 samples)."""
    h = int(np.ceil(radius + 0.5))
    g = (np.arange((2 * h + 1) * 8) + 0.5) / 8 - (h + 0.5)
    xx, yy = np.meshgrid(g, g)
    inside = (xx ** 2 + yy ** 2 <= radius ** 2).astype(np.float32)
    return inside.reshape(2 * h + 1, 8, 2 * h + 1, 8).mean(axis=(1, 3))


def dot_cover(tx, ty, xlim, ylim, radius):
    """For each pixel the number of dots covering it: a dot is a disc of that radius; its position is shared among
    the four nearest pixels."""
    m = (xlim[1] - xlim[0]) / W
    fx, fy = (tx - xlim[0]) / m - 0.5, (ylim[1] - ty) / m - 0.5
    ix, iy = np.floor(fx).astype(np.int64), np.floor(fy).astype(np.int64)
    ax_, ay_ = fx - ix, fy - iy
    img = np.zeros(W * H)
    for dx, dy, wgt in ((0, 0, (1 - ax_) * (1 - ay_)), (1, 0, ax_ * (1 - ay_)), (0, 1, (1 - ax_) * ay_), (1, 1, ax_ * ay_)):
        jx, jy = ix + dx, iy + dy
        ok = (jx >= 0) & (jx < W) & (jy >= 0) & (jy < H)
        img += np.bincount(jy[ok] * W + jx[ok], weights=wgt[ok], minlength=W * H)
    img = img.reshape(H, W).astype(np.float32)
    k = disc_kernel(radius)
    h = k.shape[0] // 2
    pad = np.pad(img, h)
    out = np.zeros_like(img)
    for i in range(k.shape[0]):
        for j in range(k.shape[1]):
            if k[i, j] > 0:
                out += k[i, j] * pad[i:i + H, j:j + W]
    return out


def colour_layer(covers, a):
    """(rgb, alpha): the colour is the classes' colours weighted by their coverage; the opacity is that of the total
    coverage n: n itself (at most 1) when a = 1, otherwise n x a below one dot and 1 - (1 - a)^n above."""
    from matplotlib.colors import to_rgb
    n = covers[0] + covers[1] + covers[2]
    rgb = np.zeros(n.shape + (3,), dtype=np.float64)
    for cv, name in zip(covers, GL.CLASSES):
        rgb += cv[..., None].astype(np.float64) * np.array(to_rgb(COLOURS[name]))
    pos = n > 0
    out = np.empty(n.shape + (3,), dtype=np.float64)
    out[...] = to_rgb(COLOURS["other"])
    out[pos] = rgb[pos] / n[pos, None]
    if a >= 1.0:
        alpha = np.clip(n, 0.0, 1.0)
    else:
        alpha = np.where(n < 1.0, n * a, 1.0 - np.power(1.0 - a, np.maximum(n, 1.0)))
    return out, alpha.astype(np.float64)


def patch_of(geoms, c, **kw):
    """One matplotlib patch for the polygons of a list of geometries, turned."""
    from matplotlib.patches import PathPatch
    from matplotlib.path import Path as MPath
    verts, codes = [], []
    polys = shapely.get_parts(shapely.get_parts(np.asarray(geoms, dtype=object)))
    for p in polys[shapely.get_type_id(polys) == 3]:
        for ring in [p.exterior, *p.interiors]:
            xy = rot(np.asarray(ring.coords)[:, :2], c)
            if len(xy) < 4:
                continue
            verts.append(xy)
            codes.append(np.r_[MPath.MOVETO, np.full(len(xy) - 2, MPath.LINETO), MPath.CLOSEPOLY])
    if not verts:
        return None
    return PathPatch(MPath(np.vstack(verts), np.concatenate(codes)), **kw)


def lines_of(geoms, c):
    out = []
    parts = shapely.get_parts(shapely.get_parts(np.asarray(geoms, dtype=object)))
    for p in parts[shapely.get_type_id(parts) == 1]:
        out.append(rot(np.asarray(p.coords)[:, :2], c))
    return out


def base_map(land, c, xlim, ylim, wide, osm=None):
    """The picture under the dots (H, W, 3) in 0..1: land, the territory's outline and, in a close view, the detailed
    map (parks, water, buildings, roads, railways) when its layers were given."""
    import matplotlib
    matplotlib.use("Agg")
    from matplotlib.figure import Figure
    from matplotlib.backends.backend_agg import FigureCanvasAgg
    from matplotlib.collections import LineCollection
    DPI = 100
    m = (xlim[1] - xlim[0]) / W
    fig = Figure(figsize=(W / DPI, H / DPI), dpi=DPI, facecolor="white")
    FigureCanvasAgg(fig)
    ax = fig.add_axes([0, 0, 1, 1])
    ax.set_xlim(xlim); ax.set_ylim(ylim); ax.axis("off")
    corners = unrot(np.array([[xlim[0], ylim[0]], [xlim[1], ylim[0]], [xlim[1], ylim[1]], [xlim[0], ylim[1]]]), c)
    view = shapely.Polygon(corners)
    tol = float(min(40.0, m / 3))
    lv = shapely.intersection(land.land, view.buffer(200.0)) if not wide else land.land
    p = patch_of([shapely.simplify(lv, tol)], c, facecolor=LAND, edgecolor=LAND_EDGE, linewidth=0.45 if wide else 0.6, zorder=1)
    if p is not None:
        ax.add_patch(p)
    if osm is not None and not wide:
        vb = view.buffer(100.0)
        po = osm.polys[osm.polys.intersects(vb)]
        for kind, colour, z in (("park", PARK, 1.2), ("water", WATER, 1.3)):
            p = patch_of(po.geometry.values[(po.kind == kind).to_numpy()], c, facecolor=colour, edgecolor="none", zorder=z)
            if p is not None:
                ax.add_patch(p)
        if osm.buildings is not None:
            bb = osm.bbounds
            vx0, vy0, vx1, vy1 = vb.bounds
            near = np.flatnonzero((bb[:, 2] >= vx0) & (bb[:, 0] <= vx1) & (bb[:, 3] >= vy0) & (bb[:, 1] <= vy1))
            bg = osm.buildings.geometry.values[near]
            p = patch_of(bg[shapely.intersects(bg, vb)], c, facecolor=BUILDING, edgecolor="none", zorder=1.4)
            if p is not None:
                ax.add_patch(p)
        ln = osm.lines[osm.lines.intersects(vb)]
        rail = ln[ln.railway.notna() & ln.highway.isna()]
        if len(rail):
            ax.add_collection(LineCollection(lines_of(rail.geometry.values, c), colors="#9a9a9a", linewidths=0.9, linestyles=(0, (6, 3)),
                                             zorder=1.5))
        scale = CLOSE_W / (xlim[1] - xlim[0])
        order = sorted(set(ln.highway.dropna()) & set(ROAD_PX), key=lambda h_: ROAD_PX[h_])
        for casing in (True, False):
            for h_ in order:
                px = ROAD_PX[h_] * max(0.25, min(1.0, scale))
                ax.add_collection(LineCollection(lines_of(ln.geometry.values[(ln.highway == h_).to_numpy()], c),
                                                 colors="#a8a8a8" if casing else "#ffffff", linewidths=(px + (1.6 if casing else 0)) * 72 / DPI,
                                                 capstyle="round", joinstyle="round", zorder=1.6 if casing else 1.7))
    ov = shapely.boundary(shapely.simplify(land.u82, tol))
    if not wide:
        ov = shapely.intersection(ov, view.buffer(200.0))
    ax.add_collection(LineCollection(lines_of([ov], c), colors=OUTLINE, linewidths=0.9 if wide else 1.3, zorder=2))
    fig.canvas.draw()
    arr = np.asarray(fig.canvas.buffer_rgba())[..., :3].astype(np.float64) / 255.0
    assert arr.shape == (H, W, 3)
    return arr


def load_osm(a):
    if not (a.map_lines and a.map_polys):
        return None
    osm = argparse.Namespace()
    osm.lines = gpd.read_parquet(a.map_lines)
    osm.polys = gpd.read_parquet(a.map_polys)
    osm.buildings = gpd.read_parquet(a.map_buildings) if a.map_buildings else None
    osm.bbounds = shapely.bounds(osm.buildings.geometry.values) if osm.buildings is not None else None
    return osm


def still_name(scene, year, panel):
    return f"still_{scene}_{year}_{panel.replace(' ', '')}.png"


def stills(a, L, land):
    from PIL import Image
    out_dir = Path(a.out_dir)
    b = land.u82.bounds
    c = np.array([(b[0] + b[2]) / 2, (b[1] + b[3]) / 2])            # the turning centre (any point gives the same picture)
    outline_t = shapely.transform(land.u82, lambda xy: rot(xy, c))
    x0, y0, x1, y1 = outline_t.bounds
    m_wide = max((x1 - x0) / (MAP_BOX[0] - 24), (y1 - y0) / (MAP_BOX[1] - 24))
    cw = ((x0 + x1) / 2, (y0 + y1) / 2)
    say(f"stills: wide frame {m_wide:.2f} m a pixel ({m_wide * W / 1000:.1f} km across {W} px, the video's wide frame; the picture is "
        f"{W} x {H}, so {m_wide * H / 1000:.1f} km tall where the video's map box shows {m_wide * MAP_BOX[1] / 1000:.1f} km); close view "
        f"{CLOSE_W / 1000:.3f} km across {W} px ({CLOSE_W / W:.3f} m a pixel)")
    # the panels: turned positions, living flag and class at each still year
    panels = {}
    k_ = L.keep
    t = rot(np.column_stack([L.x, L.y]), c)
    ref = dict(tx=t[:, 0], ty=t[:, 1], x=L.x, y=L.y, alive={}, cls={})
    for y in STILL_YEARS:
        _, alive, state = direct_class_counts(L, y)
        ref["alive"][y], ref["cls"][y] = alive, state
    panels["reference"] = ref
    rows = []
    for s in a.sizes:
        g = GL.decode_grid(grid_path(a, s).read_bytes())
        x, y_, run_of = GL.scatter(g, a.seed)
        t = rot(np.column_stack([x, y_]), c)
        tab = GL.class_table(g)
        p = dict(tx=t[:, 0], ty=t[:, 1], x=x, y=y_, alive={}, cls={})
        for y in STILL_YEARS:
            p["alive"][y] = GL.living_runs(g, y)[run_of]
            p["cls"][y] = tab[g.run_tl[run_of], y - g.year0].astype(np.int64)
        panels[f"{s} m"] = p
    for name, p in panels.items():                       # where the drawn dots fall (an evaluation; the masks never use it)
        for y in STILL_YEARS:
            al = p["alive"][y]
            on = shapely.contains_xy(land.land, p["x"][al], p["y"][al])
            in82 = shapely.contains_xy(land.u82, p["x"][al], p["y"][al])
            rows.append(dict(scene="(whole territory)", year=y, panel=name, dots_drawn=int(al.sum()), dots_in_view="",
                             dots_not_on_land=int((~on).sum()), dots_outside_the_82=int((~in82).sum())))
            say(f"   {name}, end of {y}: {int(al.sum()):,} dots drawn; {int((~on).sum()):,} not on land (in water by the water layer, or "
                f"outside the 82), of which {int((~in82).sum()):,} outside the 82")
    osm = load_osm(a)
    for scene, title, centre in SCENES:
        if a.scenes and scene not in a.scenes:
            continue
        wide = centre is None
        if wide:
            cen, m = cw, m_wide
        else:
            cen, m = rot(np.array([centre]), c)[0], CLOSE_W / W
        xlim, ylim = (cen[0] - W / 2 * m, cen[0] + W / 2 * m), (cen[1] - H / 2 * m, cen[1] + H / 2 * m)
        t0 = time.time()
        base = base_map(land, c, xlim, ylim, wide, osm)
        for y in STILL_YEARS:
            for name, p in panels.items():
                al = p["alive"][y]
                inv = al & (p["tx"] >= xlim[0] - 10 * m) & (p["tx"] <= xlim[1] + 10 * m) & (p["ty"] >= ylim[0] - 10 * m) & (p["ty"] <= ylim[1] + 10 * m)
                nview = int((al & (p["tx"] >= xlim[0]) & (p["tx"] <= xlim[1]) & (p["ty"] >= ylim[0]) & (p["ty"] <= ylim[1])).sum())
                covers = [dot_cover(p["tx"][inv & (p["cls"][y] == q)], p["ty"][inv & (p["cls"][y] == q)], xlim, ylim,
                                    WIDE_RADIUS if wide else CLOSE_RADIUS) for q in range(3)]
                op = opacity_for(int(al.sum())) if wide else CLOSE_OPACITY
                rgb, alpha = colour_layer(covers, op)
                img = base * (1 - alpha[..., None]) + rgb * alpha[..., None]
                Image.fromarray(np.clip(np.round(img * 255), 0, 255).astype(np.uint8)).save(out_dir / still_name(scene, y, name), optimize=True)
                on = shapely.contains_xy(land.land, p["x"][inv], p["y"][inv])
                rows.append(dict(scene=scene, year=y, panel=name, dots_drawn=int(al.sum()), dots_in_view=nview,
                                 dots_not_on_land=int((~on).sum()), dots_outside_the_82=""))
        say(f"   scene {scene}: centre {('the wide frame' if wide else f'x {centre[0]:.0f}, y {centre[1]:.0f} (EPSG:32188)')}, "
            f"{len(STILL_YEARS) * len(panels)} stills ({time.time() - t0:.0f} s)")
    pd.DataFrame(rows).to_csv(out_dir / "grid_size_test_stills_dots.csv", index=False)


# ------------------------------------------------------------------ contact sheets
def _font(px, bold=False):
    from PIL import ImageFont
    from matplotlib import font_manager
    return ImageFont.truetype(font_manager.findfont(font_manager.FontProperties(family="DejaVu Sans", weight="bold" if bold else "normal")), px)


def _sheet(tiles, labels, title, out, max_w=None, max_bytes=4_000_000):
    from PIL import Image, ImageDraw
    tw, th = tiles[0].size
    gap, top = 8, 64
    sheet = Image.new("RGB", (2 * tw + gap, top + 2 * th + gap), "white")
    d = ImageDraw.Draw(sheet)
    px = 34
    while px > 16 and d.textlength(title, font=_font(px, bold=True)) > sheet.size[0] - 32:
        px -= 1
    d.text((16, 12), title, fill="#222222", font=_font(px, bold=True))
    for i, (tile, lab) in enumerate(zip(tiles, labels)):
        x, y = (i % 2) * (tw + gap), top + (i // 2) * (th + gap)
        sheet.paste(tile, (x, y))
        f = _font(30, bold=True)
        bx = d.textbbox((x + 18, y + 14), lab, font=f)
        d.rectangle((bx[0] - 10, bx[1] - 8, bx[2] + 10, bx[3] + 8), fill="white", outline="#222222", width=2)
        d.text((x + 18, y + 14), lab, fill="#222222", font=f)
    widths = [sheet.size[0]] if max_w is None else [w_ for w_ in (max_w, 2400, 2200, 2000, 1800, 1600) if w_ <= max_w]
    for w_ in widths:
        im = sheet if w_ == sheet.size[0] else sheet.resize((w_, round(sheet.size[1] * w_ / sheet.size[0])), Image.LANCZOS)
        im.save(out, optimize=True)
        if out.stat().st_size < max_bytes:
            break
    return im.size, out.stat().st_size


def sheets(a):
    from PIL import Image
    out_dir = Path(a.out_dir)
    names = PANELS + [f"{s} m" for s in a.sizes]
    labels = ["reference: the dot layer's own positions"] + [f"{s} m cells" for s in a.sizes]
    assert len(names) == 4, "a contact sheet holds the reference and three sizes"
    for scene, title, centre in SCENES:
        if a.scenes and scene not in a.scenes:
            continue
        view = "wide frame" if centre is None else f"close view, {CLOSE_W / 1000:.3f} km across"
        for y in STILL_YEARS:
            tiles = [Image.open(out_dir / still_name(scene, y, n_)).convert("RGB") for n_ in names]
            size, nb = _sheet(tiles, labels, f"{title} ({view}), end of {y}", out_dir / f"sheet_{scene}_{y}.png", max_w=2560)
            say(f"sheet_{scene}_{y}.png: {size[0]} x {size[1]} px, {nb:,} bytes")
            if centre is not None and y == STILL_YEARS[-1]:
                crops = [t_.crop(((W - 960) // 2, (H - 540) // 2, (W - 960) // 2 + 960, (H - 540) // 2 + 540)) for t_ in tiles]
                size, nb = _sheet(crops, labels, f"{title}: 1:1 crops of the centre, end of {y}", out_dir / f"crop_{scene}_{y}.png")
                say(f"crop_{scene}_{y}.png: {size[0]} x {size[1]} px, {nb:,} bytes")


# ------------------------------------------------------------------ an estimate outside the brief's format
def estimate(a, L):
    """NOT the trial format: the size of a file that would hold, for each cell, part and year end, only how many dots
    enter and leave by class and how many change class, without pairing them into lives (the picture drawn from it
    would have the same number of dots of each class in each cell at each year end). Printed only."""
    import gzip
    k_ = L.keep
    for s in a.sizes:
        ix, iy = np.floor(L.x[k_] / s).astype(np.int64), np.floor(L.y[k_] / s).astype(np.int64)
        lin = (iy - iy.min()) * (ix.max() - ix.min() + 1) + (ix - ix.min())
        rec = lin * 3 + L.part[k_]
        E, D, tl = L.E[k_] - YEAR0, L.D[k_], L.tl[k_]
        tab = np.zeros((len(L.timelines) + 1, N_YEARS), dtype=np.int64)
        for t_, tline in enumerate(L.timelines, start=1):
            for y, c_ in tline:
                tab[t_, y - YEAR0:] = c_
        ev = []                                           # (record, year index, kind): kind 0-2 enter by class, 3-5 leave by class, 6-14 change a -> b
        ev.append(np.stack([rec, E, tab[tl, E]], axis=1))
        ended = D != NO_END
        ev.append(np.stack([rec[ended], D[ended] - YEAR0, 3 + tab[tl[ended], D[ended] - YEAR0 - 1]], axis=1))
        for t_, tline in enumerate(L.timelines, start=1):
            sel = np.flatnonzero(tl == t_)
            prev = 0
            for y, c_ in tline:
                ch = sel[E[sel] < y - YEAR0]             # a change at the entering year end is the entering class
                ev.append(np.stack([rec[ch], np.full(len(ch), y - YEAR0), np.full(len(ch), 6 + prev * 3 + c_)], axis=1))
                prev = c_
        ev = np.concatenate(ev)
        key = (ev[:, 0] * N_YEARS + ev[:, 1]) * 15 + ev[:, 2]
        u, n = np.unique(key, return_counts=True)
        r_, yk = u // (N_YEARS * 15), u % (N_YEARS * 15)
        new_rec = np.r_[True, r_[1:] != r_[:-1]]
        dyk = np.where(new_rec, yk, yk - np.r_[0, yk[:-1]])
        raw = (GL.varints(np.diff(np.r_[0, r_[new_rec]])) + GL.varints(np.diff(np.r_[np.flatnonzero(new_rec), len(u)])) + GL.varints(dyk)
               + GL.varints(n - 1))
        say(f"estimate {s} m (counts only, no lives; not the trial format, masks not included): {int(new_rec.sum()):,} records, "
            f"{len(u):,} (record, year end, kind) counts; {len(raw):,} bytes raw, {len(gzip.compress(raw, 9)):,} gzip-compressed")


# ------------------------------------------------------------------ main
def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--dots", required=True, help="the dot layer (parquet: x, y, pool, birth, death)")
    ap.add_argument("--events", required=True, help="the class events of the dot layer (parquet: row, t, cls)")
    ap.add_argument("--values", required=True, help="the published values by year (csv: year, island, laval, ring, total)")
    ap.add_argument("--outline", required=True, help="the municipalities of the territory (parquet, EPSG:32188)")
    ap.add_argument("--water", required=True, help="the water polygons (parquet, EPSG:32188)")
    ap.add_argument("--grids-dir", required=True, help="where the trial grid files are written and read")
    ap.add_argument("--out-dir", required=True, help="where the table, the stills and the sheets are written")
    ap.add_argument("--map-lines", help="roads and railways for the close views (parquet: highway, railway)")
    ap.add_argument("--map-polys", help="parks and water for the close views (parquet: kind)")
    ap.add_argument("--map-buildings", help="building outlines for the close views (parquet)")
    ap.add_argument("--sizes", default="50,100,200", help="cell sizes in metres, multiples of 25")
    ap.add_argument("--seed", type=int, default=20261213, help="the seed of the scatter of the stills")
    ap.add_argument("--steps", default="build,check,stills,sheets")
    ap.add_argument("--scenes", default="", help="only these scenes (comma separated; default all)")
    a = ap.parse_args()
    a.sizes = [int(v) for v in a.sizes.split(",")]
    a.scenes = [v for v in a.scenes.split(",") if v]
    assert all(s % SUB_M == 0 for s in a.sizes)
    steps = a.steps.split(",")
    t0 = time.time()
    say(f"grid size test: sizes {a.sizes} m, steps {steps}, seed {a.seed}")
    L = load_lives(a)
    say(f"dot layer: {L.n_rows:,} lives; lives that live at no year end (D <= E), left out: {int((~L.keep).sum()):,}; kept {int(L.keep.sum()):,}; "
        f"by part: island {int((L.part[L.keep] == 0).sum()):,}, Laval {int((L.part[L.keep] == 1).sum()):,}, ring {int((L.part[L.keep] == 2).sum()):,}")
    say(f"class events: {len(L.ev_row):,}; lives with a timeline {int((L.tl > 0).sum()):,} (of which {L.n_multi:,} with more than one change "
        f"after reduction to year ends); distinct timelines {len(L.timelines)}; distinct (E, D) pairs {len(np.unique(L.E[L.keep] * 10**7 + L.D[L.keep])):,}")
    land = None
    if "build" in steps or "stills" in steps:
        land = load_land(a)
        say(f"land: {land.n_muni} municipalities, {land.u82.area / 1e6:,.1f} km2; water inside or outside {land.water.area / 1e6:,.1f} km2; "
            f"land (outline less water) {land.land.area / 1e6:,.1f} km2")
    ok = True
    if "build" in steps:
        build(a, L, land)
    if "check" in steps:
        ok = check(a, L)
    if "stills" in steps:
        stills(a, L, land)
    if "sheets" in steps:
        sheets(a)
    if "estimate" in steps:
        estimate(a, L)
    say(f"done ({time.time() - t0:.0f} s)")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
