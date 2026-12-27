//! The charts: what each one draws, built from `values.json` alone, and its
//! drawing as SVG text. NO web dependency here: the same functions draw the
//! chart on the page, write the picture that is exported, and are tested
//! natively against the data file.
//!
//! Four charts:
//! - (a) the long record: one line each for the island of Montréal, Laval,
//!   the ring and the 82 together; the style of the line follows the status
//!   of each year for that territory (`status_kind`);
//! - (b) the fuel classes: hybrid and battery-electric vehicles as shares of
//!   all vehicles of one part;
//! - (c) vehicles per 1,000 residents: one public table at a time, never two
//!   territories on one plot;
//! - (d) the model after 2025, on its own, never joined to (a); with it, as
//!   a line of its own and a shaded band, the file's scenario of vehicles
//!   added after 2025 and still registered. The two are NEVER added: no
//!   series, read-out, label or exported picture gives their sum.
//!
//! Every number and status is read from the file; the app computes only the
//! percentage of a share (× 100) and the whole number nearest an expected
//! count.

use crate::data::types::{Markers, Series as PartSeries, Values};
use crate::i18n::{group_digits, Lang, T};

/// How a year is drawn on the long record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineKind {
    /// A count.
    Solid,
    /// An estimate from counts of a larger area.
    Dashed,
    /// An interpolated or scaled value: a model.
    Dotted,
}

impl LineKind {
    pub const ALL: [LineKind; 3] = [LineKind::Solid, LineKind::Dashed, LineKind::Dotted];

    /// The SVG attributes of the stroke.
    fn stroke(self) -> &'static str {
        match self {
            LineKind::Solid => "",
            LineKind::Dashed => " stroke-dasharray=\"7 4\"",
            LineKind::Dotted => " stroke-dasharray=\"0.1 4.4\"",
        }
    }
}

/// The style of a year from its status in `values.json`: a status that says
/// « model » or « interpolated » is dotted; one that starts with « estimate »
/// is dashed; a count (« count », « published count », « count as printed »,
/// « sum of published rows ») is solid. `None` for a status this rule does
/// not know (a test checks that the file has none).
pub fn status_kind(status: &str) -> Option<LineKind> {
    if status.contains("model") || status.starts_with("interpolated") {
        Some(LineKind::Dotted)
    } else if status.starts_with("estimate") {
        Some(LineKind::Dashed)
    } else if status.contains("count") || status.contains("published rows") {
        Some(LineKind::Solid)
    } else {
        None
    }
}

/// One year of a series.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub year: i32,
    pub y: f64,
    pub kind: LineKind,
    /// The value as the read-out shows it.
    pub value: String,
    /// What the read-out adds: the year's status, a count, a source line.
    pub detail: String,
    /// The row before this one in its table has a value too: the two are
    /// joined by a segment (no segment runs across an empty cell).
    pub joins: bool,
}

/// The rows of a table as points: a row without a value gives no point, and
/// the point after it is not joined to the one before.
fn points_of(rows: impl Iterator<Item = (i32, Option<(f64, LineKind, String, String)>)>) -> Vec<Point> {
    let mut out = Vec::new();
    let mut before = false;
    for (year, row) in rows {
        match row {
            Some((y, kind, value, detail)) => {
                out.push(Point { year, y, kind, value, detail, joins: before });
                before = true;
            }
            None => before = false,
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub label: String,
    pub colour: String,
    /// The sum of the others (the 82 together; all the classes): drawn stronger.
    pub strong: bool,
    pub points: Vec<Point>,
    /// The year end at which the series is 0 by its definition, before its
    /// first point: on the linear scale the line is drawn from there. It is
    /// not a point of the file and has no read-out.
    pub zero_at: Option<i32>,
}

/// A shaded band between two series of the file (the two ends of the
/// scenario's band), with its own line of the read-out.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    pub label: String,
    /// The colour of the line the band goes with; the band is a light wash of it.
    pub colour: String,
    pub points: Vec<AreaPoint>,
    /// As `Series::zero_at`.
    pub zero_at: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AreaPoint {
    pub year: i32,
    pub low: f64,
    pub high: f64,
    /// The two ends as the read-out shows them.
    pub value: String,
}

/// A run of years marked on the plot (the periods of the fuel record).
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    pub from: i32,
    pub to: i32,
    /// The label on the plot (the years, as the file writes them).
    pub label: String,
    /// The file's wording for these years.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Whole numbers of vehicles or dots.
    Count,
    /// Percentages.
    Percent,
    /// Vehicles per 1,000 residents.
    Rate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub series: Vec<Series>,
    pub first_year: i32,
    pub last_year: i32,
    pub log: bool,
    pub axis: Axis,
    pub bands: Vec<Band>,
    /// Shaded bands between two series of the file, drawn under the lines.
    pub areas: Vec<Area>,
    /// Small ticks along the years (the first year of each marker).
    pub ticks: Vec<i32>,
    /// Lines the read-out adds for a year (the fuel status line of the
    /// period; the markers listed at that year end).
    pub year_notes: Vec<(i32, String)>,
}

/// The colours of the territories on the long record. The 82 together, the
/// sum, is drawn in the ink; the three parts and a selected municipality in
/// four hues that stay apart for the common forms of colour blindness
/// (checked pair by pair). None is a colour of the fuel classes.
pub const INK: &str = "#222222";
pub const COLOUR_ISLAND: &str = "#257de0";
pub const COLOUR_LAVAL: &str = "#ec4647";
pub const COLOUR_RING: &str = "#008a17";
pub const COLOUR_MUNICIPALITY: &str = "#f2a600";
/// The scenario of vehicles added after 2025: its line, and the light wash
/// of its band (the same colour at `SCENARIO_BAND_OPACITY` over white).
/// Neither is a colour of the fuel classes or of a territory.
pub const COLOUR_SCENARIO: &str = "#8a4fbf";
pub const COLOUR_SCENARIO_BAND: &str = "#e8dcf2";
pub const SCENARIO_BAND_OPACITY: f64 = 0.2;
/// The columns of a table of rates, in the table's order.
pub const RATE_COLOURS: [&str; 6] = ["#257de0", "#ec4647", "#008a17", "#f2a600", "#666666", "#9a9a9a"];

/// The keys of the four territories, in the order of the legend.
pub const PARTS: [&str; 4] = ["all82", "island", "laval", "ring"];

fn part_colour(part: &str) -> &'static str {
    match part {
        "island" => COLOUR_ISLAND,
        "laval" => COLOUR_LAVAL,
        "ring" => COLOUR_RING,
        _ => INK,
    }
}

fn part_points(years: &[i32], s: &PartSeries, t: &T) -> Vec<Point> {
    points_of(years.iter().zip(&s.values).zip(&s.status).map(|((&year, &v), status)| {
        // a status the rule does not know is drawn as the least certain
        (year, Some((v as f64, status_kind(status).unwrap_or(LineKind::Dotted), group_digits(v, t.thousands), t.d(status).into_owned())))
    }))
}

/// The last year of the SAAQ's open data on vehicles in circulation; the
/// counts by municipality of the later years come from the files released
/// under the Act (the two proposed source lines of a municipal count).
pub const LAST_OPEN_DATA_YEAR: i32 = 2022;

/// The proposed source line of a municipal count of `year`: the open data
/// to the last year they cover, the files released under the Act after it.
pub fn municipal_source_line(year: i32, t: &T) -> &'static str {
    if year <= LAST_OPEN_DATA_YEAR {
        t.src_muni_open
    } else {
        t.src_muni_released
    }
}

/// (a) The long record: the 82 together, the island of Montréal, Laval, the
/// ring; and, when a municipality is selected on the map, its own counts for
/// the years the public table has, as a fifth line.
pub fn long_record(v: &Values, municipality: Option<&str>, log: bool, markers: Option<&Markers>, lang: Lang) -> Chart {
    let t = lang.t();
    let years = &v.by_year.years;
    let mut series: Vec<Series> = PARTS
        .iter()
        .filter_map(|part| {
            let s = v.part_series(part)?;
            Some(Series { label: t.d(&s.territory).into_owned(), colour: part_colour(part).to_string(), strong: *part == "all82", points: part_points(years, s, t), zero_at: None })
        })
        .collect();
    if let Some(m) = municipality.and_then(|code| v.municipality(code)) {
        let points = points_of(v.by_municipality.years.iter().map(|&year| {
            (year, v.municipal_count(&m.code, year).map(|n| (n as f64, LineKind::Solid, group_digits(n, t.thousands), municipal_source_line(year, t).to_string())))
        }));
        if !points.is_empty() {
            series.push(Series { label: m.name.clone(), colour: COLOUR_MUNICIPALITY.to_string(), strong: false, points, zero_at: None });
        }
    }
    let mut ticks = Vec::new();
    let mut year_notes = Vec::new();
    if let Some(markers) = markers {
        for m in &markers.markers {
            if ticks.last() != Some(&m.first_year) {
                ticks.push(m.first_year);
            }
        }
        for &year in years {
            // the markers listed at a still picture of the end of the year
            for m in markers.markers.iter().filter(|m| m.shown_at(year as f64 + 1.0)) {
                year_notes.push((year, format!("{} {}", m.years, m.text(lang))));
            }
        }
    }
    Chart { series, first_year: v.first_year(), last_year: v.last_year(), log, axis: Axis::Count, bands: Vec::new(), areas: Vec::new(), ticks, year_notes }
}

