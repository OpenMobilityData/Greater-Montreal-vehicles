//! The interface's own words, in English and French.
//!
//! Every string of the interface is a field of `T`, with one constant for
//! each language; a view reads `lang.t().field`. The French table starts as a
//! copy of the English one (`..EN`): a string that is not yet written in
//! French falls back to English, and writing it is one line in `FR`.
//!
//! Texts that state a fact about the data (the status of a year, the names of
//! the fuel classes, the name of a territory) are NOT here: they come from
//! `static/data/values.json`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Fr,
}

impl Lang {
    /// The language of the browser: French if it starts with « fr ».
    pub fn from_browser() -> Self {
        let lang = web_sys::window().and_then(|w| w.navigator().language()).unwrap_or_default();
        if lang.to_lowercase().starts_with("fr") {
            Self::Fr
        } else {
            Self::En
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "en" => Some(Self::En),
            "fr" => Some(Self::Fr),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::En => Self::Fr,
            Self::Fr => Self::En,
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Fr => "FR",
        }
    }

    pub fn t(self) -> &'static T {
        match self {
            Self::En => &EN,
            Self::Fr => &FR,
        }
    }
}

/// The signature of the app; the same in both languages.
pub const SIGNATURE: &str = "OpenMobilityData MTL";

#[derive(Clone, Copy)]
pub struct T {
    // Header
    /// The title of the app (the title of the video).
    pub title: &'static str,
    /// Before the year: « end of 1958 ».
    pub end_of: &'static str,
    /// Between groups of three digits of a number.
    pub thousands: &'static str,
    /// The button that changes the language (names the other language).
    pub switch_language: &'static str,

    // Controls
    pub play: &'static str,
    pub pause: &'static str,
    pub previous_year: &'static str,
    pub next_year: &'static str,
    /// The name of the slider, for screen readers.
    pub year_slider: &'static str,

    // Legend (two fixed lines of the brief)
    pub one_dot_one_vehicle: &'static str,
    pub position_is_illustration: &'static str,
    pub north: &'static str,
    pub unit_m: &'static str,
    pub unit_km: &'static str,
    /// The name of the legend, for screen readers.
    pub legend: &'static str,

    // Loading
    pub loading_dots: &'static str,
    pub dots_failed: &'static str,
    pub no_webgl: &'static str,
    /// The name of the map, for screen readers.
    pub map_label: &'static str,

    // The panel of a selection (a tap on the map)
    /// Between the whole part and the decimals of a number.
    pub decimal: &'static str,
    pub close: &'static str,
    pub municipality: &'static str,
    pub autoroute_piece: &'static str,
    pub route_numbers: &'static str,
    pub year_opened: &'static str,
    pub source_of_year: &'static str,
    pub status: &'static str,
    pub source: &'static str,
    /// Where the public table has no count for a municipality in a year.
    pub no_count_this_year: &'static str,
    /// Before the first and last year of the counts by municipality:
    /// « counts by municipality exist only for 2011–2024 ».
    pub counts_by_municipality_only_for: &'static str,
    /// The name of the panel, for screen readers.
    pub selection: &'static str,

    // The markers
    /// The name of the markers' panel, for screen readers.
    pub markers: &'static str,
    /// The button that opens the whole list in a narrow window.
    pub all_markers: &'static str,

    // The model after 2025
    /// The switch of the mode.
    pub model_switch: &'static str,
    /// Under the number of the header in the mode.
    pub model_count_label: &'static str,
    pub loading_model: &'static str,
    pub model_failed: &'static str,
}

pub const EN: T = T {
    title: "Cars in Greater Montréal, 1899–2025",
    end_of: "end of",
    thousands: ",",
    switch_language: "Français",
    play: "Play",
    pause: "Pause",
    previous_year: "Previous year",
    next_year: "Next year",
    year_slider: "Year",
    one_dot_one_vehicle: "one dot = one vehicle",
    position_is_illustration: "the position of a dot is an illustration",
    north: "N",
    unit_m: "m",
    unit_km: "km",
    legend: "Legend",
    loading_dots: "Loading the dots…",
    dots_failed: "The dots could not be loaded.",
    no_webgl: "This browser cannot draw the map (WebGL 2 is not available).",
    map_label: "Map of the 82 municipalities",
    decimal: ".",
    close: "Close",
    municipality: "Municipality",
    autoroute_piece: "Autoroute piece",
    route_numbers: "Route numbers",
    year_opened: "Year opened",
    source_of_year: "Source of the year",
    status: "Status",
    source: "Source",
    no_count_this_year: "no count in the public table for this year",
    counts_by_municipality_only_for: "counts by municipality exist only for",
    selection: "Selection",
    markers: "Markers",
    all_markers: "All the markers of this time",
    model_switch: "After 2025: a model",
    model_count_label: "dots in the model’s picture",
    loading_model: "Loading the model…",
    model_failed: "The model could not be loaded.",
};

/// French: not written yet. Every field falls back to English, except the
/// name of the other language on the switch.
pub const FR: T = T { switch_language: "English", ..EN };

/// A decimal number as the data file writes it (`4482.4897`, `55260.0`):
/// the whole part in groups of three digits, the decimals unchanged.
pub fn group_decimal(x: f64, separator: &str, decimal: &str) -> String {
    // the shortest digits that give the number back: those of the file
    let text = format!("{x:?}");
    if !x.is_finite() || text.contains('e') {
        return text;
    }
    match text.split_once('.') {
        Some((whole, fraction)) => format!("{}{decimal}{fraction}", group_digits(whole.parse().unwrap_or(0), separator)),
        None => text,
    }
}

/// A whole number with its groups of three digits.
pub fn group_digits(n: i64, separator: &str) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push_str(separator);
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_in_groups_of_three() {
        assert_eq!(group_digits(1, ","), "1");
        assert_eq!(group_digits(999, ","), "999");
        assert_eq!(group_digits(1000, ","), "1,000");
        assert_eq!(group_digits(2_577_078, ","), "2,577,078");
        assert_eq!(group_digits(2_577_078, "\u{a0}"), "2\u{a0}577\u{a0}078");
        assert_eq!(group_decimal(4482.4897, ",", "."), "4,482.4897");
        assert_eq!(group_decimal(55260.0, ",", "."), "55,260.0");
        assert_eq!(group_decimal(0.0014, ",", "."), "0.0014");
        assert_eq!(group_decimal(895833.221, "\u{a0}", ","), "895\u{a0}833,221");
    }

    #[test]
    fn french_falls_back_to_english() {
        assert_eq!(FR.play, EN.play);
        assert_eq!(FR.title, EN.title);
    }
}
