//! The dot grid: decoding `grid.bin.gz` and turning its lives into dots.
//!
//! This file has no web dependency, so that `cargo test` runs it natively.
//! The format is described in `prep/FORMAT_GRID.md`, part 1 (version 2).
//! The file of the model after 2025 (part 2) is read in `model.rs`.
//!
//! Words used here, as in the format's description:
//! - a **life** is one dot: it enters the picture at a year end `E` and leaves
//!   it at a year end `D` (or never); it is in the picture at the year ends
//!   `E, E+1, …, D−1`;
//! - a **run** is a number of lives of one cell and part with the same `E`,
//!   the same `D` and the same class timeline;
//! - a **stretch** is a part of a life during which its fuel class does not
//!   change. The map draws one point for each stretch.

use miniz_oxide::inflate::decompress_to_vec_with_limit;

/// Fixed-point time of the dots: this many units a year, counted from the
/// start of `year0` (1899). With 256 units a year a `u16` reaches 2154.
pub const TIME_UNITS: u32 = 256;
/// The end time of a stretch that never ends.
pub const NEVER: u16 = u16::MAX;
/// The first automobile (the only life that enters at the year end 1899) is
/// shown from this fraction of the year 1899 on.
pub const FIRST_AUTOMOBILE_FRACTION: f64 = 0.888;

/// A run's leaving year index when its lives never leave.
const NO_END: u16 = u16::MAX;
/// The largest uncompressed size accepted (the file is about 4.4 MB).
const MAX_RAW_BYTES: usize = 64 << 20;

pub const N_PARTS: usize = 3;
pub const N_CLASSES: usize = 3;

#[derive(Debug, Clone, Default)]
pub struct Header {
    pub cell_m: u32,
    pub mask_k: u32,
    pub year0: u32,
    pub n_years: u32,
    pub n_parts: u32,
    pub n_classes: u32,
    pub ix0: u32,
    pub iy0: u32,
    pub ncols: u32,
    pub nrows: u32,
    pub n_cells: u32,
    pub n_masks: u32,
    pub n_records: u32,
    pub n_runs: u32,
    pub n_lives: u32,
    pub n_timelines: u32,
}

/// A change of class: from the year end of index `year` (counted from
/// `year0`) on, the life has class `class`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub year: u16,
    pub class: u8,
}

/// The decoded tables of the file.
#[derive(Debug, Default)]
pub struct Grid {
    pub header: Header,
    /// `timelines[0]` is empty (class 0 at every year end).
    pub timelines: Vec<Vec<Change>>,
    pub cell_ix: Vec<u32>,
    pub cell_iy: Vec<u32>,
    /// One bit a sub-cell (bit `j·k + i`); all ones for a cell with no mask.
    pub cell_mask: Vec<u64>,
    pub rec_cell: Vec<u32>,
    pub rec_part: Vec<u8>,
    /// The runs of record `r` are `rec_first_run[r] .. rec_first_run[r + 1]`.
    pub rec_first_run: Vec<u32>,
    /// Entering year end, as an index from `year0`.
    pub run_e: Vec<u16>,
    /// Leaving year end, as an index from `year0`; `u16::MAX` = never.
    pub run_d: Vec<u16>,
    pub run_tl: Vec<u16>,
    pub run_count: Vec<u32>,
}

// ---------------------------------------------------------------- container

/// The CRC-32 of gzip and zlib.
pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *slot = c;
    }
    let mut crc = !0u32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Expand one whole gzip stream and check its length and CRC-32.
