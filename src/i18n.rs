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
};

/// French: not written yet. Every field falls back to English, except the
/// name of the other language on the switch.
pub const FR: T = T { switch_language: "English", ..EN };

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
    }

    #[test]
    fn french_falls_back_to_english() {
        assert_eq!(FR.play, EN.play);
        assert_eq!(FR.title, EN.title);
    }
}
