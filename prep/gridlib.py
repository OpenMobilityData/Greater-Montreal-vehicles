"""Encoders and decoders of the two binary files of the dot layer; the exact layouts are in FORMAT_GRID.md, which is
the specification: this module follows it.

The GRID file (format version 2; version 1, the trial files of the grid-size test, is still read) holds, for each
occupied cell of a square grid and each part of the territory, the LIVES of the dots of that cell as runs of identical
(entering year end, leaving year end, class timeline) with a count, and, for some cells, a land mask of k x k
sub-cells. The MODEL file (version 1) holds, for each (cell, part) record of a grid file and each class, how many of
the dots living at the last year end leave the model's picture at each later year end. Neither holds a position of a
dot: only cell indices, mask bits, years, classes and counts.

    encode_grid(...)              -> the gzip-compressed bytes of a grid file (and the uncompressed size)
    decode_grid(data)             -> the decoded tables (fast: numpy)
    decode_grid_reference(data)   -> the same tables by a plain sequential reader that mirrors FORMAT_GRID.md
    pack_grid(g)                  -> the uncompressed bytes of a grid file from decoded tables
    encode_model / decode_model / decode_model_reference / pack_model: the same for the model file
and helpers on the decoded tables (living_by_part, class_table, living_by_record_class, scatter, ...).

Needs numpy only.
"""
import gzip
import zlib
from types import SimpleNamespace

import numpy as np

MAGIC = b"GMVG"
VERSION = 2
MODEL_MAGIC = b"GMVM"
MODEL_VERSION = 1
PARTS = ("island", "laval", "ring")
CLASSES = ("other", "hybrid", "bev")
N_SECTIONS = 8
N_MODEL_SECTIONS = 4
GRID_HEADER = ("cell_m", "mask_k", "year0", "n_years", "n_parts", "n_classes", "ix0", "iy0", "ncols", "nrows", "n_cells", "n_masks",
               "n_records", "n_runs", "n_lives", "n_timelines")
MODEL_HEADER = ("cell_m", "year_base", "n_exit_years", "n_parts", "n_classes", "grid_crc32", "n_records", "n_groups", "n_runs", "n_dots")


# ------------------------------------------------------------------ LEB128 varints
def varints(values):
    """Unsigned LEB128 of each value, concatenated (bytes)."""
    v = np.ascontiguousarray(values, dtype=np.uint64)
    if len(v) == 0:
        return b""
    n = np.ones(len(v), dtype=np.int64)
    t = v >> np.uint64(7)
    while t.any():
        n += t > 0
        t >>= np.uint64(7)
    off = np.cumsum(n) - n
    out = np.zeros(int(n.sum()), dtype=np.uint8)
    for k in range(int(n.max())):
        sel = n > k
        byte = ((v[sel] >> np.uint64(7 * k)) & np.uint64(127)).astype(np.uint8)
        out[off[sel] + k] = byte | ((n[sel] > k + 1).astype(np.uint8) << 7)
    return out.tobytes()


def varint(value):
    return varints([value])


def unvarints(buf):
    """Every varint of a buffer that holds varints only (numpy int64 array)."""
    b = np.frombuffer(buf, dtype=np.uint8)
    if len(b) == 0:
        return np.zeros(0, dtype=np.int64)
    ends = np.flatnonzero(b < 128)
    assert len(ends) and ends[-1] == len(b) - 1, "a varint section does not end on a final byte"
    starts = np.r_[0, ends[:-1] + 1]
    n = ends - starts + 1
    assert n.max() <= 9, "a varint longer than nine bytes"
    out = np.zeros(len(ends), dtype=np.int64)
    for k in range(int(n.max())):
        sel = n > k
        out[sel] |= (b[starts[sel] + k].astype(np.int64) & 127) << (7 * k)
    return out


class Reader:
    """A sequential reader of varints and raw bytes (the reference decoders' cursor)."""

    def __init__(self, buf, pos=0):
        self.buf, self.pos = buf, pos

    def varint(self):
        v, shift = 0, 0
        while True:
            b = self.buf[self.pos]
            self.pos += 1
            v |= (b & 127) << shift
            if b < 128:
                return v
            shift += 7

    def raw(self, n):
        out = self.buf[self.pos:self.pos + n]
        assert len(out) == n, "the file ends inside a section"
        self.pos += n
        return out

    def done(self):
        return self.pos == len(self.buf)


def mask_bytes(k):
    """The bytes of one mask of k x k sub-cells."""
    return (k * k + 7) // 8