/// A share of the file (0 to 1) as a percentage for the read-out.
pub fn percent_text(share: f64, t: &T) -> String {
    let p = share * 100.0;
    let text = if p >= 0.1 { format!("{p:.2}") } else { format!("{p:.3}") };
    format!("{}{}", text.replace('.', t.decimal), t.percent)
}

/// (b) The fuel classes of a part: hybrid and battery-electric vehicles as
/// shares of all vehicles of that part (the file's own shares, × 100); the
/// read-out adds the count (the file's expected count, as a whole number)
/// and the status line of the year's period.
pub fn fuel_shares(v: &Values, part: &str, t: &T) -> Chart {
    let years = &v.fuel.years;
    let mut series = Vec::new();
    if let Some(counts) = v.fuel.by_part.get(part) {
        // every class but the first of the file's order (the large one)
        for name in v.fuel.class_order.iter().skip(1) {
            let (Some(class), Some(shares), Some(vehicles)) = (v.fuel.classes.get(name), counts.share.get(name), counts.vehicles.get(name)) else {
                continue;
            };
            let points = points_of(years.iter().enumerate().map(|(i, &year)| {
                let row = shares.get(i).copied().flatten().zip(vehicles.get(i).copied());
                (year, row.map(|(share, n)| (share * 100.0, LineKind::Solid, percent_text(share, t), group_digits(n.round() as i64, t.thousands))))
            }));
            series.push(Series { label: t.d(&class.legend).into_owned(), colour: class.colour.clone(), strong: false, points, zero_at: None });
        }
    }
    let bands = v.fuel.periods.iter().map(|p| Band { from: p.from, to: p.to, label: p.years.clone(), text: t.d(&p.line_on_the_frame).into_owned() }).collect();
    let year_notes = years.iter().filter_map(|&y| v.fuel_line(y).map(|line| (y, t.d(line).into_owned()))).collect();
    Chart {
        series,
        first_year: years.first().copied().unwrap_or(2011),
        last_year: years.last().copied().unwrap_or(2025),
        log: false,
        axis: Axis::Percent,
        bands,
        areas: Vec::new(),
        ticks: Vec::new(),
        year_notes,
    }
}

/// A column's name as a label: the table's own name, its underscores as spaces.
pub fn column_label(name: &str) -> String {
    name.replace('_', " ")
}

/// The label of a column of rates (legend, read-out, exported picture): the
/// text the interface's table gives for the column's name (`T::rate_labels`);
/// a column the table does not know keeps its own name, its underscores as
/// spaces (a test checks that the data file has no such column).
pub fn rate_label(name: &str, t: &T) -> String {
    t.rate_labels.iter().find(|(column, _)| *column == name).map(|(_, text)| text.to_string()).unwrap_or_else(|| column_label(name))
}

/// (c) Vehicles per 1,000 residents: the columns of ONE of the file's
/// tables, which is for one territory.
pub fn rates(v: &Values, index: usize, t: &T) -> Option<Chart> {
    let s = v.per_1000_residents.series.get(index)?;
    let series = s
        .rate_columns()
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            // the value with the file's digits
            let points = points_of(s.years.iter().zip(&s.columns[name]).map(|(&year, value)| (year, value.map(|x| (x, LineKind::Solid, format!("{x:?}").replace('.', t.decimal), String::new())))));
            Series { label: rate_label(name, t), colour: RATE_COLOURS[i.min(RATE_COLOURS.len() - 1)].to_string(), strong: false, points, zero_at: None }
        })
        .collect();
    // the read-out adds the table's other columns for the year (the
    // residents; for one table, the vehicles the rate is made of), under
    // the labels of the interface's table (W16; a column it does not know
    // would keep its own name)
    let mut year_notes = Vec::new();
    for name in s.other_columns() {
        for (&year, value) in s.years.iter().zip(&s.columns[name]) {
            if let Some(x) = value {
                let text = if x.fract() == 0.0 { group_digits(*x as i64, t.thousands) } else { format!("{x:?}").replace('.', t.decimal) };
                year_notes.push((year, format!("{}{} {text}", rate_label(name, t), t.colon)));
            }
        }
    }
    Some(Chart {
        series,
        first_year: *s.years.first()?,
        last_year: *s.years.last()?,
        log: false,
        axis: Axis::Rate,
        bands: Vec::new(),
        areas: Vec::new(),
        ticks: Vec::new(),
        year_notes,
    })
}

/// (d) The model after 2025: the dots in the model's picture at each year
/// end, in total and by class. Never joined to the long record.
///
/// With it, when the file has it, the scenario of vehicles added after 2025
/// and still registered: one more line (the central number added each
/// year) and a shaded band between the two ends of the file's band, each
/// value the whole number nearest the file's. The scenario's values are
/// never added to the model's: the chart has no series of their sum.
pub fn model(v: &Values, log: bool, t: &T) -> Chart {
    let d = &v.model_after_2025.dots_in_the_picture;
    let line = |label: String, colour: String, strong: bool, values: &[i64]| Series {
        label,
        colour,
        strong,
        points: points_of(d.years.iter().zip(values).map(|(&year, &n)| (year, Some((n as f64, LineKind::Solid, group_digits(n, t.thousands), String::new()))))),
        zero_at: None,
    };
    let mut series = vec![line(t.model_count_label.to_string(), INK.to_string(), true, &d.remaining)];
    let by_class = [&d.remaining_other, &d.remaining_hybrid, &d.remaining_bev];
    for (name, values) in v.fuel.class_order.iter().zip(by_class) {
        if let Some(class) = v.fuel.classes.get(name) {
            series.push(line(t.d(&class.legend).into_owned(), class.colour.clone(), false, values));
        }
    }
    let mut areas = Vec::new();
    if let Some(s) = &v.model_after_2025.additions_scenario {
        // no vehicle has been added after 2025 at the end of 2025: the year end before the scenario's first
        let zero_at = s.years.first().map(|y| y - 1).filter(|y| d.years.first() == Some(y));
        let whole = |x: f64| group_digits(x.round() as i64, t.thousands);
        let reg = &s.added_and_still_registered;
        series.push(Series {
            label: t.d(&s.label).into_owned(),
            colour: COLOUR_SCENARIO.to_string(),
            strong: false,
            points: points_of(s.years.iter().zip(&reg.central).map(|(&year, &x)| (year, Some((x, LineKind::Solid, whole(x), String::new()))))),
            zero_at,
        });
        areas.push(Area {
            label: t.d(&s.band_label).into_owned(),
            colour: COLOUR_SCENARIO.to_string(),
            points: s.years.iter().zip(reg.low.iter().zip(&reg.high)).map(|(&year, (&low, &high))| AreaPoint { year, low, high, value: format!("{} – {}", whole(low), whole(high)) }).collect(),
            zero_at,
        });
    }
    Chart {
        series,
        first_year: d.years.first().copied().unwrap_or(2025),
        last_year: d.years.last().copied().unwrap_or(2066),
        log,
        axis: Axis::Count,
        bands: Vec::new(),
        areas,
        ticks: Vec::new(),
        year_notes: Vec::new(),
    }
}

/// The scenario's line of the three numbers added each year: the file's
/// sentence (in the page's language) with the file's three numbers, as
/// whole numbers, at their places.
pub fn scenario_rates_line(s: &crate::data::types::AdditionsScenario, t: &T) -> String {
    let whole = |x: f64| group_digits(x.round() as i64, t.thousands);
    t.d(&s.rates_line).replace("{central}", &whole(s.added_each_year.central)).replace("{low}", &whole(s.added_each_year.low)).replace("{high}", &whole(s.added_each_year.high))
}

/// The statuses of the file that are drawn in each style, in the file's own
/// words, in the order they first appear (the 82 together first).
pub fn styles_in_the_file(v: &Values) -> Vec<(LineKind, Vec<String>)> {
    let mut out: Vec<(LineKind, Vec<String>)> = LineKind::ALL.iter().map(|k| (*k, Vec::new())).collect();
    for part in PARTS {
        let Some(s) = v.part_series(part) else {
            continue;
        };
        for status in &s.status {
            let kind = status_kind(status).unwrap_or(LineKind::Dotted);
            let list = &mut out.iter_mut().find(|(k, _)| *k == kind).unwrap().1;
            if !list.contains(status) {
                list.push(status.clone());
            }
        }
    }
    out
}

// ------------------------------------------------------------------ drawing

/// The size of the drawing and its margins, in the units of its `viewBox`
/// (CSS pixels when the drawing is shown at its own size).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub w: f64,
    pub h: f64,
    pub pad_l: f64,
    pub pad_r: f64,
    pub pad_t: f64,
    pub pad_b: f64,
    pub font: f64,
}

impl Layout {
    /// A wide window, and the exported picture.
    pub const WIDE: Layout = Layout { w: 900.0, h: 400.0, pad_l: 52.0, pad_r: 18.0, pad_t: 24.0, pad_b: 30.0, font: 12.0 };
    /// A phone held upright.
    pub const NARROW: Layout = Layout { w: 380.0, h: 300.0, pad_l: 40.0, pad_r: 12.0, pad_t: 22.0, pad_b: 26.0, font: 11.0 };

    pub fn plot_w(&self) -> f64 {
        self.w - self.pad_l - self.pad_r
    }

    pub fn plot_h(&self) -> f64 {
        self.h - self.pad_t - self.pad_b
    }
}

