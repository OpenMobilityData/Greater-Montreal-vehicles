//! What the page shows: the signals the components read, the options of the
//! address (`?seed=`, `?fps=1`, `?test=`) and the view kept in its fragment
//! (`#y=1958&x=297822,5041878&z=1.77&lang=en&sel=66023`; with the model after
//! 2025 switched on, `#y=2047&m=1`; on another tab than the map,
//! `&tab=density`, `&tab=charts` or `&tab=method`; the density view turned
//! away from its first view, `&az=135&el=30`; the two switches of the map of
//! dots, the satellite image under it and the names on it, `&sat=1&names=1`,
//! `0` for off: both are on unless the address or, failing it, the choice
//! kept in the browser says otherwise).

use std::sync::Arc;

use leptos::prelude::*;

use crate::components::fallback::PlainMap;
use crate::data::types::{Highways, Markers, Values};
use crate::i18n::Lang;
use crate::map::MapHandle;

pub const FIRST_YEAR: i32 = 1899;
pub const LAST_YEAR: i32 = 2025;
/// The address is not asked for a year beyond this (the last year of the
/// model after 2025 comes from the data file; the map keeps to it).
const MAX_ADDRESS_YEAR: i32 = 2200;

/// The tabs of the page. The Map and the Density tabs share the canvas, the
/// camera, the year, play and the switch of the model after 2025.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Map,
    Density,
    Charts,
    Method,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Map, Tab::Density, Tab::Charts, Tab::Method];

    /// The tab shows the canvas (the map of dots, or the density view).
    pub fn on_canvas(self) -> bool {
        matches!(self, Tab::Map | Tab::Density)
    }

    /// The tab's name in the address (`tab=`); the map has none.
    pub fn code(self) -> &'static str {
        match self {
            Tab::Map => "map",
            Tab::Density => "density",
            Tab::Charts => "charts",
            Tab::Method => "method",
        }
    }

    pub fn from_code(code: &str) -> Option<Tab> {
        Tab::ALL.into_iter().find(|t| t.code() == code)
    }

    pub fn label(self, t: &crate::i18n::T) -> &'static str {
        match self {
            Tab::Map => t.tab_map,
            Tab::Density => t.tab_density,
            Tab::Charts => t.tab_charts,
            Tab::Method => t.tab_method,
        }
    }
}

/// What a tap on the map selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// One of the 82 municipalities, by its code.
    Municipality(String),
    /// An autoroute piece, by its identifier.
    Highway(String),
}

/// The model after 2025: a separate mode, off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStatus {
    Off,
    /// Switched on; its file is on its way to the graphics card.
    Loading,
    On,
    /// Switched on, but its file could not be loaded: the mode is off again.
    Failed,
}

impl ModelStatus {
    /// The switch is on (the fixed line of the model is on screen).
    pub fn switched_on(self) -> bool {
        matches!(self, ModelStatus::Loading | ModelStatus::On)
    }
}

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
    /// With the model after 2025 switched on: T from 2026 to 2067 and back,
    /// over 10 seconds.
    Model,
    /// On the Density tab: T from 1899 to 2026 and back over 10 seconds,
    /// then the zoom run's zoom and pan over 10 more.
    Density,
}

/// The options of the address's query.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Params {
    /// `?seed=N`: the seed of the dots' places and times (reproducible pictures).
    pub seed: Option<u64>,
    /// `?fps=1`: the overlay of frame times and counts.
    pub fps: bool,
    /// `?test=sweep`, `?test=zoom`, `?test=model` or `?test=density`.
    pub test: Option<Test>,
    /// `?insecure=1`: behave as on a page that is not a secure one (plain
    /// http): no copying to the clipboard. For test drivers.
    pub insecure: bool,
    /// `?satwater=image`: with the satellite image under the map, the
    /// image's own water shows in place of the app's white water. For
    /// comparing the two.
    pub sat_water_image: bool,
    /// `?satveil=0–1`: another strength for the veil drawn over the satellite
    /// image outside the 82 (0: none). For comparing.
    pub sat_veil: Option<f64>,
}

