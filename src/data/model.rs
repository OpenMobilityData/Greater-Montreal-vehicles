//! The model after 2025: decoding `model_2026_2066.bin.gz`.
//!
//! No web dependency here, so that `cargo test` runs it natively. The format
//! is described in `prep/FORMAT_GRID.md`, part 2 (version 1).
//!
//! The file says, for each **record** of the grid file (a cell and a part)
//! and each fuel class at the last year end of the grid (the **base** year,
//! 2025), how many of the record's dots leave the model's picture at each
//! year end `X`, from the base year to the last leaving year (2066). A dot
//! paired with `X` is in the model's picture at the year ends base … `X − 1`;
//! `X` = base means that it is not in the model's picture at all.
//!
//! The file does not say which dot leaves when. `RecordExits` hands the
//! leaving years of a record out in the file's order, class by class; the
//! caller takes the record's dots living at the base year in the grid file's
//! order of the lives (see `map/dots.rs`, `leaving_times`).

use super::grid::{Reader, N_CLASSES, N_PARTS};

#[derive(Debug, Clone, Default)]
pub struct Header {
    pub cell_m: u32,
    /// The last year end of the grid file.
    pub year_base: u32,
    /// The number of leaving year ends: base … base + n − 1.
    pub n_exit_years: u32,
    pub n_parts: u32,
    pub n_classes: u32,
    /// The CRC-32 of the uncompressed bytes of the grid file the model was
    /// built for.
    pub grid_crc32: u32,
    pub n_records: u32,
    pub n_groups: u32,
    pub n_runs: u32,
    pub n_dots: u32,
}

/// The decoded tables of the file.
#[derive(Debug, Default)]
pub struct Model {
    pub header: Header,
    /// The groups of record `r` are `rec_first_group[r] .. rec_first_group[r + 1]`,
    /// in the order of their classes.
    pub rec_first_group: Vec<u32>,
    pub group_class: Vec<u8>,
    /// The runs of group `g` are `group_first_run[g] .. group_first_run[g + 1]`,
    /// in increasing order of leaving year.
    pub group_first_run: Vec<u32>,
    /// The leaving year end of a run, less the base year.
    pub run_x: Vec<u8>,
    pub run_count: Vec<u32>,
}

