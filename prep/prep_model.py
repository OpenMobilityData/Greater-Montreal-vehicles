#!/usr/bin/env python
"""Build static/data/model_2026_2066.bin.gz: the model after 2025, by record of the grid (format: FORMAT_GRID.md,
part 2). The application loads it only when its « model after 2025 » mode is switched on.

The model (not a forecast of the fleet) says how long the vehicles registered at the end of 2025 would stay
registered if no vehicle were added, a vehicle leaving the picture at 40 years of age at the latest. Its table (not
published: one row a dot) gives each dot living at the end of 2025 a time t_exit at which it leaves the picture. A dot
is in the model's picture at the end of year Y when t_exit > Y + 1, so it LEAVES at year end X = ceil(t_exit) - 1
(X = 2025 for the dots already aged 40 or more at the end of 2025: t_exit = 2026.0 exactly; they are not in the
model's picture at the end of 2025).

This program writes, for each (cell, part) record of the grid file and each class at the end of 2025 (other, hybrid,
bev), how many of the record's living dots leave at each year end X. No position, no row number: the browser gives
these leaving years to the dots of that record and class that live at the end of 2025.

    python prep/prep_model.py --dots DOTS.parquet --exits EXITS.parquet --grid static/data/grid.bin.gz \\
        --out static/data/model_2026_2066.bin.gz

Every path is an argument. The same inputs give the same bytes. The grid file must be the one built by prep_grid.py
from the same dot layer: the model file carries the CRC-32 of that grid file's uncompressed bytes.

Needs numpy, pandas, pyarrow.
"""
import argparse
import sys
import time
from pathlib import Path

import numpy as np
import pandas as pd

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import gridlib as GL

PART_OF_POOL = {"M": 0, "R": 0, "L": 1, "C": 2}


def say(s=""):
    print(s, flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--dots", required=True, help="the dot layer (parquet: x, y, pool)")
    ap.add_argument("--exits", required=True, help="the model's exits (parquet: row, t_exit, cls), one row a dot living at the last year end")
    ap.add_argument("--grid", required=True, help="the grid file built from the same dot layer")
    ap.add_argument("--out", required=True, help="the model file to write")
    a = ap.parse_args()
    t0 = time.time()
    grid_data = Path(a.grid).read_bytes()
    g = GL.decode_grid(grid_data)
    crc = GL.grid_crc32(grid_data)
    base = g.year0 + g.n_years - 1                       # the last year end of the grid: 2025
    d = pd.read_parquet(a.dots, columns=["x", "y", "pool"])
    ex = pd.read_parquet(a.exits, columns=["row", "t_exit", "cls"])
    row, t = ex.row.to_numpy(dtype=np.int64), ex.t_exit.to_numpy()
    cls = ex.cls.astype(str).map({c: i for i, c in enumerate(GL.CLASSES)}).to_numpy(dtype=np.int64)
    assert len(np.unique(row)) == len(row) and np.isfinite(t).all() and t.min() >= base + 1.0
    # the record of each dot: its cell and part, found in the grid file's own list of records
    ix = np.floor(d.x.to_numpy(dtype=np.float64)[row] / g.cell_m).astype(np.int64)
    iy = np.floor(d.y.to_numpy(dtype=np.float64)[row] / g.cell_m).astype(np.int64)
    part = d.pool.astype(str).map(PART_OF_POOL).to_numpy(dtype=np.int64)[row]
    rec_key = ((g.cell_iy - g.iy0) * g.ncols + (g.cell_ix - g.ix0))[g.rec_cell] * len(GL.PARTS) + g.rec_part
    assert (np.diff(rec_key) > 0).all()
    key = ((iy - g.iy0) * g.ncols + (ix - g.ix0)) * len(GL.PARTS) + part
    rec = np.searchsorted(rec_key, key)
    assert (rec < g.n_records).all() and (rec_key[rec] == key).all(), "a dot of the model in no record of the grid file"
    x = np.ceil(t).astype(np.int64) - 1 - base            # the leaving year end less 2025: 0 .. 41
    n_exit_years = int(x.max()) + 1
    # the grid's living dots at the last year end, by record and class, must be the model's dots exactly
    mine = np.zeros((g.n_records, len(GL.CLASSES)), dtype=np.int64)
    np.add.at(mine, (rec, cls), 1)
    assert np.array_equal(mine, GL.living_by_record_class(g, base)), "the model's dots are not the grid's living dots, record by record and class by class"
    gz, raw, n = GL.encode_model(g.cell_m, base, n_exit_years, crc, g.n_records, rec, cls, x)
    Path(a.out).parent.mkdir(parents=True, exist_ok=True)
    with open(a.out, "wb") as f:
        f.write(gz)
    dt = time.time() - t0
    m = GL.decode_model(gz)
    same = GL.same_model(m, GL.decode_model_reference(gz))
    say(f"model: {len(row):,} dots living at the end of {base}; leaving year ends {base}-{base + n_exit_years - 1} ({n_exit_years} year ends); "
        f"built for the grid file whose uncompressed bytes have CRC-32 {crc:08x} ({g.n_records:,} records)")
    say(f"   {n['groups']:,} (record, class) groups with dots, {n['runs']:,} runs; {raw:,} bytes uncompressed, {len(gz):,} gzip-compressed; "
        f"sections (bytes) {n['section_bytes']}")
    say(f"   the model's dots by record and class equal the grid file's living dots at the end of {base}: "
        f"{g.n_records * len(GL.CLASSES):,} numbers compared, 0 differ (asserted before writing)")
    say(f"   the sequential reference decoder gives {'the same tables' if same else 'DIFFERENT TABLES'}")
    # the decoded file against the exits table read directly: dots in the picture at each year end, by class
    by = GL.model_exits_by_year_class(m)
    remaining = by.sum(axis=0)[None, :] - np.cumsum(by, axis=0)                # in the picture at the end of base + j: X > base + j
    nd = 0
    for j in range(n_exit_years):
        direct = np.bincount(cls[t > base + j + 1.0], minlength=len(GL.CLASSES))
        nd += int((direct != remaining[j]).sum())
    say(f"   dots in the model's picture at each year end {base}-{base + n_exit_years - 1}, by class, decoded file against the exits table "
        f"read directly (t_exit > year + 1): {n_exit_years * len(GL.CLASSES)} numbers compared, {nd} differ")
    say(f"   in the picture at the end of {base}: {int(remaining[0].sum()):,} (leaving at {base}: {int(by[0].sum()):,}); at the end of 2047: "
        f"{int(remaining[2047 - base].sum()):,}; at the end of {base + n_exit_years - 2}: {int(remaining[-2].sum()):,}; at the end of "
        f"{base + n_exit_years - 1}: {int(remaining[-1].sum()):,}")
    pairs = GL.pair_exits(g, m)
    say(f"   pairing of FORMAT_GRID.md run on the two files: {int((pairs >= 0).sum()):,} lives given a leaving year end, "
        f"{int((pairs < 0).sum()):,} lives not living at the end of {base}")
    ok = same and nd == 0
    say(f"{'OK' if ok else 'DIFFERENCE'}: built in {dt:.1f} s -> {Path(a.out).name} (done in {time.time() - t0:.0f} s)")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