def gunzip_whole(data):
    """The uncompressed bytes of a file that is ONE gzip stream with nothing after it, no file name, no comment, no
    extra field and a zero time stamp (so that the same contents always give the same bytes)."""
    assert data[:3] == b"\x1f\x8b\x08", "not a gzip stream"
    assert data[3] == 0, "the gzip header carries a name, a comment or an extra field"
    assert data[4:8] == b"\x00\x00\x00\x00", "the gzip header carries a time stamp"
    d = zlib.decompressobj(wbits=31)
    payload = d.decompress(data)
    assert d.eof and d.unused_data == b"", "bytes after the gzip stream"
    return payload


def _gzip(payload):
    return gzip.compress(bytes(payload), compresslevel=9, mtime=0)


# ------------------------------------------------------------------ the grid file: encoder
def _pack(h, timelines, cell_lin, cell_has_mask, cell_parts, mask_raw, rec_runs, r_new_rec, r_e, r_d, r_tl, run_count):
    """The uncompressed bytes of a grid file (format version 2) from its tables."""
    year0, n_years = h["year0"], h["n_years"]
    s1 = bytearray()
    for tl in timelines:
        assert len(tl) >= 1
        s1 += varint(len(tl))
        prev = year0
        for j, (y, c) in enumerate(tl):
            assert 0 <= c < len(CLASSES) and (y - prev >= (0 if j == 0 else 1)) and y < year0 + n_years
            s1 += varint(((y - prev) << 2) | c)
            prev = y
    d_lin = np.diff(np.r_[0, cell_lin])
    s2 = varints((d_lin << 4) | (cell_has_mask.astype(np.int64) << 3) | cell_parts)
    s4 = varints(rec_runs)
    prev_e = np.r_[0, r_e[:-1]]
    prev_e[r_new_rec] = 0
    has_end, has_tl, has_count = (r_d > 0), (r_tl > 0), (run_count > 1)
    s5 = varints(((r_e - prev_e) << 3) | (has_end.astype(np.int64) << 2) | (has_tl.astype(np.int64) << 1) | has_count.astype(np.int64))
    s6 = varints(r_d[has_end])
    s7 = varints(r_tl[has_tl])
    s8 = varints(run_count[has_count] - 2)
    payload = bytearray(MAGIC) + bytes([VERSION]) + varints([h[n] for n in GRID_HEADER])
    sections = [bytes(s1), s2, bytes(mask_raw), s4, s5, s6, s7, s8]
    for s in sections:
        payload += varint(len(s)) + s
    return bytes(payload), [len(s) for s in sections]


def _mask_raw(bits, k):
    """Masks (n, k, k) [mask, row j south to north, column i west to east] as bytes: bit index b = j * k + i, least
    significant bit first."""
    nb = mask_bytes(k)
    bits = np.asarray(bits, dtype=bool).reshape(-1, k * k)
    padded = np.zeros((len(bits), nb * 8), dtype=np.uint8)
    padded[:, :k * k] = bits
    return np.packbits(padded, axis=1, bitorder="little").tobytes()