pub fn gunzip(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 18 || data[0] != 0x1F || data[1] != 0x8B || data[2] != 8 {
        return Err("not a gzip stream".into());
    }
    let flags = data[3];
    let mut pos = 10usize;
    let need = |pos: usize, n: usize| -> Result<(), String> {
        if pos + n + 8 > data.len() { Err("gzip header runs past the end".to_string()) } else { Ok(()) }
    };
    if flags & 4 != 0 {
        need(pos, 2)?;
        let n = data[pos] as usize | (data[pos + 1] as usize) << 8;
        pos += 2;
        need(pos, n)?;
        pos += n;
    }
    for bit in [8u8, 16u8] {
        if flags & bit != 0 {
            loop {
                need(pos, 1)?;
                pos += 1;
                if data[pos - 1] == 0 {
                    break;
                }
            }
        }
    }
    if flags & 2 != 0 {
        need(pos, 2)?;
        pos += 2;
    }
    let body = &data[pos..data.len() - 8];
    let raw = decompress_to_vec_with_limit(body, MAX_RAW_BYTES).map_err(|e| format!("cannot expand the gzip stream: {e:?}"))?;
    let tail = &data[data.len() - 8..];
    let want_crc = u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]);
    let want_len = u32::from_le_bytes([tail[4], tail[5], tail[6], tail[7]]);
    if raw.len() as u32 != want_len {
        return Err(format!("gzip length {} where the stream says {}", raw.len(), want_len));
    }
    if crc32(&raw) != want_crc {
        return Err("gzip CRC-32 does not match".into());
    }
    Ok(raw)
}

/// A cursor over a slice of varints and raw bytes.
pub(crate) struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }

    /// One unsigned LEB128 number. (Inlined in every reading loop: the grid
    /// file alone holds some ten million of them.)
    #[inline(always)]
    pub(crate) fn varint(&mut self) -> Result<u64, String> {
        let mut value = 0u64;
        let mut shift = 0u32;
        loop {
            let b = *self.buf.get(self.pos).ok_or("a varint runs past the end of its section")?;
            self.pos += 1;
            value |= ((b & 0x7F) as u64) << shift;
            if b & 0x80 == 0 {
                return Ok(value);
            }
            shift += 7;
            if shift > 63 {
                return Err("a varint is too long".into());
            }
        }
    }

    pub(crate) fn raw(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len()).ok_or("a section runs past the end of the file")?;
        let out = &self.buf[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    pub(crate) fn done(&self) -> bool {
        self.pos == self.buf.len()
    }
}

// ---------------------------------------------------------------- decoding

