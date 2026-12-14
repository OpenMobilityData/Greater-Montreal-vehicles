//! The density view's surface: vehicles per km² on a grid of 250 m cells,
//! smoothed by a Gaussian of sigma 500 m.
//!
//! This file has no web dependency, so that `cargo test` runs it natively.
//!
//! The rules are fixed (they are those of the stills test,
//! `prep/density_stills_test.py`, « equal steps, sigma 500 m »):
//! - the living dots of the grid file at a year end are summed into cells of
//!   250 m, aligned on multiples of 250 m of EPSG:32188, over the frame of the
//!   82 municipalities (378 columns × 337 rows);
//! - a cell's count divided by its area (0.0625 km²) is vehicles per km²;
//! - the grid is smoothed by a separable Gaussian of sigma 500 m, truncated at
//!   3 sigma (13 weights adding to 1), on a grid with a border of 6 empty
//!   cells a side: the sum is preserved;
//! - the terraces stand at 250 and then at every 1,000 vehicles per km².
//!
//! What is kept: for each 250 m cell that ever holds a dot, the number of
//! living dots at each year end (`DensityCells`, built once from the decoded
//! grid). A surface for any time is then a matter of a millisecond or two
//! (`Surface::set_time`): between two year ends the counts are read on a
//! straight line, as the header's number is during play.
//!
//! A cell's value is never shown to the reader: the surface is only drawn.

use super::grid::Grid;

/// The side of a cell of the density grid, in metres.
pub const CELL_M: i32 = 250;
/// The area of a cell, in km².
pub const CELL_KM2: f64 = 0.0625;
/// The Gaussian's sigma, in metres.
pub const SIGMA_M: f64 = 500.0;
/// The frame of the 82 municipalities: the territory's bounds, outward to
/// multiples of 250 m (EPSG:32188), and its size in cells.
pub const FRAME_X0: i32 = 244_750;
pub const FRAME_Y0: i32 = 5_009_750;
pub const NCOLS: usize = 378;
pub const NROWS: usize = 337;
/// The border of empty cells a side: the reach of the truncated Gaussian.
pub const PAD: usize = 6;
/// The padded grid: what is smoothed, and what the graphics card receives.
pub const PCOLS: usize = NCOLS + 2 * PAD;
pub const PROWS: usize = NROWS + 2 * PAD;
/// The west and south edges of the padded grid, in metres of EPSG:32188.
pub const PADDED_X0: i32 = FRAME_X0 - PAD as i32 * CELL_M;
pub const PADDED_Y0: i32 = FRAME_Y0 - PAD as i32 * CELL_M;

/// The lowest terrace, and the step of the others, in vehicles per km².
pub const BASE_LEVEL: f64 = 250.0;
pub const LEVEL_STEP: f64 = 1000.0;

/// A coarse grid of blocks of this many cells a side: the largest value in
/// and around each block, which lets the drawing skip empty space.
pub const BLOCK_CELLS: usize = 4;
/// A block's value is the largest of the cells of the block and of this many
/// cells around it.
pub const BLOCK_REACH_CELLS: usize = 3;
pub const BCOLS: usize = PCOLS.div_ceil(BLOCK_CELLS);
pub const BROWS: usize = PROWS.div_ceil(BLOCK_CELLS);

/// The level of index `k`: 250, 1,000, 2,000, 3,000, …
pub fn level_value(k: usize) -> f64 {
    if k == 0 {
        BASE_LEVEL
    } else {
        k as f64 * LEVEL_STEP
    }
}

/// The index of the highest level a density reaches; `None` under the lowest.
pub fn level_index(density: f64) -> Option<usize> {
    if density < BASE_LEVEL {
        None
    } else if density < LEVEL_STEP {
        Some(0)
    } else {
        Some((density / LEVEL_STEP).floor() as usize)
    }
}

/// The Gaussian's weights on the 250 m grid, truncated at 3 sigma, adding to 1.
pub fn kernel() -> Vec<f64> {
    let sc = SIGMA_M / CELL_M as f64;
    let r = (3.0 * sc).ceil() as i32;
    let k: Vec<f64> = (-r..=r).map(|d| (-0.5 * (d as f64 / sc).powi(2)).exp()).collect();
    let sum: f64 = k.iter().sum();
    k.into_iter().map(|w| w / sum).collect()
}

