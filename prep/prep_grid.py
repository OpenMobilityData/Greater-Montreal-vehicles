#!/usr/bin/env python
"""Build static/data/grid.bin.gz: the dots of the picture as counts by 50 m cell (format: FORMAT_GRID.md, part 1).

The dot layer (not published) holds one row for each LIFE of a dot: a modelled position, the time the dot enters the
picture and the time it leaves, and its fuel class by time. The application must not receive the positions. This
program writes, for each 50 m cell and each part of the territory, the lives of the cell's dots (entering year end,
leaving year end, class by year end) and, for the cells at a shore or at the edge of the territory, a land mask of
12.5 m sub-cells made from the outline and the water polygons only. The browser scatters each cell's dots at random
inside the cell, on the sub-cells its mask allows.

    python prep/prep_grid.py --dots DOTS.parquet --events EVENTS.parquet --outline OUTLINE.parquet \\
        --water WATER.parquet --out static/data/grid.bin.gz [--check-against-dots]

Every path is an argument. The same inputs give the same bytes.

Definitions:
  cell (ix, iy) = (floor(x / 50), floor(y / 50)), x and y in metres of EPSG:32188;
  part: island of Montréal (pools M and R of the dot layer), Laval (L), ring (C);
  a life ENTERS at year end E = ceil(birth) - 1 and LEAVES at year end D = ceil(death) - 1 (none when death is
  infinite): it is in the picture at the year ends E .. D - 1; a life with D <= E is in the picture at no year end and
  is left out (counted in the log);
  class: « other » from E; an event at time t gives the new class from year end ceil(t) - 1;
  land mask (cells that touch water or the outer edge of the territory): a 12.5 m sub-cell is allowed when it lies
  WHOLLY on land inside the territory (it meets no water polygon and does not cross the outer edge). First fallback,
  for a cell with dots and no such sub-cell: a sub-cell is allowed when its centre is on land inside the territory.
  Second fallback, when no centre is on land either: every sub-cell is allowed. A cell carries a mask in the file
  only when at least one of its sub-cells is not allowed.

Options for the private side (they need files that are not published):
  --check-against-dots      decode the file written and compare, cell by cell, with the dot layer binned directly
  --measure                 scatter the file as a browser would (--seed) and count the dots of the last year end that
                            fall on water or outside the territory; --old-grid FILE does the same for another grid file
  --stills-dir DIR --still NAME,X,Y [...]   with --old-grid: for each centre (EPSG:32188) a 1:1 picture of the last
                            year end, the other file's scatter beside this file's (needs grid_size_test.py's drawing
                            and, for the detailed map, --map-lines, --map-polys, --map-buildings)

Needs numpy, pandas, pyarrow, shapely 2, geopandas (and matplotlib, Pillow for the stills).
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

CELL_M = 50
MASK_K = 4                          # 4 x 4 sub-cells of 12.5 m
YEAR0, YEAR1 = 1899, 2025
N_YEARS = YEAR1 - YEAR0 + 1
PART_OF_POOL = {"M": 0, "R": 0, "L": 1, "C": 2}
CLASS_YEARS = range(2011, 2026)
NO_END = 10 ** 6


def say(s=""):
    print(s, flush=True)


# ------------------------------------------------------------------ the lives
def load_lives(dots, events):
    """Every life of the dot layer with its cell coordinates, part, entering and leaving year ends, class timeline."""
    d = pd.read_parquet(dots, columns=["x", "y", "pool", "birth", "death"])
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
    ev = pd.read_parquet(events, columns=["row", "t", "cls"])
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
    ordered = sorted(freq, key=lambda k_: (-freq[k_], k_))          # the commonest timeline first; ties by content
    index = {k_: i + 1 for i, k_ in enumerate(ordered)}
    L.timelines = [tuple((YEAR0 + c_ // 4, c_ % 4) for c_ in k_) for k_ in ordered]
    L.tl = np.zeros(L.n_rows, dtype=np.int64)
    L.tl[rows_u[cnt == 1]] = np.array([index[(int(c_),)] for c_ in single_codes], dtype=np.int64)[inv]
    L.tl[rows_u[cnt > 1]] = [index[k_] for k_ in keys]
    L.n_multi = len(keys)
    return L


def state_at(L, year):
    """(living flag, class code) of every row at the end of that year, straight from the two input tables: a row
    lives when birth <= year + 1 < death; its class is that of its last event with t <= year + 1."""
    T = year + 1.0
    alive = (L.birth <= T) & (L.death > T)
    sel = L.ev_t <= T
    r, c = L.ev_row[sel], L.ev_cls[sel]
    lastev = np.r_[r[1:] != r[:-1], True] if len(r) else np.zeros(0, dtype=bool)
    state = np.zeros(L.n_rows, dtype=np.int64)
    state[r[lastev]] = c[lastev]
    return alive, state


# ------------------------------------------------------------------ land (outline and water layers only)
def load_land(outline, water):
    csd = gpd.read_parquet(outline)
    wa = gpd.read_parquet(water)
    assert csd.crs.to_epsg() == 32188 and wa.crs.to_epsg() == 32188
    u82 = shapely.union_all(csd.geometry.values)
    parts = shapely.get_parts(shapely.get_parts(shapely.make_valid(wa.geometry.values)))
    wat = shapely.union_all(parts[shapely.get_type_id(parts) == 3])
    land = shapely.difference(u82, wat)
    shapely.prepare(land)
    return argparse.Namespace(u82=u82, water=wat, land=land, n_muni=len(csd))


def land_masks(land, cix, ciy):
    """For each cell: bits (k, k) [row south to north, column west to east], True = allowed, and the rule that gave
    them: 0 = the cell lies wholly on land (all allowed); 1 = sub-cells wholly on land; 2 = first fallback (sub-cell
    centres on land); 3 = second fallback (all allowed)."""
    s, k = CELL_M, MASK_K
    sub = s / k
    n = len(cix)
    bits = np.ones((n, k, k), dtype=bool)
    rule = np.zeros(n, dtype=np.int64)
    whole = shapely.contains_properly(land, shapely.box(cix * s, ciy * s, (cix + 1) * s, (ciy + 1) * s))
    t = np.flatnonzero(~whole)
    x0 = (cix[t] * s)[:, None, None] + (np.arange(k) * sub)[None, None, :] + np.zeros((1, k, 1))
    y0 = (ciy[t] * s)[:, None, None] + (np.arange(k) * sub)[None, :, None] + np.zeros((1, 1, k))
    inside = shapely.contains_properly(land, shapely.box(x0.ravel(), y0.ravel(), x0.ravel() + sub, y0.ravel() + sub)).reshape(len(t), k, k)
    centre = shapely.contains_xy(land, x0.ravel() + sub / 2, y0.ravel() + sub / 2).reshape(len(t), k, k)
    has1 = inside.any(axis=(1, 2))
    has2 = centre.any(axis=(1, 2))
    bits[t] = np.where(has1[:, None, None], inside, np.where(has2[:, None, None], centre, True))
    rule[t] = np.where(has1, 1, np.where(has2, 2, 3))
    return bits, rule


# ------------------------------------------------------------------ build
def build(a, L, land):
    t0 = time.time()
    k_ = L.keep
    ix, iy = np.floor(L.x[k_] / CELL_M).astype(np.int64), np.floor(L.y[k_] / CELL_M).astype(np.int64)
    cells = np.unique(np.stack([iy, ix], axis=1), axis=0)
    ciy, cix = cells[:, 0], cells[:, 1]
    bits, rule = land_masks(land.land, cix, ciy)
    ship = ~bits.all(axis=(1, 2))
    dcode = np.where(L.D[k_] == NO_END, 0, L.D[k_] - L.E[k_])
    gz, raw, n = GL.encode_grid(CELL_M, CELL_M / MASK_K, YEAR0, N_YEARS, ix, iy, L.part[k_], L.E[k_] - YEAR0, dcode, L.tl[k_], L.timelines,
                                mask_cells=(cix[ship], ciy[ship]), mask_bits=bits[ship])
    Path(a.out).parent.mkdir(parents=True, exist_ok=True)
    with open(a.out, "wb") as f:
        f.write(gz)
    dt = time.time() - t0
    g = GL.decode_grid(gz)
    liv = GL.living_by_cell(g, YEAR1)
    say(f"grid: {CELL_M} m cells, masks of {MASK_K} x {MASK_K} sub-cells of {CELL_M / MASK_K:g} m; {n['cells']:,} occupied cells, "
        f"{n['records']:,} records, {n['runs']:,} runs, {n['lives']:,} lives, {n['timelines']} timelines")
    say(f"   {raw:,} bytes uncompressed, {len(gz):,} gzip-compressed (CRC-32 of the uncompressed bytes {GL.grid_crc32(gz):08x}); "
        f"sections (bytes) {n['section_bytes']}")
    say(f"   masks: {int((rule > 0).sum()):,} cells touch water or the outer edge; rule (sub-cells wholly on land) {int((rule == 1).sum()):,}; "
        f"first fallback (sub-cell centres on land) {int((rule == 2).sum()):,}; second fallback (all allowed) {int((rule == 3).sum()):,}; "
        f"cells that carry a mask {n['masks']:,}; touching cells with every sub-cell allowed (no mask) {int(((rule > 0) & ~ship).sum()):,}")
    al = bits[ship].sum(axis=(1, 2))
    say(f"   allowed sub-cells in a mask: least {int(al.min())}, median {np.median(al):g}, most {int(al.max())} of {MASK_K * MASK_K}")
    say(f"   living dots in one cell at the end of {YEAR1}: largest {int(liv.max()):,}; median over the {int((liv > 0).sum()):,} cells "
        f"with a living dot {np.median(liv[liv > 0]):g}; built in {dt:.1f} s -> {Path(a.out).name}")
    return gz


def check_against_dots(a, L, gz):
    """The decoded file against the dot layer binned directly (the private side's check)."""
    g = GL.decode_grid(gz)
    gref = GL.decode_grid_reference(gz)
    same = GL.same_tables(g, gref)
    say(f"check against the dots: the sequential reference decoder gives {'the same tables' if same else 'DIFFERENT TABLES'} "
        f"({g.n_runs:,} runs, {g.n_lives:,} lives)")
    ncell = g.ncols * g.nrows
    slot = (g.cell_iy - g.iy0) * g.ncols + (g.cell_ix - g.ix0)
    lin = (np.floor(L.y / CELL_M).astype(np.int64) - g.iy0) * g.ncols + (np.floor(L.x / CELL_M).astype(np.int64) - g.ix0)
    tab = GL.class_table(g)
    n1 = d1 = n2 = d2 = n3 = d3 = 0
    for y in range(YEAR0, YEAR1 + 1):
        alive, state = state_at(L, y)
        runs = GL.living_runs(g, y)
        # by cell and part
        dirc = np.bincount(lin[alive] * 3 + L.part[alive], minlength=ncell * 3)
        decc = np.bincount(slot[g.run_cell[runs]] * 3 + g.run_part[runs], weights=g.run_count[runs], minlength=ncell * 3).astype(np.int64)
        n1 += int((dirc > 0).sum()); d1 += int((dirc != decc).sum())
        if y in CLASS_YEARS:                             # by cell, part and class
            cls = tab[g.run_tl[runs], y - g.year0].astype(np.int64)
            dirc = np.bincount((lin[alive] * 3 + L.part[alive]) * 3 + state[alive], minlength=ncell * 9)
            decc = np.bincount((slot[g.run_cell[runs]] * 3 + g.run_part[runs]) * 3 + cls, weights=g.run_count[runs],
                               minlength=ncell * 9).astype(np.int64)
            n2 += int((dirc > 0).sum()); d2 += int((dirc != decc).sum())
            pc = np.zeros((3, 3), dtype=np.int64)
            np.add.at(pc, (L.part[alive], state[alive]), 1)
            n3 += 9; d3 += int((pc != GL.living_by_part_class(g, y)).sum())
    say(f"   living dots by cell and part at every year end {YEAR0}-{YEAR1}: {n1:,} occupied (cell, part, year end) compared, {d1} differ")
    say(f"   living dots by cell, part and class at every year end {CLASS_YEARS[0]}-{CLASS_YEARS[-1]}: {n2:,} occupied (cell, part, class, "
        f"year end) compared, {d2} differ")
    say(f"   living dots by part and class at every year end {CLASS_YEARS[0]}-{CLASS_YEARS[-1]}: {n3} numbers compared, {d3} differ")
    ok = same and d1 == 0 and d2 == 0 and d3 == 0
    say("CHECK AGAINST THE DOTS: " + ("every comparison equal" if ok else "AT LEAST ONE DIFFERENCE"))
    return ok


# ------------------------------------------------------------------ the private side: where the scattered dots fall
def scattered(g, seed):
    x, y, run_of = GL.scatter(g, seed)
    alive = GL.living_runs(g, YEAR1)[run_of]
    cls = GL.class_table(g)[g.run_tl[run_of], YEAR1 - g.year0].astype(np.int64)
    return x[alive], y[alive], cls[alive]


def off_land(land, x, y):
    on = shapely.contains_xy(land.land, x, y)
    in82 = shapely.contains_xy(land.u82, x, y)
    return ~on, ~in82


def measure(a, L, land, gz):
    out = {}
    alive, state = state_at(L, YEAR1)
    off, outside = off_land(land, L.x[alive], L.y[alive])
    say(f"measure, end of {YEAR1}, {int(alive.sum()):,} living dots: the dot layer's own positions: {int(off.sum()):,} on water or outside "
        f"the territory, of which {int(outside.sum()):,} outside the territory")
    out["reference"] = (L.x[alive], L.y[alive], state[alive], off)
    files = [("this file", gz)] + ([("the other file", Path(a.old_grid).read_bytes())] if a.old_grid else [])
    for name, data in files:
        g = GL.decode_grid(data)
        x, y, cls = scattered(g, a.seed)
        off, outside = off_land(land, x, y)
        say(f"   {name} (format version {g.version}, {g.cell_m} m cells, {g.k} x {g.k} sub-cells of {g.sub_m:g} m, {g.n_masks:,} masks), "
            f"scatter seed {a.seed}: {len(x):,} dots drawn; {int(off.sum()):,} on water or outside the territory, of which "
            f"{int(outside.sum()):,} outside the territory")
        out[name] = (x, y, cls, off)
    return out


def stills(a, land, drawn):
    """For each centre: the other file's scatter beside this file's, 1:1 at the closest zoom, the dots that are not on
    land ringed in red."""
    import grid_size_test as T
    from PIL import Image, ImageDraw
    out_dir = Path(a.stills_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    b = land.u82.bounds
    c = np.array([(b[0] + b[2]) / 2, (b[1] + b[3]) / 2])
    T_args = argparse.Namespace(map_lines=a.map_lines, map_polys=a.map_polys, map_buildings=a.map_buildings)
    osm = T.load_osm(T_args)
    m = T.CLOSE_W / T.W
    pw = (T.W - 8) // 2                                  # two panels of 956 px and a gap of 8
    for spec in a.still:
        name, cx, cy = spec.split(",")
        cen = T.rot(np.array([[float(cx), float(cy)]]), c)[0]
        xlim, ylim = (cen[0] - T.W / 2 * m, cen[0] + T.W / 2 * m), (cen[1] - T.H / 2 * m, cen[1] + T.H / 2 * m)
        base = T.base_map(land, c, xlim, ylim, False, osm)
        sheet = Image.new("RGB", (T.W, T.H), "white")
        d = ImageDraw.Draw(sheet)
        crop0 = (T.W - pw) // 2
        notes = []
        for j, (key, label) in enumerate((("the other file", "old mask: 25 m sub-cells, centre on land"),
                                          ("this file", "new mask: 12.5 m sub-cells wholly on land"))):
            x, y, cls, off = drawn[key]
            t = T.rot(np.column_stack([x, y]), c)
            inv = (t[:, 0] >= xlim[0] - 10 * m) & (t[:, 0] <= xlim[1] + 10 * m) & (t[:, 1] >= ylim[0] - 10 * m) & (t[:, 1] <= ylim[1] + 10 * m)
            covers = [T.dot_cover(t[inv & (cls == q), 0], t[inv & (cls == q), 1], xlim, ylim, T.CLOSE_RADIUS) for q in range(3)]
            rgb, alpha = T.colour_layer(covers, T.CLOSE_OPACITY)
            img = base * (1 - alpha[..., None]) + rgb * alpha[..., None]
            panel = Image.fromarray(np.clip(np.round(img * 255), 0, 255).astype(np.uint8)).crop((crop0, 0, crop0 + pw, T.H))
            pd_ = ImageDraw.Draw(panel)
            px = (t[:, 0] - xlim[0]) / m - crop0
            py = (ylim[1] - t[:, 1]) / m
            inpanel = (px >= 0) & (px < pw) & (py >= 0) & (py < T.H)
            for qx, qy in zip(px[off & inpanel], py[off & inpanel]):
                pd_.ellipse((qx - 7, qy - 7, qx + 7, qy + 7), outline="#d00000", width=2)
            n_off, n_in = int((off & inpanel).sum()), int(inpanel.sum())
            x_ = j * (pw + 8)
            sheet.paste(panel, (x_, 0))
            txt = f"{label}: {n_off} of {n_in:,} dots not on land (ringed in red)"
            size = 24
            while size > 12 and d.textlength(txt, font=T._font(size, bold=True)) > pw - 44:
                size -= 1
            f = T._font(size, bold=True)
            bx = d.textbbox((x_ + 14, 12), txt, font=f)
            d.rectangle((bx[0] - 8, bx[1] - 6, bx[2] + 8, bx[3] + 6), fill="white", outline="#222222", width=2)
            d.text((x_ + 14, 12), txt, fill="#222222", font=f)
            notes.append(f"{key}: {n_off} of {n_in:,} in the panel not on land")
        out = out_dir / f"mask_old_new_{name}_{YEAR1}.png"
        sheet.save(out, optimize=True)
        say(f"   still {out.name}: centre x {float(cx):.0f}, y {float(cy):.0f}; {T.W} x {T.H} px, 1:1 at {m:.3f} m a pixel; " + "; ".join(notes))


# ------------------------------------------------------------------ main
def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--dots", required=True, help="the dot layer (parquet: x, y, pool, birth, death)")
    ap.add_argument("--events", required=True, help="the class events of the dot layer (parquet: row, t, cls)")
    ap.add_argument("--outline", required=True, help="the municipalities of the territory (parquet, EPSG:32188)")
    ap.add_argument("--water", required=True, help="the water polygons (parquet, EPSG:32188)")
    ap.add_argument("--out", required=True, help="the grid file to write")
    ap.add_argument("--check-against-dots", action="store_true")
    ap.add_argument("--measure", action="store_true")
    ap.add_argument("--old-grid", help="another grid file to measure and draw beside this one")
    ap.add_argument("--seed", type=int, default=20261213)
    ap.add_argument("--stills-dir")
    ap.add_argument("--still", action="append", default=[], help="NAME,X,Y (EPSG:32188); may be repeated")
    ap.add_argument("--map-lines")
    ap.add_argument("--map-polys")
    ap.add_argument("--map-buildings")
    a = ap.parse_args()
    t0 = time.time()
    L = load_lives(a.dots, a.events)
    say(f"dot layer: {L.n_rows:,} lives; lives in the picture at no year end (D <= E), left out: {int((~L.keep).sum()):,}; kept "
        f"{int(L.keep.sum()):,}; class events {len(L.ev_row):,}; lives with a timeline {int((L.tl > 0).sum()):,} ({L.n_multi:,} with more "
        f"than one change); distinct timelines {len(L.timelines)}")
    land = load_land(a.outline, a.water)
    say(f"land: {land.n_muni} municipalities, {land.u82.area / 1e6:,.1f} km2; land (outline less water) {land.land.area / 1e6:,.1f} km2")
    gz = build(a, L, land)
    ok = True
    if a.check_against_dots:
        ok = check_against_dots(a, L, gz)
    if a.measure or a.still:
        drawn = measure(a, L, land, gz)
        if a.still:
            assert a.old_grid and a.stills_dir, "--still needs --old-grid and --stills-dir"
            stills(a, land, drawn)
    say(f"done ({time.time() - t0:.0f} s)")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