/// Decode the uncompressed bytes of a model file, following the « Reading
/// order » of the format's description. Every section must be used up exactly
/// and the totals must equal the header's.
pub fn decode(raw: &[u8]) -> Result<Model, String> {
    let mut r = Reader::new(raw);
    if r.raw(4)? != b"GMVM" {
        return Err("not a model file (magic)".into());
    }
    let version = r.raw(1)?[0];
    if version != 1 {
        return Err(format!("model format version {version}: this reader knows version 1"));
    }
    let mut h = [0u32; 10];
    for slot in h.iter_mut() {
        *slot = u32::try_from(r.varint()?).map_err(|_| "a header number is too large")?;
    }
    let header = Header {
        cell_m: h[0],
        year_base: h[1],
        n_exit_years: h[2],
        n_parts: h[3],
        n_classes: h[4],
        grid_crc32: h[5],
        n_records: h[6],
        n_groups: h[7],
        n_runs: h[8],
        n_dots: h[9],
    };
    if header.n_parts as usize != N_PARTS || header.n_classes as usize != N_CLASSES {
        return Err("the model file does not have three parts and three classes".into());
    }
    if header.n_exit_years == 0 || header.n_exit_years > 255 {
        return Err("the model's leaving years are out of range".into());
    }
    let mut sections: Vec<Reader> = Vec::with_capacity(4);
    for _ in 0..4 {
        let n = r.varint()? as usize;
        sections.push(Reader::new(r.raw(n)?));
    }
    if !r.done() {
        return Err("bytes left after the fourth section".into());
    }
    let mut it = sections.into_iter();
    let (mut s1, mut s2, mut s3, mut s4) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap(), it.next().unwrap());

    let (n_records, n_groups, n_runs) = (header.n_records as usize, header.n_groups as usize, header.n_runs as usize);
    let mut m = Model {
        rec_first_group: Vec::with_capacity(n_records + 1),
        group_class: Vec::with_capacity(n_groups),
        group_first_run: Vec::with_capacity(n_groups + 1),
        run_x: Vec::with_capacity(n_runs),
        run_count: Vec::with_capacity(n_runs),
        header,
    };
    let n_exit = m.header.n_exit_years as u64;
    let mut n_dots = 0u64;
    for _ in 0..n_records {
        let bits = s1.varint()?;
        if bits >> N_CLASSES != 0 {
            return Err("a record names a class that is not in the file".into());
        }
        m.rec_first_group.push(m.group_class.len() as u32);
        for class in 0..N_CLASSES as u8 {
            if (bits >> class) & 1 == 0 {
                continue;
            }
            m.group_class.push(class);
            m.group_first_run.push(m.run_x.len() as u32);
            let runs = s2.varint()?;
            if runs == 0 {
                return Err("a group with no run".into());
            }
            let mut x = 0u64;
            for i in 0..runs {
                let head = s3.varint()?;
                let step = head >> 1;
                if i > 0 && step == 0 {
                    return Err("two runs of a group at the same leaving year".into());
                }
                x += step;
                if x >= n_exit {
                    return Err("a run leaves after the last leaving year".into());
                }
                let count = if head & 1 != 0 { s4.varint()? + 2 } else { 1 };
                n_dots += count;
                m.run_x.push(x as u8);
                m.run_count.push(u32::try_from(count).map_err(|_| "a run's count is too large")?);
            }
        }
    }
    m.rec_first_group.push(m.group_class.len() as u32);
    m.group_first_run.push(m.run_x.len() as u32);
    if !(s1.done() && s2.done() && s3.done() && s4.done()) {
        return Err("a section of the model file is not used up exactly".into());
    }
    if m.group_class.len() != n_groups || m.run_x.len() != n_runs || n_dots != m.header.n_dots as u64 {
        return Err("the model's tables do not add up to the header's numbers".into());
    }
    Ok(m)
}

impl Model {
    /// Whether the model was built for the grid file whose uncompressed bytes
    /// are given: the file carries the CRC-32 of those bytes.
    pub fn names_grid(&self, grid_raw: &[u8]) -> bool {
        super::grid::crc32(grid_raw) == self.header.grid_crc32
    }

    /// The dots leaving the model's picture at each leaving year end, by
    /// class: `[year index][class]`.
    pub fn leaving_by_year(&self) -> Vec<[u64; N_CLASSES]> {
        let mut out = vec![[0u64; N_CLASSES]; self.header.n_exit_years as usize];
        for g in 0..self.group_class.len() {
            let class = self.group_class[g] as usize;
            for run in self.group_first_run[g] as usize..self.group_first_run[g + 1] as usize {
                out[self.run_x[run] as usize][class] += self.run_count[run] as u64;
            }
        }
        out
    }

    /// The dots in the model's picture at each year end from the base year
    /// on (those whose leaving year end is later), by class.
    pub fn remaining_by_year(&self) -> Vec<[u64; N_CLASSES]> {
        let leaving = self.leaving_by_year();
        let mut left = [0u64; N_CLASSES];
        for year in &leaving {
            for c in 0..N_CLASSES {
                left[c] += year[c];
            }
        }
        leaving
            .iter()
            .map(|year| {
                for c in 0..N_CLASSES {
                    left[c] -= year[c];
                }
                left
            })
            .collect()
    }

    /// The leaving years of a record, to hand out to its dots.
    pub fn record(&self, rec: usize) -> RecordExits<'_> {
        let mut e = RecordExits { model: self, run: [0; N_CLASSES], end: [0; N_CLASSES], left: [0; N_CLASSES] };
        for g in self.rec_first_group[rec] as usize..self.rec_first_group[rec + 1] as usize {
            let c = self.group_class[g] as usize;
            e.run[c] = self.group_first_run[g];
            e.end[c] = self.group_first_run[g + 1];
            e.left[c] = self.run_count[e.run[c] as usize];
        }
        e
    }
}

