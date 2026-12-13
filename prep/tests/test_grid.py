#!/usr/bin/env python
"""static/data/grid.bin.gz and static/data/model_2026_2066.bin.gz against the PUBLIC tables of the video's folder in
the repository Quebec-vehicle-registrations, and against their own format (prep/FORMAT_GRID.md).

Needs only the two shipped files, prep/gridlib.py and that public repository:

    python prep/tests/test_grid.py --qvr PATH_TO/Quebec-vehicle-registrations

The public tables are read with the csv module by this file's own code. Tables used, under
video-cars-in-greater-montreal-1899-2025/:
    region_values_by_year_1899-2025.csv            columns year, island, laval, ring, total
    tables/colour/classes_by_year_check_v2.csv     rows with level = part; columns year, part, dots_other,
                                                   dots_hybrid, dots_bev (the classes of the DOTS)
    tables/fuel/fuel_class_totals_by_part.csv      columns year, part, cls, vehicles (the classes of the VEHICLES of
                                                   the registration files: a different quantity from the dots' classes;
                                                   compared and REPORTED, nothing asserted)
    tables/age40/exits_by_year.csv                 columns year, remaining_at_start, leaving_total, remaining,
                                                   remaining_other, remaining_hybrid, remaining_bev

T3 = the files decode completely and hold only what the format says; T2 = the decoded counts equal the public tables.
One line a check, with the number of values compared; any failed assertion stops the program.
"""
import argparse
import csv
import sys
from pathlib import Path

import numpy as np

sys.dont_write_bytecode = True
REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "prep"))
import gridlib as GL

VIDEO = "video-cars-in-greater-montreal-1899-2025"
N = {"checks": 0, "values": 0, "reported": 0}


def passed(what, values):
    N["checks"] += 1
    N["values"] += values
    print(f"PASS  {what} [{values:,} values compared]")


def table(path):
    with open(path, newline="", encoding="utf-8") as f:
        return list(csv.DictReader(f))


