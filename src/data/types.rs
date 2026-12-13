//! The JSON files of `static/data/`, as far as this phase of the app reads
//! them. Their exact structure is in `prep/FORMAT.md`; a key that is not
//! named here is ignored.

use std::collections::HashMap;

use serde::Deserialize;

// ---------------------------------------------------------------- values.json

#[derive(Debug, Clone, Deserialize)]
pub struct Values {
    pub signature: String,
    pub territories: Territories,
    pub by_year: ByYear,
    pub fuel: Fuel,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Territories {
    pub island: String,
    pub laval: String,
    pub ring: String,
    pub all82: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ByYear {
    /// What the numbers are, in the words of the data file.
    pub what: String,
    pub years: Vec<i32>,
    pub island: Series,
    pub laval: Series,
    pub ring: Series,
    pub all82: Series,
    pub status_wording: StatusWording,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Series {
    pub territory: String,
    pub values: Vec<i64>,
    pub status: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StatusWording {
    /// The status line of the video for each year.
    pub wording: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Fuel {
    pub what: String,
    pub class_order: Vec<String>,
    pub classes: HashMap<String, FuelClass>,
    pub years: Vec<i32>,
    pub periods: Vec<FuelPeriod>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FuelClass {
    pub legend: String,
    pub colour: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FuelPeriod {
    pub from: i32,
    pub to: i32,
    /// The line the video shows on its frames during these years.
    pub line_on_the_frame: String,
}

impl Values {
    pub fn first_year(&self) -> i32 {
        self.by_year.years.first().copied().unwrap_or(1899)
    }

    pub fn last_year(&self) -> i32 {
        self.by_year.years.last().copied().unwrap_or(2025)
    }

    fn index(&self, year: i32) -> Option<usize> {
        self.by_year.years.iter().position(|&y| y == year)
    }

    /// The value for the 82 together at the end of `year`.
    pub fn total(&self, year: i32) -> Option<i64> {
        self.index(year).and_then(|i| self.by_year.all82.values.get(i).copied())
    }

    /// The video's status line for `year`.
    pub fn status_line(&self, year: i32) -> Option<&str> {
        self.index(year).and_then(|i| self.by_year.status_wording.wording.get(i)).map(String::as_str)
    }

    /// What the numbers by year count, in the data file's own words: the
    /// start of its sentence, up to « at the end of the year ».
    pub fn what_is_counted(&self) -> &str {
        let what = self.by_year.what.as_str();
        what.split(" at the end of the year").next().unwrap_or(what)
    }

    /// The data file's own words on the years without fuel classes: the last
    /// clause of its sentence on the classes.
    pub fn no_fuel_clause(&self) -> &str {
        let what = self.fuel.what.as_str();
        what.rsplit("; ").next().unwrap_or(what)
    }

    /// The first year for which the data give fuel classes.
    pub fn first_fuel_year(&self) -> i32 {
        self.fuel.years.first().copied().unwrap_or(2011)
    }

    /// The video's line about the fuel classes for `year`, if it has one.
    pub fn fuel_line(&self, year: i32) -> Option<&str> {
        self.fuel.periods.iter().find(|p| p.from <= year && year <= p.to).map(|p| p.line_on_the_frame.as_str())
    }

    /// The number of living dots at display time `t` (the end of the year Y is
    /// Y + 1), between year ends by a straight line: used only to set the
    /// opacity of the dots, never shown.
    pub fn dots_at(&self, t: f64) -> f64 {
        let v = &self.by_year.all82.values;
        if v.is_empty() {
            return 0.0;
        }
        // the value of index i belongs to T = first_year + i + 1
        let pos = t - (self.first_year() as f64 + 1.0);
        if pos <= -1.0 {
            return 0.0;
        }
        if pos < 0.0 {
            return v[0] as f64 * (pos + 1.0);
        }
        let i = (pos.floor() as usize).min(v.len() - 1);
        let j = (i + 1).min(v.len() - 1);
        let frac = (pos - i as f64).clamp(0.0, 1.0);
        v[i] as f64 + (v[j] - v[i]) as f64 * frac
    }
}

/// `#rrggbb` as three numbers from 0 to 1.
pub fn parse_hex_colour(s: &str) -> Option<[f32; 3]> {
    let s = s.strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    Some([((n >> 16) & 255) as f32 / 255.0, ((n >> 8) & 255) as f32 / 255.0, (n & 255) as f32 / 255.0])
}

// ---------------------------------------------------------------- outlines.json, outlines_fine.json

/// A ring: `[x0, y0, dx1, dy1, …]`, whole metres of EPSG:32188, not closed.
pub type DeltaRing = Vec<i32>;
/// A polygon: its exterior ring, then its holes.
pub type DeltaPolygon = Vec<DeltaRing>;

#[derive(Debug, Clone, Deserialize)]
pub struct Outlines {
    pub level: String,
    pub frame: [f64; 4],
    pub municipalities: Vec<Municipality>,
    pub territory: Vec<DeltaPolygon>,
    pub outside: Vec<DeltaPolygon>,
    pub water: Vec<DeltaPolygon>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Municipality {
    pub code: String,
    pub name: String,
    pub part: String,
    pub polygons: Vec<DeltaPolygon>,
}

// ---------------------------------------------------------------- highways.json

#[derive(Debug, Clone, Deserialize)]
pub struct Highways {
    pub pieces: Vec<HighwayPiece>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HighwayPiece {
    pub piece_id: String,
    /// The piece is drawn from this year on.
    pub year: i32,
    pub lines: Vec<Vec<i32>>,
}

/// Decode a delta-encoded line or ring into points (metres of EPSG:32188).
pub fn decode_points(deltas: &[i32]) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(deltas.len() / 2);
    let (mut x, mut y) = (0i64, 0i64);
    for pair in deltas.chunks_exact(2) {
        x += pair[0] as i64;
        y += pair[1] as i64;
        out.push((x as f64, y as f64));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn data_file(name: &str) -> Vec<u8> {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {name}: {e}"))
    }

    #[test]
    fn the_json_files_parse() {
        let v: Values = serde_json::from_slice(&data_file("values.json")).unwrap();
        assert_eq!((v.first_year(), v.last_year()), (1899, 2025));
        assert_eq!(v.by_year.status_wording.wording.len(), 127);
        assert_eq!(v.fuel.class_order, ["other", "hybrid", "bev"]);
        for c in &v.fuel.class_order {
            assert!(parse_hex_colour(&v.fuel.classes[c].colour).is_some());
        }
        assert!(v.fuel_line(2010).is_none() && v.fuel_line(2011).is_some() && v.fuel_line(2025).is_some());
        assert_eq!(v.dots_at(2026.0), v.total(2025).unwrap() as f64);
        assert_eq!(v.dots_at(1900.0), 1.0);
        println!("what is counted: « {} »; the years without classes: « {} »", v.what_is_counted(), v.no_fuel_clause());
        assert!(v.by_year.what.starts_with(v.what_is_counted()) && v.fuel.what.ends_with(v.no_fuel_clause()));
        for name in ["outlines.json", "outlines_fine.json"] {
            let o: Outlines = serde_json::from_slice(&data_file(name)).unwrap();
            assert_eq!(o.municipalities.len(), 82);
            assert!(!o.territory.is_empty() && !o.outside.is_empty() && !o.water.is_empty());
        }
        let h: Highways = serde_json::from_slice(&data_file("highways.json")).unwrap();
        assert_eq!(h.pieces.len(), 98);
        println!("values.json, outlines.json, outlines_fine.json and highways.json parse; 82 municipalities, 98 autoroute pieces");
    }
}
