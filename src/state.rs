//! What the page shows: the signals the components read, the options of the
//! address (`?seed=`, `?fps=1`, `?test=`) and the view kept in its fragment
//! (`#y=1958&x=297822,5041878&z=1.77&lang=en`).

use std::sync::Arc;

use leptos::prelude::*;

use crate::data::types::Values;
use crate::i18n::Lang;
use crate::map::MapHandle;

pub const FIRST_YEAR: i32 = 1899;
pub const LAST_YEAR: i32 = 2025;

/// Where the dot grid is on its way to the graphics card.
#[derive(Debug, Clone, PartialEq)]
pub enum DotsStatus {
    Loading,
    Ready,
    Failed(String),
}

/// The scale bar: a round length and its size on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScaleBar {
    pub metres: f64,
    pub px: f64,
}

/// A scripted run that measures frame times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Test {
    /// T from 1899 to 2026 and back, over 10 seconds.
    Sweep,
    /// At the end of 2025: zoom in to the closest view, pan 5 km, zoom out.
    Zoom,
}

/// The options of the address's query.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Params {
    /// `?seed=N`: the seed of the dots' places and times (reproducible pictures).
    pub seed: Option<u64>,
    /// `?fps=1`: the overlay of frame times and counts.
    pub fps: bool,
    /// `?test=sweep` or `?test=zoom`.
    pub test: Option<Test>,
}

impl Params {
    pub fn parse(query: &str) -> Self {
        let mut p = Params::default();
        for (key, value) in pairs(query.trim_start_matches('?')) {
            match key {
                "seed" => p.seed = value.parse().ok(),
                "fps" => p.fps = value == "1",
                "test" => {
                    p.test = match value {
                        "sweep" => Some(Test::Sweep),
                        "zoom" => Some(Test::Zoom),
                        _ => None,
                    }
                }
                _ => {}
            }
        }
        p
    }

    pub fn from_location() -> Self {
        let query = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
        Self::parse(&query)
    }
}

/// The view kept in the address's fragment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fragment {
    /// `y`: the year whose end is shown.
    pub year: Option<i32>,
    /// `x`: the centre of the view, easting and northing in metres of
    /// EPSG:32188, separated by a comma.
    pub centre: Option<(f64, f64)>,
    /// `z`: the scale, in metres a CSS pixel.
    pub scale: Option<f64>,
    pub lang: Option<Lang>,
}

impl Fragment {
    pub fn parse(fragment: &str) -> Self {
        let mut f = Fragment::default();
        for (key, value) in pairs(fragment.trim_start_matches('#')) {
            match key {
                "y" => f.year = value.parse().ok().filter(|y| (FIRST_YEAR..=LAST_YEAR).contains(y)),
                "x" => {
                    f.centre = value.split_once(',').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))).filter(|(a, b)| a.is_finite() && b.is_finite())
                }
                "z" => f.scale = value.parse::<f64>().ok().filter(|z| z.is_finite() && *z > 0.0),
                "lang" => f.lang = Lang::from_code(value),
                _ => {}
            }
        }
        f
    }

    pub fn from_location() -> Self {
        let hash = web_sys::window().and_then(|w| w.location().hash().ok()).unwrap_or_default();
        Self::parse(&hash)
    }

    pub fn format(&self) -> String {
        let mut parts = Vec::new();
        if let Some(y) = self.year {
            parts.push(format!("y={y}"));
        }
        if let Some((x, y)) = self.centre {
            parts.push(format!("x={:.0},{:.0}", x, y));
        }
        if let Some(z) = self.scale {
            parts.push(format!("z={:.2}", z));
        }
        if let Some(l) = self.lang {
            parts.push(format!("lang={}", l.code()));
        }
        format!("#{}", parts.join("&"))
    }
}

fn pairs(s: &str) -> impl Iterator<Item = (&str, &str)> {
    s.split('&').filter_map(|pair| pair.split_once('='))
}

/// The signals of the page. `Copy`: every component takes it from the context.
#[derive(Clone, Copy)]
pub struct AppState {
    pub lang: RwSignal<Lang>,
    /// The year whose end the picture shows; during play, the last year end
    /// reached.
    pub year: RwSignal<i32>,
    pub playing: RwSignal<bool>,
    /// `values.json`, once loaded.
    pub values: RwSignal<Option<Arc<Values>>>,
    pub dots: RwSignal<DotsStatus>,
    /// False when the browser gives no WebGL 2 context.
    pub webgl: RwSignal<bool>,
    pub scale_bar: RwSignal<ScaleBar>,
    /// The lines of the measuring overlay (`?fps=1`, `?test=`).
    pub perf: RwSignal<Vec<PerfLine>>,
    pub params: StoredValue<Params>,
    /// The map itself (the camera, the time, the graphics card's buffers).
    pub map: StoredValue<MapHandle, LocalStorage>,
}

/// One line of the measuring overlay; `alert` marks a check that failed.
#[derive(Debug, Clone, PartialEq)]
pub struct PerfLine {
    pub text: String,
    pub alert: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_options() {
        let p = Params::parse("?seed=1&fps=1");
        assert_eq!(p, Params { seed: Some(1), fps: true, test: None });
        assert_eq!(Params::parse("?test=sweep").test, Some(Test::Sweep));
        assert_eq!(Params::parse("?test=zoom&seed=7").test, Some(Test::Zoom));
        assert_eq!(Params::parse(""), Params::default());
    }

    #[test]
    fn the_fragment_round_trips() {
        let f = Fragment::parse("#y=1958&x=297822,5041878&z=1.77&lang=en");
        assert_eq!(f.year, Some(1958));
        assert_eq!(f.centre, Some((297_822.0, 5_041_878.0)));
        assert_eq!(f.scale, Some(1.77));
        assert_eq!(f.lang, Some(Lang::En));
        assert_eq!(f.format(), "#y=1958&x=297822,5041878&z=1.77&lang=en");
        assert_eq!(Fragment::parse("#y=1700&z=-3&x=abc"), Fragment::default());
        assert_eq!(Fragment::parse(""), Fragment::default());
    }
}
