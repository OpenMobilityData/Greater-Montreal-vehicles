//! The JSON files of `static/data/`, as far as this phase of the app reads
//! them. Their exact structure is in `prep/FORMAT.md`; a key that is not
//! named here is ignored.

use std::collections::HashMap;

use serde::Deserialize;

// ---------------------------------------------------------------- values.json

#[derive(Debug, Clone, Deserialize)]
pub struct Values {
    pub signature: String,
    /// The public repository the paths of every « source » are inside.
    pub source_repository: String,
    pub territories: Territories,
    pub by_year: ByYear,
    pub municipalities: Municipalities,
    pub by_municipality: ByMunicipality,
    pub fuel: Fuel,
    pub model_after_2025: ModelAfter,
    /// Vehicles per 1,000 residents: a few series, each for a named territory.
    pub per_1000_residents: PerThousand,
    /// The French of the file's texts that the app shows: the English text → its French.
    #[serde(default)]
    pub fr: HashMap<String, String>,
}

/// Registered vehicles per 1,000 residents, where a public table gives it.
#[derive(Debug, Clone, Deserialize)]
pub struct PerThousand {
    pub what: String,
    /// The file's own note on these rates.
    pub note: String,
    pub series: Vec<RateSeries>,
}

/// One public table of rates: its territory, its residents, its columns under
/// their own names (parallel to `years`; `None` where the cell is empty).
#[derive(Debug, Clone, Deserialize)]
pub struct RateSeries {
    pub territory: String,
    pub residents: String,
    pub years: Vec<i32>,
    pub columns: HashMap<String, Vec<Option<f64>>>,
    pub source: String,
}

impl RateSeries {
    /// The names of the columns that hold rates, in the order of `source`
    /// (the table's own order): the columns whose name says « per 1000 ».
    pub fn rate_columns(&self) -> Vec<&str> {
        let listed = self.source.split_once(": columns ").map(|(_, c)| c).unwrap_or("");
        listed.split(", ").map(str::trim).filter(|c| c.contains("per_1000") && self.columns.contains_key(*c)).collect()
    }

    /// The names of the other columns, in the same order: what the rates
    /// are made of (the residents; for one table, the vehicles too).
    pub fn other_columns(&self) -> Vec<&str> {
        let listed = self.source.split_once(": columns ").map(|(_, c)| c).unwrap_or("");
        listed.split(", ").map(str::trim).filter(|c| !c.contains("per_1000") && self.columns.contains_key(*c)).collect()
    }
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
    /// The same in a few words, for the app to show as it is.
    pub what_short: String,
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
    pub source: String,
}