/// The living dots of each 250 m cell at each year end.
pub struct DensityCells {
    pub year0: i32,
    pub n_years: usize,
    /// The place of each cell that ever holds a dot, in the padded grid
    /// (row × `PCOLS` + column; rows from the south).
    pub place: Vec<u32>,
    /// `counts[cell × n_years + year index]`.
    pub counts: Vec<u16>,
}

impl DensityCells {
    /// Sum the lives of the decoded grid into the 250 m cells, year end by
    /// year end. The dots themselves are not built.
    pub fn build(grid: &Grid) -> Result<DensityCells, String> {
        let h = &grid.header;
        let k = CELL_M as u32 / h.cell_m.max(1);
        if h.cell_m * k != CELL_M as u32 {
            return Err(format!("the grid's cells of {} m do not divide 250 m", h.cell_m));
        }
        let n_years = h.n_years as usize;
        let (jx0, jy0) = (FRAME_X0 / CELL_M, FRAME_Y0 / CELL_M);
        // each 250 m cell of the frame: its number among the cells that hold dots
        let mut slot_of = vec![u32::MAX; NCOLS * NROWS];
        let mut place: Vec<u32> = Vec::new();
        let mut cell_slot = Vec::with_capacity(grid.cell_ix.len());
        for (&ix, &iy) in grid.cell_ix.iter().zip(&grid.cell_iy) {
            let (jx, jy) = ((ix / k) as i64 - jx0 as i64, (iy / k) as i64 - jy0 as i64);
            if jx < 0 || jy < 0 || jx >= NCOLS as i64 || jy >= NROWS as i64 {
                return Err("a cell of the grid lies outside the frame of the density grid".into());
            }
            let lin = jy as usize * NCOLS + jx as usize;
            if slot_of[lin] == u32::MAX {
                slot_of[lin] = place.len() as u32;
                place.push(((jy as usize + PAD) * PCOLS + jx as usize + PAD) as u32);
            }
            cell_slot.push(slot_of[lin]);
        }
        drop(slot_of);
        // the lives that enter and leave at each year end, cell by cell
        let stride = n_years + 1;
        let mut diff = vec![0i32; place.len() * stride];
        for rec in 0..grid.rec_cell.len() {
            let base = cell_slot[grid.rec_cell[rec] as usize] as usize * stride;
            let d = &mut diff[base..base + stride];
            for run in grid.rec_first_run[rec] as usize..grid.rec_first_run[rec + 1] as usize {
                let count = grid.run_count[run] as i32;
                d[grid.run_e[run] as usize] += count;
                if let Some(end) = grid.run_end(run) {
                    d[end as usize] -= count;
                }
            }
        }
        let mut counts = vec![0u16; place.len() * n_years];
        for cell in 0..place.len() {
            let mut living = 0i32;
            for y in 0..n_years {
                living += diff[cell * stride + y];
                counts[cell * n_years + y] = u16::try_from(living).map_err(|_| "a 250 m cell holds more dots than this table can keep")?;
            }
        }
        Ok(DensityCells { year0: h.year0 as i32, n_years, place, counts })
    }

    /// The positions on the year ends of the display time `t` (the end of
    /// the year Y is Y + 1): the two year-end indices to read and the weight
    /// of the second; before the first year end, the first with a weight
    /// that grows from 0.
    fn position(&self, t: f64) -> (usize, usize, f64, f64) {
        let last = self.n_years - 1;
        let pos = t - (self.year0 as f64 + 1.0);
        if pos <= 0.0 {
            // from nothing at the start of the first year to its year end
            return (0, 0, (pos + 1.0).clamp(0.0, 1.0), 0.0);
        }
        let i = (pos.floor() as usize).min(last);
        let j = (i + 1).min(last);
        let w = if j == i { 0.0 } else { pos - i as f64 };
        (i, j, 1.0 - w, w)
    }

    /// The vehicles of all the cells at the display time `t`.
    pub fn total_at(&self, t: f64) -> f64 {
        let (i, j, wi, wj) = self.position(t);
        let n = self.n_years;
        (0..self.place.len()).map(|c| self.counts[c * n + i] as f64 * wi + self.counts[c * n + j] as f64 * wj).sum()
    }
}

/// The surface of one moment, and the buffers it is made in.
pub struct Surface {
    kernel: Vec<f64>,
    /// Vehicles per km² by cell of the padded grid, before smoothing.
    raw: Vec<f64>,
    /// After the pass along the rows.
    rows: Vec<f64>,
    /// The columns of each row that the pass along the rows wrote (first, end).
    spans: Vec<(u32, u32)>,
    /// The smoothed surface, vehicles per km² (padded grid, rows from the south).
    pub smooth: Vec<f64>,
    /// The same as 32-bit numbers, for the graphics card.
    pub texels: Vec<f32>,
    /// The largest smoothed value in and around each block of cells.
    pub blocks: Vec<f32>,
    block_tmp: Vec<f32>,
    /// The largest smoothed value.
    pub max: f64,
}