/// Decode the uncompressed bytes of a grid file, following the « Reading
/// order » of the format's description. Every section must be used up
/// exactly and the totals must equal the header's.
pub fn decode(raw: &[u8]) -> Result<Grid, String> {
    let mut r = Reader::new(raw);
    if r.raw(4)? != b"GMVG" {
        return Err("not a grid file (magic)".into());
    }
    let version = r.raw(1)?[0];
    if version != 2 {
        return Err(format!("grid format version {version}: this reader knows version 2"));
    }
    let mut h = [0u32; 16];
    for slot in h.iter_mut() {
        *slot = u32::try_from(r.varint()?).map_err(|_| "a header number is too large")?;
    }
    let header = Header {
        cell_m: h[0],
        mask_k: h[1],
        year0: h[2],
        n_years: h[3],
        n_parts: h[4],
        n_classes: h[5],
        ix0: h[6],
        iy0: h[7],
        ncols: h[8],
        nrows: h[9],
        n_cells: h[10],
        n_masks: h[11],
        n_records: h[12],
        n_runs: h[13],
        n_lives: h[14],
        n_timelines: h[15],
    };
    let k = header.mask_k as usize;
    if header.n_parts as usize != N_PARTS || header.n_classes as usize != N_CLASSES {
        return Err("the file does not have three parts and three classes".into());
    }
    if k == 0 || k * k > 64 || header.cell_m == 0 || header.ncols == 0 {
        return Err("a header number is out of range".into());
    }
    if header.n_years == 0 || header.n_years >= (NEVER as u32) / TIME_UNITS {
        return Err("the record's years do not fit the time scale of the dots".into());
    }
    let mut sections: Vec<Reader> = Vec::with_capacity(8);
    for _ in 0..8 {
        let n = r.varint()? as usize;
        sections.push(Reader::new(r.raw(n)?));
    }
    if !r.done() {
        return Err("bytes left after the eighth section".into());
    }
    let mut it = sections.into_iter();
    let (mut s1, mut s2, mut s3, mut s4) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
    let (mut s5, mut s6, mut s7, mut s8) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap(), it.next().unwrap());

    // section 1: the timelines (number 0 is not stored)
    let mut timelines: Vec<Vec<Change>> = Vec::with_capacity(header.n_timelines as usize + 1);
    timelines.push(Vec::new());
    for _ in 0..header.n_timelines {
        let n = s1.varint()? as usize;
        if n == 0 {
            return Err("a timeline with no change".into());
        }
        let mut changes = Vec::with_capacity(n);
        let mut year = 0u64;
        for i in 0..n {
            let c = s1.varint()?;
            let step = c >> 2;
            if i > 0 && step == 0 {
                return Err("two changes of a timeline at the same year end".into());
            }
            year += step;
            let class = (c & 3) as u8;
            if class as usize >= N_CLASSES || year >= header.n_years as u64 {
                return Err("a timeline change is out of range".into());
            }
            changes.push(Change { year: year as u16, class });
        }
        timelines.push(changes);
    }

    let n_cells = header.n_cells as usize;
    let n_records = header.n_records as usize;
    let n_runs = header.n_runs as usize;
    let mask_len = (k * k).div_ceil(8);
    let all_ones: u64 = if k * k == 64 { u64::MAX } else { (1u64 << (k * k)) - 1 };

    let mut g = Grid {
        timelines,
        cell_ix: Vec::with_capacity(n_cells),
        cell_iy: Vec::with_capacity(n_cells),
        cell_mask: Vec::with_capacity(n_cells),
        rec_cell: Vec::with_capacity(n_records),
        rec_part: Vec::with_capacity(n_records),
        rec_first_run: Vec::with_capacity(n_records + 1),
        run_e: Vec::with_capacity(n_runs),
        run_d: Vec::with_capacity(n_runs),
        run_tl: Vec::with_capacity(n_runs),
        run_count: Vec::with_capacity(n_runs),
        header,
    };
    let h = &g.header;
    let mut lin = 0u64;
    let mut n_masks = 0u32;
    let mut n_lives = 0u64;
    for cell in 0..n_cells {
        let head = s2.varint()?;
        let step = head >> 4;
        if cell > 0 && step == 0 {
            return Err("two cells at the same place".into());
        }
        lin += step;
        if lin >= h.ncols as u64 * h.nrows as u64 {
            return Err("a cell lies outside the stated columns and rows".into());
        }
        g.cell_ix.push(h.ix0 + (lin % h.ncols as u64) as u32);
        g.cell_iy.push(h.iy0 + (lin / h.ncols as u64) as u32);
        let mut mask = all_ones;
        if head & 8 != 0 {
            let bytes = s3.raw(mask_len)?;
            mask = 0;
            for (i, &b) in bytes.iter().enumerate() {
                mask |= (b as u64) << (8 * i);
            }
            if mask == 0 || mask & !all_ones != 0 {
                return Err("a mask allows no sub-cell or has a bit beyond its sub-cells".into());
            }
            n_masks += 1;
        }
        g.cell_mask.push(mask);
        if head & 7 == 0 {
            return Err("a cell with no part".into());
        }
        for part in 0..N_PARTS as u8 {
            if (head >> part) & 1 == 0 {
                continue;
            }
            g.rec_cell.push(cell as u32);
            g.rec_part.push(part);
            g.rec_first_run.push(g.run_e.len() as u32);
            let runs = s4.varint()?;
            if runs == 0 {
                return Err("a record with no run".into());
            }
            let mut e = 0u64;
            for _ in 0..runs {
                let rh = s5.varint()?;
                e += rh >> 3;
                if e >= h.n_years as u64 {
                    return Err("a run enters after the last year end".into());
                }
                let d = if rh & 4 != 0 {
                    let len = s6.varint()?;
                    if len == 0 || e + len >= h.n_years as u64 {
                        return Err("a run's leaving year end is out of range".into());
                    }
                    (e + len) as u16
                } else {
                    NO_END
                };
                let tl = if rh & 2 != 0 {
                    let t = s7.varint()?;
                    if t == 0 || t > h.n_timelines as u64 {
                        return Err("a run names a timeline that is not in the file".into());
                    }
                    t as u16
                } else {
                    0
                };
                let count = if rh & 1 != 0 { s8.varint()? + 2 } else { 1 };
                n_lives += count;
                g.run_e.push(e as u16);
                g.run_d.push(d);
                g.run_tl.push(tl);
                g.run_count.push(u32::try_from(count).map_err(|_| "a run's count is too large")?);
            }
        }
    }
    g.rec_first_run.push(g.run_e.len() as u32);
    if !(s1.done() && s2.done() && s3.done() && s4.done() && s5.done() && s6.done() && s7.done() && s8.done()) {
        return Err("a section is not used up exactly".into());
    }
    if g.rec_cell.len() != n_records || g.run_e.len() != n_runs || n_lives != h.n_lives as u64 || n_masks != h.n_masks {
        return Err("the tables read do not add up to the header's numbers".into());
    }
    Ok(g)
}