/// The list of the 82 municipalities.
#[derive(Debug, Clone, Deserialize)]
pub struct Municipalities {
    pub list: Vec<MunicipalityInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MunicipalityInfo {
    pub code: String,
    pub name: String,
    /// `island`, `laval` or `ring`.
    pub part: String,
}

/// All vehicles by municipality, for the years the public table covers.
#[derive(Debug, Clone, Deserialize)]
pub struct ByMunicipality {
    pub what: String,
    pub source: String,
    pub years: Vec<i32>,
    /// By municipal code; `None` where the table has no row for the year.
    pub values: HashMap<String, Vec<Option<i64>>>,
}

/// The model after 2025: kept apart from the values of 1899–2025.
#[derive(Debug, Clone, Deserialize)]
pub struct ModelAfter {
    pub what: String,
    pub territory: String,
    /// The sentence shown wherever the model's numbers are shown.
    pub fixed_line: String,
    pub dots_in_the_picture: ModelDots,
    /// A scenario of vehicles added after 2025, for the chart of the model
    /// only (never the map). `None` with a file written before it existed.
    #[serde(default)]
    pub additions_scenario: Option<AdditionsScenario>,
}

/// The scenario of vehicles added after 2025 and still registered: a
/// constant number added each year, each vehicle leaving at the model's
/// rates. It is never added to `ModelDots::remaining`.
#[derive(Debug, Clone, Deserialize)]
pub struct AdditionsScenario {
    /// The name of the trace, and of its band.
    pub label: String,
    pub band_label: String,
    /// The sentence shown wherever the scenario's numbers are shown.
    pub fixed_line: String,
    /// The line of the three numbers added each year, with their places
    /// `{central}`, `{low}`, `{high}`.
    pub rates_line: String,
    pub traces_note: String,
    /// The year ends (the first is the year after the model's first).
    pub years: Vec<i32>,
    pub added_each_year: ScenarioRates<f64>,
    pub added_and_still_registered: ScenarioRates<Vec<f64>>,
}

/// A value for the central number added each year and for the two ends of
/// its band.
#[derive(Debug, Clone, Deserialize)]
pub struct ScenarioRates<V> {
    pub central: V,
    pub low: V,
    pub high: V,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelDots {
    pub source: String,
    pub years: Vec<i32>,
    /// The number in the model's picture at the end of each year.
    pub remaining: Vec<i64>,
    pub remaining_other: Vec<i64>,
    pub remaining_hybrid: Vec<i64>,
    pub remaining_bev: Vec<i64>,
    pub leaving_age40_at_start: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StatusWording {
    /// The status line of the video for each year.
    pub wording: Vec<String>,
    /// The line style of the video's strip for each year (« solid », « long
    /// dashes », « short dashes »).
    pub strip_line: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Fuel {
    pub what: String,
    /// The data file's words on the years without fuel classes.
    pub before_2011_note: String,
    pub class_order: Vec<String>,
    pub classes: HashMap<String, FuelClass>,
    pub years: Vec<i32>,
    /// The table's status code of each year.
    pub status: Vec<String>,
    pub periods: Vec<FuelPeriod>,
    /// By municipal code.
    pub by_municipality: HashMap<String, FuelCounts>,
    pub by_municipality_source: String,
    /// By part (`island`, `laval`, `ring`, `all82`).
    pub by_part: HashMap<String, FuelCounts>,
    pub by_part_source: String,
}

/// Vehicles by fuel class (expected counts: decimal numbers), by class name,
/// parallel to `Fuel::years`.
#[derive(Debug, Clone, Deserialize)]
pub struct FuelCounts {
    pub vehicles: HashMap<String, Vec<f64>>,
    /// The class's share of the unit's vehicles (0 to 1); `None` where the
    /// table's cell is empty.
    #[serde(default)]
    pub share: HashMap<String, Vec<Option<f64>>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FuelClass {
    pub legend: String,
    pub colour: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FuelPeriod {
    /// The period's years as the method page writes them (« 2011–2016 »).
    pub years: String,
    pub from: i32,
    pub to: i32,
    /// The status code of `Fuel::status` these years carry.
    pub status_in_table: String,
    /// What gives each municipality's counts by class in these years.
    pub what_gives_the_counts: String,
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

    /// The first year for which the data give fuel classes.
    pub fn first_fuel_year(&self) -> i32 {
        self.fuel.years.first().copied().unwrap_or(2011)
    }

    /// The video's line about the fuel classes for `year`, if it has one:
    /// the line of the period that carries the year's status code.
    pub fn fuel_line(&self, year: i32) -> Option<&str> {
        let i = self.fuel.years.iter().position(|&y| y == year)?;
        let status = self.fuel.status.get(i)?;
        self.fuel.periods.iter().find(|p| &p.status_in_table == status && p.from <= year && year <= p.to).map(|p| p.line_on_the_frame.as_str())
    }

    /// The last year for which the data give fuel classes.
    pub fn last_fuel_year(&self) -> i32 {
        self.fuel.years.last().copied().unwrap_or(2025)
    }

    /// The vehicles of each fuel class, in the order of `fuel.class_order`,
    /// for a municipality (`Ok(code)`) or a part (`Err(part)`) at the end of
    /// `year`: (the class's name in the legend, its colour, the count).
    pub fn fuel_counts(&self, unit: Result<&str, &str>, year: i32) -> Option<Vec<(&str, &str, f64)>> {
        let i = self.fuel.years.iter().position(|&y| y == year)?;
        let counts = match unit {
            Ok(code) => self.fuel.by_municipality.get(code)?,
            Err(part) => self.fuel.by_part.get(part)?,
        };
        let mut out = Vec::with_capacity(self.fuel.class_order.len());
        for name in &self.fuel.class_order {
            let class = self.fuel.classes.get(name)?;
            out.push((class.legend.as_str(), class.colour.as_str(), *counts.vehicles.get(name)?.get(i)?));
        }
        Some(out)
    }

    /// One of the 82 municipalities, by its code.
    pub fn municipality(&self, code: &str) -> Option<&MunicipalityInfo> {
        self.municipalities.list.iter().find(|m| m.code == code)
    }

    /// The series of a part (`island`, `laval`, `ring`) or of the 82 together.
    pub fn part_series(&self, part: &str) -> Option<&Series> {
        match part {
            "island" => Some(&self.by_year.island),
            "laval" => Some(&self.by_year.laval),
            "ring" => Some(&self.by_year.ring),
            "all82" => Some(&self.by_year.all82),
            _ => None,
        }
    }

    /// The value and the status of a part at the end of `year`.
    pub fn part_value(&self, part: &str, year: i32) -> Option<(i64, &str)> {
        let i = self.index(year)?;
        let s = self.part_series(part)?;
        Some((*s.values.get(i)?, s.status.get(i)?.as_str()))
    }

    /// The first and the last year of the counts by municipality.
    pub fn municipal_years(&self) -> Option<(i32, i32)> {
        Some((*self.by_municipality.years.first()?, *self.by_municipality.years.last()?))
    }

    /// Whether `year` is one of the years of the counts by municipality.
    pub fn is_municipal_year(&self, year: i32) -> bool {
        self.by_municipality.years.contains(&year)
    }

    /// A municipality's count at the end of `year`: `None` when the year is
    /// not one of the table's, or the table has no row for it.
    pub fn municipal_count(&self, code: &str, year: i32) -> Option<i64> {
        let i = self.by_municipality.years.iter().position(|&y| y == year)?;
        self.by_municipality.values.get(code)?.get(i).copied().flatten()
    }

    /// The first and the last year end of the model after 2025.
    pub fn model_years(&self) -> Option<(i32, i32)> {
        let y = &self.model_after_2025.dots_in_the_picture.years;
        Some((*y.first()?, *y.last()?))
    }

    /// The number of dots in the model's picture at the end of `year`.
    pub fn model_remaining(&self, year: i32) -> Option<i64> {
        let d = &self.model_after_2025.dots_in_the_picture;
        d.years.iter().position(|&y| y == year).and_then(|i| d.remaining.get(i).copied())
    }

    /// The number of dots in the model's picture at display time `t` (the end
    /// of the year Y is Y + 1), between year ends by a straight line: used
    /// only to set the opacity of the dots, never shown.
    pub fn model_dots_at(&self, t: f64) -> f64 {
        let d = &self.model_after_2025.dots_in_the_picture;
        let (Some(&first), false) = (d.years.first(), d.remaining.is_empty()) else {
            return 0.0;
        };
        let pos = (t - (first as f64 + 1.0)).clamp(0.0, (d.remaining.len() - 1) as f64);
        let i = pos.floor() as usize;
        let j = (i + 1).min(d.remaining.len() - 1);
        d.remaining[i] as f64 + (d.remaining[j] - d.remaining[i]) as f64 * (pos - i as f64)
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
    pub sources: HighwaySources,
    pub pieces: Vec<HighwayPiece>,
    /// The French of the statuses, of the sources of the years and of the notes on realignment:
    /// the English text → its French (a text without French there is shown as it is).
    #[serde(default)]
    pub fr: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HighwaySources {
    /// The public table of the pieces.
    pub table: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HighwayPiece {
    pub piece_id: String,
    /// Route numbers.
    #[serde(default)]
    pub autoroutes: Vec<String>,
    /// The names of the piece's sections, as the public table writes them
    /// (may be empty).
    #[serde(default)]
    pub sections: Vec<String>,
    /// The piece is drawn from this year on.
    pub year: i32,
    pub year_source: String,
    pub status: String,
    /// Present on the pieces of a realigned structure only.
    #[serde(default)]
    pub flag: Option<String>,
    pub lines: Vec<Vec<i32>>,
}

// ---------------------------------------------------------------- markers.json

#[derive(Debug, Clone, Deserialize)]
pub struct Markers {
    /// The fixed note shown with the markers.
    pub note: Bilingual,
    /// The tables of the markers, one for each language.
    pub sources: Bilingual,
    pub markers: Vec<Marker>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Bilingual {
    pub en: String,
    #[serde(deserialize_with = "typeset_french")]
    pub fr: String,
}

/// A French text of a data file, typeset as it is read (`i18n::typeset_fr`).
fn typeset_french<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let text = String::deserialize(d)?;
    Ok(crate::i18n::typeset_fr(&text).into_owned())
}

#[derive(Debug, Clone, Deserialize)]
pub struct Marker {
    /// The label of the years, as the video prints it.
    pub years: String,
    pub first_year: i32,
    pub en: String,
    #[serde(deserialize_with = "typeset_french")]
    pub fr: String,
    /// The marker's window on the time axis (the end of the year Y is Y + 1).
    pub start: f64,
    pub end: f64,
}

impl Bilingual {
    pub fn text(&self, lang: crate::i18n::Lang) -> &str {
        match lang {
            crate::i18n::Lang::En => &self.en,
            crate::i18n::Lang::Fr => &self.fr,
        }
    }
}

impl Marker {
    /// The marker's text in a language of the page.
    pub fn text(&self, lang: crate::i18n::Lang) -> &str {
        match lang {
            crate::i18n::Lang::En => &self.en,
            crate::i18n::Lang::Fr => &self.fr,
        }
    }

    /// Whether the marker is listed at display time `t`. A still picture of
    /// the end of the year Y (t = Y + 1) belongs to the year Y: the window is
    /// taken open at its start and closed at its end.
    pub fn shown_at(&self, t: f64) -> bool {
        self.start < t && t <= self.end
    }
}

// ---------------------------------------------------------------- roads.json

/// The main roads with their names, and the place names, for the close zoom
/// (`prep/FORMAT.md`, section 5).
#[derive(Debug, Clone, Deserialize)]
pub struct Roads {
    /// The credits to show wherever the roads, their names or the borough
    /// names are drawn.
    pub credit: RoadsCredit,
    /// By class (trunk, primary, secondary, tertiary), the longest first.
    pub roads: Vec<Road>,
    pub places: Places,
    /// The French of the credit of the roads: the English text → its French.
    #[serde(default)]
    pub fr: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RoadsCredit {
    pub roads: String,
    pub boroughs: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Road {
    /// OpenStreetMap's name, unchanged; empty for a way without one.
    pub name: String,
    pub class: String,
    pub length_m: u32,
    pub lines: Vec<Vec<i32>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Places {
    pub municipalities: Vec<PlaceMunicipality>,
    pub boroughs: Vec<PlaceBorough>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlaceMunicipality {
    pub code: String,
    pub name: String,
    pub point: [i32; 2],
}

/// A borough of the City of Montréal: `name` is the usual spelling (an en
/// dash between the parts of a compound name), `name_source` the City
/// file's own.
#[derive(Debug, Clone, Deserialize)]
pub struct PlaceBorough {
    pub name: String,
    pub name_source: String,
    pub point: [i32; 2],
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
        println!("what is counted: « {} »; the years without classes: « {} »", v.by_year.what_short, v.fuel.before_2011_note);
        assert!(v.by_year.what.contains(&v.by_year.what_short) && v.fuel.what.contains(&v.fuel.before_2011_note));
        // the list of the 82, the counts by municipality, the fuel classes by unit
        assert_eq!(v.municipalities.list.len(), 82);
        assert_eq!(v.by_municipality.values.len(), 82);
        let (m0, m1) = v.municipal_years().unwrap();
        for m in &v.municipalities.list {
            assert!(v.part_series(&m.part).is_some() && m.part != "all82", "{}: part {}", m.code, m.part);
            assert_eq!(v.by_municipality.values[&m.code].len(), v.by_municipality.years.len());
            for y in v.fuel.years.iter().copied() {
                assert_eq!(v.fuel_counts(Ok(&m.code), y).map(|c| c.len()), Some(3), "{} {y}", m.code);
            }
        }
        let without: Vec<String> = v
            .municipalities
            .list
            .iter()
            .filter(|m| (m0..=m1).any(|y| v.municipal_count(&m.code, y).is_none()))
            .map(|m| format!("{} ({} of {} years)", m.name, (m0..=m1).filter(|&y| v.municipal_count(&m.code, y).is_none()).count(), m1 - m0 + 1))
            .collect();
        println!("counts by municipality: {m0}-{m1}; without a count in some year: {}", without.join(", "));
        for part in ["island", "laval", "ring", "all82"] {
            for y in v.fuel.years.iter().copied() {
                assert_eq!(v.fuel_counts(Err(part), y).map(|c| c.len()), Some(3));
                assert!(v.fuel_line(y).is_some(), "no fuel line for {y}");
            }
        }
        // the model after 2025
        let d = &v.model_after_2025.dots_in_the_picture;
        assert_eq!(v.model_years(), Some((v.last_year(), 2066)));
        for i in 0..d.years.len() {
            assert_eq!(d.remaining[i], d.remaining_other[i] + d.remaining_hybrid[i] + d.remaining_bev[i]);
        }
        assert_eq!(v.total(v.last_year()).unwrap(), d.remaining[0] + d.leaving_age40_at_start[0]);
        assert_eq!(v.model_dots_at(2026.0), d.remaining[0] as f64);
        assert_eq!(v.model_dots_at(2067.0), 0.0);
        assert!(!v.model_after_2025.fixed_line.is_empty());
        for name in ["outlines.json", "outlines_fine.json"] {
            let o: Outlines = serde_json::from_slice(&data_file(name)).unwrap();
            assert_eq!(o.municipalities.len(), 82);
            assert!(!o.territory.is_empty() && !o.outside.is_empty() && !o.water.is_empty());
        }
        let h: Highways = serde_json::from_slice(&data_file("highways.json")).unwrap();
        assert_eq!(h.pieces.len(), 98);
        assert!(h.pieces.iter().all(|p| !p.status.is_empty() && !p.year_source.is_empty()));
        let m: Markers = serde_json::from_slice(&data_file("markers.json")).unwrap();
        assert_eq!(m.markers.len(), 39);
        assert!(m.markers.len() <= 64, "the markers shown are kept as bits of a 64-bit number");
        // the markers listed at a still picture of the end of a year
        let at = |year: i32| m.markers.iter().filter(|k| k.shown_at(year as f64 + 1.0)).map(|k| k.en.as_str()).collect::<Vec<_>>().join(" | ");
        let most = (1899..=2025).map(|y| m.markers.iter().filter(|k| k.shown_at(y as f64 + 1.0)).count()).max().unwrap();
        println!("markers at the end of 1967: {}; at the end of 2012: {}; the most at one year end: {most}", at(1967), at(2012));
        // a marker is listed at the end of each year of its label, and not the year before
        for k in &m.markers {
            assert!(k.shown_at(k.first_year as f64 + 1.0) && !k.shown_at(k.first_year as f64), "{}", k.en);
        }
        println!("values.json, outlines.json, outlines_fine.json, highways.json and markers.json parse; 82 municipalities, 98 autoroute pieces, 39 markers");
    }
}