def stream(data, magic, n_header, n_sections):
    """The file is one gzip stream with nothing after it; its uncompressed bytes are the magic, a version byte, the
    header's varints and the sections, each of exactly its stated length, with nothing after the last. Returns the
    uncompressed bytes."""
    payload = GL.gunzip_whole(data)
    assert payload[:4] == magic
    r = GL.Reader(payload, 5)
    for _ in range(n_header):
        r.varint()
    for _ in range(n_sections):
        r.raw(r.varint())
    assert r.done(), "bytes after the last section"
    return payload


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--qvr", required=True, help="the public repository Quebec-vehicle-registrations")
    ap.add_argument("--grid", default=str(REPO / "static" / "data" / "grid.bin.gz"))
    ap.add_argument("--model", default=str(REPO / "static" / "data" / "model_2026_2066.bin.gz"))
    a = ap.parse_args()
    tables = Path(a.qvr) / VIDEO
    grid_data, model_data = Path(a.grid).read_bytes(), Path(a.model).read_bytes()

    # ---------------------------------------------------------------- T3: the grid file
    payload = stream(grid_data, GL.MAGIC, len(GL.GRID_HEADER), GL.N_SECTIONS)
    passed(f"T3 grid: one gzip stream (no name, no time stamp, nothing after it), {len(grid_data):,} bytes; {len(payload):,} bytes "
           f"uncompressed = magic, version, 16 header numbers and 8 sections of their stated lengths, no byte left over", len(payload))
    g = GL.decode_grid_reference(grid_data)                      # asserts that every section is used up exactly
    assert g.version == 2 and g.cell_m == 50 and g.k == 4 and g.year0 == 1899 and g.n_years == 127
    passed(f"T3 grid: read by the sequential decoder, every section used up exactly; version 2, 50 m cells, masks of 4 x 4 "
           f"sub-cells, year ends 1899-2025; {g.n_cells:,} cells, {g.n_masks:,} masks, {g.n_records:,} records, {g.n_runs:,} runs, "
           f"{g.n_lives:,} lives, {g.n_timelines} timelines", g.n_cells + g.n_masks + g.n_records + 4 * g.n_runs)
    assert GL.same_tables(g, GL.decode_grid(grid_data))
    passed("T3 grid: the numpy decoder gives the same tables", 13)
    lin = (g.cell_iy - g.iy0) * g.ncols + (g.cell_ix - g.ix0)
    assert (np.diff(lin) > 0).all() and lin[0] >= 0 and lin[-1] < g.ncols * g.nrows
    assert g.cell_ix.min() == g.ix0 and g.cell_iy.min() == g.iy0 and g.cell_ix.max() == g.ix0 + g.ncols - 1 and g.cell_iy.max() == g.iy0 + g.nrows - 1
    assert set(np.unique(g.rec_part)) <= {0, 1, 2} and (g.rec_runs >= 1).all() and (g.run_count >= 1).all()
    assert g.run_e.min() >= 0 and (g.run_e + g.run_d).max() <= g.n_years - 1 and g.run_d.min() >= 0
    assert g.run_tl.min() >= 0 and g.run_tl.max() <= g.n_timelines
    flat = g.masks.reshape(g.n_masks, -1)
    assert flat.any(axis=1).all() and not flat.all(axis=1).any(), "a mask that is all zeros or all ones"
    for tl in g.timelines:
        ys = [y for y, _ in tl]
        assert ys == sorted(set(ys)) and all(1899 <= y <= 2025 and c in (0, 1, 2) for y, c in tl)
    passed("T3 grid: cell indices increasing and inside the stated columns and rows; parts 0-2; year ends inside 1899-2025; classes "
           "0-2; counts of 1 or more; no mask all zeros or all ones", g.n_cells + g.n_records + 3 * g.n_runs + g.n_masks)
    assert GL.pack_grid(g) == payload
    passed("T3 grid: the file holds nothing but its tables (cell indices, masks, years, classes, counts): the decoded tables, packed "
           "again by the format's rules, give the file's uncompressed bytes back, byte for byte", len(payload))

    # ---------------------------------------------------------------- T3: the model file
    mpayload = stream(model_data, GL.MODEL_MAGIC, len(GL.MODEL_HEADER), GL.N_MODEL_SECTIONS)
    passed(f"T3 model: one gzip stream (no name, no time stamp, nothing after it), {len(model_data):,} bytes; {len(mpayload):,} bytes "
           f"uncompressed = magic, version, 10 header numbers and 4 sections of their stated lengths, no byte left over", len(mpayload))
    m = GL.decode_model_reference(model_data)
    assert m.year_base == 2025 and m.n_exit_years == 42 and m.cell_m == g.cell_m
    passed(f"T3 model: read by the sequential decoder, every section used up exactly; leaving year ends 2025-2066; {m.n_records:,} "
           f"records, {m.n_groups:,} (record, class) groups, {m.n_runs:,} runs, {m.n_dots:,} dots", m.n_records + m.n_groups + 2 * m.n_runs)
    assert GL.same_model(m, GL.decode_model(model_data))
    passed("T3 model: the numpy decoder gives the same tables", 7)
    assert m.rec_bits.min() >= 0 and m.rec_bits.max() <= 7 and (m.group_runs >= 1).all() and (m.run_count >= 1).all()
    assert m.run_x.min() >= 0 and m.run_x.max() <= m.n_exit_years - 1
    passed("T3 model: class bits 0-7; leaving year ends inside 2025-2066; counts of 1 or more", m.n_records + m.n_groups + 2 * m.n_runs)
    assert GL.pack_model(m) == mpayload
    passed("T3 model: the file holds nothing but its tables (class bits by record, years, counts): the decoded tables, packed again, "
           "give the file's uncompressed bytes back, byte for byte", len(mpayload))
    assert m.n_records == g.n_records and m.grid_crc32 == GL.grid_crc32(grid_data)
    passed(f"T3 model: built for this grid file (same number of records; CRC-32 of the grid's uncompressed bytes {m.grid_crc32:08x})", 2)

    # ---------------------------------------------------------------- T2: the public tables
    V = table(tables / "region_values_by_year_1899-2025.csv")
    assert [int(r["year"]) for r in V] == list(range(1899, 2026))
    liv = GL.living_by_part(g)
    for j, r in enumerate(V):
        got = [int(liv[j, 0]), int(liv[j, 1]), int(liv[j, 2]), int(liv[j].sum())]
        want = [int(r["island"]), int(r["laval"]), int(r["ring"]), int(r["total"])]
        assert got == want, (r["year"], got, want)
    passed(f"T2 living dots at each year end 1899-2025 = region_values_by_year_1899-2025.csv, columns island, laval, ring, total "
           f"(127 year ends; end of 2025: {int(liv[-1, 0]):,} + {int(liv[-1, 1]):,} + {int(liv[-1, 2]):,} = {int(liv[-1].sum()):,})", 127 * 4)

    cls_now = {y: GL.living_by_part_class(g, y) for y in range(2011, 2026)}
    C = [r for r in table(tables / "tables" / "colour" / "classes_by_year_check_v2.csv") if r["level"] == "part"]
    n = 0
    for r in C:
        y = int(r["year"])
        want = [int(r["dots_other"]), int(r["dots_hybrid"]), int(r["dots_bev"])]
        got = cls_now[y].sum(axis=0) if r["part"] == "the 82" else cls_now[y][GL.PARTS.index(r["part"])]
        assert [int(v) for v in got] == want, (r["year"], r["part"], list(got), want)
        assert int(r["living_dots"]) == sum(want)
        n += 3
    assert n == 15 * 4 * 3
    passed("T2 classes of the dots at each year end 2011-2025, by part = tables/colour/classes_by_year_check_v2.csv, rows level = "
           "part (island, laval, ring, the 82), columns dots_other, dots_hybrid, dots_bev (15 year ends x 4 x 3)", n)

    F = table(tables / "tables" / "fuel" / "fuel_class_totals_by_part.csv")
    n = equal = 0
    worst = (0.0, None)
    for r in F:
        y, c = int(r["year"]), GL.CLASSES.index(r["cls"])
        got = int(cls_now[y][:, c].sum()) if r["part"] == "all82" else int(cls_now[y][GL.PARTS.index(r["part"]), c])
        diff = got - float(r["vehicles"])
        n += 1
        equal += diff == 0
        if abs(diff) > abs(worst[0]):
            worst = (diff, f"{y} {r['part']} {r['cls']}: dots {got:,}, table {float(r['vehicles']):,.3f}")
    N["reported"] += 1
    print(f"NOTE  T2 classes against tables/fuel/fuel_class_totals_by_part.csv, column vehicles (year, part, cls): {n} values compared, "
          f"{equal} equal, {n - equal} differ; largest difference {worst[0]:+,.3f} ({worst[1]}). That table gives the classes of the "
          f"VEHICLES of the registration files by part (its program sums the vehicles by class over the municipalities); the dots take "
          f"each municipality's class SHARES applied to its number of dots, and their counts are the table of the line above. Reported, "
          f"nothing asserted.")

    X = table(tables / "tables" / "age40" / "exits_by_year.csv")
    assert [int(r["year"]) for r in X] == list(range(2025, 2067))
    by = GL.model_exits_by_year_class(m)                         # leaving at year end 2025 + j, by class
    remaining = by.sum(axis=0)[None, :] - np.cumsum(by, axis=0)  # in the picture at the end of 2025 + j
    start = int(by.sum())
    for j, r in enumerate(X):
        got = [start, int(by[j].sum()), int(remaining[j].sum()), int(remaining[j, 0]), int(remaining[j, 1]), int(remaining[j, 2])]
        want = [int(r[k]) for k in ("remaining_at_start", "leaving_total", "remaining", "remaining_other", "remaining_hybrid", "remaining_bev")]
        assert got == want, (r["year"], got, want)
        start = got[2]
    passed(f"T2 model: dots in the picture at each year end 2025-2066 = tables/age40/exits_by_year.csv, columns remaining_at_start, "
           f"leaving_total, remaining, remaining_other, remaining_hybrid, remaining_bev (42 year ends; in the picture at the end of 2025: "
           f"{int(remaining[0].sum()):,}; 2047: {int(remaining[22].sum()):,}; 2066: {int(remaining[-1].sum()):,})", 42 * 6)

    grid_2025 = GL.living_by_record_class(g, 2025)
    assert np.array_equal(GL.model_dots_by_record_class(m), grid_2025)
    passed(f"T2 model: for each record and class, the model's number of leaving dots = the grid's living dots at the end of 2025 "
           f"({g.n_records:,} records x 3 classes; {int(grid_2025.sum()):,} dots)", grid_2025.size)
    pairs = GL.pair_exits(g, m)
    assert int((pairs >= 0).sum()) == int(grid_2025.sum()) and np.array_equal(np.bincount(pairs[pairs >= 0], minlength=42), by.sum(axis=1))
    passed("T2 model: the pairing of FORMAT_GRID.md gives every life living at the end of 2025 one leaving year end, and the leaving "
           "year ends given out are the file's", 42 + 1)

    print(f"{N['checks']} checks passed, 0 failed ({N['values']:,} values compared); {N['reported']} comparison reported without an assertion")
    return 0


if __name__ == "__main__":
    sys.exit(main())