// ---------------------------------------------------------------- reading the tables

impl Grid {
    /// Whether a run's lives are in the picture at the year end of index `t`.
    #[inline]
    pub fn run_lives_at(&self, run: usize, t: u16) -> bool {
        self.run_e[run] <= t && (self.run_d[run] == NO_END || t < self.run_d[run])
    }

    /// Whether a run's lives leave the picture, and at which year-end index.
    #[inline]
    pub fn run_end(&self, run: usize) -> Option<u16> {
        (self.run_d[run] != NO_END).then_some(self.run_d[run])
    }

    /// The class of a timeline at the year end of index `t`: the class of its
    /// last change at or before `t`, and 0 if there is none.
    pub fn class_at(&self, timeline: u16, t: u16) -> u8 {
        let mut class = 0;
        for ch in &self.timelines[timeline as usize] {
            if ch.year <= t {
                class = ch.class;
            } else {
                break;
            }
        }
        class
    }

    /// The living lives at every year end, by part: `[part][year index]`.
    pub fn living_by_part(&self) -> [Vec<u32>; N_PARTS] {
        let n = self.header.n_years as usize;
        let mut diff = [vec![0i64; n + 1], vec![0i64; n + 1], vec![0i64; n + 1]];
        for rec in 0..self.rec_cell.len() {
            let diff = &mut diff[self.rec_part[rec] as usize];
            let runs = self.rec_first_run[rec] as usize..self.rec_first_run[rec + 1] as usize;
            for ((&e, &d), &count) in self.run_e[runs.clone()].iter().zip(&self.run_d[runs.clone()]).zip(&self.run_count[runs]) {
                diff[e as usize] += count as i64;
                if d != NO_END {
                    diff[d as usize] -= count as i64;
                }
            }
        }
        diff.map(|d| {
            let mut acc = 0i64;
            d[..n]
                .iter()
                .map(|v| {
                    acc += v;
                    acc as u32
                })
                .collect()
        })
    }

    /// The living lives at every year end, the three parts together.
    pub fn living_total(&self) -> Vec<u32> {
        let [a, b, c] = self.living_by_part();
        a.iter().zip(&b).zip(&c).map(|((x, y), z)| x + y + z).collect()
    }
}

// ---------------------------------------------------------------- the dots

/// A small generator of random numbers (SplitMix64): the same seed gives the
/// same picture.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number below `n` (`n` at least 1).
    #[inline]
    pub fn below(&mut self, n: u32) -> u32 {
        (((self.next_u64() >> 32) * n as u64) >> 32) as u32
    }
}

/// One stretch of a life: the dot's place and class, and the time during
/// which it is drawn: `start <= T < end`, both in `TIME_UNITS` a year from
/// the start of `year0`.
#[derive(Debug, Clone, Copy)]
pub struct Stretch {
    /// Metres of EPSG:32188.
    pub x: f64,
    pub y: f64,
    pub cell: u32,
    /// The record index (a cell and a part), as the model file counts them.
    pub rec: u32,
    pub part: u8,
    pub class: u8,
    pub start: u16,
    pub end: u16,
}