impl Default for Surface {
    fn default() -> Self {
        Self::new()
    }
}

impl Surface {
    pub fn new() -> Self {
        let n = PCOLS * PROWS;
        Surface {
            kernel: kernel(),
            raw: vec![0.0; n],
            rows: vec![0.0; n],
            spans: vec![(0, 0); PROWS],
            smooth: vec![0.0; n],
            texels: vec![0.0; n],
            blocks: vec![0.0; BCOLS * BROWS],
            block_tmp: vec![0.0; BCOLS * PROWS],
            max: 0.0,
        }
    }

    /// The sum of the surface before smoothing, in vehicles.
    pub fn raw_vehicles(&self) -> f64 {
        self.raw.iter().sum::<f64>() * CELL_KM2
    }

    /// The sum of the smoothed surface, in vehicles.
    pub fn smooth_vehicles(&self) -> f64 {
        self.smooth.iter().sum::<f64>() * CELL_KM2
    }

    /// The unsmoothed grid of the display time `t`: each cell's vehicles
    /// over its area.
    pub fn sum(&mut self, cells: &DensityCells, t: f64) {
        self.raw.fill(0.0);
        let (i, j, wi, wj) = cells.position(t);
        let n = cells.n_years;
        let per_km2 = 1.0 / CELL_KM2;
        if wj == 0.0 {
            for (c, &place) in cells.place.iter().enumerate() {
                self.raw[place as usize] = cells.counts[c * n + i] as f64 * wi * per_km2;
            }
        } else {
            for (c, &place) in cells.place.iter().enumerate() {
                self.raw[place as usize] = (cells.counts[c * n + i] as f64 * wi + cells.counts[c * n + j] as f64 * wj) * per_km2;
            }
        }
    }

    /// Smooth the unsmoothed grid (the Gaussian along the rows, then along
    /// the columns; nothing beyond the grid's edges), and find its largest
    /// value and the largest value around each block.
    pub fn smooth(&mut self) {
        let r = self.kernel.len() / 2;
        // along the rows: each cell that holds something spreads over its neighbours
        self.rows.fill(0.0);
        for row in 0..PROWS {
            let src = &self.raw[row * PCOLS..(row + 1) * PCOLS];
            let dst = &mut self.rows[row * PCOLS..(row + 1) * PCOLS];
            let (mut first, mut end) = (u32::MAX, 0u32);
            for (c, &v) in src.iter().enumerate() {
                if v == 0.0 {
                    continue;
                }
                // the border of empty cells is as wide as the kernel's reach
                debug_assert!(c >= r && c + r < PCOLS);
                for (d, &w) in dst[c - r..=c + r].iter_mut().zip(&self.kernel) {
                    *d += v * w;
                }
                first = first.min((c - r) as u32);
                end = end.max((c + r + 1) as u32);
            }
            self.spans[row] = if first == u32::MAX { (0, 0) } else { (first, end) };
        }
        // along the columns: each row adds itself, weighted, to its neighbours
        self.smooth.fill(0.0);
        for row in 0..PROWS {
            let (first, end) = (self.spans[row].0 as usize, self.spans[row].1 as usize);
            if first == end {
                continue;
            }
            debug_assert!(row >= r && row + r < PROWS);
            let src = &self.rows[row * PCOLS + first..row * PCOLS + end];
            for (k, &w) in self.kernel.iter().enumerate() {
                let to = row + k - r;
                let dst = &mut self.smooth[to * PCOLS + first..to * PCOLS + end];
                for (d, &v) in dst.iter_mut().zip(src) {
                    *d += v * w;
                }
            }
        }
        let mut max = 0.0f64;
        for (t, &v) in self.texels.iter_mut().zip(&self.smooth) {
            *t = v as f32;
            max = max.max(v);
        }
        self.max = max;
        // the largest value in and around each block: along the rows, then along the columns
        let reach = BLOCK_REACH_CELLS;
        for row in 0..PROWS {
            let src = &self.texels[row * PCOLS..(row + 1) * PCOLS];
            for b in 0..BCOLS {
                let lo = (b * BLOCK_CELLS).saturating_sub(reach);
                let hi = ((b + 1) * BLOCK_CELLS + reach).min(PCOLS);
                self.block_tmp[row * BCOLS + b] = src[lo..hi].iter().fold(0.0f32, |m, &v| m.max(v));
            }
        }
        for br in 0..BROWS {
            let lo = (br * BLOCK_CELLS).saturating_sub(reach);
            let hi = ((br + 1) * BLOCK_CELLS + reach).min(PROWS);
            let out = &mut self.blocks[br * BCOLS..(br + 1) * BCOLS];
            out.fill(0.0);
            for row in lo..hi {
                for (o, &v) in out.iter_mut().zip(&self.block_tmp[row * BCOLS..(row + 1) * BCOLS]) {
                    *o = o.max(v);
                }
            }
        }
    }

