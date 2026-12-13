# The two binary files of the dot layer: `grid.bin.gz` and `model_2026_2066.bin.gz`

- Part 1: `static/data/grid.bin.gz`, the dots of the picture from 1899 to 2025 as counts by 50 m cell (grid format,
  version 2).
- Part 2: `static/data/model_2026_2066.bin.gz`, the model after 2025 (model format, version 1), loaded only when the
  application's « model after 2025 » mode is switched on.

The encoders and two decoders for each file (one with numpy, one a plain sequential reader that follows the
« Reading order » sections below) are in `gridlib.py`. This note is meant to be enough to write a decoder without
reading them.

## How the files are built and tested

The two files are built from tables that are NOT published (the dot layer: one row for each life of a dot, with a
modelled position; its class events; the model's exits). The programs take every path as an argument:

```
python prep/prep_grid.py  --dots DOTS.parquet --events EVENTS.parquet --outline OUTLINE.parquet \
                          --water WATER.parquet --out static/data/grid.bin.gz [--check-against-dots]
python prep/prep_model.py --dots DOTS.parquet --exits EXITS.parquet --grid static/data/grid.bin.gz \
                          --out static/data/model_2026_2066.bin.gz
python prep/tests/test_grid.py --qvr PATH_TO/Quebec-vehicle-registrations
```

- `prep_grid.py` first, then `prep_model.py` (it reads the grid file and writes the CRC-32 of the grid's uncompressed
  bytes into the model file), then the test.
- The test needs only the two files, `gridlib.py` and the public repository Quebec-vehicle-registrations (tables under
  `video-cars-in-greater-montreal-1899-2025/`). It checks that both files decode completely with no byte left over,
  that they hold nothing but their tables, and that the decoded counts equal the public tables.
- `--check-against-dots` (private side) decodes the grid file and compares it, cell by cell, part by part and class by
  class, at every year end, with the dot layer binned directly.
- The same inputs give the same bytes: the gzip header carries no name and a zero time stamp. (The compressed bytes
  also depend on the zlib library's version; the uncompressed bytes do not.)
- `grid_size_test.py` is the earlier test of the cell size (50, 100, 200 m); its trial files were written in grid
  format version 1, which `gridlib.py` still reads.

Neither file holds a coordinate of a dot or of a building: only cell indices, mask bits, years, classes and counts.
The mask bits are computed from the territory's outline and from water polygons only, never from the dots.

---

# Part 1. The grid file (format version 2)

## What the file holds

The picture draws one dot for each registered motor vehicle. For each occupied cell of a square grid and each part
of the territory, the file holds the **lives** of the dots of that cell:

- a life **enters** the picture at a year end `E` and **leaves** it at a year end `D` (or never, if it is still in
  the picture at the last year end): it is in the picture at the year ends `E, E+1, …, D−1`;
- a life has a **class** at each year end (0 = other, 1 = hybrid, 2 = bev), given by a **timeline**;

and, for some cells, a **land mask**. A reader draws each life as a dot at a random place inside its cell, inside
the sub-cells its mask allows.

## Geometry

- Coordinates are metres of EPSG:32188 (NAD83 / MTM zone 8).
- The cell of a point is `(ix, iy) = (floor(x / cell_m), floor(y / cell_m))`. Cell `(ix, iy)` is the square
  `[ix·cell_m, (ix+1)·cell_m) × [iy·cell_m, (iy+1)·cell_m)`. In `grid.bin.gz`, `cell_m` = 50.
- A cell is cut into `k × k` sub-cells of side `sub = cell_m / k` metres (`k` = 4, so 12.5 m, in `grid.bin.gz`).
  Sub-cell `(i, j)`, `i` = column counted from the west, `j` = row counted from the south, both from 0, is the
  square `[ix·cell_m + i·sub, … + sub) × [iy·cell_m + j·sub, … + sub)`.

## Container

The file is ONE gzip stream (level 9, no file name, zero time stamp), with nothing after it. Everything below
describes the bytes after decompression.

An integer written « varint » is an unsigned LEB128: seven bits a byte, least significant group first, the high bit
of a byte set when another byte follows. There are no signed numbers in the file.

```
magic        4 bytes   "GMVG"
version      1 byte    2
header       16 varints, in this order:
  cell_m       the cell's side in metres (50)
  mask_k       k, the number of sub-cells along a cell's side (4)
  year0        the first year end of the record (1899)
  n_years      the number of year ends (127: 1899 … 2025); the last year end is year0 + n_years − 1
  n_parts      3 (part 0 = the island of Montréal, 1 = Laval, 2 = the ring: the 65 other municipalities)
  n_classes    3 (class 0 = other, 1 = hybrid, 2 = bev)
  ix0, iy0     the smallest ix and the smallest iy among the cells of the file
  ncols, nrows the number of columns and rows from there (largest ix − ix0 + 1, largest iy − iy0 + 1)
  n_cells      the number of cells in the file (each holds at least one life)
  n_masks      the number of cells that carry a mask
  n_records    the number of (cell, part) records
  n_runs       the number of runs
  n_lives      the number of lives (the sum of the runs' counts)
  n_timelines  the number of timelines in section 1
sections     8 sections, in order; each is: varint byte length, then that many bytes
```

Nothing follows the eighth section. The eight sections are read with one cursor each, in step, as described under
« Reading order ». Sections 1, 2, 4, 5, 6, 7 and 8 hold varints only; section 3 holds raw bytes.

(Version 1, the trial files of the grid-size test, differs in one place only: its second header number is the
sub-cell's side in metres, 25, in place of `k`; then `k = cell_m / 25`.)

### Section 1: timelines

`n_timelines` entries, numbered from 1. Each entry:

```
varint n_changes                       (at least 1)
n_changes × varint c                   class = c & 3;  year step = c >> 2
```

The year end of the first change is `year0 + step`; the year end of each later change is the previous change's
year end plus its step (a later step is at least 1). A life with this timeline has class 0 (other) from its entering
year end; at each change `(Y, class)` it takes that class from year end `Y` on. So its class at a year end `T` is the
class of its last change with `Y ≤ T`, and 0 if there is none. Every life that uses a timeline has `E ≤` the first
change's year end and, if it leaves, `D >` the last change's year end; a change with `Y = E` means the life has that
class from the start.

Timeline number 0 is not stored: it means class 0 at every year end.

### Section 2: cells

`n_cells` varints, one a cell, the cells in increasing order of `L = (iy − iy0)·ncols + (ix − ix0)`:

```
head = (dL << 4) | (mask << 3) | parts
```

- `dL` = this cell's `L` less the previous cell's `L` (for the first cell: its `L`). Then `ix = ix0 + L mod ncols`,
  `iy = iy0 + L div ncols`.
- `mask` (one bit): 1 when the cell carries a mask in section 3.
- `parts` (three bits, at least one set): bit 0 = the cell has a record for part 0 (island), bit 1 = part 1
  (Laval), bit 2 = part 2 (ring).

### Section 3: masks

For each cell whose head has `mask = 1`, in the cells' order: `ceil(k·k / 8)` bytes (2 bytes for `k` = 4). The bit
of sub-cell `(i, j)` has index `b = j·k + i`; it is bit `b mod 8` (the least significant bit is bit 0) of byte
`b div 8`. Unused high bits of the last byte are 0. A bit is 1 when dots may be drawn in the sub-cell.

How `prep_grid.py` sets the bits of `grid.bin.gz` (« land » = inside the union of the 82 municipalities' outlines and
outside every water polygon):

1. A cell that lies wholly on land has every sub-cell allowed.
2. Otherwise (the cell touches water or the territory's outer edge), a sub-cell is allowed when it lies WHOLLY on
   land: it meets no water polygon and does not cross the outer edge.
3. First fallback, for a cell in which no sub-cell is wholly on land: a sub-cell is allowed when its CENTRE is on
   land.
4. Second fallback, when no sub-cell centre is on land either: every sub-cell is allowed.

A mask is stored only for a cell with at least one sub-cell not allowed; a stored mask has at least one 1 and at
least one 0. A cell with no mask is to be read as all ones. With rule 2 a dot is never drawn on water or outside the
territory; in the cells of the two fallbacks (they hold dots all the same, because the dot layer puts dots there) it
can be.

### Section 4: records

`n_records` varints. The records are in the cells' order and, inside a cell, in the order part 0, part 1, part 2,
for the parts whose bit is set in the cell's head. Each varint is the record's number of runs (at least 1). The
position of a record in this order, counted from 0, is its **record index** (part 2 uses it).

### Sections 5 to 8: runs

A run is a number of lives of one record with the same `E`, the same `D` and the same timeline. Inside a record the
runs are sorted by `E`, then by `D − E` (the runs that never leave first), then by timeline number.

Section 5 holds one varint a run (`n_runs` in all), in the records' order:

```
head = (dE << 3) | (has_end << 2) | (has_timeline << 1) | has_count
```

- `dE`: the run's `e = E − year0` less the `e` of the previous run OF THE SAME RECORD (for the first run of a
  record: its `e`).
- `has_end` = 1: the next varint of section 6 is `D − E` (at least 1): the lives are in the picture at the year
  ends `E … D − 1`. `has_end` = 0: the lives never leave (they are in the picture from `E` to the last year end)
  and nothing is read from section 6.
- `has_timeline` = 1: the next varint of section 7 is the run's timeline number (1 … `n_timelines`).
  `has_timeline` = 0: timeline 0 (class 0 throughout); nothing is read from section 7.
- `has_count` = 1: the next varint of section 8 is the run's number of lives less 2. `has_count` = 0: one life;
  nothing is read from section 8.

## Reading order

```
read the header and the eight sections; read section 1 into a table of timelines
L = 0;  record = −1
for each of the n_cells cells:
    head = varint from section 2;  L += head >> 4;  ix = ix0 + L mod ncols;  iy = iy0 + L div ncols
    if head & 8: read ceil(k·k / 8) bytes from section 3 (the cell's mask)
    for part in 0, 1, 2, if (head >> part) & 1:
        record += 1
        e = 0
        repeat (varint from section 4) times:
            h = varint from section 5;  e += h >> 3
            d = varint from section 6 if h & 4, else « never leaves »      (D = E + d)
            t = varint from section 7 if h & 2, else 0
            n = (varint from section 8) + 2 if h & 1, else 1
            -> n lives in cell (ix, iy), of that part, with E = year0 + e, that D, timeline t
```

At the end every section is used up exactly, the runs read number `n_runs` and their counts add up to `n_lives`.
The **file's order of the lives** is this order: record after record, run after run, the `n` lives of a run together.

## What a reader can compute

- The dots in the picture at year end `T`: the lives with `E ≤ T` and (never leaving or `T < D`).
- Their class at `T`: from the timeline, as above (the record holds classes from the year end 2011 on; before that
  every life is class 0, which the video draws in a single colour).
- The part of a life is its record's part (the published values by year are by part).

## Drawing a file

For each life, three uniform numbers `u, v, w` in [0, 1):

- a cell without a mask: `x = (ix + u)·cell_m`, `y = (iy + v)·cell_m`;
- a cell with a mask whose allowed sub-cells, in increasing bit index, are `b_0 … b_(n−1)`: `b = b_floor(w·n)`,
  `i = b mod k`, `j = b div k`, `x = ix·cell_m + (i + u)·sub`, `y = iy·cell_m + (j + v)·sub`.

A life keeps its place for its whole life. (`gridlib.scatter` draws the numbers with numpy's `default_rng(seed)`,
`random((n_lives, 3))`, in the file's order of the lives; an application uses its own generator, and its picture
differs dot by dot, not in the count of dots in any cell.)

---

# Part 2. The model file (format version 1)

## What the file holds

The model (not a forecast of the fleet) says how long the vehicles registered at the end of 2025 would stay
registered if no vehicle were added, a vehicle leaving the picture at 40 years of age at the latest. Each dot living
at the last year end of the grid file (`year_base` = 2025) has a year end `X`, from `year_base` to
`year_base + n_exit_years − 1` (2025 to 2066), at which it **leaves the model's picture**: it is in the model's
picture at the year ends `year_base, …, X − 1`. So:

- `X = year_base` (2025): the dot is NOT in the model's picture even at the end of 2025 (the 14,568 dots that stand
  for vehicles already aged 40 or more: they are in the grid's picture at the end of 2025, and the model starts
  without them);
- no dot is in the model's picture at the end of 2066.

The file does not say which dot leaves when. For each **record** of the grid file (a cell and a part) and each
**class at the end of 2025**, it gives how many of the record's dots leave at each year end.

## Container

ONE gzip stream (level 9, no file name, zero time stamp), nothing after it. After decompression (varints as in
part 1):

```
magic        4 bytes   "GMVM"
version      1 byte    1
header       10 varints, in this order:
  cell_m        the cell's side in metres of the grid file this model was built for (50)
  year_base     the last year end of the grid file (2025)
  n_exit_years  the number of leaving year ends (42: 2025 … 2066)
  n_parts       3
  n_classes     3
  grid_crc32    the CRC-32 (the gzip and zlib polynomial) of the UNCOMPRESSED bytes of that grid file; it is also the
                number stored, least significant byte first, in the 4 bytes that start 8 bytes before the end of the
                grid file's gzip stream
  n_records     the number of records of that grid file
  n_groups      the number of (record, class) groups that hold at least one dot
  n_runs        the number of runs
  n_dots        the number of dots (the sum of the runs' counts): the grid's living dots at year end year_base
sections     4 sections, in order; each is: varint byte length, then that many bytes (varints only)
```

- **Section 1, records:** `n_records` varints, one for each record of the grid file, in the order of the record
  index (part 1, section 4). Bit `c` (0, 1, 2) of the value is 1 when the record has a group for class `c`, that is,
  at least one life living at year end `year_base` whose class at `year_base` is `c`. The value is 0 for a record
  with no living dot at `year_base`.
- **Section 2, groups:** `n_groups` varints, the groups in the records' order and, inside a record, in the order
  class 0, 1, 2 for the bits set: the group's number of runs (at least 1).
- **Section 3, runs:** `n_runs` varints, in the groups' order; inside a group the runs are in increasing order of
  leaving year end: `head = (dX << 1) | has_count`, where `dX` is the run's `x = X − year_base` less the `x` of the
  previous run of the same group (for the first run of a group: its `x`, which can be 0; later `dX` is at least 1).
- **Section 4, counts:** for each run with `has_count` = 1, in order: the run's number of dots less 2
  (`has_count` = 0: one dot).

## Reading order

```
read the header and the four sections
for record in 0 … n_records − 1:
    bits = varint from section 1
    for class in 0, 1, 2, if (bits >> class) & 1:
        x = 0
        repeat (varint from section 2) times:
            h = varint from section 3;  x += h >> 1
            n = (varint from section 4) + 2 if h & 1, else 1
            -> n dots of this record and class leave the model's picture at year end year_base + x
```

At the end every section is used up exactly; the runs number `n_runs`; their counts add up to `n_dots`.

## How the browser pairs the leaving years with the dots

For a record `r` and a class `c`:

- the **dots** are the lives of record `r` in the grid file that live at year end `year_base` (their run has
  `has_end` = 0, and `E ≤ year_base` always holds) and whose class at `year_base`, from their timeline, is `c`;
- the **leaving years** are those of the model file's group `(r, c)`, each run's year repeated by its count.

The two lists have the same length for every `(r, c)`: the test checks it for all of them, and a record or class with
no living dot has no group. The pairing to use: take the dots in the grid file's order of the lives, take the
leaving years in the model file's order (increasing year), and give the first year to the first dot, the second to
the second, and so on. (`gridlib.pair_exits` does exactly this.)

Any other one-to-one pairing inside a group gives the same picture in every respect the model defines: the dots of a
group share a cell, a part and a class, and their places inside the cell are drawn at random anyway. What must not be
done is to pair across groups (another record or another class), or to give a leaving year to a life that does not
live at year end `year_base`.

Then, with the mode on, a dot paired with `X` is drawn at the year ends `year_base … X − 1` of the model, at the
place it has in the grid's picture and in its class of `year_base` (the model keeps the class of 2025). With the mode
off the model file is not needed and the picture ends at `year_base` with every living dot drawn.

## What a reader can compute

- Dots in the model's picture at year end `T` (2025 … 2066): those with `X > T`; by class from the groups' classes;
  by part from the records' parts (read in the grid file).
- Dots leaving at year end `T`: those with `X = T`.

---

# Checks

`prep/tests/test_grid.py` (public side; prints one line a check):

- each file is one gzip stream with no name, no time stamp and nothing after it; its uncompressed bytes are the
  magic, the version, the header and the sections of their stated lengths, with no byte left over;
- each file is read by the sequential decoder with every section used up exactly, and the numpy decoder gives the
  same tables;
- every number is in its range (cell indices increasing and inside the stated columns and rows, parts, year ends,
  classes, counts of 1 or more, no mask all zeros or all ones);
- each file holds nothing but its tables: the decoded tables, packed again by the rules above, give the file's
  uncompressed bytes back, byte for byte;
- the model file names this grid file (same number of records, same CRC-32);
- living dots at each of the 127 year ends, by part and in total = the published values;
- classes of the dots at each year end 2011–2025, by part = the published table of the dots' classes;
- the model's dots in the picture at each year end 2025–2066, in total and by class, and the dots leaving at each =
  the published table of the model's exits;
- for each record and class, the model's number of dots = the grid's living dots at the end of 2025;
- the pairing above gives every living life one leaving year end.

`prep_grid.py --check-against-dots` (private side): the decoded grid file against the dot layer binned directly, by
cell and part at every year end, and by cell, part and class at every year end 2011–2025.