/// Call `f` once for every stretch of every life, in the file's order of the
/// lives (the stretches of a life one after the other).
///
/// Place: drawn at random inside the life's cell, on the sub-cells its mask
/// allows; a life keeps its place.
///
/// Time: the end of the year Y is T = Y + 1. A life that enters at the year
/// end E appears at E + u, u drawn in (0, 1]; one that leaves at the year end
/// D disappears at D + u′; a change of class at the year end C happens at
/// C + u″. So at every whole T the picture holds exactly the lives of the
/// year end T − 1, each in its class of that year end.
///
/// The same seed always gives the same calls.
pub fn for_each_stretch(g: &Grid, seed: u64, mut f: impl FnMut(&Stretch)) {
    let mut rng = Rng::new(seed);
    let cell_m = g.header.cell_m as f64;
    let k = g.header.mask_k;
    let sub_m = cell_m / k as f64;
    let all_ones: u64 = if k * k == 64 { u64::MAX } else { (1u64 << (k * k)) - 1 };
    let unit = 1.0 / (1u64 << 24) as f64;
    let first_start = (FIRST_AUTOMOBILE_FRACTION * TIME_UNITS as f64) as u16;
    for rec in 0..g.rec_cell.len() {
        let cell = g.rec_cell[rec];
        let part = g.rec_part[rec];
        let (ix, iy) = (g.cell_ix[cell as usize] as f64, g.cell_iy[cell as usize] as f64);
        let mask = g.cell_mask[cell as usize];
        let n_allowed = mask.count_ones();
        for run in g.rec_first_run[rec] as usize..g.rec_first_run[rec + 1] as usize {
            let e = g.run_e[run];
            let d = g.run_end(run);
            let changes = &g.timelines[g.run_tl[run] as usize];
            for _ in 0..g.run_count[run] {
                // the place
                let r = rng.next_u64();
                let u = (r >> 40) as f64 * unit;
                let v = ((r >> 16) & 0xFF_FFFF) as f64 * unit;
                let (x, y) = if mask == all_ones {
                    ((ix + u) * cell_m, (iy + v) * cell_m)
                } else {
                    let mut left = rng.below(n_allowed);
                    let mut bits = mask;
                    while left > 0 {
                        bits &= bits - 1;
                        left -= 1;
                    }
                    let b = bits.trailing_zeros();
                    (ix * cell_m + ((b % k) as f64 + u) * sub_m, iy * cell_m + ((b / k) as f64 + v) * sub_m)
                };
                // the times
                let mut start = e * TIME_UNITS as u16
                    + if e == 0 { first_start } else { 1 + rng.below(TIME_UNITS) as u16 };
                let end = match d {
                    Some(d) => d * TIME_UNITS as u16 + 1 + rng.below(TIME_UNITS) as u16,
                    None => NEVER,
                };
                let mut class = 0u8;
                for ch in changes {
                    if ch.year <= e {
                        // a change at the entering year end: the class from the start
                        class = ch.class;
                        continue;
                    }
                    if d.is_some_and(|d| ch.year >= d) {
                        break; // a change at or after the leaving year end shows at no year end
                    }
                    if ch.class == class {
                        continue;
                    }
                    let at = ch.year * TIME_UNITS as u16 + 1 + rng.below(TIME_UNITS) as u16;
                    f(&Stretch { x, y, cell, rec: rec as u32, part, class, start, end: at });
                    start = at;
                    class = ch.class;
                }
                f(&Stretch { x, y, cell, rec: rec as u32, part, class, start, end });
            }
        }
    }
}