    /// The surface of the display time `t`.
    pub fn set_time(&mut self, cells: &DensityCells, t: f64) {
        self.sum(cells, t);
        self.smooth();
    }

    /// The smoothed surface at a point (metres of EPSG:32188), read between
    /// the centres of the cells as the graphics card reads its texture.
    pub fn at(&self, x: f64, y: f64) -> f64 {
        let fx = (x - PADDED_X0 as f64) / CELL_M as f64 - 0.5;
        let fy = (y - PADDED_Y0 as f64) / CELL_M as f64 - 0.5;
        let (i0, j0) = (fx.floor().clamp(0.0, (PCOLS - 2) as f64), fy.floor().clamp(0.0, (PROWS - 2) as f64));
        let (tx, ty) = ((fx - i0).clamp(0.0, 1.0), (fy - j0).clamp(0.0, 1.0));
        let (i0, j0) = (i0 as usize, j0 as usize);
        let s = |i: usize, j: usize| self.smooth[j * PCOLS + i];
        let a = s(i0, j0) * (1.0 - tx) + s(i0 + 1, j0) * tx;
        let b = s(i0, j0 + 1) * (1.0 - tx) + s(i0 + 1, j0 + 1) * tx;
        a * (1.0 - ty) + b * ty
    }
}

/// The highest value each cell of the padded grid reaches at any year end:
/// what the first view of the density view must hold (« the top of the
/// highest terrace of any year »). Between two year ends a cell's value lies
/// between its values at the two ends, and the graphics card reads between
/// the centres of the cells: no terrace drawn at any moment stands higher
/// than the level this gives for the cells around it.
pub struct Envelope {
    /// Vehicles per km², by cell of the padded grid.
    pub max: Vec<f32>,
    /// The number of year ends added.
    pub years: usize,
}

impl Default for Envelope {
    fn default() -> Self {
        Self::new()
    }
}

impl Envelope {
    pub fn new() -> Self {
        Envelope { max: vec![0.0; PCOLS * PROWS], years: 0 }
    }

    /// Add the surface of one year end.
    pub fn add(&mut self, surface: &Surface) {
        for (m, &v) in self.max.iter_mut().zip(&surface.texels) {
            if v > *m {
                *m = v;
            }
        }
        self.years += 1;
    }

    /// Add the year ends of index `from` to `to` (not included) of the cells.
    pub fn add_years(&mut self, cells: &DensityCells, surface: &mut Surface, from: usize, to: usize) {
        for i in from..to.min(cells.n_years) {
            surface.set_time(cells, (cells.year0 + i as i32) as f64 + 1.0);
            self.add(surface);
        }
    }

    /// The highest level reached anywhere in any year, in vehicles per km².
    pub fn top_level(&self) -> Option<f64> {
        level_index(self.max.iter().fold(0.0f32, |m, &v| m.max(v)) as f64).map(level_value)
    }