/// The leaving years of one record, class by class, in the model file's
/// order (increasing year): each call of `next` gives the year of the next
/// dot of that class.
pub struct RecordExits<'a> {
    model: &'a Model,
    run: [u32; N_CLASSES],
    end: [u32; N_CLASSES],
    left: [u32; N_CLASSES],
}

impl RecordExits<'_> {
    /// The leaving year end (less the base year) of the record's next dot of
    /// this class; `None` when the file has no more for it.
    #[inline]
    pub fn next(&mut self, class: u8) -> Option<u8> {
        let c = class as usize;
        if self.run[c] >= self.end[c] {
            return None;
        }
        let x = self.model.run_x[self.run[c] as usize];
        self.left[c] -= 1;
        if self.left[c] == 0 {
            self.run[c] += 1;
            if self.run[c] < self.end[c] {
                self.left[c] = self.model.run_count[self.run[c] as usize];
            }
        }
        Some(x)
    }

    /// Whether every leaving year of the record has been handed out.
    pub fn exhausted(&self) -> bool {
        (0..N_CLASSES).all(|c| self.run[c] >= self.end[c])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::grid;
    use crate::data::types::Values;
    use std::path::PathBuf;

    fn data_file(name: &str) -> Vec<u8> {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {name}: {e}"))
    }

    #[test]
    fn the_model_file_decodes_and_equals_the_published_series() {
        let grid_raw = grid::gunzip(&data_file("grid.bin.gz")).expect("the grid file expands");
        let raw = grid::gunzip(&data_file("model_2026_2066.bin.gz")).expect("the model file expands");
        let m = decode(&raw).expect("the model file decodes completely");
        let h = &m.header;
        println!(
            "model: {} bytes expanded; base year {}, {} leaving year ends ({}-{}); {} records, {} groups, {} runs, {} dots; names the grid file by CRC-32 {:08x}",
            raw.len(),
            h.year_base,
            h.n_exit_years,
            h.year_base,
            h.year_base + h.n_exit_years - 1,
            h.n_records,
            h.n_groups,
            h.n_runs,
            h.n_dots,
            h.grid_crc32
        );
        assert!(m.names_grid(&grid_raw), "the model file names another grid file");
        // one byte of the grid changed: no longer the grid the model names
        let mut other = grid_raw.clone();
        *other.last_mut().unwrap() ^= 1;
        assert!(!m.names_grid(&other));
        let g = grid::decode(&grid_raw).unwrap();
        assert_eq!(h.n_records, g.header.n_records);
        assert_eq!(h.year_base, g.header.year0 + g.header.n_years - 1);

        let v: Values = serde_json::from_slice(&data_file("values.json")).unwrap();
        let d = &v.model_after_2025.dots_in_the_picture;
        assert_eq!(d.years.len(), h.n_exit_years as usize);
        assert_eq!(d.years[0] as u32, h.year_base);
        let remaining = m.remaining_by_year();
        let leaving = m.leaving_by_year();
        for (i, left) in remaining.iter().enumerate() {
            assert_eq!([left[0] as i64, left[1] as i64, left[2] as i64], [d.remaining_other[i], d.remaining_hybrid[i], d.remaining_bev[i]], "end of {}", d.years[i]);
            assert_eq!(left.iter().sum::<u64>() as i64, d.remaining[i]);
        }
        assert_eq!(leaving[0].iter().sum::<u64>() as i64, d.leaving_age40_at_start[0]);
        assert_eq!(h.n_dots as i64, v.total(v.last_year()).unwrap());
        println!(
            "the model's dots in the picture at each of the {} year ends {}-{}, in total and by class, equal values.json; leaving at the base year end: {} (the vehicles aged 40 or more); of {} dots",
            remaining.len(),
            d.years[0],
            d.years[d.years.len() - 1],
            leaving[0].iter().sum::<u64>(),
            h.n_dots
        );
    }
}