def encode_grid(cell_m, sub_m, year0, n_years, ix, iy, part, e, dcode, timeline, timelines, mask_cells=None, mask_bits=None):
    """One life per element of the arrays:
        ix, iy     the cell (integers: floor(x / cell_m), floor(y / cell_m))
        part       0 island, 1 Laval, 2 ring
        e          the entering year end less year0 (0 .. n_years - 1)
        dcode      0 = no leaving year end (living at the last year end); otherwise leaving year end less entering
                   year end (>= 1)
        timeline   0 = « other » from the entering year end on; k >= 1 = timelines[k - 1]
    timelines: a list of tuples of (year end, class code) changes, in order of year.
    sub_m: the side of a mask's sub-cell in metres (cell_m / sub_m = k sub-cells a side, a whole number).
    mask_cells: (ix, iy) arrays of the cells that carry a mask; mask_bits: a bool array (len(mask_cells), k, k),
    indexed [cell, row j (south to north), column i (west to east)], True = allowed.
    Returns (gzip bytes, uncompressed size, counts)."""
    ix, iy = np.asarray(ix, dtype=np.int64), np.asarray(iy, dtype=np.int64)
    part, e = np.asarray(part, dtype=np.int64), np.asarray(e, dtype=np.int64)
    dcode, timeline = np.asarray(dcode, dtype=np.int64), np.asarray(timeline, dtype=np.int64)
    k = int(round(cell_m / sub_m))
    assert len(ix) and k >= 1 and k * sub_m == cell_m
    assert part.min() >= 0 and part.max() < len(PARTS) and e.min() >= 0 and e.max() < n_years
    assert dcode.min() >= 0 and (e + dcode).max() < n_years and timeline.min() >= 0 and timeline.max() <= len(timelines)
    ix0, iy0 = int(ix.min()), int(iy.min())
    ncols, nrows = int(ix.max()) - ix0 + 1, int(iy.max()) - iy0 + 1
    lin = (iy - iy0) * ncols + (ix - ix0)
    order = np.lexsort((timeline, dcode, e, part, lin))
    lin, part, e, dcode, timeline = lin[order], part[order], e[order], dcode[order], timeline[order]
    new_rec = np.r_[True, (lin[1:] != lin[:-1]) | (part[1:] != part[:-1])]
    new_run = new_rec | np.r_[True, (e[1:] != e[:-1]) | (dcode[1:] != dcode[:-1]) | (timeline[1:] != timeline[:-1])]
    run_start = np.flatnonzero(new_run)
    run_count = np.diff(np.r_[run_start, len(lin)])
    r_lin, r_part, r_e, r_d, r_tl = lin[run_start], part[run_start], e[run_start], dcode[run_start], timeline[run_start]
    r_new_rec = new_rec[run_start]
    rec_start = np.flatnonzero(r_new_rec)                 # positions among the runs
    rec_runs = np.diff(np.r_[rec_start, len(run_start)])
    rec_lin, rec_part = r_lin[rec_start], r_part[rec_start]
    cell_first = np.r_[True, rec_lin[1:] != rec_lin[:-1]]
    cell_lin = rec_lin[cell_first]
    cell_of_rec = np.cumsum(cell_first) - 1
    cell_parts = np.zeros(len(cell_lin), dtype=np.int64)
    np.bitwise_or.at(cell_parts, cell_of_rec, 1 << rec_part)
    has_mask = np.zeros(len(cell_lin), dtype=bool)
    mask_raw = b""
    if mask_cells is not None and len(mask_cells[0]):
        m_lin = (np.asarray(mask_cells[1], dtype=np.int64) - iy0) * ncols + (np.asarray(mask_cells[0], dtype=np.int64) - ix0)
        assert len(np.unique(m_lin)) == len(m_lin), "a cell carries two masks"
        pos = np.searchsorted(cell_lin, m_lin)
        assert (pos < len(cell_lin)).all() and (cell_lin[pos] == m_lin).all(), "a mask for a cell that holds no life"
        o = np.argsort(pos)
        has_mask[pos[o]] = True
        mask_raw = _mask_raw(np.asarray(mask_bits, dtype=bool)[o], k)
    counts = dict(cells=len(cell_lin), masks=int(has_mask.sum()), records=len(rec_start), runs=len(run_start), lives=len(lin),
                  timelines=len(timelines))
    h = dict(cell_m=cell_m, mask_k=k, year0=year0, n_years=n_years, n_parts=len(PARTS), n_classes=len(CLASSES), ix0=ix0, iy0=iy0,
             ncols=ncols, nrows=nrows, n_cells=counts["cells"], n_masks=counts["masks"], n_records=counts["records"],
             n_runs=counts["runs"], n_lives=counts["lives"], n_timelines=counts["timelines"])
    payload, counts["section_bytes"] = _pack(h, timelines, cell_lin, has_mask, cell_parts, mask_raw, rec_runs, r_new_rec, r_e, r_d, r_tl,
                                             run_count)
    return _gzip(payload), len(payload), counts


def pack_grid(g):
    """The uncompressed bytes of a grid file (format version 2) from decoded tables: decoding a version 2 file and
    packing its tables gives the file's own uncompressed bytes back when the file holds nothing but its tables."""
    h = {n: getattr(g, n) for n in GRID_HEADER}
    cell_lin = (g.cell_iy - g.iy0) * g.ncols + (g.cell_ix - g.ix0)
    cell_parts = np.zeros(g.n_cells, dtype=np.int64)
    np.bitwise_or.at(cell_parts, g.rec_cell, 1 << g.rec_part)
    r_new_rec = np.r_[True, g.run_rec[1:] != g.run_rec[:-1]]
    return _pack(h, g.timelines, cell_lin, g.cell_has_mask, cell_parts, _mask_raw(g.masks, g.k), g.rec_runs, r_new_rec, g.run_e, g.run_d,
                 g.run_tl, g.run_count)[0]