impl Params {
    pub fn parse(query: &str) -> Self {
        let mut p = Params::default();
        for (key, value) in pairs(query.trim_start_matches('?')) {
            match key {
                "seed" => p.seed = value.parse().ok(),
                "fps" => p.fps = value == "1",
                "insecure" => p.insecure = value == "1",
                "satwater" => p.sat_water_image = value == "image",
                "satveil" => p.sat_veil = value.parse::<f64>().ok().filter(|v| (0.0..=1.0).contains(v)),
                "test" => {
                    p.test = match value {
                        "sweep" => Some(Test::Sweep),
                        "zoom" => Some(Test::Zoom),
                        "model" => Some(Test::Model),
                        "density" => Some(Test::Density),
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
    /// `m=1`: the model after 2025 is switched on (`y` then runs to its last year).
    pub model: bool,
    /// `sel`: the code of the selected municipality, or `hw`: the identifier
    /// of the selected autoroute piece.
    pub selection: Option<Selection>,
    /// `tab`: the tab shown (the map when the address names none).
    pub tab: Tab,
    /// `az`, `el`: where the density view is seen from, in degrees: the
    /// direction around the centre and the angle above the horizon (none:
    /// the first view).
    pub view: Option<(f64, f64)>,
    /// `sat=1` or `sat=0`: the satellite image under the map of dots is
    /// switched on or off (none: the address does not say).
    pub sat: Option<bool>,
    /// `names=1` or `names=0`: the names on the map of dots (streets,
    /// municipalities, boroughs) are switched on or off (none: the address
    /// does not say).
    pub names: Option<bool>,
}

/// The two switches of the map of dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switches {
    /// The satellite image under the map.
    pub sat: bool,
    /// The names on the map.
    pub names: bool,
}

/// The names the reader's choices are kept under in the browser's local storage.
pub const SAT_KEY: &str = "gmv-sat";
pub const NAMES_KEY: &str = "gmv-names";

impl Switches {
    /// Both on by default; the choice kept in the browser replaces the
    /// default; the address wins over both.
    pub fn resolve(fragment: &Fragment, stored_sat: Option<bool>, stored_names: Option<bool>) -> Self {
        Switches { sat: fragment.sat.or(stored_sat).unwrap_or(true), names: fragment.names.or(stored_names).unwrap_or(true) }
    }

    pub fn from_browser(fragment: &Fragment) -> Self {
        Self::resolve(fragment, stored_choice(SAT_KEY), stored_choice(NAMES_KEY))
    }
}

/// `1` or `0` as a switch's state; anything else says nothing.
pub fn on_off(value: &str) -> Option<bool> {
    match value {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

/// A switch's state as the reader left it at an earlier visit, if the browser kept it.
pub fn stored_choice(key: &str) -> Option<bool> {
    storage().and_then(|s| s.get_item(key).ok().flatten()).and_then(|v| on_off(&v))
}

/// Keep a switch's state for the next visit (a browser that refuses is left alone).
pub fn store_choice(key: &str, on: bool) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, if on { "1" } else { "0" });
    }
}

impl Fragment {
    pub fn parse(fragment: &str) -> Self {
        let mut f = Fragment::default();
        let (mut az, mut el): (Option<f64>, Option<f64>) = (None, None);
        for (key, value) in pairs(fragment.trim_start_matches('#')) {
            match key {
                "y" => f.year = value.parse().ok().filter(|y| (FIRST_YEAR..=MAX_ADDRESS_YEAR).contains(y)),
                "x" => {
                    f.centre = value.split_once(',').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))).filter(|(a, b)| a.is_finite() && b.is_finite())
                }
                "z" => f.scale = value.parse::<f64>().ok().filter(|z| z.is_finite() && *z > 0.0),
                "lang" => f.lang = Lang::from_code(value),
                "m" => f.model = value == "1",
                "sat" => f.sat = on_off(value),
                "names" => f.names = on_off(value),
                "sel" if is_identifier(value) => f.selection = Some(Selection::Municipality(value.to_string())),
                "hw" if is_identifier(value) => f.selection = Some(Selection::Highway(value.to_string())),
                "tab" => f.tab = Tab::from_code(value).unwrap_or_default(),
                "az" => az = value.parse::<f64>().ok().filter(|v| v.is_finite()),
                "el" => el = value.parse::<f64>().ok().filter(|v| v.is_finite()),
                _ => {}
            }
        }
        if az.is_some() || el.is_some() {
            // one angle alone: the other is the first view's
            let view = crate::map::oblique::Oblique::new(az.unwrap_or(crate::map::oblique::FIRST_AZIMUTH_DEG), el.unwrap_or(crate::map::oblique::FIRST_ELEVATION_DEG));
            f.view = (!view.is_first()).then_some((view.az, view.el));
        }
        if !f.model {
            // without the model the picture ends with the record's last year
            f.year = f.year.map(|y| y.min(LAST_YEAR));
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
        if self.model {
            parts.push("m=1".to_string());
        }
        match &self.selection {
            Some(Selection::Municipality(code)) => parts.push(format!("sel={code}")),
            Some(Selection::Highway(id)) => parts.push(format!("hw={id}")),
            None => {}
        }
        if self.tab != Tab::Map {
            parts.push(format!("tab={}", self.tab.code()));
        }
        if let Some((az, el)) = self.view {
            parts.push(format!("az={}&el={}", trim_number(az), trim_number(el)));
        }
        if let Some(on) = self.sat {
            parts.push(format!("sat={}", u8::from(on)));
        }
        if let Some(on) = self.names {
            parts.push(format!("names={}", u8::from(on)));
        }
        format!("#{}", parts.join("&"))
    }
}

/// A number of degrees to a tenth, without a useless « .0 ».
fn trim_number(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// A municipal code or a piece identifier: a few letters and digits.
fn is_identifier(s: &str) -> bool {
    !s.is_empty() && s.len() <= 12 && s.chars().all(|c| c.is_ascii_alphanumeric())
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
    /// `highways.json` and `markers.json`, once loaded (their texts).
    pub highways: RwSignal<Option<Arc<Highways>>>,
    pub markers: RwSignal<Option<Arc<Markers>>>,
    /// The markers listed at the time shown: bit `i` for marker `i`.
    pub markers_shown: RwSignal<u64>,
    /// In a narrow window: the whole list of the markers shown is open.
    pub markers_open: RwSignal<bool>,
    /// What a tap on the map selected.
    pub selection: RwSignal<Option<Selection>>,
    /// The model after 2025.
    pub model: RwSignal<ModelStatus>,
    /// The tab shown.
    pub tab: RwSignal<Tab>,
    /// The credits of `roads.json` (roads, boroughs), once it is loaded.
    pub credit: RwSignal<Option<(String, String)>>,
    /// What of `roads.json` is on the map now: bit 0 the roads or their
    /// names, bit 1 names of boroughs.
    pub roads_shown: RwSignal<u8>,
    /// The number of levels the density view reaches at the end of the
    /// record's last year (0 until its cells are built): its legend.
    pub density_levels: RwSignal<usize>,
    /// The density view's direction and angle above the horizon, in degrees.
    pub angles: RwSignal<(f64, f64)>,
    /// The density view is its first view.
    pub first_view: RwSignal<bool>,
    /// The satellite image under the map of dots is switched on.
    pub satellite: RwSignal<bool>,
    /// The names on the map of dots are switched on.
    pub names: RwSignal<bool>,
    /// The day of the satellite image, as its file gives it (`YYYY-MM-DD`), once the file is loaded.
    pub sat_date: RwSignal<Option<String>>,
    /// Its credit line, as its file gives it, once the file is loaded.
    pub sat_credit: RwSignal<Option<String>>,
    /// The section of the method view to bring into view (its identifier),
    /// with a number that changes at each request.
    pub method_section: RwSignal<Option<(&'static str, u32)>>,
    /// The plain map of the municipalities, made from the coarse outlines
    /// only when the browser gives no WebGL 2 context.
    pub plain_map: RwSignal<Option<Arc<PlainMap>>>,
    /// The window is narrow (a phone held upright): the charts are drawn
    /// for it.
    pub narrow: RwSignal<bool>,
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
        assert_eq!(p, Params { seed: Some(1), fps: true, test: None, insecure: false, sat_water_image: false, sat_veil: None });
        assert_eq!(Params::parse("?satveil=0.35").sat_veil, Some(0.35));
        assert_eq!((Params::parse("?satveil=0").sat_veil, Params::parse("?satveil=1").sat_veil), (Some(0.0), Some(1.0)));
        assert!(Params::parse("?satveil=1.5").sat_veil.is_none() && Params::parse("?satveil=-0.1").sat_veil.is_none() && Params::parse("?satveil=x").sat_veil.is_none() && Params::parse("?satveil=NaN").sat_veil.is_none());
        // the fade of the satellite image is gone: its old option is read as nothing
        assert_eq!(Params::parse("?satfade=5,7"), Params::default());
        assert!(Params::parse("?satwater=image").sat_water_image);
        assert!(!Params::parse("?satwater=plain").sat_water_image);
        assert!(Params::parse("?insecure=1").insecure);
        assert!(!Params::parse("?insecure=0").insecure);
        assert_eq!(Params::parse("?test=sweep").test, Some(Test::Sweep));
        assert_eq!(Params::parse("?test=zoom&seed=7").test, Some(Test::Zoom));
        assert_eq!(Params::parse("?test=model").test, Some(Test::Model));
        assert_eq!(Params::parse("?test=density").test, Some(Test::Density));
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
        // a selection, and the model after 2025
        let f = Fragment::parse("#y=2016&lang=en&sel=66092");
        assert_eq!(f.selection, Some(Selection::Municipality("66092".into())));
        assert_eq!(f.format(), "#y=2016&lang=en&sel=66092");
        let f = Fragment::parse("#y=1970&hw=P045");
        assert_eq!(f.selection, Some(Selection::Highway("P045".into())));
        assert_eq!(f.format(), "#y=1970&hw=P045");
        let f = Fragment::parse("#y=2047&lang=en&m=1");
        assert_eq!((f.year, f.model), (Some(2047), true));
        assert_eq!(f.format(), "#y=2047&lang=en&m=1");
        // a year after the record's last without the model: the last year
        assert_eq!(Fragment::parse("#y=2047").year, Some(LAST_YEAR));
        assert_eq!(Fragment::parse("#sel=<script>&hw=").selection, None);
        // the tab: the map has no word in the address
        let f = Fragment::parse("#y=2016&lang=en&sel=66092&tab=charts");
        assert_eq!(f.tab, Tab::Charts);
        assert_eq!(f.format(), "#y=2016&lang=en&sel=66092&tab=charts");
        assert_eq!(Fragment::parse("#tab=method").tab, Tab::Method);
        assert_eq!(Fragment::parse("#tab=map").format(), "#");
        assert_eq!(Fragment::parse("#tab=density").tab, Tab::Density);
        assert_eq!(Fragment::parse("#y=1990&tab=density").format(), "#y=1990&tab=density");
        assert_eq!(Fragment::parse("#tab=nothing").tab, Tab::Map);
        // the density view's two angles: kept when they are not the first view's
        let f = Fragment::parse("#y=2025&tab=density&az=135&el=30");
        assert_eq!(f.view, Some((135.0, 30.0)));
        assert_eq!(f.format(), "#y=2025&tab=density&az=135&el=30");
        assert_eq!(Fragment::parse("#tab=density&az=0&el=50").view, None);
        assert_eq!(Fragment::parse("#tab=density&az=-15").view, Some((345.0, 50.0)));
        assert_eq!(Fragment::parse("#tab=density&el=95&az=722.26").format(), "#tab=density&az=2.3&el=80");
        assert_eq!(Fragment::parse("#tab=density&az=abc&el=inf").view, None);
        // the two switches: the address says on, off, or nothing
        assert_eq!((Fragment::parse("#y=1958").sat, Fragment::parse("#sat=0").sat, Fragment::parse("#sat=yes").sat), (None, Some(false), None));
        assert_eq!((Fragment::parse("#y=1958").names, Fragment::parse("#names=0").names, Fragment::parse("#names=1").names, Fragment::parse("#names=").names), (None, Some(false), Some(true), None));
        let f = Fragment::parse("#y=2025&x=297822,5041878&z=20.00&lang=en&sat=1");
        assert_eq!((f.sat, f.names), (Some(true), None));
        assert_eq!(f.format(), "#y=2025&x=297822,5041878&z=20.00&lang=en&sat=1");
        assert_eq!(Fragment::parse("#sat=1&tab=density&az=135&el=30").format(), "#tab=density&az=135&el=30&sat=1");
        assert_eq!(Fragment::parse("#names=0&y=1990&sat=0").format(), "#y=1990&sat=0&names=0");
        assert_eq!(Fragment::parse("#names=1&sat=1").format(), "#sat=1&names=1");
    }

    #[test]
    fn the_two_switches_from_the_address_and_from_the_stored_choice() {
        let sw = |sat, names| Switches { sat, names };
        // nothing said anywhere: both on
        assert_eq!(Switches::resolve(&Fragment::parse("#y=1958"), None, None), sw(true, true));
        // an old link with sat=1 still shows the image (and the names)
        assert_eq!(Switches::resolve(&Fragment::parse("#y=2025&sat=1"), None, None), sw(true, true));
        for sat in [false, true] {
            for names in [false, true] {
                let address = format!("#y=2025&sat={}&names={}", u8::from(sat), u8::from(names));
                // the four combinations from the address
                assert_eq!(Switches::resolve(&Fragment::parse(&address), None, None), sw(sat, names));
                // the four combinations from the stored choice, the address saying nothing
                assert_eq!(Switches::resolve(&Fragment::parse("#y=2025"), Some(sat), Some(names)), sw(sat, names));
                // the address wins over the stored choice, whatever that is
                for stored_sat in [None, Some(false), Some(true)] {
                    for stored_names in [None, Some(false), Some(true)] {
                        assert_eq!(Switches::resolve(&Fragment::parse(&address), stored_sat, stored_names), sw(sat, names));
                    }
                }
                // each switch on its own: the address for one, the stored choice for the other
                assert_eq!(Switches::resolve(&Fragment::parse(&format!("#sat={}", u8::from(sat))), Some(!sat), Some(names)), sw(sat, names));
                assert_eq!(Switches::resolve(&Fragment::parse(&format!("#names={}", u8::from(names))), Some(sat), Some(!names)), sw(sat, names));
            }
        }
        // a stored value that is neither 1 nor 0 says nothing
        assert_eq!((on_off("1"), on_off("0"), on_off("true"), on_off("")), (Some(true), Some(false), None, None));
    }
}