/// The display time T (in years: the end of the year Y is Y + 1) as the
/// fixed-point number the stretches are compared with.
pub fn time_units(year0: u32, t: f64) -> f64 {
    (t - year0 as f64) * TIME_UNITS as f64
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::types::Values;
    use std::path::PathBuf;

    fn data_file(name: &str) -> Vec<u8> {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {name}: {e}"))
    }

    fn load() -> (Grid, Values) {
        let raw = gunzip(&data_file("grid.bin.gz")).expect("the grid file expands");
        let grid = decode(&raw).expect("the grid file decodes completely");
        let values: Values = serde_json::from_slice(&data_file("values.json")).expect("values.json parses");
        (grid, values)
    }

    #[test]
    fn decodes_completely() {
        let (g, _) = load();
        let h = &g.header;
        println!(
            "grid: cells of {} m, masks of {} x {} sub-cells; {} cells ({} with a mask), {} records, {} runs, {} lives, {} timelines; year ends {}-{}",
            h.cell_m, h.mask_k, h.mask_k, h.n_cells, h.n_masks, h.n_records, h.n_runs, h.n_lives, h.n_timelines, h.year0,
            h.year0 + h.n_years - 1
        );
        assert_eq!((h.cell_m, h.mask_k, h.year0, h.n_years), (50, 4, 1899, 127));
        assert_eq!(g.run_count.iter().map(|&c| c as u64).sum::<u64>(), h.n_lives as u64);
        assert_eq!(g.cell_ix.len(), h.n_cells as usize);
        assert_eq!(g.rec_cell.len(), h.n_records as usize);
        assert_eq!(g.run_e.len(), h.n_runs as usize);
    }

    #[test]
    fn living_lives_equal_the_published_values() {
        let (g, v) = load();
        let by = &v.by_year;
        assert_eq!(by.years.len(), 127);
        assert_eq!(by.years[0] as u32, g.header.year0);
        let [island, laval, ring] = g.living_by_part();
        let total = g.living_total();
        let mut compared = 0;
        for i in 0..127 {
            assert_eq!(island[i] as i64, by.island.values[i], "island, {}", by.years[i]);
            assert_eq!(laval[i] as i64, by.laval.values[i], "Laval, {}", by.years[i]);
            assert_eq!(ring[i] as i64, by.ring.values[i], "ring, {}", by.years[i]);
            assert_eq!(total[i] as i64, by.all82.values[i], "the 82 together, {}", by.years[i]);
            compared += 4;
        }
        println!(
            "living lives against values.json: {compared} numbers compared (127 year ends x island, Laval, ring, the 82 together), all equal; end of 2025: island {}, Laval {}, ring {}, the 82 together {}",
            island[126], laval[126], ring[126], total[126]
        );
    }

    /// The number of constant-class stretches, counted without the code that
    /// builds them: for each run, the class at each year end it lives at.
    fn stretches_by_class_table(g: &Grid) -> u64 {
        let last = g.header.n_years as u16 - 1;
        let mut n = 0u64;
        for run in 0..g.run_e.len() {
            let e = g.run_e[run];
            let end = g.run_end(run).map(|d| d - 1).unwrap_or(last);
            let mut pieces = 1u64;
            let mut class = g.class_at(g.run_tl[run], e);
            for t in e + 1..=end {
                let c = g.class_at(g.run_tl[run], t);
                if c != class {
                    pieces += 1;
                    class = c;
                }
            }
            n += pieces * g.run_count[run] as u64;
        }
        n
    }

    #[test]
    fn stretches_times_and_places() {
        let (g, v) = load();
        let h = g.header.clone();
        let n_years = h.n_years as usize;
        let expected = stretches_by_class_table(&g);

        // every stretch: its place, and a difference table of its time
        let mut built = 0u64;
        let mut outside_cell = 0u64;
        let mut on_forbidden = 0u64;
        let mut bad_order = 0u64;
        let units = TIME_UNITS as usize;
        // alive[class][whole T index]: stretches with start <= T < end, T = year0 + index
        let mut diff = vec![vec![0i64; n_years + 2]; N_CLASSES];
        let k = h.mask_k as f64;
        let sub = h.cell_m as f64 / k;
        for_each_stretch(&g, 20261213, |s| {
            built += 1;
            let (ix, iy) = (g.cell_ix[s.cell as usize], g.cell_iy[s.cell as usize]);
            if (s.x / h.cell_m as f64).floor() as u32 != ix || (s.y / h.cell_m as f64).floor() as u32 != iy {
                outside_cell += 1;
            }
            let i = ((s.x - ix as f64 * h.cell_m as f64) / sub).floor() as u32;
            let j = ((s.y - iy as f64 * h.cell_m as f64) / sub).floor() as u32;
            if i >= h.mask_k || j >= h.mask_k || (g.cell_mask[s.cell as usize] >> (j * h.mask_k + i)) & 1 == 0 {
                on_forbidden += 1;
            }
            if s.start >= s.end {
                bad_order += 1;
            }
            // the first whole T at which the stretch is drawn, and the first at which it no longer is
            let first = (s.start as usize).div_ceil(units);
            let after = if s.end == NEVER { n_years + 1 } else { (s.end as usize).div_ceil(units) };
            diff[s.class as usize][first] += 1;
            diff[s.class as usize][after] -= 1;
        });
        println!("stretches: {built} built; {expected} counted from the class of each run at each year end it lives at");
        assert_eq!(built, expected);
        println!("places: {outside_cell} outside their cell, {on_forbidden} on a sub-cell the mask does not allow (of {built})");
        assert_eq!(outside_cell, 0);
        assert_eq!(on_forbidden, 0);
        assert_eq!(bad_order, 0, "a stretch that ends before it starts");

        // whole T from 1899 (nothing) to 2026 (the end of 2025)
        let mut alive = [0i64; N_CLASSES];
        let mut compared = 0;
        for t in 0..=n_years {
            for c in 0..N_CLASSES {
                alive[c] += diff[c][t];
            }
            let total: i64 = alive.iter().sum();
            if t == 0 {
                assert_eq!(total, 0, "a dot drawn at T = {}", h.year0);
                continue;
            }
            // T = year0 + t is the end of the year year0 + t - 1
            let year_index = t - 1;
            assert_eq!(total, v.by_year.all82.values[year_index], "T = {}", h.year0 as usize + t);
            compared += 1;
            // the classes: against the lives' classes at that year end
            let mut by_class = [0i64; N_CLASSES];
            for run in 0..g.run_e.len() {
                if g.run_lives_at(run, year_index as u16) {
                    by_class[g.class_at(g.run_tl[run], year_index as u16) as usize] += g.run_count[run] as i64;
                }
            }
            assert_eq!(alive, by_class, "classes at T = {}", h.year0 as usize + t);
        }
        println!(
            "time rule: at each of the {compared} whole T from 1900 to 2026, the stretches with start <= T < end number the value of values.json for the year end T - 1 (the 82 together), and their classes are the lives' classes at that year end; T = 1899: none; T = 2026: other {}, hybrid {}, bev {}",
            alive[0], alive[1], alive[2]
        );
    }

    #[test]
    fn the_first_automobile() {
        let (g, _) = load();
        let mut first = Vec::new();
        for_each_stretch(&g, 1, |s| {
            if (s.start as u32) < TIME_UNITS {
                first.push(*s);
            }
        });
        assert_eq!(first.len(), 1, "one life enters at the year end 1899");
        let t = g.header.year0 as f64 + first[0].start as f64 / TIME_UNITS as f64;
        println!("the first automobile is drawn from T = {t:.4}");
        assert!((t - 1899.888).abs() < 1.0 / TIME_UNITS as f64);
    }

    #[test]
    fn the_same_seed_gives_the_same_dots() {
        let (g, _) = load();
        let sum = |seed: u64| {
            let mut acc = 0u64;
            let mut n = 0u64;
            for_each_stretch(&g, seed, |s| {
                n += 1;
                acc = acc.wrapping_mul(31).wrapping_add(s.x.to_bits() ^ s.y.to_bits().rotate_left(17) ^ ((s.start as u64) << 20) ^ s.end as u64);
            });
            (n, acc)
        };
        let (a, b, c) = (sum(1), sum(1), sum(2));
        assert_eq!(a, b);
        assert_eq!(a.0, c.0);
        assert_ne!(a.1, c.1);
    }
}