# ------------------------------------------------------------------ the grid file: decoders
def _header(payload):
    assert payload[:4] == MAGIC, "not a grid file"
    version = payload[4]
    assert version in (1, 2), "an unknown version"
    r = Reader(payload, 5)
    h = SimpleNamespace(**{n: r.varint() for n in GRID_HEADER})
    h.version = version
    if version == 1:                                     # version 1 wrote the sub-cell's side in metres there
        h.mask_k = h.cell_m // h.mask_k
    assert h.n_parts == len(PARTS) and h.n_classes == len(CLASSES) and h.mask_k >= 1
    sections = []
    for _ in range(N_SECTIONS):
        n = r.varint()
        sections.append(r.raw(n))
    assert r.done(), "bytes after the last section"
    return h, sections


def _timelines(h, s1):
    r = Reader(s1)
    out = []
    for _ in range(h.n_timelines):
        n = r.varint()
        prev, tl = h.year0, []
        for _ in range(n):
            v = r.varint()
            prev += v >> 2
            tl.append((prev, v & 3))
        out.append(tuple(tl))
    assert r.done()
    return out


def _result(h, timelines, cell_ix, cell_iy, cell_has_mask, masks, rec_cell, rec_part, rec_runs, run_e, run_d, run_tl, run_count):
    g = SimpleNamespace(**vars(h))
    g.k = h.mask_k
    g.sub_m = h.cell_m / h.mask_k                        # the side of a sub-cell in metres (12.5 for a 50 m cell and k = 4)
    g.timelines = timelines                              # index t >= 1 of a run = timelines[t - 1]
    g.cell_ix, g.cell_iy, g.cell_has_mask = cell_ix, cell_iy, cell_has_mask
    g.masks = masks                                      # bool (n_masks, k, k): [mask, row j south to north, column i west to east]
    g.mask_of_cell = np.where(cell_has_mask, np.cumsum(cell_has_mask) - 1, -1)
    g.rec_cell, g.rec_part, g.rec_runs = rec_cell, rec_part, rec_runs
    g.run_rec = np.repeat(np.arange(len(rec_cell)), rec_runs)
    g.run_cell, g.run_part = rec_cell[g.run_rec], rec_part[g.run_rec]
    g.run_e, g.run_d, g.run_tl, g.run_count = run_e, run_d, run_tl, run_count
    assert len(cell_ix) == h.n_cells and int(cell_has_mask.sum()) == h.n_masks == len(masks)
    assert len(rec_cell) == h.n_records and len(run_e) == h.n_runs and int(run_count.sum()) == h.n_lives
    return g


def decode_grid(data):
    """The decoded tables of a grid file (data: the file's bytes, gzip-compressed)."""
    h, (s1, s2, s3, s4, s5, s6, s7, s8) = _header(gunzip_whole(data))
    timelines = _timelines(h, s1)
    k = h.mask_k
    nb = mask_bytes(k)
    heads = unvarints(s2)
    assert len(heads) == h.n_cells
    lin = np.cumsum(heads >> 4)
    cell_has_mask = ((heads >> 3) & 1).astype(bool)
    parts = heads & 7
    assert (parts > 0).all() and (heads[1:] >> 4 >= 1).all() and lin[-1] < h.ncols * h.nrows
    cell_ix, cell_iy = h.ix0 + lin % h.ncols, h.iy0 + lin // h.ncols
    assert len(s3) == nb * h.n_masks
    raw = np.frombuffer(s3, dtype=np.uint8).reshape(h.n_masks, nb)
    allbits = np.unpackbits(raw, axis=1, bitorder="little")
    assert not allbits[:, k * k:].any(), "a mask with a bit set beyond its sub-cells"
    masks = allbits[:, :k * k].astype(bool).reshape(h.n_masks, k, k)
    # records: for each cell, its parts present in the order island, Laval, ring
    pres = np.stack([(parts >> p) & 1 for p in range(len(PARTS))], axis=1).astype(bool)      # (cells, 3)
    rec_cell = np.repeat(np.arange(h.n_cells), len(PARTS)).reshape(h.n_cells, len(PARTS))[pres]
    rec_part = np.tile(np.arange(len(PARTS)), h.n_cells).reshape(h.n_cells, len(PARTS))[pres]
    rec_runs = unvarints(s4)
    assert len(rec_runs) == h.n_records == len(rec_cell) and (rec_runs > 0).all()
    rh = unvarints(s5)
    assert len(rh) == h.n_runs == int(rec_runs.sum())
    de = rh >> 3
    has_end, has_tl, has_count = ((rh >> 2) & 1).astype(bool), ((rh >> 1) & 1).astype(bool), (rh & 1).astype(bool)
    cs = np.cumsum(de)                                   # e = the sum of de inside each record
    first = np.cumsum(rec_runs) - rec_runs
    run_e = cs - np.repeat(cs[first] - de[first], rec_runs)
    run_d = np.zeros(h.n_runs, dtype=np.int64)
    ends = unvarints(s6)
    assert len(ends) == int(has_end.sum()) and (len(ends) == 0 or ends.min() >= 1)
    run_d[has_end] = ends
    run_tl = np.zeros(h.n_runs, dtype=np.int64)
    tl = unvarints(s7)
    assert len(tl) == int(has_tl.sum()) and (len(tl) == 0 or (tl.min() >= 1 and tl.max() <= h.n_timelines))
    run_tl[has_tl] = tl
    run_count = np.ones(h.n_runs, dtype=np.int64)
    cn = unvarints(s8)
    assert len(cn) == int(has_count.sum())
    run_count[has_count] = cn + 2
    assert (run_e + run_d < h.n_years).all()
    return _result(h, timelines, cell_ix, cell_iy, cell_has_mask, masks, rec_cell, rec_part, rec_runs, run_e, run_d, run_tl, run_count)