/// A row of the read-out.
#[derive(Debug, Clone, PartialEq)]
pub struct HoverRow {
    pub colour: String,
    pub label: String,
    pub value: String,
    pub detail: String,
    /// Where the point is on the drawing.
    pub x: f64,
    pub y: f64,
    /// The row of a shaded band: it has no point, and no ring is drawn for it.
    pub band: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hover {
    pub year: i32,
    /// The place of the year on the drawing.
    pub x: f64,
    pub rows: Vec<HoverRow>,
    pub notes: Vec<String>,
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `#rrggbb`, or the ink: a colour of the data file goes into an attribute.
fn safe_colour(colour: &str) -> &str {
    if colour.len() == 7 && colour.starts_with('#') && colour[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        colour
    } else {
        INK
    }
}

/// A round step (1, 2, 2.5 or 5 × a power of ten) that gives at most `most`
/// steps up to `max`.
fn round_step(max: f64, most: usize) -> f64 {
    if !(max > 0.0) {
        return 1.0;
    }
    let raw = max / most as f64;
    let power = 10f64.powf(raw.log10().floor());
    for m in [1.0, 2.0, 2.5, 5.0, 10.0] {
        if m * power >= raw - 1e-12 {
            return m * power;
        }
    }
    10.0 * power
}

impl Chart {
    fn y_max_data(&self) -> f64 {
        let lines = self.series.iter().flat_map(|s| s.points.iter().map(|p| p.y));
        lines.chain(self.areas.iter().flat_map(|a| a.points.iter().map(|p| p.high))).fold(0.0, f64::max)
    }

    /// The top of the vertical axis and the values of its ticks.
    pub fn y_ticks(&self) -> (f64, Vec<f64>) {
        let max = self.y_max_data();
        if self.log {
            // powers of ten from 1 to the first at or above the largest value
            let top = max.max(10.0).log10().ceil() as i32;
            return (10f64.powi(top), (0..=top).map(|e| 10f64.powi(e)).collect());
        }
        let step = round_step(max.max(1e-9), 6);
        let n = (max / step - 1e-9).ceil().max(1.0) as usize;
        (step * n as f64, (0..=n).map(|i| step * i as f64).collect())
    }

    /// A value of the vertical axis as a tick label: in full under 10,000,
    /// compact on an axis that reaches it.
    pub fn tick_label(&self, value: f64, top: f64, t: &T) -> String {
        let decimal = |x: f64| {
            let text = format!("{x:.2}");
            text.trim_end_matches('0').trim_end_matches('.').replace('.', t.decimal)
        };
        match self.axis {
            Axis::Percent => format!("{}{}", decimal(value), t.percent),
            Axis::Rate => decimal(value),
            Axis::Count => {
                if top < 10_000.0 {
                    group_digits(value.round() as i64, t.thousands)
                } else if value >= 1_000_000.0 {
                    format!("{}{}", decimal(value / 1_000_000.0), t.million_suffix)
                } else if value >= 1_000.0 {
                    format!("{}{}", decimal(value / 1_000.0), t.thousand_suffix)
                } else {
                    decimal(value)
                }
            }
        }
    }

    pub fn x_of(&self, l: &Layout, year: f64) -> f64 {
        let span = (self.last_year - self.first_year).max(1) as f64;
        l.pad_l + (year - self.first_year as f64) / span * l.plot_w()
    }

    /// The height of a value on the drawing; `None` for a value the scale
    /// cannot place (zero or less on the logarithmic scale).
    pub fn y_of(&self, l: &Layout, top: f64, value: f64) -> Option<f64> {
        let frac = if self.log {
            if value < 1.0 {
                return None;
            }
            value.log10() / top.log10()
        } else {
            value / top
        };
        Some(l.pad_t + l.plot_h() * (1.0 - frac))
    }

    /// The years labelled along the horizontal axis.
    pub fn x_ticks(&self, l: &Layout) -> Vec<i32> {
        let span = self.last_year - self.first_year;
        let most = (l.plot_w() / (l.font * 4.2)).floor().max(2.0) as i32;
        let step = [1, 2, 5, 10, 20, 25, 50].into_iter().find(|s| span / s <= most).unwrap_or(50);
        let first = (self.first_year + step - 1).div_euclid(step) * step;
        (0..).map(|i| first + i * step).take_while(|y| *y <= self.last_year).collect()
    }

    /// The year under a place of the drawing (`x` in its units).
    pub fn year_at(&self, l: &Layout, x: f64) -> i32 {
        let span = (self.last_year - self.first_year).max(1) as f64;
        let year = self.first_year as f64 + (x - l.pad_l) / l.plot_w() * span;
        (year.round() as i32).clamp(self.first_year, self.last_year)
    }

    /// The read-out for a year: a row for each series that has the year.
    pub fn hover(&self, l: &Layout, year: i32) -> Option<Hover> {
        let (top, _) = self.y_ticks();
        let mut rows: Vec<HoverRow> = self
            .series
            .iter()
            .filter_map(|s| {
                let p = s.points.iter().find(|p| p.year == year)?;
                Some(HoverRow {
                    colour: s.colour.clone(),
                    label: s.label.clone(),
                    value: p.value.clone(),
                    detail: p.detail.clone(),
                    x: self.x_of(l, year as f64),
                    // a value the scale cannot place is read at the foot of the plot
                    y: self.y_of(l, top, p.y).unwrap_or(l.pad_t + l.plot_h()),
                    band: false,
                })
            })
            .collect();
        // a band: its two ends for the year, after the lines
        for a in &self.areas {
            if let Some(p) = a.points.iter().find(|p| p.year == year) {
                rows.push(HoverRow { colour: COLOUR_SCENARIO_BAND.to_string(), label: a.label.clone(), value: p.value.clone(), detail: String::new(), x: self.x_of(l, year as f64), y: l.pad_t + l.plot_h(), band: true });
            }
        }
        if rows.is_empty() {
            return None;
        }
        let notes = self.year_notes.iter().filter(|(y, _)| *y == year).map(|(_, n)| n.clone()).collect();
        Some(Hover { year, x: self.x_of(l, year as f64), rows, notes })
    }

    /// The drawing: the elements inside an `<svg>` whose `viewBox` is
    /// `0 0 w h`. Grid and axes are recessive; the lines are 2 units wide
    /// with round ends; each year's segment, from the year before, takes
    /// that year's style.
    pub fn svg_body(&self, l: &Layout, t: &T) -> String {
        use std::fmt::Write;
        let mut s = String::with_capacity(16 * 1024);
        let (top, y_ticks) = self.y_ticks();
        let (x0, x1, y0, y1) = (l.pad_l, l.pad_l + l.plot_w(), l.pad_t, l.pad_t + l.plot_h());
        let small = l.font - 1.0;

        // the periods: alternate washes, with their years at the top (a
        // label that would run into the one before it is left out: the
        // periods are listed under the chart)
        let mut last_label_end = f64::NEG_INFINITY;
        for (i, b) in self.bands.iter().enumerate() {
            let (a, z) = (self.x_of(l, b.from as f64 - 0.5).max(x0), self.x_of(l, b.to as f64 + 0.5).min(x1));
            if i % 2 == 0 {
                let _ = write!(s, "<rect x=\"{a:.1}\" y=\"{y0:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#f3f3f3\"/>", z - a, y1 - y0);
            }
            let half = b.label.chars().count() as f64 * small * 0.3;
            if (a + z) / 2.0 - half < last_label_end + 4.0 {
                continue;
            }
            last_label_end = (a + z) / 2.0 + half;
            let _ = write!(
                s,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{small}\" fill=\"#555555\" text-anchor=\"middle\">{}</text>",
                (a + z) / 2.0,
                y0 - 7.0,
                esc(&b.label)
            );
        }
        // the grid and the labels of the vertical axis
        for v in &y_ticks {
            let Some(y) = self.y_of(l, top, *v) else {
                continue;
            };
            let _ = write!(s, "<line x1=\"{x0:.1}\" y1=\"{y:.1}\" x2=\"{x1:.1}\" y2=\"{y:.1}\" stroke=\"#e2e2e2\" stroke-width=\"1\"/>");
            let _ = write!(
                s,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{small}\" fill=\"#555555\" text-anchor=\"end\">{}</text>",
                x0 - 6.0,
                y + small * 0.35,
                esc(&self.tick_label(*v, top, t))
            );
        }
        // the horizontal axis and its years
        let _ = write!(s, "<line x1=\"{x0:.1}\" y1=\"{y1:.1}\" x2=\"{x1:.1}\" y2=\"{y1:.1}\" stroke=\"#9a9a9a\" stroke-width=\"1\"/>");
        for year in self.x_ticks(l) {
            let x = self.x_of(l, year as f64);
            let _ = write!(s, "<line x1=\"{x:.1}\" y1=\"{y1:.1}\" x2=\"{x:.1}\" y2=\"{:.1}\" stroke=\"#9a9a9a\" stroke-width=\"1\"/>", y1 + 4.0);
            let _ = write!(s, "<text x=\"{x:.1}\" y=\"{:.1}\" font-size=\"{small}\" fill=\"#555555\" text-anchor=\"middle\">{year}</text>", y1 + 5.0 + small);
        }
        // the markers' ticks, inside the plot at its foot
        for year in &self.ticks {
            let x = self.x_of(l, *year as f64);
            let _ = write!(s, "<line x1=\"{x:.1}\" y1=\"{:.1}\" x2=\"{x:.1}\" y2=\"{y1:.1}\" stroke=\"#555555\" stroke-width=\"1\"/>", y1 - 7.0);
        }
        // the shaded bands, under the lines: up along the high end, back along the low end; a
        // value the scale cannot place (the 0 of the start, on the logarithmic scale) is left out
        for area in &self.areas {
            let place = |year: i32, value: f64| Some((self.x_of(l, year as f64), self.y_of(l, top, value)?));
            let zero = area.zero_at.and_then(|year| place(year, 0.0));
            let high: Vec<(f64, f64)> = area.points.iter().filter_map(|p| place(p.year, p.high)).collect();
            let low: Vec<(f64, f64)> = area.points.iter().filter_map(|p| place(p.year, p.low)).collect();
            if high.len() < 2 || low.len() != high.len() {
                continue;
            }
            let mut path = String::new();
            for (i, (x, y)) in zero.iter().chain(&high).chain(low.iter().rev()).enumerate() {
                let _ = write!(path, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
            }
            let _ = write!(s, "<path class=\"area\" d=\"{path}Z\" fill=\"{}\" fill-opacity=\"{SCENARIO_BAND_OPACITY}\" stroke=\"none\"/>", safe_colour(&area.colour));
        }
        // the lines: runs of segments of one style; the sum last, on top
        let mut order: Vec<&Series> = self.series.iter().filter(|s| !s.strong).collect();
        order.extend(self.series.iter().filter(|s| s.strong));
        for series in order {
            let colour = safe_colour(&series.colour);
            let width = if series.strong { 2.6 } else { 2.0 };
            let placed: Vec<(usize, f64, f64)> =
                series.points.iter().enumerate().filter_map(|(i, p)| Some((i, self.x_of(l, p.year as f64), self.y_of(l, top, p.y)?))).collect();
            let mut joined = vec![false; series.points.len()];
            // a series that is 0 by its definition a year before its first point: the line starts there
            if let (Some(zero), Some((0, bx, by))) = (series.zero_at.and_then(|year| Some((self.x_of(l, year as f64), self.y_of(l, top, 0.0)?))), placed.first().copied()) {
                let _ = write!(
                    s,
                    "<path d=\"M{:.1} {:.1}L{bx:.1} {by:.1}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"{width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                    zero.0, zero.1
                );
                joined[0] = true;
            }
            let mut path = String::new();
            let mut path_kind: Option<LineKind> = None;
            let flush = |s: &mut String, path: &mut String, kind: Option<LineKind>| {
                if let (false, Some(kind)) = (path.is_empty(), kind) {
                    let _ = write!(
                        s,
                        "<path d=\"{path}\" fill=\"none\" stroke=\"{colour}\" stroke-width=\"{width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{}/>",
                        kind.stroke()
                    );
                }
                path.clear();
            };
            for pair in placed.windows(2) {
                let ((i, ax, ay), (j, bx, by)) = (pair[0], pair[1]);
                // no segment across a row without a value, or across a
                // value the scale cannot place
                if j != i + 1 || !series.points[j].joins {
                    flush(&mut s, &mut path, path_kind);
                    path_kind = None;
                    continue;
                }
                let kind = series.points[j].kind;
                if path_kind != Some(kind) {
                    flush(&mut s, &mut path, path_kind);
                    path_kind = Some(kind);
                    let _ = write!(path, "M{ax:.1} {ay:.1}");
                }
                let _ = write!(path, "L{bx:.1} {by:.1}");
                joined[i] = true;
                joined[j] = true;
            }
            flush(&mut s, &mut path, path_kind);
            // a point with no segment, and every point of a short series: a
            // small disc with a ring in the surface's colour
            let all = series.points.len() <= 16;
            for (i, x, y) in &placed {
                if all || !joined[*i] {
                    let _ = write!(s, "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{}\" fill=\"{colour}\" stroke=\"#ffffff\" stroke-width=\"1.5\"/>", if all { 3.2 } else { 2.6 });
                }
            }
        }
        s
    }

    /// The drawing of the read-out: the line of the year and a ring on each
    /// point (drawn over the chart, in the same units).
    pub fn svg_hover(&self, l: &Layout, hover: &Hover) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        let _ = write!(
            s,
            "<line x1=\"{x:.1}\" y1=\"{:.1}\" x2=\"{x:.1}\" y2=\"{:.1}\" stroke=\"#555555\" stroke-width=\"1\"/>",
            l.pad_t,
            l.pad_t + l.plot_h(),
            x = hover.x
        );
        for row in hover.rows.iter().filter(|row| !row.band) {
            let _ = write!(s, "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4.5\" fill=\"{}\" stroke=\"#ffffff\" stroke-width=\"2\"/>", row.x, row.y, safe_colour(&row.colour));
        }
        s
    }
}

/// A line of a legend: a sample of a line, and its words.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendItem {
    pub colour: String,
    pub kind: LineKind,
    pub label: String,
    /// Not a line: a shaded band (its sample is a block of the band's wash).
    pub band: bool,
}

impl LegendItem {
    /// The item of a line.
    pub fn line(colour: String, kind: LineKind, label: String) -> Self {
        LegendItem { colour, kind, label, band: false }
    }

    /// The items of a chart: its lines, each drawn solid, then its bands.
    pub fn of_chart(chart: &Chart) -> Vec<LegendItem> {
        let lines = chart.series.iter().map(|s| LegendItem::line(s.colour.clone(), LineKind::Solid, s.label.clone()));
        lines.chain(chart.areas.iter().map(|a| LegendItem { colour: a.colour.clone(), kind: LineKind::Solid, label: a.label.clone(), band: true })).collect()
    }

    /// The sample as SVG elements, `width` units long, at (`x`, `y`): a line in its style, or a block of the band's wash.
    pub fn sample(&self, x: f64, y: f64, width: f64) -> String {
        if self.band {
            format!("<rect x=\"{x:.1}\" y=\"{:.1}\" width=\"{width:.1}\" height=\"7\" fill=\"{}\" fill-opacity=\"{SCENARIO_BAND_OPACITY}\"/>", y - 3.5, safe_colour(&self.colour))
        } else {
            sample_svg(&self.colour, self.kind, x, y, width)
        }
    }
}

/// The sample of a line as SVG elements, `width` units long, at (`x`, `y`).
pub fn sample_svg(colour: &str, kind: LineKind, x: f64, y: f64, width: f64) -> String {
    format!(
        "<line x1=\"{x:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"{}\" stroke-width=\"2.2\" stroke-linecap=\"round\"{}/>",
        x + width,
        safe_colour(colour),
        kind.stroke()
    )
}

/// Break a text into lines of at most `max` characters, at spaces.
pub fn wrap(text: &str, max: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut len = 0;
    // at spaces only: a no-break space keeps its two words together
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        let n = word.chars().count();
        if len > 0 && len + 1 + n > max {
            lines.push(std::mem::take(&mut line));
            len = 0;
        }
        if len > 0 {
            line.push(' ');
            len += 1;
        }
        line.push_str(word);
        len += n;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// What the exported picture carries around the drawing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Export {
    pub title: String,
    /// Under the title: what is counted, the territory, a fixed line.
    pub lead: Vec<String>,
    pub legend: Vec<LegendItem>,
    /// The styles of the lines with the file's words, one to a row.
    pub styles: Vec<LegendItem>,
    /// Under the legend: the periods, the file's notes.
    pub notes: Vec<String>,
    pub source: String,
    /// The signature and the version stamp.
    pub signature: String,
}

/// The exported picture as one SVG document: the title, the lead, the
/// drawing, the legend with the names of the territories or classes, the
/// notes, a source line and the signature. Returns the document and its
/// width and height in CSS pixels.
pub fn export_svg(chart: &Chart, e: &Export, t: &T) -> (String, f64, f64) {
    use std::fmt::Write;
    let l = Layout::WIDE;
    let (w, margin) = (l.w + 40.0, 20.0);
    let per_line = 138;
    let mut body = String::with_capacity(24 * 1024);
    let mut y = 34.0;
    let _ = write!(body, "<text x=\"{margin}\" y=\"{y}\" font-size=\"18\" font-weight=\"650\" fill=\"{INK}\">{}</text>", esc(&e.title));
    for line in e.lead.iter().flat_map(|p| wrap(p, per_line)) {
        y += 18.0;
        let _ = write!(body, "<text x=\"{margin}\" y=\"{y}\" font-size=\"12.5\" fill=\"#333333\">{}</text>", esc(&line));
    }
    y += 12.0;
    let _ = write!(body, "<svg x=\"{margin}\" y=\"{y}\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">{}</svg>", l.w, l.h, l.w, l.h, chart.svg_body(&l, t));
    y += l.h + 8.0;
    // the legend: as many to a row as fit
    let mut x = margin;
    for item in &e.legend {
        let width = 34.0 + item.label.chars().count() as f64 * 6.6 + 18.0;
        if x > margin && x + width > w - margin {
            x = margin;
            y += 19.0;
        }
        let _ = write!(body, "{}", item.sample(x, y + 8.0, 26.0));
        let _ = write!(body, "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12.5\" fill=\"{INK}\">{}</text>", x + 33.0, y + 12.0, esc(&item.label));
        x += width;
    }
    y += 24.0;
    for item in &e.styles {
        let _ = write!(body, "{}", item.sample(margin, y + 8.0, 26.0));
        for line in wrap(&item.label, per_line) {
            let _ = write!(body, "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11.5\" fill=\"#333333\">{}</text>", margin + 33.0, y + 12.0, esc(&line));
            y += 16.0;
        }
        y += 3.0;
    }
    for line in e.notes.iter().flat_map(|p| wrap(p, per_line + 8)) {
        y += 16.0;
        let _ = write!(body, "<text x=\"{margin}\" y=\"{y}\" font-size=\"11.5\" fill=\"#444444\">{}</text>", esc(&line));
    }
    y += 8.0;
    for line in wrap(&e.source, per_line + 8) {
        y += 16.0;
        let _ = write!(body, "<text x=\"{margin}\" y=\"{y}\" font-size=\"11.5\" fill=\"#444444\">{}</text>", esc(&line));
    }
    y += 22.0;
    let _ = write!(body, "<text x=\"{margin}\" y=\"{y}\" font-size=\"11.5\" fill=\"#555555\" letter-spacing=\"0.2\">{}</text>", esc(&e.signature));
    let h = (y + 18.0).ceil();
    let doc = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" font-family=\"system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif\"><rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>{body}</svg>"
    );
    (doc, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::EN;
    use std::path::PathBuf;

    /// The charts in French: the names of the territories and of the classes, the statuses of the
    /// read-out and the lines of the periods are the file's own French; the numbers, the percentages
    /// and the axis are written the French way; the drawing itself is the English one.
    #[test]
    fn the_charts_in_french() {
        use crate::i18n::{fr, register_data_texts, NNBSP};
        let v = values();
        register_data_texts(&v.fr);
        let t = fr();
        let (a_fr, a_en) = (long_record(&v, None, false, None, Lang::Fr), long_record(&v, None, false, None, Lang::En));
        assert_eq!(a_fr.series.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["les 82 ensemble", "l'île de Montréal", "Laval", "la couronne"]);
        let l = Layout::WIDE;
        let h = a_fr.hover(&l, 1958).unwrap();
        assert_eq!((h.rows[0].value.as_str(), h.rows[0].detail.as_str()), (format!("441{NNBSP}461").as_str(), "estimation d'après des nombres publiés pour un territoire plus vaste"));
        // the same points, the same styles: only the words differ
        for (f, e) in a_fr.series.iter().zip(&a_en.series) {
            assert!(f.points.iter().zip(&e.points).all(|(p, q)| (p.year, p.y, p.kind, p.joins) == (q.year, q.y, q.kind, q.joins)));
        }
        let (top, _) = a_fr.y_ticks();
        assert_eq!((a_fr.tick_label(500_000.0, top, t), a_fr.tick_label(2_500_000.0, top, t)), (format!("500{NNBSP}k"), format!("2,5{NNBSP}M")));
        assert_eq!((a_en.tick_label(500_000.0, top, &EN), a_en.tick_label(2_500_000.0, top, &EN)), ("500K".to_string(), "2.5M".to_string()));
        let b = fuel_shares(&v, "all82", t);
        assert_eq!(b.series.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["hybrides (y compris rechargeables)", "électriques à batterie"]);
        let h = b.hover(&l, 2025).unwrap();
        assert_eq!(h.rows.iter().map(|r| (r.value.clone(), r.detail.clone())).collect::<Vec<_>>(), vec![(format!("5,68{NNBSP}%"), format!("146{NNBSP}309")), (format!("5,89{NNBSP}%"), format!("151{NNBSP}805"))]);
        assert_eq!(h.notes, [format!("carburant{NNBSP}: publié par région{NNBSP}; par municipalité, répartition de 2024 ajustée aux nombres régionaux publiés de 2025")]);
        let (top, _) = b.y_ticks();
        assert_eq!(b.tick_label(top, top, t), format!("6{NNBSP}%"));
        let c = rates(&v, 0, t).unwrap();
        assert_eq!(c.series[0].label, "Tous les véhicules");
        assert!(c.series.iter().all(|s| s.points.iter().all(|p| !p.value.contains('.'))));
        assert_eq!(rate_label("automobiles_light_trucks_personal_use_per_1000", t), "Automobiles et camions légers, promenade (usage personnel)");
        // W16: the read-out's other columns under their French labels, never under the columns' names
        assert_eq!(c.year_notes.iter().find(|(y, _)| *y == 2025).map(|(_, n)| n.as_str()), Some(format!("Habitants au 1er juillet{NNBSP}: 2{NNBSP}172{NNBSP}259").as_str()));
        let census = rates(&v, 3, t).unwrap();
        let notes: Vec<&str> = census.year_notes.iter().filter(|(y, _)| *y == 2021).map(|(_, n)| n.as_str()).collect();
        assert_eq!(notes, vec![format!("Population au recensement{NNBSP}: 1{NNBSP}762{NNBSP}949"), format!("Automobiles et camions légers{NNBSP}: 750{NNBSP}071")]);
        for i in 0..v.per_1000_residents.series.len() {
            for (_, n) in &rates(&v, i, t).unwrap().year_notes {
                assert!(!n.contains('_') && !["residents july 1", "population census", "automobiles light trucks"].iter().any(|raw| n.contains(raw)), "« {n} »");
            }
        }
        let d = model(&v, false, t);
        assert_eq!(d.series.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["points sur la carte selon le modèle", "essence, diésel et autres", "hybrides (y compris rechargeables)", "électriques à batterie", "véhicules ajoutés après 2025 et toujours immatriculés (un scénario)"]);
        assert_eq!(a_fr.svg_body(&l, t).replace(&format!("{NNBSP}k"), "K").replace(&format!("{NNBSP}M"), "M").replace(',', "."), a_en.svg_body(&l, &EN));
    }

    fn data_file(name: &str) -> Vec<u8> {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {name}: {e}"))
    }

    fn values() -> Values {
        serde_json::from_slice(&data_file("values.json")).unwrap()
    }

    /// The same numbers read from the file without the app's structures.
    fn raw() -> serde_json::Value {
        serde_json::from_slice(&data_file("values.json")).unwrap()
    }

    #[test]
    fn the_styles_follow_the_statuses_of_the_file() {
        let v = values();
        let mut seen: Vec<(String, LineKind)> = Vec::new();
        for part in PARTS {
            let s = v.part_series(part).unwrap();
            for status in &s.status {
                let kind = status_kind(status).unwrap_or_else(|| panic!("a status of the file has no style: « {status} » ({part})"));
                if !seen.iter().any(|(st, _)| st == status) {
                    seen.push((status.clone(), kind));
                }
            }
        }
        for (status, kind) in &seen {
            println!("{kind:?}: « {status} »");
        }
        // the rule, word by word: a model or an interpolation is dotted, an estimate dashed, a count solid
        for (status, kind) in &seen {
            let expect = if status.contains("model") || status.contains("interpolated") {
                LineKind::Dotted
            } else if status.contains("estimate") {
                LineKind::Dashed
            } else {
                LineKind::Solid
            };
            assert_eq!(*kind, expect, "{status}");
        }
        assert_eq!(seen.len(), 10, "the statuses of the four territories");
        assert_eq!(status_kind("something else"), None);
        // each point of the chart carries the style of its year's status in the file
        let chart = long_record(&v, None, false, None, Lang::En);
        let raw = raw();
        let mut compared = 0;
        for (series, part) in chart.series.iter().zip(PARTS) {
            let status = raw["by_year"][part]["status"].as_array().unwrap();
            for (p, st) in series.points.iter().zip(status) {
                assert_eq!(Some(p.kind), status_kind(st.as_str().unwrap()));
                assert_eq!(p.detail, st.as_str().unwrap());
                compared += 1;
            }
        }
        println!("styles: {compared} year-and-territory pairs carry the style of their status in values.json");
        // the 82 together against the video's own strip (the file's « strip_line »)
        let strip = &v.by_year.status_wording.strip_line;
        let differ: Vec<i32> = v
            .by_year
            .years
            .iter()
            .zip(&v.by_year.all82.status)
            .zip(strip)
            .filter(|((_, status), line)| {
                let of_strip = match line.as_str() {
                    "solid" => LineKind::Solid,
                    "long dashes" => LineKind::Dashed,
                    _ => LineKind::Dotted,
                };
                status_kind(status) != Some(of_strip)
            })
            .map(|((y, _), _)| *y)
            .collect();
        println!("the 82 together: the style by status differs from the video's strip line in {} year(s): {differ:?}", differ.len());
        assert!(differ.len() <= 1);
        // the three styles with the file's own words
        for (kind, words) in styles_in_the_file(&v) {
            println!("{kind:?}: {}", words.join(" · "));
            assert!(!words.is_empty());
        }
    }

    #[test]
    fn the_series_equal_values_json_point_for_point() {
        let v = values();
        let raw = raw();
        let ints = |x: &serde_json::Value| -> Vec<Option<f64>> { x.as_array().unwrap().iter().map(|n| n.as_f64()).collect() };

        // (a) the long record, with a municipality as a fifth line
        let chart = long_record(&v, Some("58227"), true, None, Lang::En);
        assert_eq!(chart.series.len(), 5);
        let years: Vec<i64> = raw["by_year"]["years"].as_array().unwrap().iter().map(|y| y.as_i64().unwrap()).collect();
        let mut n = 0;
        for (series, part) in chart.series.iter().zip(PARTS) {
            assert_eq!(series.label, raw["by_year"][part]["territory"].as_str().unwrap());
            assert_eq!(series.label, raw["territories"][part].as_str().unwrap());
            let values = ints(&raw["by_year"][part]["values"]);
            assert_eq!(series.points.len(), 127);
            for ((p, y), value) in series.points.iter().zip(&years).zip(&values) {
                assert_eq!((p.year as i64, Some(p.y)), (*y, *value));
                assert_eq!(p.value, group_digits(value.unwrap() as i64, ","));
                n += 1;
            }
        }
        let muni = &chart.series[4];
        assert_eq!(muni.label, "Longueuil");
        let m_years = raw["by_municipality"]["years"].as_array().unwrap();
        let m_values = ints(&raw["by_municipality"]["values"]["58227"]);
        assert_eq!(muni.points.len(), 14);
        for ((p, y), value) in muni.points.iter().zip(m_years).zip(&m_values) {
            assert_eq!((p.year as i64, Some(p.y)), (y.as_i64().unwrap(), *value));
            assert_eq!(p.detail, if p.year <= 2022 { EN.src_muni_open } else { EN.src_muni_released });
            n += 1;
        }
        // a municipality without a row in some years: only the years that have one
        let cadieux = long_record(&v, Some("71095"), false, None, Lang::En);
        assert_eq!(cadieux.series[4].points.iter().map(|p| (p.year, p.y)).collect::<Vec<_>>(), vec![(2023, 45.0), (2024, 76.0)]);
        // one without any row: no fifth line; an unknown code: none either
        assert_eq!(long_record(&v, Some("66092"), false, None, Lang::En).series.len(), 4);
        assert_eq!(long_record(&v, Some("99999"), false, None, Lang::En).series.len(), 4);
        println!("(a) the long record: {n} points equal values.json (4 territories x 127 years, and Longueuil's 14 counts)");

        // (b) the fuel classes, for each part
        let f_years = raw["fuel"]["years"].as_array().unwrap();
        let mut n = 0;
        for part in PARTS {
            let chart = fuel_shares(&v, part, &EN);
            assert_eq!(chart.series.len(), 2);
            for (series, class) in chart.series.iter().zip(["hybrid", "bev"]) {
                assert_eq!(series.label, raw["fuel"]["classes"][class]["legend"].as_str().unwrap());
                assert_eq!(series.colour, raw["fuel"]["classes"][class]["colour"].as_str().unwrap());
                let share = ints(&raw["fuel"]["by_part"][part]["share"][class]);
                let vehicles = ints(&raw["fuel"]["by_part"][part]["vehicles"][class]);
                assert_eq!(series.points.len(), 15);
                for (i, p) in series.points.iter().enumerate() {
                    assert_eq!(p.year as i64, f_years[i].as_i64().unwrap());
                    assert_eq!(p.y, share[i].unwrap() * 100.0);
                    assert_eq!(p.detail, group_digits(vehicles[i].unwrap().round() as i64, ","));
                    n += 1;
                }
            }
            // the read-out's line of each year is the line of its period in the file
            for (y, note) in &chart.year_notes {
                let period = raw["fuel"]["periods"].as_array().unwrap().iter().find(|p| p["from"].as_i64().unwrap() <= *y as i64 && *y as i64 <= p["to"].as_i64().unwrap()).unwrap();
                assert_eq!(note, period["line_on_the_frame"].as_str().unwrap());
            }
            assert_eq!(chart.year_notes.len(), 15);
            assert_eq!(chart.bands.len(), raw["fuel"]["periods"].as_array().unwrap().len());
        }
        println!("(b) the fuel classes: {n} points equal values.json (4 parts x 2 classes x 15 years: share x 100, and the count as a whole number)");

        // (c) vehicles per 1,000 residents: each table on its own
        let tables = raw["per_1000_residents"]["series"].as_array().unwrap();
        let mut n = 0;
        for (i, table) in tables.iter().enumerate() {
            let chart = rates(&v, i, &EN).unwrap();
            let columns: Vec<&String> = table["columns"].as_object().unwrap().keys().filter(|k| k.contains("per_1000")).collect();
            assert_eq!(chart.series.len(), columns.len(), "table {i}");
            // the columns of rates in the order the table's source line lists them
            let listed: Vec<&str> = table["source"].as_str().unwrap().split_once(": columns ").unwrap().1.split(", ").filter(|c| c.contains("per_1000")).collect();
            assert_eq!(listed.len(), columns.len(), "table {i}");
            for (series, name) in chart.series.iter().zip(&listed) {
                let name = name.to_string();
                // the label is the interface's text for the column; no column of the file is without one
                assert!(EN.rate_labels.iter().any(|(column, _)| *column == name), "the column « {name} » of values.json has no label in the interface's table");
                assert_eq!(series.label, rate_label(&name, &EN), "{name}");
                println!("    {name} -> « {} »", series.label);
                let column = ints(&table["columns"][&name]);
                let t_years = table["years"].as_array().unwrap();
                let expect: Vec<(i64, f64)> = t_years.iter().zip(&column).filter_map(|(y, x)| Some((y.as_i64().unwrap(), (*x)?))).collect();
                assert_eq!(series.points.iter().map(|p| (p.year as i64, p.y)).collect::<Vec<_>>(), expect, "{name}");
                n += expect.len();
            }
            println!("(c) table {i}: {} · {}: {} column(s)", table["territory"].as_str().unwrap(), table["residents"].as_str().unwrap(), chart.series.len());
        }
        assert!(rates(&v, tables.len(), &EN).is_none());
        // the read-out of a year names what the rate is made of, from the table's other columns
        let census = rates(&v, 3, &EN).unwrap();
        let notes: Vec<&str> = census.year_notes.iter().filter(|(y, _)| *y == 2021).map(|(_, n)| n.as_str()).collect();
        // W16: under their labels, never under the columns' names
        assert_eq!(notes, vec!["Population, census: 1,762,949", "Automobiles and light trucks: 750,071"]);
        assert_eq!(tables[3]["columns"]["population_census"][1].as_i64(), Some(1_762_949));
        assert_eq!(tables[3]["columns"]["automobiles_light_trucks"][1].as_i64(), Some(750_071));
        let island = rates(&v, 0, &EN).unwrap();
        assert_eq!(island.year_notes.iter().find(|(y, _)| *y == 2025).map(|(_, n)| n.as_str()), Some("Residents, July 1: 2,172,259"));
        // W16: no note of any table shows a column's own name (underscores or spaces)
        for i in 0..tables.len() {
            let c = rates(&v, i, &EN).unwrap();
            for name in ["residents_july_1", "population_census", "automobiles_light_trucks"] {
                assert!(c.year_notes.iter().all(|(_, n)| !n.contains(name) && !n.contains(&column_label(name))), "table {i}: « {name} » in the read-out");
            }
        }
        println!("(c) vehicles per 1,000 residents: {n} points equal values.json ({} tables)", tables.len());

        // (d) the model after 2025
        let chart = model(&v, false, &EN);
        let d = &raw["model_after_2025"]["dots_in_the_picture"];
        let mut n = 0;
        for (series, key) in chart.series.iter().zip(["remaining", "remaining_other", "remaining_hybrid", "remaining_bev"]) {
            let column = ints(&d[key]);
            assert_eq!(series.points.len(), 42);
            for ((p, y), value) in series.points.iter().zip(d["years"].as_array().unwrap()).zip(&column) {
                assert_eq!((p.year as i64, Some(p.y)), (y.as_i64().unwrap(), *value));
                n += 1;
            }
        }
        assert_eq!((chart.first_year, chart.last_year), (2025, 2066));
        println!("(d) the model after 2025: {n} points equal values.json (the total and 3 classes x 42 year ends)");
    }

    /// The scenario of vehicles added after 2025 on the chart of the model: its line and its band
    /// are the file's numbers, each the whole number nearest; the read-out gives the central value
    /// and the band's two ends; the three numbers of its line are read in the file.
    #[test]
    fn the_scenario_equals_values_json() {
        use crate::i18n::{fr, register_data_texts, NNBSP};
        let v = values();
        let raw = raw();
        let sc = &raw["model_after_2025"]["additions_scenario"];
        let floats = |x: &serde_json::Value| -> Vec<f64> { x.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect() };
        let years: Vec<i64> = sc["years"].as_array().unwrap().iter().map(|y| y.as_i64().unwrap()).collect();
        assert_eq!(years, (2026..=2066).collect::<Vec<i64>>());
        let (central, low, high) = (floats(&sc["added_and_still_registered"]["central"]), floats(&sc["added_and_still_registered"]["low"]), floats(&sc["added_and_still_registered"]["high"]));
        let l = Layout::WIDE;
        for log in [false, true] {
            let chart = model(&v, log, &EN);
            // the four lines of before, unchanged, then the scenario's line; one band
            assert_eq!(chart.series.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["dots in the model’s picture", "gasoline, diesel and other", "hybrid (incl. plug-in)", "battery-electric", sc["label"].as_str().unwrap()]);
            assert_eq!(chart.series[4].label, "vehicles added after 2025 and still registered (a scenario)");
            let line = &chart.series[4];
            assert_eq!((line.colour.as_str(), line.strong, line.zero_at), ("#8a4fbf", false, Some(2025)));
            assert_eq!(line.points.len(), 41);
            for ((p, y), x) in line.points.iter().zip(&years).zip(&central) {
                assert_eq!((p.year as i64, p.y, p.kind), (*y, *x, LineKind::Solid));
                assert_eq!(p.value, group_digits(x.round() as i64, ","));
            }
            assert_eq!(chart.areas.len(), 1);
            let band = &chart.areas[0];
            assert_eq!((band.label.as_str(), band.colour.as_str(), band.zero_at), ("between the lowest and the highest year counted, 2012–2024", "#8a4fbf", Some(2025)));
            assert_eq!(band.points.len(), 41);
            for (((p, y), lo), hi) in band.points.iter().zip(&years).zip(&low).zip(&high) {
                assert_eq!((p.year as i64, p.low, p.high), (*y, *lo, *hi));
                assert_eq!(p.value, format!("{} – {}", group_digits(lo.round() as i64, ","), group_digits(hi.round() as i64, ",")));
                assert!(p.low < p.high);
            }
            // the read-out of 2033: the five lines, then the band's two ends, as whole numbers
            let h = chart.hover(&l, 2033).unwrap();
            assert_eq!(h.rows.len(), 6);
            assert_eq!((h.rows[0].value.as_str(), h.rows[4].value.as_str(), h.rows[5].value.as_str()), ("1,242,422", "1,337,585", "1,118,072 – 1,445,021"));
            assert_eq!((h.rows[4].label.as_str(), h.rows[5].label.as_str()), (line.label.as_str(), band.label.as_str()));
            assert!(h.rows[5].band && h.rows[..5].iter().all(|r| !r.band));
            assert_eq!(chart.svg_hover(&l, &h).matches("<circle").count(), 5);
            // the two traces cross between the ends of 2032 and 2033 (the file's numbers)
            let at = |year: i32| (chart.series[0].points.iter().find(|p| p.year == year).unwrap().y, line.points.iter().find(|p| p.year == year).unwrap().y);
            assert!(at(2032).1 < at(2032).0 && at(2033).1 > at(2033).0);
            // the end of 2025 is not a year of the scenario's table: no row for it in the read-out
            let h = chart.hover(&l, 2025).unwrap();
            assert_eq!(h.rows.len(), 4);
            assert_eq!(chart.hover(&l, 2066).unwrap().rows[4].value, "2,677,482");
            assert_eq!((chart.first_year, chart.last_year), (2025, 2066));
        }
        println!("the scenario: 41 year ends x (the central trace and the two ends of its band) equal values.json; read-out of 2033: 1,337,585 and 1,118,072 – 1,445,021");
        // the line of the three numbers added each year: the file's sentence with the file's numbers
        let s = v.model_after_2025.additions_scenario.as_ref().unwrap();
        let each = &sc["added_each_year"];
        assert_eq!((each["central"].as_f64(), each["low"].as_i64(), each["high"].as_i64()), (Some(183932.462), Some(153_747), Some(198_706)));
        assert_eq!((s.added_each_year.central, s.added_each_year.low, s.added_each_year.high), (183932.462, 153_747.0, 198_706.0));
        assert_eq!(
            scenario_rates_line(s, &EN),
            "Vehicles added each year in the scenario: 183,932 (the average counted in 2012–2024); band: 153,747 (the lowest year, 2020) to 198,706 (the highest year, 2015)."
        );
        for digits in ["183,932", "153,747", "198,706"] {
            assert!(!s.rates_line.contains(digits), "a number of the line is typed in the file's sentence");
        }
        assert_eq!(s.fixed_line, "A scenario, not a forecast: vehicles added each year at the average counted in 2012–2024, leaving at the model's rates.");
        assert_eq!(s.traces_note, "Both traces follow vehicles under 40 years of age; the two traces are not added together.");
        // in French: the file's French, typeset, with the numbers written the French way
        register_data_texts(&v.fr);
        let t = fr();
        assert_eq!(
            scenario_rates_line(s, t),
            format!("Véhicules ajoutés chaque année dans le scénario{NNBSP}: 183{NNBSP}932 (la moyenne dénombrée de 2012 à 2024){NNBSP}; fourchette{NNBSP}: de 153{NNBSP}747 (l'année la plus basse, 2020) à 198{NNBSP}706 (l'année la plus haute, 2015).")
        );
        assert_eq!(t.d(&s.fixed_line), format!("Un scénario, non une prévision{NNBSP}: des véhicules ajoutés chaque année à la moyenne dénombrée de 2012 à 2024, qui quittent aux taux du modèle."));
        assert_eq!(t.d(&s.traces_note), format!("Les deux tracés suivent des véhicules de moins de 40 ans{NNBSP}; les deux tracés ne sont pas additionnés."));
        let d = model(&v, false, t);
        assert_eq!(d.areas[0].label, "entre l'année la plus basse et l'année la plus haute dénombrées, 2012–2024");
        let h = d.hover(&l, 2033).unwrap();
        assert_eq!((h.rows[4].value.clone(), h.rows[5].value.clone()), (format!("1{NNBSP}337{NNBSP}585"), format!("1{NNBSP}118{NNBSP}072 – 1{NNBSP}445{NNBSP}021")));
        // none of the words ruled out, in either language, in any text of the scenario
        for text in [&s.label, &s.band_label, &s.fixed_line, &s.rates_line, &s.traces_note, &EN.chart_d_title.to_string(), &EN.m.model_scenario.to_string()] {
            let lower = format!(" {} ", text.to_lowercase());
            assert!(!lower.contains("projection") && !lower.contains("expected") && !lower.contains(" will "), "{text}");
        }
        for text in [t.d(&s.label).into_owned(), t.d(&s.band_label).into_owned(), t.d(&s.fixed_line).into_owned(), t.d(&s.rates_line).into_owned(), t.d(&s.traces_note).into_owned(), t.chart_d_title.to_string(), t.m.model_scenario.to_string()] {
            let lower = text.to_lowercase();
            assert!(!lower.contains("projection") && !lower.contains("prévu"), "{text}");
        }
        assert_eq!(EN.chart_d_title, "After 2025: the vehicles of 2025 that remain, and a scenario of vehicles added");
        assert_eq!(t.chart_d_title, format!("Après 2025{NNBSP}: les véhicules de 2025 qui restent, et un scénario de véhicules ajoutés"));
    }

    /// The two traces are never added: no series or band of the chart is their sum, at any year
    /// end, for any of the three numbers added each year; no read-out and no exported picture
    /// holds a number of that sum; nothing is named a sum or a total.
    #[test]
    fn no_sum_of_the_two_traces() {
        let v = values();
        let s = v.model_after_2025.additions_scenario.as_ref().unwrap();
        let d = &v.model_after_2025.dots_in_the_picture;
        let remaining = |year: i32| d.years.iter().position(|y| *y == year).map(|i| d.remaining[i] as f64).unwrap();
        // the sums this test rules out (computed here only, to look for them). At the end of 2066
        // no vehicle of 2025 remains, so a « sum » there is the scenario's own number: that year
        // end cannot tell a sum from a trace and is left out of the search.
        let last = *s.years.last().unwrap();
        assert_eq!((last, remaining(last)), (2066, 0.0));
        assert!(s.years.iter().filter(|y| **y != last).all(|y| remaining(*y) > 100.0));
        let reg = &s.added_and_still_registered;
        let sums: Vec<Vec<f64>> = [&reg.central, &reg.low, &reg.high].iter().map(|trace| s.years.iter().zip(trace.iter()).map(|(&y, &x)| remaining(y) + x).collect()).collect();
        let l = Layout::WIDE;
        let mut looked = 0;
        for log in [false, true] {
            let chart = model(&v, log, &EN);
            assert_eq!((chart.series.len(), chart.areas.len()), (5, 1));
            let mut drawn: Vec<Vec<f64>> = chart.series.iter().map(|series| s.years.iter().map(|y| series.points.iter().find(|p| p.year == *y).map(|p| p.y).unwrap_or(f64::NAN)).collect()).collect();
            drawn.push(chart.areas[0].points.iter().map(|p| p.low).collect());
            drawn.push(chart.areas[0].points.iter().map(|p| p.high).collect());
            for (i, values) in drawn.iter().enumerate() {
                for sum in &sums {
                    let near = values.iter().zip(sum).zip(&s.years).filter(|((a, b), y)| **y != last && (**a - **b).abs() < 1.0).count();
                    assert_eq!(near, 0, "series {i} equals the sum of the two traces at {near} year end(s)");
                    looked += 1;
                }
            }
            for name in chart.series.iter().map(|x| &x.label).chain(chart.areas.iter().map(|a| &a.label)) {
                let lower = name.to_lowercase();
                assert!(!lower.contains("sum") && !lower.contains("total") && !lower.contains("together") && !lower.contains("fleet"), "{name}");
            }
            // the read-out of every year, and the exported picture with every text of the card
            let e = Export {
                title: EN.chart_d_title.into(),
                lead: vec![v.model_after_2025.fixed_line.clone(), s.fixed_line.clone()],
                legend: LegendItem::of_chart(&chart),
                notes: vec![scenario_rates_line(s, &EN), s.traces_note.clone()],
                ..Export::default()
            };
            let (doc, _, _) = export_svg(&chart, &e, &EN);
            assert_eq!(e.legend.len(), 6);
            assert!(e.legend[5].band && e.legend[..5].iter().all(|item| !item.band));
            assert!(doc.contains(&s.label) && doc.contains(&s.band_label) && doc.contains("183,932") && doc.contains("fill-opacity=\"0.2\""));
            for (k, &year) in s.years.iter().enumerate().filter(|(_, y)| **y != last) {
                let h = chart.hover(&l, year).unwrap();
                let read: String = h.rows.iter().map(|r| format!("{} {} {}", r.label, r.value, r.detail)).chain(h.notes.iter().cloned()).collect::<Vec<_>>().join(" | ");
                for sum in &sums {
                    let text = group_digits(sum[k].round() as i64, ",");
                    assert!(!read.contains(&text), "the read-out of {year} holds {text}");
                    assert!(!doc.contains(&text), "the exported picture holds {text}");
                    looked += 1;
                }
            }
        }
        println!("no sum of the two traces: {looked} comparisons (3 sums x 7 drawn series, and 3 sums x 40 read-outs and the exported picture, on both scales; the end of 2066, where no vehicle of 2025 remains, apart)");
    }

    /// The scenario on the two scales: on the linear scale its line and its band start from 0 at
    /// the end of 2025; on the logarithmic scale, where 0 has no place, they start at the end of 2026.
    #[test]
    fn the_scenario_on_the_logarithmic_scale() {
        let v = values();
        let l = Layout::WIDE;
        let lin = model(&v, false, &EN);
        let log = model(&v, true, &EN);
        let (top_lin, ticks_lin) = lin.y_ticks();
        assert_eq!((top_lin, ticks_lin.len()), (3_000_000.0, 7));
        let (top_log, ticks_log) = log.y_ticks();
        assert_eq!((top_log, ticks_log.len()), (10_000_000.0, 8));
        let foot = l.pad_t + l.plot_h();
        let (x25, x26) = (lin.x_of(&l, 2025.0), lin.x_of(&l, 2026.0));
        assert_eq!(x25, l.pad_l);
        let first = lin.series[4].points[0].y;
        let stroke = "stroke=\"#8a4fbf\"";
        // linear: one short path from (2025, 0) to the first point, and the band's outline starts at (2025, 0)
        let body = lin.svg_body(&l, &EN);
        let from_zero = format!("<path d=\"M{x25:.1} {foot:.1}L{x26:.1} {:.1}\" fill=\"none\" {stroke}", lin.y_of(&l, top_lin, first).unwrap());
        assert_eq!(body.matches(&from_zero).count(), 1, "{from_zero}");
        assert_eq!(body.matches("<path class=\"area\"").count(), 1);
        assert!(body.contains(&format!("<path class=\"area\" d=\"M{x25:.1} {foot:.1}L{x26:.1} ")));
        assert_eq!(body.matches(stroke).count(), 2);
        // logarithmic: 0 has no place; the line and the band start at the end of 2026
        assert_eq!(log.y_of(&l, top_log, 0.0), None);
        let body = log.svg_body(&l, &EN);
        assert_eq!(body.matches(stroke).count(), 1);
        let y26 = log.y_of(&l, top_log, first).unwrap();
        assert!(body.contains(&format!("<path d=\"M{x26:.1} {y26:.1}L")) && !body.contains(&format!("M{x25:.1} {foot:.1}L{x26:.1}")));
        let high26 = log.y_of(&l, top_log, log.areas[0].points[0].high).unwrap();
        assert!(body.contains(&format!("<path class=\"area\" d=\"M{x26:.1} {high26:.1}L")));
        // the band lies inside the plot on both scales, and the line inside the band
        for (chart, top) in [(&lin, top_lin), (&log, top_log)] {
            for (p, a) in chart.series[4].points.iter().zip(&chart.areas[0].points) {
                let (y, y_low, y_high) = (chart.y_of(&l, top, p.y).unwrap(), chart.y_of(&l, top, a.low).unwrap(), chart.y_of(&l, top, a.high).unwrap());
                assert!(l.pad_t <= y_high && y_high < y && y < y_low && y_low <= foot);
            }
        }
        // a chart without the scenario (a file written before it): the four lines of before, no band
        let mut old = v.clone();
        old.model_after_2025.additions_scenario = None;
        let chart = model(&old, false, &EN);
        assert_eq!((chart.series.len(), chart.areas.len()), (4, 0));
        assert!(!chart.svg_body(&l, &EN).contains("#8a4fbf"));
    }

    #[test]
    fn the_drawing() {
        let v = values();
        let markers: Markers = serde_json::from_slice(&data_file("markers.json")).unwrap();
        let l = Layout::WIDE;
        let chart = long_record(&v, None, false, Some(&markers), Lang::En);
        let (top, ticks) = chart.y_ticks();
        assert_eq!(top, 3_000_000.0);
        assert_eq!(ticks.len(), 7);
        assert_eq!(chart.tick_label(500_000.0, top, &EN), "500K");
        assert_eq!(chart.tick_label(2_500_000.0, top, &EN), "2.5M");
        assert_eq!(chart.x_of(&l, 1899.0), l.pad_l);
        assert_eq!(chart.x_of(&l, 2025.0), l.w - l.pad_r);
        assert_eq!(chart.year_at(&l, chart.x_of(&l, 1958.0) + 1.0), 1958);
        assert_eq!(chart.year_at(&l, 0.0), 1899);
        // W17: 37 ticks since the Métropolitaine is listed from 1960 in the application (it shared 1959 with the last streetcars)
        assert_eq!(chart.ticks.len(), 37);
        let h = chart.hover(&l, 1967).unwrap();
        assert_eq!(h.rows.len(), 4);
        assert_eq!(h.rows[0].label, "the 82 together");
        assert_eq!(h.notes.len(), 3);
        assert!(chart.hover(&l, 2030).is_none());
        let body = chart.svg_body(&l, &EN);
        assert!(body.contains("stroke-dasharray=\"7 4\"") && body.contains("stroke-dasharray=\"0.1 4.4\""));
        // the logarithmic scale: a value of 0 has no place, and the line starts at the first value of 1 or more
        let log = long_record(&v, None, true, None, Lang::En);
        let (top, ticks) = log.y_ticks();
        assert_eq!((top, ticks.len()), (10_000_000.0, 8));
        assert_eq!(log.y_of(&l, top, 0.0), None);
        assert_eq!(log.y_of(&l, top, 1.0), Some(l.pad_t + l.plot_h()));
        // the shares: a percentage axis
        let fuel = fuel_shares(&v, "all82", &EN);
        let (top, _) = fuel.y_ticks();
        assert_eq!(fuel.tick_label(top, top, &EN), "6\u{a0}%");
        assert_eq!(percent_text(0.05678161, &EN), "5.68\u{a0}%");
        assert_eq!(percent_text(0.00004968, &EN), "0.005\u{a0}%");
        let h = fuel.hover(&l, 2025).unwrap();
        assert_eq!(h.rows.iter().map(|r| (r.value.as_str(), r.detail.as_str())).collect::<Vec<_>>(), vec![("5.68\u{a0}%", "146,309"), ("5.89\u{a0}%", "151,805")]);
        assert_eq!(h.notes, vec![v.fuel_line(2025).unwrap().to_string()]);
        // the exported picture holds the title, the names, the source and the signature
        let e = Export {
            title: "T & <t>".into(),
            lead: vec!["lead".into()],
            legend: LegendItem::of_chart(&chart),
            styles: vec![LegendItem::line(INK.into(), LineKind::Dotted, "« a model »".into())],
            notes: vec!["note ".repeat(60)],
            source: "the source".into(),
            signature: "OpenMobilityData MTL".into(),
        };
        let (doc, w, h) = export_svg(&chart, &e, &EN);
        assert!(doc.starts_with("<svg xmlns") && doc.ends_with("</svg>") && w == 940.0 && h > 500.0);
        assert!(doc.contains("T &amp; &lt;t&gt;") && doc.contains("the island of Montréal") && doc.contains("the source") && doc.contains("OpenMobilityData MTL"));
        assert_eq!(wrap("a bb ccc dddd", 6), vec!["a bb", "ccc", "dddd"]);
        assert_eq!(round_step(2_577_078.0, 5), 1_000_000.0);
        assert_eq!(column_label("all_vehicles_per_1000"), "all vehicles per 1000");
        // the labels of the columns of rates: the six ruled texts; a column not in the table keeps its own name
        assert_eq!(rate_label("all_vehicles_per_1000", &EN), "All vehicles");
        assert_eq!(rate_label("automobiles_light_trucks_every_use_per_1000", &EN), "Automobiles and light trucks, every use");
        assert_eq!(rate_label("automobiles_light_trucks_personal_use_per_1000", &EN), "Automobiles and light trucks, personal use");
        assert_eq!(rate_label("automobiles_trucks_buses_per_1000", &EN), "Automobiles, trucks and buses (four wheels or more)");
        assert_eq!(rate_label("context_regie_three_categories_per_1000", &EN), "Régie, three categories (context, not joined)");
        assert_eq!(rate_label("context_regie_total_per_1000", &EN), "Régie, total (context, not joined)");
        assert_eq!(rate_label("per_1000_residents", &EN), "Automobiles and light trucks, every use");
        assert_eq!(rate_label("a_column_not_in_the_table", &EN), "a column not in the table");
        // the read-out and the exported picture carry the label, not the column's name
        let island = rates(&v, 0, &EN).unwrap();
        let h = island.hover(&l, 2025).unwrap();
        assert_eq!(h.rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), vec!["All vehicles", "Automobiles and light trucks, every use", "Automobiles and light trucks, personal use", "Automobiles, trucks and buses (four wheels or more)"]);
        let e = Export { title: "c".into(), legend: LegendItem::of_chart(&island), ..Export::default() };
        let (doc, _, _) = export_svg(&island, &e, &EN);
        assert!(doc.contains("Régie, total (context, not joined)") && doc.contains("Automobiles, trucks and buses (four wheels or more)"));
        assert!(!doc.contains("per_1000") && !doc.contains("per 1000"));
    }
}