    /// The cells that reach a level in some year: the centre of the cell
    /// (metres of EPSG:32188) and the highest level reached there or in one
    /// of the eight cells around it (the graphics card reads between the
    /// centres of the cells), in vehicles per km².
    pub fn tops(&self) -> Vec<(f64, f64, f64)> {
        let mut out = Vec::new();
        for row in 0..PROWS {
            for col in 0..PCOLS {
                let mut m = 0.0f32;
                for r in row.saturating_sub(1)..(row + 2).min(PROWS) {
                    for c in col.saturating_sub(1)..(col + 2).min(PCOLS) {
                        m = m.max(self.max[r * PCOLS + c]);
                    }
                }
                if let Some(k) = level_index(m as f64) {
                    out.push((PADDED_X0 as f64 + (col as f64 + 0.5) * CELL_M as f64, PADDED_Y0 as f64 + (row as f64 + 0.5) * CELL_M as f64, level_value(k)));
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::grid::{decode, gunzip};
    use crate::data::types::{decode_points, Outlines, Values};
    use std::path::PathBuf;

    fn data_file(name: &str) -> Vec<u8> {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {name}: {e}"))
    }

    fn load() -> (Grid, Values, Outlines) {
        let raw = gunzip(&data_file("grid.bin.gz")).expect("the grid file expands");
        (
            decode(&raw).expect("the grid file decodes"),
            serde_json::from_slice(&data_file("values.json")).expect("values.json parses"),
            serde_json::from_slice(&data_file("outlines.json")).expect("outlines.json parses"),
        )
    }

    /// Even-odd test of a point against the rings of polygons.
    fn inside(polygons: &[Vec<Vec<i32>>], x: f64, y: f64) -> bool {
        let mut odd = false;
        for polygon in polygons {
            for ring in polygon {
                let pts = decode_points(ring);
                for i in 0..pts.len() {
                    let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                    if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
                        odd = !odd;
                    }
                }
            }
        }
        odd
    }

    #[test]
    fn the_levels() {
        let first: Vec<f64> = (0..6).map(level_value).collect();
        assert_eq!(first, [250.0, 1000.0, 2000.0, 3000.0, 4000.0, 5000.0]);
        assert_eq!(level_index(0.0), None);
        assert_eq!(level_index(249.999), None);
        assert_eq!(level_index(250.0), Some(0));
        assert_eq!(level_index(999.9), Some(0));
        assert_eq!(level_index(1000.0), Some(1));
        assert_eq!(level_index(11_399.0), Some(11));
        for k in 0..25 {
            assert_eq!(level_index(level_value(k)), Some(k));
            assert_eq!(level_index(level_value(k) - 1e-9), k.checked_sub(1));
        }
        println!("the levels: {} …, in vehicles per km2", (0..5).map(|k| level_value(k).to_string()).collect::<Vec<_>>().join(", "));
    }

    #[test]
    fn the_kernel() {
        let k = kernel();
        assert_eq!(k.len(), 2 * PAD + 1, "the border of the grid is the kernel's reach");
        assert!((k.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        // the weights the stills test printed
        let printed = [0.00222, 0.00877, 0.02702, 0.06483, 0.12111, 0.17621, 0.19968, 0.17621, 0.12111, 0.06483, 0.02702, 0.00877, 0.00222];
        for (w, p) in k.iter().zip(printed) {
            assert!((w - p).abs() < 5.1e-6, "{w} against {p}");
        }
        println!("kernel, sigma 500 m on cells of 250 m: {} weights: {}", k.len(), k.iter().map(|w| format!("{w:.5}")).collect::<Vec<_>>().join(" "));
    }

    #[test]
    fn the_frame_is_the_bounds_of_the_82() {
        let (_, _, outlines) = load();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for polygon in &outlines.territory {
            for ring in polygon {
                for (x, y) in decode_points(ring) {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
            }
        }
        let c = CELL_M as f64;
        let frame = ((x0 / c).floor() * c, (y0 / c).floor() * c, (x1 / c).ceil() * c, (y1 / c).ceil() * c);
        println!(
            "the territory's bounds in outlines.json: x {x0:.0} to {x1:.0}, y {y0:.0} to {y1:.0}; outward to multiples of 250 m: x {:.0} to {:.0}, y {:.0} to {:.0}: {} columns x {} rows",
            frame.0,
            frame.2,
            frame.1,
            frame.3,
            (frame.2 - frame.0) / c,
            (frame.3 - frame.1) / c
        );
        assert_eq!(frame.0, FRAME_X0 as f64);
        assert_eq!(frame.1, FRAME_Y0 as f64);
        assert_eq!((frame.2 - frame.0) / c, NCOLS as f64);
        assert_eq!((frame.3 - frame.1) / c, NROWS as f64);
        assert_eq!((PCOLS, PROWS), (390, 349));
    }

    #[test]
    fn the_density_grid_holds_the_published_values() {
        let (grid, values, outlines) = load();
        let t0 = std::time::Instant::now();
        let cells = DensityCells::build(&grid).expect("the cells are built");
        let build_ms = t0.elapsed().as_secs_f64() * 1e3;
        println!(
            "density cells: {} cells of 250 m ever hold a dot (of {} in the frame); {} year ends; {:.1} MB; built in {build_ms:.1} ms (native); the most dots in a cell at a year end: {}",
            cells.place.len(),
            NCOLS * NROWS,
            cells.n_years,
            (cells.counts.len() * 2) as f64 / 1e6,
            cells.counts.iter().max().unwrap()
        );
        let mut surface = Surface::new();
        // every year end: the sum of the cells is the value of values.json
        for (i, &year) in values.by_year.years.iter().enumerate() {
            surface.sum(&cells, year as f64 + 1.0);
            let got = surface.raw_vehicles();
            assert_eq!(got, values.by_year.all82.values[i] as f64, "the cells' sum at the end of {year}");
        }
        println!("at each of the {} year ends the cells of 250 m sum to the value of values.json (the 82 together)", values.by_year.years.len());
        // the three year ends of the stills test, before and after smoothing
        for (year, want) in [(1958, 441_461.0), (1990, 1_562_460.0), (2025, 2_577_078.0)] {
            assert_eq!(values.total(year), Some(want as i64));
            surface.set_time(&cells, year as f64 + 1.0);
            let (before, after) = (surface.raw_vehicles(), surface.smooth_vehicles());
            println!(
                "end of {year}: values.json {want:.0}; the grid before smoothing {before:.3}; after smoothing {after:.6} (difference {:+.2e}); the largest smoothed value {:.1} per km2 (level {})",
                after - want,
                surface.max,
                level_value(level_index(surface.max).unwrap())
            );
            assert_eq!(before, want);
            assert!((after - want).abs() < 1e-3, "the smoothing does not keep the sum at the end of {year}: {after}");
        }
        // the largest smoothed value of the end of 2025: the stills test found 11,399 per km2, on the land
        let (mut best, mut at) = (0.0f64, 0usize);
        for (i, &v) in surface.smooth.iter().enumerate() {
            if v > best {
                (best, at) = (v, i);
            }
        }
        let (col, row) = (at % PCOLS, at / PCOLS);
        let (x, y) = (PADDED_X0 as f64 + (col as f64 + 0.5) * CELL_M as f64, PADDED_Y0 as f64 + (row as f64 + 0.5) * CELL_M as f64);
        let on_land = inside(&outlines.territory, x, y) && !inside(&outlines.water, x, y);
        println!("end of 2025: the largest smoothed value is {best:.1} per km2, in the cell centred on x {x:.0}, y {y:.0}; on the land of the 82: {on_land}; the stills test: 11,399");
        assert!(on_land);
        assert!((best - 11_399.0).abs() / 11_399.0 < 0.02);
        assert_eq!(surface.max, best);
        assert!((surface.at(x, y) - best).abs() < 1e-9);
        // the blocks: each holds at least every cell of the block and of its surroundings
        for br in 0..BROWS {
            for bc in 0..BCOLS {
                let b = surface.blocks[br * BCOLS + bc];
                for row in (br * BLOCK_CELLS).saturating_sub(BLOCK_REACH_CELLS)..((br + 1) * BLOCK_CELLS + BLOCK_REACH_CELLS).min(PROWS) {
                    for col in (bc * BLOCK_CELLS).saturating_sub(BLOCK_REACH_CELLS)..((bc + 1) * BLOCK_CELLS + BLOCK_REACH_CELLS).min(PCOLS) {
                        assert!(surface.texels[row * PCOLS + col] <= b);
                    }
                }
            }
        }
        // between two year ends: a straight line; before the first: from nothing
        let mid = cells.total_at(1990.5);
        let (a, b) = (values.total(1989).unwrap() as f64, values.total(1990).unwrap() as f64);
        assert!((mid - (a + b) / 2.0).abs() < 1e-6);
        assert_eq!(cells.total_at(1899.0), 0.0);
        assert_eq!(cells.total_at(2026.0), 2_577_078.0);
        assert_eq!(cells.total_at(2300.0), 2_577_078.0);
        // the times of the two steps (native; the browser's are in the measuring overlay)
        let n = 200;
        let t0 = std::time::Instant::now();
        for i in 0..n {
            surface.sum(&cells, 2026.0 - (i % 2) as f64 * 0.5);
        }
        let sum_ms = t0.elapsed().as_secs_f64() * 1e3 / n as f64;
        let t0 = std::time::Instant::now();
        for _ in 0..n {
            surface.smooth();
        }
        let smooth_ms = t0.elapsed().as_secs_f64() * 1e3 / n as f64;
        println!("times (native, the mean of {n}): the year's grid from the cells {sum_ms:.3} ms; smoothing, largest value and blocks {smooth_ms:.3} ms");
    }
}