def decode_grid_reference(data):
    """The same tables by a plain sequential reader (slow; one cursor a section, as a decoder written from
    FORMAT_GRID.md would read them). Every section must be used up exactly."""
    h, (s1, s2, s3, s4, s5, s6, s7, s8) = _header(gunzip_whole(data))
    timelines = _timelines(h, s1)
    k = h.mask_k
    nb = mask_bytes(k)
    c2, c3, c4, c5, c6, c7, c8 = (Reader(s) for s in (s2, s3, s4, s5, s6, s7, s8))
    cell_ix, cell_iy, cell_has_mask, masks = [], [], [], []
    rec_cell, rec_part, rec_runs, run_e, run_d, run_tl, run_count = [], [], [], [], [], [], []
    lin = 0
    for cell in range(h.n_cells):
        head = c2.varint()
        lin += head >> 4
        cell_ix.append(h.ix0 + lin % h.ncols)
        cell_iy.append(h.iy0 + lin // h.ncols)
        cell_has_mask.append(bool(head & 8))
        if head & 8:
            raw = c3.raw(nb)
            m = np.zeros((k, k), dtype=bool)
            for b in range(k * k):
                m[b // k, b % k] = (raw[b >> 3] >> (b & 7)) & 1
            masks.append(m)
        for p in range(len(PARTS)):
            if not (head >> p) & 1:
                continue
            n = c4.varint()
            rec_cell.append(cell); rec_part.append(p); rec_runs.append(n)
            e = 0
            for _ in range(n):
                rh = c5.varint()
                e += rh >> 3
                run_e.append(e)
                run_d.append(c6.varint() if rh & 4 else 0)
                run_tl.append(c7.varint() if rh & 2 else 0)
                run_count.append(c8.varint() + 2 if rh & 1 else 1)
    assert all(c.done() for c in (c2, c3, c4, c5, c6, c7, c8)), "a section is longer than its contents"
    a = lambda v: np.asarray(v, dtype=np.int64)
    return _result(h, timelines, a(cell_ix), a(cell_iy), np.asarray(cell_has_mask, dtype=bool),
                   np.asarray(masks, dtype=bool).reshape(len(masks), k, k), a(rec_cell), a(rec_part), a(rec_runs), a(run_e), a(run_d),
                   a(run_tl), a(run_count))


def same_tables(a, b):
    """True when two decodings hold the same tables."""
    keys = ("cell_ix", "cell_iy", "cell_has_mask", "masks", "rec_cell", "rec_part", "rec_runs", "run_cell", "run_part", "run_e", "run_d",
            "run_tl", "run_count")
    return (all(np.array_equal(getattr(a, k_), getattr(b, k_)) for k_ in keys) and a.timelines == b.timelines
            and all(getattr(a, k_) == getattr(b, k_) for k_ in ("cell_m", "k", "year0", "n_years", "ix0", "iy0", "ncols", "nrows")))


# ------------------------------------------------------------------ on the decoded grid
def class_table(g):
    """table[t, j] = the class code at year end year0 + j of a life with timeline index t (the class of its last
    change at or before that year end; « other » before the first). Valid at the year ends at which the life lives."""
    tab = np.zeros((g.n_timelines + 1, g.n_years), dtype=np.int8)
    for t, tl in enumerate(g.timelines, start=1):
        for y, c in tl:
            tab[t, y - g.year0:] = c
    return tab


def living_runs(g, year):
    """A bool array over the runs: the run's lives live at the end of that year (E <= year < D)."""
    j = year - g.year0
    return (g.run_e <= j) & ((g.run_d == 0) | (j < g.run_e + g.run_d))


def living_by_part(g):
    """An array (n_years, 3): the living lives at each year end, by part, from the runs alone."""
    out = np.zeros((g.n_years + 1, len(PARTS)), dtype=np.int64)
    np.add.at(out, (g.run_e, g.run_part), g.run_count)
    ended = g.run_d > 0
    np.add.at(out, (g.run_e[ended] + g.run_d[ended], g.run_part[ended]), -g.run_count[ended])
    return np.cumsum(out, axis=0)[:g.n_years]


def living_by_part_class(g, year):
    """An array (3 parts, 3 classes): the living lives at the end of that year."""
    alive = living_runs(g, year)
    cls = class_table(g)[g.run_tl[alive], year - g.year0]
    out = np.zeros((len(PARTS), len(CLASSES)), dtype=np.int64)
    np.add.at(out, (g.run_part[alive], cls), g.run_count[alive])
    return out


def living_by_cell(g, year):
    """The living lives of each cell at the end of that year (an array over the cells)."""
    alive = living_runs(g, year)
    return np.bincount(g.run_cell[alive], weights=g.run_count[alive], minlength=g.n_cells).astype(np.int64)


def living_by_record_class(g, year):
    """An array (n_records, 3): the living lives of each record at the end of that year, by class."""
    alive = living_runs(g, year)
    cls = class_table(g)[g.run_tl[alive], year - g.year0]
    out = np.zeros((g.n_records, len(CLASSES)), dtype=np.int64)
    np.add.at(out, (g.run_rec[alive], cls), g.run_count[alive])
    return out


def scatter(g, seed):
    """One position for every life of the file, in the file's order (run after run, a run's lives together), as a
    browser would draw them: uniformly at random inside the life's cell, restricted to the sub-cells its mask allows
    (a cell without a mask: the whole cell). Returns (x, y, run index of each life).

    The rule: three uniform numbers u, v, w in [0, 1) a life, drawn as rng.random((n_lives, 3)) from
    numpy.random.default_rng(seed). Without a mask: x = (ix + u) * cell_m, y = (iy + v) * cell_m. With a mask whose
    allowed sub-cells, in order of bit index, are b_0 .. b_(n-1): b = b_floor(w * n), i = b mod k, j = b div k,
    x = ix * cell_m + (i + u) * sub_m, y = iy * cell_m + (j + v) * sub_m (sub_m = cell_m / k)."""
    rng = np.random.default_rng(seed)
    run_of = np.repeat(np.arange(g.n_runs), g.run_count)
    cell = g.run_cell[run_of]
    r = rng.random((len(run_of), 3))
    u, v, w = r[:, 0], r[:, 1], r[:, 2]
    x = (g.cell_ix[cell] + u) * g.cell_m
    y = (g.cell_iy[cell] + v) * g.cell_m
    mi = g.mask_of_cell[cell]
    sel = np.flatnonzero(mi >= 0)
    if len(sel):
        flat = g.masks.reshape(g.n_masks, g.k * g.k)
        n_allowed = flat.sum(axis=1)
        assert (n_allowed > 0).all(), "a mask that allows no sub-cell"
        start = np.cumsum(n_allowed) - n_allowed
        allowed = np.nonzero(flat)[1]                    # the bit indices of the allowed sub-cells, mask after mask
        m = mi[sel]
        pick = np.minimum((w[sel] * n_allowed[m]).astype(np.int64), n_allowed[m] - 1)
        b = allowed[start[m] + pick]
        x[sel] = g.cell_ix[cell[sel]] * g.cell_m + (b % g.k + u[sel]) * g.sub_m
        y[sel] = g.cell_iy[cell[sel]] * g.cell_m + (b // g.k + v[sel]) * g.sub_m
    return x, y, run_of


# ------------------------------------------------------------------ the model file
def grid_crc32(grid_data):
    """The CRC-32 of a grid file's uncompressed bytes (the model file names the grid it was built for by it)."""
    return zlib.crc32(gunzip_whole(grid_data)) & 0xFFFFFFFF


def _pack_model(h, rec_bits, group_runs, g_new, r_x, r_count):
    prev = np.r_[0, r_x[:-1]]
    prev[g_new] = 0
    has_count = r_count > 1
    sections = [varints(rec_bits), varints(group_runs), varints(((r_x - prev) << 1) | has_count.astype(np.int64)),
                varints(r_count[has_count] - 2)]
    payload = bytearray(MODEL_MAGIC) + bytes([MODEL_VERSION]) + varints([h[n] for n in MODEL_HEADER])
    for s in sections:
        payload += varint(len(s)) + s
    return bytes(payload), [len(s) for s in sections]


def encode_model(cell_m, year_base, n_exit_years, crc, n_records, rec, cls, x):
    """One dot per element of the arrays: rec = the index of its (cell, part) record in the grid file (0-based, in the
    file's order), cls = its class code at year end year_base, x = the year end at which it leaves the model's
    picture less year_base (0 .. n_exit_years - 1; 0 = not in the model's picture at year_base).
    Returns (gzip bytes, uncompressed size, counts)."""
    rec, cls, x = np.asarray(rec, dtype=np.int64), np.asarray(cls, dtype=np.int64), np.asarray(x, dtype=np.int64)
    assert len(rec) and rec.min() >= 0 and rec.max() < n_records and cls.min() >= 0 and cls.max() < len(CLASSES)
    assert x.min() >= 0 and x.max() < n_exit_years
    grp = rec * len(CLASSES) + cls
    order = np.lexsort((x, grp))
    grp, x = grp[order], x[order]
    g_first = np.r_[True, grp[1:] != grp[:-1]]
    new_run = g_first | np.r_[True, x[1:] != x[:-1]]
    run_start = np.flatnonzero(new_run)
    r_count = np.diff(np.r_[run_start, len(grp)])
    r_grp, r_x, g_new = grp[run_start], x[run_start], g_first[run_start]
    g_start = np.flatnonzero(g_new)
    group_runs = np.diff(np.r_[g_start, len(run_start)])
    groups = r_grp[g_start]
    rec_bits = np.zeros(n_records, dtype=np.int64)
    np.bitwise_or.at(rec_bits, groups // len(CLASSES), 1 << (groups % len(CLASSES)))
    h = dict(cell_m=cell_m, year_base=year_base, n_exit_years=n_exit_years, n_parts=len(PARTS), n_classes=len(CLASSES), grid_crc32=crc,
             n_records=n_records, n_groups=len(groups), n_runs=len(run_start), n_dots=len(grp))
    payload, sizes = _pack_model(h, rec_bits, group_runs, g_new, r_x, r_count)
    counts = dict(records=n_records, groups=len(groups), runs=len(run_start), dots=len(grp), section_bytes=sizes)
    return _gzip(payload), len(payload), counts


def pack_model(m):
    """The uncompressed bytes of a model file from decoded tables (see pack_grid)."""
    h = {n: getattr(m, n) for n in MODEL_HEADER}
    g_new = np.r_[True, m.run_group[1:] != m.run_group[:-1]]
    return _pack_model(h, m.rec_bits, m.group_runs, g_new, m.run_x, m.run_count)[0]


def _model_header(payload):
    assert payload[:4] == MODEL_MAGIC, "not a model file"
    assert payload[4] == MODEL_VERSION, "an unknown version"
    r = Reader(payload, 5)
    h = SimpleNamespace(**{n: r.varint() for n in MODEL_HEADER})
    assert h.n_parts == len(PARTS) and h.n_classes == len(CLASSES)
    sections = []
    for _ in range(N_MODEL_SECTIONS):
        n = r.varint()
        sections.append(r.raw(n))
    assert r.done(), "bytes after the last section"
    return h, sections


def _model_result(h, rec_bits, group_rec, group_cls, group_runs, run_x, run_count):
    m = SimpleNamespace(**vars(h))
    m.rec_bits = rec_bits                                # for each record of the grid: bit c set = it has dots of class c
    m.group_rec, m.group_cls, m.group_runs = group_rec, group_cls, group_runs
    m.run_group = np.repeat(np.arange(len(group_rec)), group_runs)
    m.run_x, m.run_count = run_x, run_count              # the leaving year end less year_base, and how many dots
    assert len(rec_bits) == h.n_records and len(group_rec) == h.n_groups and len(run_x) == h.n_runs
    assert int(run_count.sum()) == h.n_dots and (len(run_x) == 0 or run_x.max() < h.n_exit_years)
    return m


def decode_model(data):
    """The decoded tables of a model file (data: the file's bytes, gzip-compressed)."""
    h, (s1, s2, s3, s4) = _model_header(gunzip_whole(data))
    rec_bits = unvarints(s1)
    assert len(rec_bits) == h.n_records and (len(rec_bits) == 0 or rec_bits.max() < 8)
    pres = np.stack([(rec_bits >> c) & 1 for c in range(len(CLASSES))], axis=1).astype(bool)
    group_rec = np.repeat(np.arange(h.n_records), len(CLASSES)).reshape(h.n_records, len(CLASSES))[pres]
    group_cls = np.tile(np.arange(len(CLASSES)), h.n_records).reshape(h.n_records, len(CLASSES))[pres]
    group_runs = unvarints(s2)
    assert len(group_runs) == h.n_groups == len(group_rec) and (group_runs > 0).all()
    rh = unvarints(s3)
    assert len(rh) == h.n_runs == int(group_runs.sum())
    dx, has_count = rh >> 1, (rh & 1).astype(bool)
    cs = np.cumsum(dx)
    first = np.cumsum(group_runs) - group_runs
    run_x = cs - np.repeat(cs[first] - dx[first], group_runs)
    later = np.ones(h.n_runs, dtype=bool)
    later[first] = False
    assert (dx[later] >= 1).all(), "two runs of a group with the same year"
    run_count = np.ones(h.n_runs, dtype=np.int64)
    cn = unvarints(s4)
    assert len(cn) == int(has_count.sum())
    run_count[has_count] = cn + 2
    return _model_result(h, rec_bits, group_rec, group_cls, group_runs, run_x, run_count)


def decode_model_reference(data):
    """The same tables by a plain sequential reader (one cursor a section). Every section must be used up exactly."""
    h, (s1, s2, s3, s4) = _model_header(gunzip_whole(data))
    c1, c2, c3, c4 = (Reader(s) for s in (s1, s2, s3, s4))
    rec_bits, group_rec, group_cls, group_runs, run_x, run_count = [], [], [], [], [], []
    for rec in range(h.n_records):
        bits = c1.varint()
        rec_bits.append(bits)
        for c in range(len(CLASSES)):
            if not (bits >> c) & 1:
                continue
            n = c2.varint()
            group_rec.append(rec); group_cls.append(c); group_runs.append(n)
            x = 0
            for _ in range(n):
                rh = c3.varint()
                x += rh >> 1
                run_x.append(x)
                run_count.append(c4.varint() + 2 if rh & 1 else 1)
    assert all(c.done() for c in (c1, c2, c3, c4)), "a section is longer than its contents"
    a = lambda v: np.asarray(v, dtype=np.int64)
    return _model_result(h, a(rec_bits), a(group_rec), a(group_cls), a(group_runs), a(run_x), a(run_count))


def same_model(a, b):
    keys = ("rec_bits", "group_rec", "group_cls", "group_runs", "run_group", "run_x", "run_count")
    return (all(np.array_equal(getattr(a, k_), getattr(b, k_)) for k_ in keys)
            and all(getattr(a, k_) == getattr(b, k_) for k_ in MODEL_HEADER))


def model_dots_by_record_class(m):
    """An array (n_records, 3): the dots of each record and class in the model file."""
    out = np.zeros((m.n_records, len(CLASSES)), dtype=np.int64)
    np.add.at(out, (m.group_rec[m.run_group], m.group_cls[m.run_group]), m.run_count)
    return out


def model_exits_by_year_class(m):
    """An array (n_exit_years, 3): the dots that leave the model's picture at each year end year_base + j, by class."""
    out = np.zeros((m.n_exit_years, len(CLASSES)), dtype=np.int64)
    np.add.at(out, (m.run_x, m.group_cls[m.run_group]), m.run_count)
    return out


def model_exits_by_year_part(m, g):
    """An array (n_exit_years, 3): the same by part (the part of each record comes from the grid file)."""
    out = np.zeros((m.n_exit_years, len(PARTS)), dtype=np.int64)
    np.add.at(out, (m.run_x, g.rec_part[m.group_rec[m.run_group]]), m.run_count)
    return out


def pair_exits(g, m):
    """The pairing of FORMAT_GRID.md, part 2: for every life of the grid file, in the file's order, the year end at
    which it leaves the model's picture less year_base, or -1 for a life that does not live at year end year_base.
    Inside each (record, class) the lives living at year_base, in the file's order, take the group's exits in the
    order of the model file (increasing year)."""
    year = m.year_base
    run_of = np.repeat(np.arange(g.n_runs), g.run_count)
    alive = living_runs(g, year)[run_of]
    cls = class_table(g)[g.run_tl[run_of], year - g.year0].astype(np.int64)
    key = g.run_rec[run_of] * len(CLASSES) + cls
    lives = np.flatnonzero(alive)
    lives = lives[np.argsort(key[lives], kind="stable")]             # by (record, class), the file's order kept inside
    exits = np.repeat(m.run_x, m.run_count)                           # by (record, class), increasing year inside
    exit_key = np.repeat((m.group_rec * len(CLASSES) + m.group_cls)[m.run_group], m.run_count)
    assert np.array_equal(key[lives], exit_key), "the model file was not built for this grid file"
    out = np.full(len(run_of), -1, dtype=np.int64)
    out[lives] = exits
    return out
