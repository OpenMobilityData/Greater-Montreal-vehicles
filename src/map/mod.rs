//! The map: the canvas, the camera, the display time, the gestures, the frame
//! loop and the measuring of frame times.
//!
//! `MapHandle` is the one object the rest of the page talks to. It owns the
//! state that changes many times a second (camera, time) outside the page's
//! signals; after each frame it tells the signals what the components need
//! (the year reached, the scale bar, the markers listed, the measuring
//! overlay).
//!
//! Also here: what a tap selects (`tap`, `select`), the model after 2025 as a
//! mode of its own (`set_model`, `load_model`), and what happens when the
//! browser takes the WebGL context away and gives it back.
//!
//! A frame is drawn only when something changed: every change marks the map
//! dirty and asks for one animation frame; play, gestures and the measuring
//! runs draw every frame.
//!
//! And only while a tab that shows the canvas is on screen (`set_view`): the
//! Map tab, or the Density tab, which shares the canvas, the camera, the
//! time, play and the switch of the model. With another tab on screen no
//! animation frame is asked for and nothing is drawn; what changes meanwhile
//! (a year or a selection restored from the address, data that arrive) is
//! drawn when the canvas is shown again. `window.gmvFrames()` gives the
//! number of frames of the map of dots drawn since the page was loaded, and
//! `window.gmvDensityFrames()` those of the density view, for test drivers:
//! while the Density tab is shown the map of dots draws no frame.
//! `window.gmvUnderlayFrames()` counts the frames that drew the satellite
//! image, and `window.gmvUnderlay` says what the last frame drew of it.
//!
//! The density view (`density.rs`, `data/density.rs`): the same frame loop
//! draws it; its surface is made again only when the time shown changes.
//!
//! The density view is seen from a direction and an angle above the horizon
//! (`oblique.rs`): a drag turns it, two fingers (or a drag with the shift
//! key or the right button) move it, the wheel and a pinch zoom it between
//! the widest view and 30 m a pixel. The two angles are kept in the address.
//!
//! A picture of the view for the clipboard or a file: `snapshot` draws a
//! fresh frame and copies the canvas in the same task (`components/picture.rs`).
//!
//! Road and place names (`roads.rs`, `labels.rs`): `roads.json` is fetched
//! when the scale first goes below 25 m a pixel; the names are laid out on a
//! canvas of their own, over the map, a moment after the camera has come to
//! rest, and hidden while it moves.
//!
//! The satellite image under the map of dots (`underlay.rs`): on by default;
//! `set_satellite` switches it, `ensure_underlay` fetches its description and
//! its 40 m image the first time, never before the first frame with dots has
//! been drawn, and `request_tiles` fetches the 20 m and 10 m tiles
//! of the view when the camera has come to rest (with the names). With it
//! off, a frame makes the calls it made before the underlay existed. The
//! names are a switch of their own (`set_names`), on by default: off, no name
//! is laid out and the roads' lines stay.

pub mod basemap;
pub mod camera;
pub mod density;
pub mod dots;
pub mod gl;
pub mod highways;
pub mod labels;
pub mod oblique;
pub mod roads;
pub mod select;
pub mod underlay;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{HtmlCanvasElement, PointerEvent, WheelEvent};

use crate::data::density::{level_index, level_value, DensityCells, Envelope, Surface};
use crate::data::grid::TIME_UNITS;
use crate::data::types::{Highways, Markers, Outlines, Roads, Values};
use basemap::LevelBuilder;
use crate::state::{Fragment, ModelStatus, PerfLine, ScaleBar, Selection, Tab, Test, FIRST_YEAR, LAST_YEAR};
use camera::{Bounds, Camera, Viewport, CLOSEST_M_PER_PX, ZOOM_STEP};
use dots::{DotBuffer, DotsLayer, ModelDraw};
use density::{DensityLayer, ObliqueDraw};
use oblique::Oblique;
use gl::{DrawStats, Frame, Highlight, Marked, Renderer};
use labels::LabelData;
use select::{HighwayShapes, Shapes};
use underlay::{UnderlayLayer, UnderlayStats};

/// Play: this many milliseconds a year.
pub const PLAY_MS_PER_YEAR: f64 = 500.0;
/// The measuring overlay keeps the last frames drawn, this many.
const PERF_FRAMES: usize = 120;
/// A measuring run lasts this long.
const TEST_MS: f64 = 10_000.0;
/// The zoom run pans this far, in metres.
const TEST_PAN_M: f64 = 5_000.0;
/// The scale bar is at most this long, in CSS pixels.
const SCALE_BAR_MAX_PX: f64 = 110.0;
/// The animated zoom step (double click, double tap) lasts this long.
const ZOOM_ANIM_MS: f64 = 220.0;
/// Two taps this close in time and place are a double tap.
const DOUBLE_TAP_MS: f64 = 350.0;
const DOUBLE_TAP_PX: f64 = 30.0;
/// A press that moves less than this is a tap, not a drag.
const TAP_MOVE_PX: f64 = 8.0;
/// The detailed outlines are prepared in slices of about this long, in
/// milliseconds, between frames.
const FINE_SLICE_MS: f64 = 5.0;
/// The address is rewritten this long after the last change.
const URL_DELAY_MS: i32 = 400;
/// When the model after 2025 is switched on, the dots that are in the picture
/// of the end of 2025 and not in the model's fade out over this long; they
/// fade back in when it is switched off.
const MODEL_FADE_MS: f64 = 1000.0;
/// The display time of the end of the record's last year: where the model
/// after 2025 starts.
const BASE_T: f64 = LAST_YEAR as f64 + 1.0;
/// A turn of the density view by a key, or back to the first view, lasts this long.
const TURN_ANIM_MS: f64 = 260.0;
/// The third part of the density run: the full turn lasts this share of it
/// (6 of its 10 seconds); the rest is the angle above the horizon, from its
/// lowest to its highest and back.
const TEST_TURN_SHARE: f64 = 0.6;
/// The satellite image's tiles that have arrived are handed to the graphics
/// card this many a frame (handing over a whole view's tiles in one frame
/// made that frame three times as long: measured).
const TILE_UPLOADS_PER_FRAME: usize = 2;
/// The names are laid out this long after the camera last moved.
const LABELS_DELAY_MS: i32 = 180;

/// The signals the map writes to.
#[derive(Clone, Copy)]
pub struct MapSignals {
    pub year: RwSignal<i32>,
    pub playing: RwSignal<bool>,
    pub scale_bar: RwSignal<ScaleBar>,
    pub perf: RwSignal<Vec<PerfLine>>,
    pub webgl: RwSignal<bool>,
    pub lang: RwSignal<crate::i18n::Lang>,
    pub selection: RwSignal<Option<Selection>>,
    pub model: RwSignal<ModelStatus>,
    pub markers_shown: RwSignal<u64>,
    /// The tab shown (read for the address; the map is told of a change by
    /// `set_view`).
    pub tab: RwSignal<Tab>,
    /// The credits of `roads.json` (roads, boroughs), once it is loaded.
    pub credit: RwSignal<Option<(String, String)>>,
    /// What of `roads.json` is on the map now: bit 0 the roads or their
    /// names, bit 1 names of boroughs.
    pub roads_shown: RwSignal<u8>,
    /// The number of levels the density view reaches at the end of the
    /// record's last year (0 until its cells are built).
    pub density_levels: RwSignal<usize>,
    /// The density view's direction and angle above the horizon, in degrees
    /// (the north arrow turns with them).
    pub angles: RwSignal<(f64, f64)>,
    /// The density view is its first view (direction, angle and the widest scale).
    pub first_view: RwSignal<bool>,
    /// The satellite image under the map of dots is switched on.
    pub satellite: RwSignal<bool>,
    /// Its credit line, as its file gives it, once the file is loaded.
    pub sat_credit: RwSignal<Option<String>>,
    /// The names on the map of dots are switched on.
    pub names: RwSignal<bool>,
    /// The day of the satellite image, as its file gives it, once the file is loaded.
    pub sat_date: RwSignal<Option<String>>,
}

/// The times of the steps that bring the model after 2025 to the graphics
/// card, in milliseconds.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModelTimes {
    pub fetch: f64,
    /// Expanding and decoding the model file.
    pub decode: f64,
    /// Expanding and decoding the grid file again (its lives are not kept).
    pub grid: f64,
    /// Pairing the leaving years with the dots, and the shuffle.
    pub pair: f64,
    pub upload: f64,
    pub gz_bytes: usize,
    pub raw_bytes: usize,
    pub leave_bytes: usize,
}

/// The times of the steps that bring the dots to the graphics card, in
/// milliseconds.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoadTimes {
    pub fetch: f64,
    pub expand: f64,
    pub decode: f64,
    pub place: f64,
    pub upload: f64,
    pub gz_bytes: usize,
    pub raw_bytes: usize,
    pub vertices: usize,
    pub buffer_bytes: usize,
}

struct Pointer {
    id: i32,
    x: f64,
    y: f64,
}

/// A press that may turn out to be a tap.
struct Press {
    at_ms: f64,
    x: f64,
    y: f64,
    moved: f64,
}

/// A change of the opacity of the dots that are not in the model's picture.
struct FadeAnim {
    start_ms: Option<f64>,
    from: f64,
    to: f64,
}

/// An animated change of the density view's two angles.
struct TurnAnim {
    start_ms: Option<f64>,
    from: Oblique,
    d_az: f64,
    d_el: f64,
    /// Back to the first view: the ground point at the centre and the scale
    /// the view starts from (they go to the first view's with the angles).
    frame_from: Option<((f64, f64), f64)>,
}

/// A picture of the canvas as drawn now, for the clipboard or a file.
pub struct Snapshot {
    /// The part of the canvas the panels leave free, in device pixels (with
    /// the names' layer on the map of dots when names are shown).
    pub canvas: HtmlCanvasElement,
    /// Its size in CSS pixels, and the device's pixels a CSS pixel.
    pub w: f64,
    pub h: f64,
    pub dpr: f64,
    /// The density view (else the map of dots).
    pub density: bool,
    /// The year whose end the picture shows.
    pub year: i32,
    /// The scale bar of the picture (the map of dots).
    pub bar: ScaleBar,
    /// The directions of the north and of the east in the picture: to the right, and up.
    pub north: (f64, f64),
    pub east: (f64, f64),
    /// What of `roads.json` is in the picture: bit 0 the roads or their
    /// names, bit 1 names of boroughs.
    pub roads_shown: u8,
    /// The satellite image is drawn in the picture.
    pub satellite: bool,
}

/// An animated change of scale about a point of the screen.
struct ZoomAnim {
    start_ms: Option<f64>,
    from: f64,
    to: f64,
    sx: f64,
    sy: f64,
}

/// A measuring run in progress.
struct Script {
    kind: Test,
    start_ms: Option<f64>,
    intervals: Vec<f64>,
    draws: Vec<f64>,
    max_vertices: u32,
    saved_cam: Camera,
    saved_t: f64,
    saved_view: Oblique,
    /// The density run: where its second part (zoom and pan) starts in
    /// `intervals` and in `draws`; its third part (the full turn); and in
    /// the third part the change of the angle above the horizon.
    part_two: Option<(usize, usize)>,
    part_three: Option<(usize, usize)>,
    part_tilt: Option<(usize, usize)>,
    /// The density run: the times of each surface made (sum, smooth, upload).
    surfaces: Vec<(f64, f64, f64)>,
    /// The frames that had drawn the satellite image when the run started.
    underlay_frames: u64,
}

/// What a frame tells the page, applied once the map is no longer borrowed.
#[derive(Default)]
struct Ui {
    year: Option<i32>,
    playing: Option<bool>,
    scale_bar: Option<ScaleBar>,
    perf: Option<Vec<PerfLine>>,
    again: bool,
    view_changed: bool,
    fetch_fine: bool,
    fetch_roads: bool,
    /// The camera is no longer where the names were laid out.
    labels_stale: bool,
    /// A measuring run with the satellite image on: tiles of the view are missing.
    fetch_tiles: bool,
    /// The satellite image is switched on, the first frame with dots has
    /// been drawn, and nothing of the image has been asked for yet.
    fetch_underlay: bool,
    markers: Option<u64>,
    /// The density view's angles, and whether it is its first view.
    angles: Option<(f64, f64)>,
    first_view: Option<bool>,
}

struct MapCore {
    signals: MapSignals,
    show_perf: bool,
    test: Option<Test>,
    canvas: Option<HtmlCanvasElement>,
    renderer: Option<Renderer>,
    cam: Camera,
    vp: Viewport,
    /// The bounds of the 82 together, in world coordinates.
    bounds: Bounds,
    have_outlines: bool,
    have_highways: bool,
    /// The centre of the island of Montréal (for the zoom run).
    island_centre: (f64, f64),
    wide_scale: f64,
    /// The view is the widest view: it stays so when the window changes.
    follow_widest: bool,
    /// A view asked for by the address, applied when the canvas is known.
    wanted: Option<(Option<(f64, f64)>, Option<f64>)>,
    /// Display time: the end of the year Y is Y + 1.
    t: f64,
    playing: bool,
    values: Option<Arc<Values>>,
    /// Living dots at each year end, counted from the decoded grid.
    living: Option<Vec<u32>>,
    year0: u32,
    dirty: bool,
    scheduled: bool,
    last_frame_ms: Option<f64>,
    last_continuous: bool,
    pointers: Vec<Pointer>,
    press: Option<Press>,
    last_tap: Option<(f64, f64, f64)>,
    zoom_anim: Option<ZoomAnim>,
    script: Option<Script>,
    test_result: Option<String>,
    intervals: VecDeque<f64>,
    perf_sent_ms: f64,
    stats: DrawStats,
    load: Option<LoadTimes>,
    notes: Vec<String>,
    fine_requested: bool,
    sent_bar: Option<ScaleBar>,
    ready_flagged: bool,
    /// The seed of the dots' places and times (the model's leaving times and
    /// a restored WebGL context need the same dots again).
    seed: u64,
    /// The grid file as fetched: its lives are decoded again when the model
    /// after 2025 is switched on, and when the WebGL context is restored.
    grid_bytes: Option<Rc<Vec<u8>>>,
    /// The municipalities' outlines for taps: coarse, fine.
    shapes: [Option<Shapes>; 2],
    highway_shapes: Option<HighwayShapes>,
    selection: Option<Selection>,
    /// The selection before the last tap: a double tap gives it back.
    before_tap: Option<Option<Selection>>,
    /// The windows of the markers (start, end), and those listed now.
    markers: Vec<(f64, f64)>,
    markers_mask: u64,
    /// The model after 2025: switched on; its leaving times are on the
    /// graphics card; its file is being loaded.
    model_wanted: bool,
    model_ready: bool,
    model_loading: bool,
    /// A year of the model asked for before the model was ready.
    model_year_wanted: Option<i32>,
    /// The opacity of the dots that are in the picture of the end of 2025 and
    /// not in the model's: 1 outside the model, 0 in it.
    fade: f64,
    fade_anim: Option<FadeAnim>,
    /// The dots in the model's picture at each of its year ends, counted
    /// from the model file.
    model_counts: Option<Vec<u64>>,
    model_load: Option<ModelTimes>,
    /// The browser took the WebGL context away (it may give it back).
    context_lost: bool,
    /// A tab that shows the canvas is on screen (Map or Density): frames
    /// are asked for and drawn only then.
    active: bool,
    /// The frames of the map of dots drawn since the page was loaded.
    frames: Rc<Cell<u64>>,
    /// The Density tab is shown: the canvas draws the density view.
    density_tab: bool,
    /// The living dots of each 250 m cell at each year end (built when the
    /// Density tab is first shown), and the surface of the time shown.
    density_cells: Option<DensityCells>,
    density_loading: bool,
    density_surface: Surface,
    /// The time whose surface is on the graphics card.
    density_t: Option<f64>,
    /// The highest level that surface reaches, in vehicles per km².
    density_top: f64,
    /// The times of the last surface made: sum, smooth, upload (ms).
    density_ms: (f64, f64, f64),
    density_frames: Rc<Cell<u64>>,
    /// The tops of the terraces of every year end (world x, world y, height
    /// in metres), once the density cells are built: the first view holds them.
    density_tops: Vec<(f32, f32, f32)>,
    /// The whole surface of the density view, for the bounds as they are.
    whole: oblique::Whole,
    /// The density view's own framing: the ground point at its centre and its
    /// scale. `None`: its first view, which holds the whole surface and
    /// follows the window.
    dcam: Option<((f64, f64), f64)>,
    /// The camera of the map of dots as it was when `dcam` was last set from
    /// it, or it from `dcam`: when it has changed since, the density view
    /// takes its place and scale from it again.
    dcam_for: Camera,
    /// Where the density view is seen from.
    view: Oblique,
    turn_anim: Option<TurnAnim>,
    /// The drag in progress moves the density view (shift key, right button)
    /// instead of turning it.
    drag_pans: bool,
    /// The view the test drivers were last told of.
    told_view: Option<ObliqueDraw>,
    /// `roads.json`, ready for the screen (fetched on zooming in).
    roads: Option<LabelData>,
    roads_requested: bool,
    /// The canvas of the names, over the map.
    labels: Option<(HtmlCanvasElement, web_sys::CanvasRenderingContext2d)>,
    /// The camera and the canvas the names were laid out for.
    labels_cam: Option<(Camera, Viewport)>,
    labels_hidden: bool,
    /// How many times the names were laid out (for test drivers).
    label_layouts: u32,
    /// The widths of the texts already measured: (style, size, text).
    label_widths: std::collections::HashMap<(labels::Style, u32, String), f32>,
    /// The satellite image under the map of dots is switched on (the layer
    /// itself is the renderer's, once its files are loaded).
    sat: bool,
    /// With it: the app's own water over the image, or the image's.
    sat_water: gl::Water,
    /// The opacity of the veil over the satellite image outside the 82.
    sat_veil: f64,
    /// Its description and its 40 m image were asked for.
    underlay_requested: bool,
    /// The names on the map of dots are switched on.
    names: bool,
    /// The tiles on their way (until they are on the graphics card).
    tiles_in_flight: Vec<underlay::Key>,
    /// The tiles that have arrived, decoded, and wait for their frame.
    tiles_arrived: Vec<(underlay::Key, web_sys::HtmlImageElement)>,
    /// The frames that drew the underlay, and what the test drivers were last told.
    underlay_frames: Rc<Cell<u64>>,
    told_underlay: Option<(bool, bool, UnderlayStats, usize, usize)>,
}

fn now_ms() -> f64 {
    crate::data::loader::now_ms()
}

fn set_global(name: &str, value: &JsValue) {
    if let Some(w) = web_sys::window() {
        let _ = js_sys::Reflect::set(&w, &JsValue::from_str(name), value);
    }
}

fn wasm_memory_bytes() -> f64 {
    wasm_bindgen::memory()
        .dyn_into::<js_sys::WebAssembly::Memory>()
        .ok()
        .and_then(|m| m.buffer().dyn_into::<js_sys::ArrayBuffer>().ok())
        .map(|b| b.byte_length() as f64)
        .unwrap_or(0.0)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

fn summary(values: &[f64]) -> (f64, f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (values.iter().sum::<f64>() / values.len() as f64, percentile(&sorted, 0.95), *sorted.last().unwrap())
}

impl MapCore {
    /// The first and the last year end of the model after 2025, from
    /// `values.json` (until it is loaded: the record's last year only).
    fn model_years(&self) -> (i32, i32) {
        self.values.as_ref().and_then(|v| v.model_years()).unwrap_or((LAST_YEAR, LAST_YEAR))
    }

    /// The year ends the time can show now: the record's, or the model's
    /// (only its first until its file is loaded).
    fn year_range(&self) -> (i32, i32) {
        if !self.model_wanted {
            (FIRST_YEAR, LAST_YEAR)
        } else if self.model_ready {
            self.model_years()
        } else {
            (LAST_YEAR, LAST_YEAR)
        }
    }

    /// The year whose end the picture has reached.
    fn year(&self) -> i32 {
        let (first, last) = self.year_range();
        ((self.t + 1e-9).floor() as i32 - 1).clamp(first, last)
    }

    /// The model after 2025 is on and drawn.
    fn in_model(&self) -> bool {
        self.model_wanted && self.model_ready
    }

    fn model_status(&self) -> ModelStatus {
        match (self.model_wanted, self.model_ready) {
            (false, _) => ModelStatus::Off,
            (true, false) => ModelStatus::Loading,
            (true, true) => ModelStatus::On,
        }
    }

    /// How the dots' leaving times are used in the next frame: in the model,
    /// and while the picture fades back from it.
    fn model_draw(&self) -> Option<ModelDraw> {
        (self.model_ready && (self.model_wanted || self.fade < 1.0))
            .then(|| ModelDraw { base_units: crate::data::grid::time_units(self.year0, BASE_T) as f32, fade: self.fade as f32 })
    }

    /// What marks the selection: an autoroute piece; the municipality when
    /// the panel shows its own count; its whole part when the panel shows the
    /// part's value.
    fn marked(&self) -> Marked {
        match &self.selection {
            None => Marked::Nothing,
            Some(Selection::Highway(_)) => Marked::Piece,
            Some(Selection::Municipality(code)) => {
                if self.model_wanted {
                    return Marked::Municipality;
                }
                match &self.values {
                    Some(v) if v.municipal_count(code, self.year()).is_none() => {
                        v.municipality(code).and_then(|m| part_index(&m.part)).map(Marked::Part).unwrap_or(Marked::Municipality)
                    }
                    _ => Marked::Municipality,
                }
            }
        }
    }

    /// The order in which the municipalities' names are tried: by their
    /// count of the last year the public table has, the largest first (the
    /// count orders the names; it is not shown).
    fn rank_places(&mut self) {
        let (Some(values), Some(data)) = (&self.values, &mut self.roads) else {
            return;
        };
        let Some((_, last)) = values.municipal_years() else {
            return;
        };
        let mut order: Vec<(i64, usize)> = data.municipalities.iter().enumerate().map(|(i, m)| (values.municipal_count(&m.code, last).unwrap_or(0), i)).collect();
        order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (rank, (_, i)) in order.into_iter().enumerate() {
            data.municipalities[i].rank = rank as u32;
        }
    }

    /// The outlines for a tap: those the base map draws at this scale.
    fn shapes_in_use(&self) -> Option<&Shapes> {
        if self.cam.scale < basemap::FINE_BELOW_M_PER_PX {
            self.shapes[1].as_ref().or(self.shapes[0].as_ref())
        } else {
            self.shapes[0].as_ref().or(self.shapes[1].as_ref())
        }
    }

    /// Put the lines of the selection on the graphics card.
    fn rebuild_highlight(&mut self) {
        let Some(r) = &mut self.renderer else {
            return;
        };
        r.highlight.clear_selection(&r.gl);
        match &self.selection {
            Some(Selection::Municipality(code)) => {
                for level in 0..2 {
                    let Some(shapes) = &self.shapes[level] else {
                        continue;
                    };
                    let Some(m) = shapes.get(code) else {
                        continue;
                    };
                    r.highlight.municipality[level] = Highlight::line_set(&r.gl, &shapes.municipality_outline(code)).ok();
                    if let Some(p) = part_index(&m.part) {
                        if r.highlight.parts[level][p].is_none() {
                            r.highlight.parts[level][p] = Highlight::line_set(&r.gl, &shapes.part_outline(&m.part)).ok();
                        }
                    }
                }
            }
            Some(Selection::Highway(id)) => {
                if let Some(h) = &self.highway_shapes {
                    let lines = h.piece_lines(id);
                    if !lines.is_empty() {
                        r.highlight.piece = Highlight::line_set(&r.gl, &lines).ok();
                    }
                }
            }
            None => {}
        }
        self.dirty = true;
    }

    /// The markers listed at the time shown, as bits.
    fn markers_at(&self) -> u64 {
        let mut mask = 0u64;
        for (i, &(start, end)) in self.markers.iter().enumerate().take(64) {
            if start < self.t && self.t <= end {
                mask |= 1 << i;
            }
        }
        mask
    }

    fn n_dots(&self) -> f64 {
        if let Some(v) = &self.values {
            if self.in_model() {
                // as in the video: through the model's years the opacity stays what it was at the
                // end of 2025, so a thinning picture is seen as fewer dots, not as darker ones
                return v.dots_at(BASE_T);
            }
            return v.dots_at(self.t.min(BASE_T));
        }
        match &self.living {
            Some(l) if !l.is_empty() => {
                let i = (self.year() - self.year0 as i32).clamp(0, l.len() as i32 - 1) as usize;
                l[i] as f64
            }
            _ => 0.0,
        }
    }

    /// The whole surface again, after the bounds or the tops of the terraces changed.
    fn rebuild_whole(&mut self) {
        let b = self.bounds;
        self.whole = oblique::Whole::new((b.x0, b.y0, b.x1, b.y1), &self.density_tops);
        self.dirty = true;
    }

    /// The room above the centre of the density view, in CSS pixels: to the
    /// top of the part of the canvas the panels leave free, less a small margin.
    fn top_room(&self) -> f64 {
        let (_, py) = self.vp.pivot();
        (py - self.vp.inset_top - oblique::TOP_ROOM_MARGIN_PX).max(1.0)
    }

    /// The widest scale of the density view, which is its first view's: the
    /// whole surface fits the free part of the canvas, the top of the highest
    /// terrace of any year included (`oblique::Whole::scale`).
    fn density_widest(&self) -> f64 {
        let (w, h) = self.vp.free_size();
        self.whole.scale(w, h, self.top_room())
    }

    /// The closest scale of the density view, in metres a CSS pixel.
    fn density_closest(&self) -> f64 {
        oblique::CLOSEST_M_PER_PX.min(self.density_widest())
    }

    /// The density view's framing: the ground point at its centre and its
    /// scale. Its first view when it has no framing of its own, or one as
    /// wide as the first view.
    fn density_frame(&self) -> ((f64, f64), f64) {
        let widest = self.density_widest();
        match self.dcam {
            Some((ground, scale)) if scale < widest * 0.999 => (ground, scale.max(self.density_closest())),
            _ => (self.whole.ground, widest),
        }
    }

    /// The scale of the density view.
    fn density_scale(&self) -> f64 {
        self.density_frame().1
    }

    /// The camera of the map of dots changed since the density view last
    /// followed it (the Map tab was used, the address was edited, a measuring
    /// run moved it): the density view takes its place and scale from it; at
    /// the map's widest view, the density view is at its own first view.
    fn sync_density(&mut self) {
        if self.cam != self.dcam_for {
            self.dcam = if self.cam.is_widest(&self.bounds, &self.vp) {
                None
            } else {
                let pivot = self.vp.pivot();
                Some((self.cam.screen_to_world(&self.vp, pivot.0, pivot.1), self.cam.scale))
            };
            self.dcam_for = self.cam;
        }
    }

    /// The lowest angle above the horizon the density view may be seen from
    /// at its scale (`oblique::Whole::lowest_elevation`).
    fn min_elevation(&self) -> f64 {
        self.whole.lowest_elevation(self.density_scale(), self.density_widest(), self.top_room())
    }

    /// The scale of the view on screen: the map of dots', or the density view's.
    fn shown_scale(&self) -> f64 {
        if self.density_tab {
            self.density_scale()
        } else {
            self.cam.scale
        }
    }

    /// The density view's point of view. Its centre (the pivot) is the middle
    /// of the part of the canvas the panels leave free. At its first view the
    /// whole surface is centred there; otherwise the ground point there is
    /// the one the map of dots shows there, so that the two tabs show the
    /// same place.
    fn oblique_draw(&self) -> ObliqueDraw {
        let (ground, scale) = self.density_frame();
        ObliqueDraw { view: self.view, pivot: self.vp.pivot(), ground, scale }
    }

    /// Set the density view's framing from a ground point at its centre and
    /// a scale; the camera of the map of dots follows (the same ground point
    /// at the same place, at the scale nearest the map's own range). At its
    /// widest scale the density view is its first view, and the map its
    /// widest view.
    fn set_density_camera(&mut self, ground: (f64, f64), scale: f64) {
        let pivot = self.vp.pivot();
        let widest = self.density_widest();
        let scale = scale.clamp(self.density_closest(), widest);
        if scale >= widest * 0.999 {
            self.dcam = None;
            self.cam = Camera::widest(&self.bounds, &self.vp);
        } else {
            // the ground point stays inside the frame of the data
            let (gx, gy) = (ground.0.clamp(self.bounds.x0, self.bounds.x1), ground.1.clamp(self.bounds.y0, self.bounds.y1));
            self.dcam = Some(((gx, gy), scale));
            if scale >= Camera::widest_scale(&self.bounds, &self.vp) * 0.999 {
                self.cam = Camera::widest(&self.bounds, &self.vp);
            } else {
                self.cam.scale = scale;
                self.cam.cx = gx - (pivot.0 - self.vp.w / 2.0) * scale;
                self.cam.cy = gy + (pivot.1 - self.vp.h / 2.0) * scale;
            }
        }
        self.dcam_for = self.cam;
    }

    /// Move the view by a number of CSS pixels (the ground follows the finger).
    fn pan_screen(&mut self, dx: f64, dy: f64) {
        if self.density_tab {
            self.sync_density();
            let o = self.oblique_draw();
            let d = o.view.to_ground(o.scale, dx, -dy);
            self.set_density_camera((o.ground.0 - d.0, o.ground.1 - d.1), o.scale);
        } else {
            let (bounds, vp) = (self.bounds, self.vp);
            self.cam.pan_px(&bounds, &vp, dx, dy);
        }
    }

    /// Multiply the scale by `factor`, keeping the ground point under the
    /// screen point (sx, sy) where it is.
    fn zoom_screen(&mut self, sx: f64, sy: f64, factor: f64) {
        if self.density_tab {
            self.sync_density();
            let o = self.oblique_draw();
            let under = o.ground_at(sx, sy);
            let widest = self.density_widest();
            let scale = (o.scale * factor).clamp(self.density_closest(), widest);
            let d = o.view.to_ground(scale, sx - o.pivot.0, o.pivot.1 - sy);
            self.set_density_camera((under.0 - d.0, under.1 - d.1), scale);
        } else {
            let (bounds, vp) = (self.bounds, self.vp);
            self.cam.zoom_about(&bounds, &vp, sx, sy, factor);
        }
    }

    /// The density view is its first view: direction, angle and the widest scale.
    fn at_first_view(&self) -> bool {
        self.view.is_first() && self.density_scale() >= self.density_widest() * 0.999
    }

    /// A finger or a button is down on the map.
    fn playing_gesture(&self) -> bool {
        !self.pointers.is_empty() || self.zoom_anim.is_some() || self.turn_anim.is_some()
    }

    /// The scale bar of the view on screen: a round length and its size.
    fn scale_bar(&self) -> ScaleBar {
        let (metres, px) = camera::scale_bar(self.shown_scale(), SCALE_BAR_MAX_PX);
        ScaleBar { metres, px: (px * 2.0).round() / 2.0 }
    }

    fn after_camera_change(&mut self) {
        self.follow_widest = self.cam.is_widest(&self.bounds, &self.vp);
        self.dirty = true;
    }

    /// Fit the canvas's buffer to its size on the screen.
    fn resize(&mut self) {
        let Some(canvas) = &self.canvas else {
            return;
        };
        let dpr = web_sys::window().map(|w| w.device_pixel_ratio()).unwrap_or(1.0);
        let (w, h) = (canvas.client_width() as f64, canvas.client_height() as f64);
        if w < 1.0 || h < 1.0 {
            return;
        }
        let (pw, ph) = ((w * dpr).round() as u32, (h * dpr).round() as u32);
        if canvas.width() != pw || canvas.height() != ph {
            canvas.set_width(pw);
            canvas.set_height(ph);
        }
        let insets = (self.vp.inset_left, self.vp.inset_top, self.vp.inset_bottom);
        self.vp = Viewport::new(w, h, dpr);
        (self.vp.inset_left, self.vp.inset_top, self.vp.inset_bottom) = insets;
        self.refit();
    }

    /// After the window, the panels or the bounds changed.
    fn refit(&mut self) {
        if let Some((centre, scale)) = self.wanted.take() {
            self.cam = Camera::widest(&self.bounds, &self.vp);
            if let Some(z) = scale {
                self.cam.scale = z;
                let (cx, cy) = centre.map(|(x, y)| camera::to_world(x, y)).unwrap_or(self.bounds.centre());
                self.cam.cx = cx;
                self.cam.cy = cy;
                self.cam.clamp(&self.bounds, &self.vp);
            }
            self.follow_widest = self.cam.is_widest(&self.bounds, &self.vp);
        } else if self.follow_widest {
            self.cam = Camera::widest(&self.bounds, &self.vp);
        } else {
            self.cam.clamp(&self.bounds, &self.vp);
            self.follow_widest = self.cam.is_widest(&self.bounds, &self.vp);
        }
        self.dirty = true;
    }

    /// The time the density view shows: the time shown, and in the years of
    /// the model after 2025 the end of the record's last year.
    fn density_time(&self) -> f64 {
        self.t.min(BASE_T)
    }

    /// One frame of the density view: the surface is made again only when
    /// the time shown has changed.
    fn draw_density(&mut self, timed: bool) -> f64 {
        let t = self.density_time();
        let o = self.oblique_draw();
        let frame = Frame { cam: self.cam, vp: self.vp, t, year0: self.year0, n_dots: 0.0, wide_scale: self.wide_scale, model: None, marked: Marked::Nothing, underlay: None, veil: 0.0 };
        let Some(r) = &mut self.renderer else {
            return 0.0;
        };
        let t0 = if timed { now_ms() } else { 0.0 };
        if r.density.is_none() {
            match DensityLayer::new(&r.gl) {
                Ok(layer) => r.density = Some(layer),
                Err(e) => web_sys::console::error_1(&JsValue::from_str(&format!("the density view: {e}"))),
            }
            self.density_t = None;
        }
        if let Some(layer) = &mut r.density {
            if !layer.has_mask() {
                match layer.make_mask(&r.gl, &r.basemap, &self.bounds) {
                    Ok(true) => {
                        if let Some((w, h, m)) = layer.mask_info() {
                            web_sys::console::log_1(&JsValue::from_str(&format!("density view: the land of the 82 drawn into a texture of {w} x {h} ({m:.1} m a pixel)")));
                        }
                    }
                    Ok(false) => {}
                    Err(e) => web_sys::console::error_1(&JsValue::from_str(&format!("the density view: {e}"))),
                }
            }
            if let Some(cells) = &self.density_cells {
                if self.density_t != Some(t) || !layer.has_surface {
                    let a = now_ms();
                    self.density_surface.sum(cells, t);
                    let b = now_ms();
                    self.density_surface.smooth();
                    let c = now_ms();
                    if let Err(e) = layer.set_surface(&r.gl, &self.density_surface.texels, &self.density_surface.blocks) {
                        web_sys::console::error_1(&JsValue::from_str(&e));
                    }
                    let d = now_ms();
                    self.density_ms = (b - a, c - b, d - c);
                    self.density_t = Some(t);
                    self.density_top = level_index(self.density_surface.max).map(level_value).unwrap_or(0.0);
                    if let Some(s) = &mut self.script {
                        s.surfaces.push(self.density_ms);
                    }
                }
            }
        }
        r.draw_density(&frame, &o, self.density_top);
        self.dirty = false;
        self.density_frames.set(self.density_frames.get() + 1);
        if timed {
            let mut px = [0u8; 4];
            let _ = r.gl.read_pixels_with_opt_u8_array(0, 0, 1, 1, gl::Gl::RGBA, gl::Gl::UNSIGNED_BYTE, Some(&mut px));
            now_ms() - t0
        } else {
            0.0
        }
    }

    /// The density view can be drawn in full: its cells are built and the
    /// land texture is made.
    fn density_ready(&self) -> bool {
        self.density_cells.is_some() && self.renderer.as_ref().and_then(|r| r.density.as_ref()).is_some_and(|d| d.has_mask() && d.has_surface)
    }

    /// The satellite image's 40 m image is on the graphics card.
    fn underlay_ready(&self) -> bool {
        self.renderer.as_ref().and_then(|r| r.underlay.as_ref()).is_some_and(|u| u.has_wide())
    }

    /// For test drivers: what of the satellite image the last frame drew
    /// (`window.gmvUnderlay`), told when it changes.
    fn tell_underlay(&mut self) {
        let loaded = self.renderer.as_ref().and_then(|r| r.underlay.as_ref()).map(|u| u.tiles_loaded()).unwrap_or(0);
        let stats = if self.sat { self.stats.underlay } else { UnderlayStats::default() };
        let key = (self.sat, self.underlay_ready(), stats, loaded, self.tiles_in_flight.len());
        if self.told_underlay == Some(key) {
            return;
        }
        self.told_underlay = Some(key);
        let json = serde_json::json!({
            "on": self.sat, "ready": self.underlay_ready(), "wide_drawn": stats.wide, "tiles_drawn": stats.tiles, "tiles_missing": stats.missing,
            "alpha": stats.alpha, "tiles_loaded": loaded, "tiles_in_flight": self.tiles_in_flight.len(), "scale": self.cam.scale,
            "water": if self.sat_water == gl::Water::Image { "image" } else { "plain" }, "frames": self.underlay_frames.get(),
            "tiles_below": underlay::TILES_BELOW, "veil": self.sat_veil,
            "fine_below": underlay::FINE_BELOW, "fine_drawn": stats.fine, "fine_missing": stats.fine_missing,
            "fine_loaded": self.renderer.as_ref().and_then(|r| r.underlay.as_ref()).map(|u| u.fine_loaded()).unwrap_or(0),
        });
        set_global("gmvUnderlay", &JsValue::from_str(&json.to_string()));
    }

    /// Hand a few of the satellite image's tiles that have arrived to the
    /// graphics card (the rest wait for the next frames).
    fn upload_tiles(&mut self) {
        let view = self.cam.view(&self.vp);
        let scale = self.cam.scale;
        let n = self.tiles_arrived.len().min(TILE_UPLOADS_PER_FRAME);
        for (tile, image) in self.tiles_arrived.drain(..n) {
            self.tiles_in_flight.retain(|t| *t != tile);
            let Some(r) = &mut self.renderer else {
                continue;
            };
            if let Some(layer) = &mut r.underlay {
                let keep = layer.meta.wanted(&view, scale);
                if let Err(e) = layer.set_tile(&r.gl, tile, &image, &keep) {
                    web_sys::console::warn_1(&JsValue::from_str(&format!("a tile of the satellite image: {e}")));
                }
            }
        }
    }

    fn draw(&mut self, timed: bool) -> f64 {
        if self.density_tab {
            return self.draw_density(timed);
        }
        if !self.tiles_arrived.is_empty() {
            self.upload_tiles();
        }
        let frame = Frame {
            cam: self.cam,
            vp: self.vp,
            t: self.t,
            year0: self.year0,
            n_dots: self.n_dots(),
            wide_scale: self.wide_scale,
            model: self.model_draw(),
            marked: self.marked(),
            underlay: self.sat.then_some(self.sat_water),
            veil: self.sat_veil as f32,
        };
        let Some(r) = &mut self.renderer else {
            return 0.0;
        };
        let t0 = if timed { now_ms() } else { 0.0 };
        self.stats = r.draw(&frame);
        self.dirty = false;
        self.frames.set(self.frames.get() + 1);
        let ms = if timed {
            // read one pixel back: the call returns only when the graphics
            // card has drawn the frame, which times the drawing itself
            let mut px = [0u8; 4];
            let _ = r.gl.read_pixels_with_opt_u8_array(0, 0, 1, 1, gl::Gl::RGBA, gl::Gl::UNSIGNED_BYTE, Some(&mut px));
            now_ms() - t0
        } else {
            0.0
        };
        if self.sat {
            if self.stats.underlay.wide || self.stats.underlay.tiles > 0 {
                self.underlay_frames.set(self.underlay_frames.get() + 1);
            }
            self.tell_underlay();
        }
        ms
    }

    fn start_script_if_ready(&mut self) {
        let Some(kind) = self.test else {
            return;
        };
        let ready = self.renderer.as_ref().is_some_and(|r| r.dots.is_some()) && self.have_outlines && self.have_highways;
        if !ready || self.script.is_some() || self.test_result.is_some() {
            return;
        }
        if kind == Test::Model {
            // the run of the model needs its leaving times on the graphics card, and the values' years
            if !self.in_model() || self.values.is_none() {
                return;
            }
            self.fade = 0.0;
            self.fade_anim = None;
        }
        if self.sat && kind != Test::Density && !self.underlay_ready() {
            // a run with the satellite image switched on measures it drawn
            return;
        }
        if kind == Test::Density && !(self.density_tab && self.density_ready()) {
            // the run of the density view needs its cells and its land texture
            return;
        }
        self.playing = false;
        self.zoom_anim = None;
        self.turn_anim = None;
        if kind == Test::Density {
            // the run starts from the first view's angles
            self.view = Oblique::FIRST;
        }
        self.script = Some(Script {
            kind,
            start_ms: None,
            intervals: Vec::new(),
            draws: Vec::new(),
            max_vertices: 0,
            saved_cam: self.cam,
            saved_t: self.t,
            saved_view: self.view,
            part_two: None,
            part_three: None,
            part_tilt: None,
            surfaces: Vec::new(),
            underlay_frames: self.underlay_frames.get(),
        });
        self.dirty = true;
    }

    /// Move the time and the camera along a measuring run. Returns false
    /// when the run is over.
    fn advance_script(&mut self, now: f64) -> bool {
        let widest = Camera::widest(&self.bounds, &self.vp);
        let model_last = self.model_years().1 as f64 + 1.0;
        // the density view's lowest angle at its widest scale
        let lowest = self.whole.lowest_elevation_at_widest(self.density_widest(), self.top_room());
        let Some(s) = &mut self.script else {
            return false;
        };
        let start = *s.start_ms.get_or_insert(now);
        let mut u = ((now - start) / TEST_MS).clamp(0.0, 1.0);
        let (first, last) = (FIRST_YEAR as f64, LAST_YEAR as f64 + 1.0);
        // the density run: the sweep of the years, then the zoom and pan, then the turn, each over the usual time
        let mut kind = s.kind;
        let mut over = u >= 1.0;
        let mut closest = CLOSEST_M_PER_PX;
        let mut turn: Option<f64> = None;
        if kind == Test::Density {
            let all = ((now - start) / (3.0 * TEST_MS)).clamp(0.0, 1.0);
            over = all >= 1.0;
            // the density view zooms in to its own closest scale
            closest = oblique::CLOSEST_M_PER_PX.min(widest.scale);
            if all < 1.0 / 3.0 {
                (kind, u) = (Test::Sweep, all * 3.0);
            } else if all < 2.0 / 3.0 {
                (kind, u) = (Test::Zoom, all * 3.0 - 1.0);
                if s.part_two.is_none() {
                    s.part_two = Some((s.intervals.len(), s.draws.len()));
                }
            } else {
                let w = all * 3.0 - 2.0;
                turn = Some(w);
                if s.part_three.is_none() {
                    s.part_three = Some((s.intervals.len(), s.draws.len()));
                }
                if w >= TEST_TURN_SHARE && s.part_tilt.is_none() {
                    s.part_tilt = Some((s.intervals.len(), s.draws.len()));
                }
            }
        }
        if let Some(w) = turn {
            // the third part, at the widest view of the end of the record's last year: a full turn, then
            // the angle above the horizon from its lowest to its highest and back
            self.cam = widest;
            self.t = last;
            self.view = if w < TEST_TURN_SHARE {
                Oblique::new(360.0 * w / TEST_TURN_SHARE, oblique::FIRST_ELEVATION_DEG)
            } else {
                let x = ((w - TEST_TURN_SHARE) / (1.0 - TEST_TURN_SHARE)).clamp(0.0, 1.0);
                let (lo, hi) = (lowest, oblique::MAX_ELEVATION_DEG);
                Oblique::new(0.0, if x < 0.5 { lo + (hi - lo) * (x / 0.5) } else { hi - (hi - lo) * ((x - 0.5) / 0.5) })
            };
            self.dirty = true;
            return !over;
        }
        match kind {
            Test::Density => {}
            Test::Sweep => {
                self.cam = widest;
                self.t = if u < 0.5 { first + (last - first) * (u / 0.5) } else { last - (last - first) * ((u - 0.5) / 0.5) };
            }
            Test::Model => {
                // the model after 2025: from the end of 2025 to the end of its last year, and back
                self.cam = widest;
                self.t = if u < 0.5 { BASE_T + (model_last - BASE_T) * (u / 0.5) } else { model_last - (model_last - BASE_T) * ((u - 0.5) / 0.5) };
            }
            Test::Zoom => {
                self.t = last;
                let (ix, iy) = self.island_centre;
                // 35 % zoom in, 30 % pan, 35 % zoom out
                let (zoom, pan) = if u < 0.35 {
                    (u / 0.35, 0.0)
                } else if u < 0.65 {
                    (1.0, (u - 0.35) / 0.30)
                } else {
                    (1.0 - (u - 0.65) / 0.35, 1.0)
                };
                let scale = widest.scale * (closest / widest.scale).powf(zoom);
                let (tx, ty) = (ix + TEST_PAN_M * pan, iy);
                // the target point comes to the centre of the canvas as the view closes in
                let w = if widest.scale > closest { (scale - closest) / (widest.scale - closest) } else { 0.0 };
                self.cam = Camera { cx: tx + (widest.cx - tx) * w, cy: ty + (widest.cy - ty) * w, scale };
            }
        }
        self.dirty = true;
        !over
    }

    fn finish_script(&mut self) {
        let Some(s) = self.script.take() else {
            return;
        };
        let (mean, p95, worst) = summary(&s.intervals);
        let (dmean, dp95, dworst) = summary(&s.draws);
        let name = match s.kind {
            Test::Sweep => "sweep",
            Test::Zoom => "zoom",
            Test::Model => "model",
            Test::Density => "density",
        };
        let renderer = self.renderer.as_ref().map(|r| r.renderer_name()).unwrap_or_default();
        let three = |v: &[f64]| {
            let (mean, p95, worst) = summary(v);
            serde_json::json!({ "mean": (mean * 100.0).round() / 100.0, "p95": (p95 * 100.0).round() / 100.0, "worst": (worst * 100.0).round() / 100.0 })
        };
        let seconds = if s.kind == Test::Density { 3.0 * TEST_MS / 1000.0 } else { TEST_MS / 1000.0 };
        let mut json = serde_json::json!({
            "test": name,
            "seconds": seconds,
            "frames": s.intervals.len() + 1,
            "frame_ms": three(&s.intervals),
            "draw_and_read_back_ms": three(&s.draws),
            "most_dot_vertices_in_a_frame": s.max_vertices,
            "canvas_css_px": [self.vp.w, self.vp.h],
            "device_pixel_ratio": self.vp.dpr,
            "renderer": renderer,
        });
        if self.sat {
            // the run was made with the satellite image switched on
            json["satellite_image"] = serde_json::json!({
                "frames_that_drew_it": self.underlay_frames.get() - s.underlay_frames,
                "tiles_on_the_graphics_card_at_the_end": self.renderer.as_ref().and_then(|r| r.underlay.as_ref()).map(|l| l.tiles_loaded()).unwrap_or(0),
            });
        }
        if s.kind == Test::Density {
            // the two parts of the run apart, and the times of the surfaces made
            let (i, d) = s.part_two.unwrap_or((s.intervals.len(), s.draws.len()));
            let column = |f: fn(&(f64, f64, f64)) -> f64| s.surfaces.iter().map(f).collect::<Vec<f64>>();
            json["sweep"] = serde_json::json!({ "frames": i + 1, "frame_ms": three(&s.intervals[..i]), "draw_and_read_back_ms": three(&s.draws[..d]) });
            // the third part: the full turn, then the angle above the horizon
            let (i3, d3) = s.part_three.unwrap_or((s.intervals.len(), s.draws.len()));
            let (i4, d4) = s.part_tilt.unwrap_or((s.intervals.len(), s.draws.len()));
            json["zoom_and_pan"] = serde_json::json!({ "frames": i3 - i, "frame_ms": three(&s.intervals[i..i3]), "draw_and_read_back_ms": three(&s.draws[d..d3]), "closest_m_per_px": oblique::CLOSEST_M_PER_PX });
            json["turn"] = serde_json::json!({ "frames": s.intervals.len() - i3, "frame_ms": three(&s.intervals[i3..]), "draw_and_read_back_ms": three(&s.draws[d3..]) });
            json["full_turn"] = serde_json::json!({ "seconds": TEST_TURN_SHARE * TEST_MS / 1000.0, "frames": i4 - i3, "frame_ms": three(&s.intervals[i3..i4]), "draw_and_read_back_ms": three(&s.draws[d3..d4]) });
            json["angle_above_the_horizon"] = serde_json::json!({ "seconds": (1.0 - TEST_TURN_SHARE) * TEST_MS / 1000.0, "from_to_and_back": [self.whole.lowest_elevation_at_widest(self.density_widest(), self.top_room()), oblique::MAX_ELEVATION_DEG], "frames": s.intervals.len() - i4, "frame_ms": three(&s.intervals[i4..]), "draw_and_read_back_ms": three(&s.draws[d4..]) });
            json["surfaces_made"] = serde_json::json!(s.surfaces.len());
            json["surface_ms"] = serde_json::json!({ "sum": three(&column(|t| t.0)), "smooth": three(&column(|t| t.1)), "upload": three(&column(|t| t.2)) });
            json["map_frames_meanwhile"] = serde_json::json!(self.frames.get());
            json["density_frames"] = serde_json::json!(self.density_frames.get());
        }
        let json = json.to_string();
        web_sys::console::log_1(&JsValue::from_str(&json));
        set_global("gmvTestResult", &JsValue::from_str(&json));
        self.test_result = Some(format!(
            "test {name}: {} frames in {:.0} s; frame mean {mean:.1} ms, 95th percentile {p95:.1} ms, worst {worst:.1} ms; drawing and reading one pixel back: mean {dmean:.1} ms, 95th percentile {dp95:.1} ms, worst {dworst:.1} ms",
            s.intervals.len() + 1,
            seconds
        ));
        self.cam = s.saved_cam;
        self.t = s.saved_t;
        self.view = s.saved_view;
        self.refit();
        self.perf_sent_ms = 0.0;
    }

    fn perf_lines(&self) -> Vec<PerfLine> {
        let mut lines = Vec::new();
        let line = |text: String| PerfLine { text, alert: false };
        let recent: Vec<f64> = self.intervals.iter().copied().collect();
        let (mean, p95, _) = summary(&recent);
        lines.push(line(format!("frame time, last {} frames drawn: mean {mean:.1} ms, 95th percentile {p95:.1} ms", recent.len())));
        lines.push(line(format!(
            "dot vertices drawn: {} in {} call(s); radius {:.2} device px, opacity {:.3}",
            crate::i18n::group_digits(self.stats.dot_vertices as i64, ","),
            self.stats.dot_calls,
            self.stats.dot_radius_px,
            self.stats.dot_alpha
        )));
        let year = self.year();
        let show = |v: Option<i64>| v.map(|n| crate::i18n::group_digits(n, ",")).unwrap_or_else(|| "…".into());
        if self.density_tab {
            // the density view: the sum of its surface beside the published value, and the times of its steps
            lines.clear();
            lines.push(line(format!("density view: frame time, last {} frames drawn: mean {mean:.1} ms, 95th percentile {p95:.1} ms", recent.len())));
            let year = ((self.density_time() + 1e-9).floor() as i32 - 1).clamp(FIRST_YEAR, LAST_YEAR);
            if self.density_cells.is_some() && self.density_t.is_some() {
                let whole = self.density_time().fract() == 0.0;
                let sum = self.density_surface.smooth_vehicles();
                let from_values = self.values.as_ref().and_then(|v| v.total(year));
                let differ = whole && from_values.is_some_and(|v| (sum - v as f64).abs() > 0.5);
                lines.push(PerfLine {
                    text: format!(
                        "smoothed surface, end of {year}: its sum {} vehicles | values.json {}{}; highest level reached {}",
                        crate::i18n::group_digits(sum.round() as i64, ","),
                        show(from_values),
                        if !whole { "  (between two year ends)" } else if differ { "  ✗ NOT EQUAL" } else if from_values.is_some() { "  ✓ equal" } else { "" },
                        crate::i18n::group_digits(self.density_top as i64, ",")
                    ),
                    alert: differ,
                });
                lines.push(line(format!(
                    "last surface made: sum {:.2} ms, smooth {:.2} ms, upload {:.2} ms; height {} m for 1 vehicle per km2 (at {}° above the horizon); seen from the direction {:.1}°, {:.1}° above the horizon",
                    self.density_ms.0,
                    self.density_ms.1,
                    self.density_ms.2,
                    density::METRES_PER_VEHICLE_PER_KM2,
                    density::VIEW_ELEVATION_DEG,
                    self.view.az,
                    self.view.el
                )));
            }
        } else if self.in_model() {
            let (first, _) = self.model_years();
            let from_file = self.model_counts.as_ref().and_then(|c| c.get((year - first) as usize).copied()).map(|n| n as i64);
            let from_values = self.values.as_ref().and_then(|v| v.model_remaining(year));
            let differ = matches!((from_file, from_values), (Some(a), Some(b)) if a != b);
            lines.push(PerfLine {
                text: format!(
                    "the model after 2025: dots in its picture, end of {year}: model file {} | values.json {}{}",
                    show(from_file),
                    show(from_values),
                    if differ { "  ✗ NOT EQUAL" } else if from_file.is_some() && from_values.is_some() { "  ✓ equal" } else { "" }
                ),
                alert: differ,
            });

        } else {
            let from_grid = self.living.as_ref().and_then(|l| l.get((year - self.year0 as i32) as usize).copied());
            let from_values = self.values.as_ref().and_then(|v| v.total(year));
            let differ = matches!((from_grid, from_values), (Some(a), Some(b)) if a as i64 != b);
            lines.push(PerfLine {
                text: format!(
                    "living dots, end of {year}: grid {} | values.json {}{}",
                    show(from_grid.map(|n| n as i64)),
                    show(from_values),
                    if differ { "  ✗ NOT EQUAL" } else if from_grid.is_some() && from_values.is_some() { "  ✓ equal" } else { "" }
                ),
                alert: differ,
            });
        }
        if let (Some(v), Some(_), false) = (&self.values, self.model_draw(), self.density_tab) {
            // in the model, and while the picture fades back from it
            lines.push(line(format!(
                "dots of the end of {LAST_YEAR} that are not in the model's picture: {}, drawn at {:.2} of the others' opacity",
                crate::i18n::group_digits((v.dots_at(BASE_T) - v.model_dots_at(BASE_T)).round() as i64, ","),
                self.fade
            )));
        }
        if self.sat && !self.density_tab {
            let u = self.stats.underlay;
            lines.push(line(format!(
                "satellite image: {}; opacity {:.2}; tiles drawn {} ({} at 10 m), not there yet {}, on the graphics card {}",
                if !self.underlay_ready() { "loading" } else if u.wide { "the 40 m image drawn" } else if u.tiles > 0 { "tiles only" } else { "not drawn at this scale" },
                u.alpha,
                u.tiles,
                u.fine,
                u.missing,
                self.renderer.as_ref().and_then(|r| r.underlay.as_ref()).map(|l| l.tiles_loaded()).unwrap_or(0)
            )));
        }
        lines.push(line(format!(
            "T = {:.3}; scale {:.2} m a CSS px; canvas {:.0} × {:.0} CSS px × {:.2}",
            self.t, self.shown_scale(), self.vp.w, self.vp.h, self.vp.dpr
        )));
        if let Some(l) = &self.load {
            lines.push(line(format!(
                "dots: fetch {:.0} ms, expand {:.0} ms, decode {:.0} ms, place {:.0} ms, upload {:.0} ms; {} vertices, {:.1} MB",
                l.fetch,
                l.expand,
                l.decode,
                l.place,
                l.upload,
                crate::i18n::group_digits(l.vertices as i64, ","),
                l.buffer_bytes as f64 / 1e6
            )));
        }
        if let Some(m) = &self.model_load {
            lines.push(line(format!(
                "model: fetch {:.0} ms, expand and decode {:.0} ms, the grid's lives again {:.0} ms, pairing {:.0} ms, upload {:.0} ms; {:.1} MB of leaving times",
                m.fetch,
                m.decode,
                m.grid,
                m.pair,
                m.upload,
                m.leave_bytes as f64 / 1e6
            )));
        }
        for n in &self.notes {
            lines.push(line(n.clone()));
        }
        if let Some(r) = &self.test_result {
            lines.push(line(r.clone()));
        }
        lines
    }

    /// One animation frame.
    fn step(&mut self, now: f64) -> Ui {
        let mut ui = Ui::default();
        let dt = self.last_frame_ms.map(|l| now - l);
        let was_continuous = self.last_continuous;

        if self.script.is_some() {
            if !self.advance_script(now) {
                self.finish_script();
            }
        } else {
            if self.playing {
                let step = if was_continuous { dt.unwrap_or(0.0).clamp(0.0, 100.0) } else { 0.0 };
                self.t += step / PLAY_MS_PER_YEAR;
                let end = self.year_range().1 as f64 + 1.0;
                if self.t >= end {
                    self.t = end;
                    self.playing = false;
                }
                self.dirty = true;
            }
            if let Some(a) = &mut self.zoom_anim {
                let start = *a.start_ms.get_or_insert(now);
                let p = ((now - start) / ZOOM_ANIM_MS).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - p) * (1.0 - p);
                let target = a.from * (a.to / a.from).powf(eased);
                let (sx, sy) = (a.sx, a.sy);
                let factor = target / self.shown_scale();
                self.zoom_screen(sx, sy, factor);
                if p >= 1.0 {
                    self.zoom_anim = None;
                }
                self.after_camera_change();
                ui.view_changed = true;
            }
            if let Some(a) = &mut self.turn_anim {
                let start = *a.start_ms.get_or_insert(now);
                let p = ((now - start) / TURN_ANIM_MS).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - p) * (1.0 - p);
                self.view = a.from.turned(a.d_az * eased, a.d_el * eased);
                let frame_from = a.frame_from;
                if p >= 1.0 {
                    self.turn_anim = None;
                }
                // back to the first view: the place and the scale go there with the angles
                if let Some((g, from)) = frame_from {
                    let (g0, widest) = (self.whole.ground, self.density_widest());
                    if p >= 1.0 {
                        self.set_density_camera(g0, widest);
                        self.follow_widest = true;
                    } else {
                        self.dcam = Some(((g.0 + (g0.0 - g.0) * eased, g.1 + (g0.1 - g.1) * eased), from * (widest / from).powf(eased)));
                    }
                }
                self.dirty = true;
                ui.view_changed = true;
            }
        }
        if self.density_tab {
            // the density view follows the map's camera when that one changed; and its angle above the
            // horizon is no lower than its scale allows
            self.sync_density();
            let raised = self.view.raised_to(self.min_elevation());
            if raised != self.view {
                self.view = raised;
                self.dirty = true;
                ui.view_changed = true;
            }
        }

        // a year of the model asked for by the address, once the model is ready
        if self.in_model() && self.values.is_some() {
            if let Some(y) = self.model_year_wanted.take() {
                let (first, last) = self.model_years();
                self.t = y.clamp(first, last) as f64 + 1.0;
                self.dirty = true;
            }
        }
        if let Some(a) = &mut self.fade_anim {
            let start = *a.start_ms.get_or_insert(now);
            let p = ((now - start) / MODEL_FADE_MS).clamp(0.0, 1.0);
            self.fade = a.from + (a.to - a.from) * p;
            if p >= 1.0 {
                self.fade_anim = None;
            }
            self.dirty = true;
        }
        if !self.model_wanted && self.t != BASE_T && self.fade < 1.0 {
            // away from the end of 2025 with the model off: nothing is left of its fade
            self.fade = 1.0;
            self.fade_anim = None;
            self.dirty = true;
        }

        // the device's pixels a CSS pixel, read again before a frame is
        // drawn: a window moved to another screen changes it without any
        // change of size (see also `watch_pixel_ratio`)
        if self.dirty {
            if let Some(dpr) = web_sys::window().map(|w| w.device_pixel_ratio()) {
                if dpr.is_finite() && dpr > 0.0 && (dpr.max(0.5) - self.vp.dpr).abs() > 1e-3 {
                    self.resize();
                }
            }
        }

        let in_script = self.script.is_some();
        if self.dirty && self.renderer.is_some() {
            let draw_ms = self.draw(in_script);
            // the time since the frame before, when the frames follow one another
            if let Some(dt) = dt {
                if was_continuous || dt < 100.0 {
                    if self.intervals.len() == PERF_FRAMES {
                        self.intervals.pop_front();
                    }
                    self.intervals.push_back(dt);
                    if let Some(s) = &mut self.script {
                        if s.start_ms.is_some_and(|st| now > st) {
                            s.intervals.push(dt);
                        }
                    }
                }
            }
            if let Some(s) = &mut self.script {
                s.draws.push(draw_ms);
                s.max_vertices = s.max_vertices.max(self.stats.dot_vertices);
            }
            self.last_frame_ms = Some(now);
            if !self.ready_flagged && self.have_outlines && self.have_highways && self.renderer.as_ref().is_some_and(|r| r.dots.is_some()) {
                self.ready_flagged = true;
                set_global("gmvReady", &JsValue::TRUE);
            }
            if self.density_tab {
                // for test drivers: the density view is drawn in full
                set_global("gmvDensityReady", &JsValue::from_bool(self.density_ready()));
                if self.test == Some(Test::Density) && self.script.is_none() && self.test_result.is_none() {
                    self.start_script_if_ready();
                }
            }
        } else if self.renderer.is_none() && !self.context_lost {
            // without WebGL 2 nothing is drawn here (the plain map follows
            // the year by itself); the clock of play runs all the same
            self.dirty = false;
            self.last_frame_ms = Some(now);
        }

        // tiles of the satellite image still wait for their frame: draw again
        let tiles_wait = !self.density_tab && !self.tiles_arrived.is_empty() && self.renderer.is_some();
        if tiles_wait {
            self.dirty = true;
        }
        ui.again = self.playing || self.zoom_anim.is_some() || self.turn_anim.is_some() || self.script.is_some() || self.fade_anim.is_some() || tiles_wait;
        self.last_continuous = ui.again;
        ui.year = Some(self.year());
        let mask = self.markers_at();
        if mask != self.markers_mask {
            self.markers_mask = mask;
            ui.markers = Some(mask);
        }
        ui.playing = Some(self.playing);
        let bar = self.scale_bar();
        if self.density_tab {
            ui.angles = Some((self.view.az, self.view.el));
            ui.first_view = Some(self.at_first_view());
            // for test drivers: where the density view is seen from (outside a measuring run)
            let o = self.oblique_draw();
            if self.script.is_none() && self.told_view != Some(o) {
                self.told_view = Some(o);
                let json = serde_json::json!({
                    "az": o.view.az, "el": o.view.el, "scale": o.scale, "pivot": [o.pivot.0, o.pivot.1], "ground": [o.ground.0, o.ground.1],
                    "height_factor": o.view.height_factor(), "closest": self.density_closest(), "first_view": self.at_first_view(),
                    "widest": self.density_widest(), "min_el": self.min_elevation(),
                    "min_el_at_widest": self.whole.lowest_elevation_at_widest(self.density_widest(), self.top_room()),
                    "tops_of_every_year": self.density_tops.len(), "top_room_px": self.top_room(),
                });
                set_global("gmvDensityView", &JsValue::from_str(&json.to_string()));
            }
        }
        if self.sent_bar != Some(bar) {
            self.sent_bar = Some(bar);
            ui.scale_bar = Some(bar);
        }
        if (self.show_perf || self.test.is_some()) && (now - self.perf_sent_ms > 250.0 || !ui.again) {
            self.perf_sent_ms = now;
            ui.perf = Some(self.perf_lines());
        }
        if self.cam.scale < basemap::FINE_BELOW_M_PER_PX && !self.fine_requested && self.have_outlines {
            self.fine_requested = true;
            ui.fetch_fine = true;
        }
        // the main roads and the names: fetched when the map of dots is first seen at their scale; and,
        // outside a measuring run, as soon as the dots are drawn, because the file also holds the places
        // of the municipalities' names, which are shown at the wide scales
        let wanted = self.cam.scale < labels::ROADS_BELOW || (self.ready_flagged && self.test.is_none());
        if !self.density_tab && wanted && !self.roads_requested && self.have_outlines && self.renderer.is_some() {
            self.roads_requested = true;
            ui.fetch_roads = true;
        }
        // the names were laid out for another camera, or for another canvas
        // (not during a measuring run, and not under the density view, which has none)
        ui.labels_stale = self.labels.is_some() && !self.density_tab && self.script.is_none() && self.labels_cam != Some((self.cam, self.vp));
        // during a measuring run the camera never rests: the tiles of the view are asked for as they are missed
        ui.fetch_tiles = self.sat && self.script.is_some() && self.stats.underlay.missing > 0;
        // the satellite image is on by default: nothing of it is asked for before the first frame with dots
        ui.fetch_underlay = self.sat && self.ready_flagged && !self.underlay_requested && !self.density_tab && self.active && self.renderer.is_some();
        ui
    }
}

struct Inner {
    core: RefCell<MapCore>,
    raf: RefCell<Option<Closure<dyn FnMut(f64)>>>,
    url_cb: RefCell<Option<Closure<dyn FnMut()>>>,
    url_timer: Cell<Option<i32>>,
    /// Lays the names out a moment after the camera has come to rest.
    labels_cb: RefCell<Option<Closure<dyn FnMut()>>>,
    labels_timer: Cell<Option<i32>>,
    listeners: RefCell<Vec<Closure<dyn FnMut(web_sys::Event)>>>,
    observer: RefCell<Option<(web_sys::ResizeObserver, Closure<dyn FnMut(JsValue)>)>>,
    /// Loads the data files again (after the WebGL context was restored).
    reload: RefCell<Option<Rc<dyn Fn()>>>,
}

/// The index of a part in the grid's order: the island of Montréal, Laval,
/// the ring.
fn part_index(part: &str) -> Option<usize> {
    ["island", "laval", "ring"].iter().position(|p| *p == part)
}

/// The map, as the rest of the page holds it.
#[derive(Clone)]
pub struct MapHandle(Rc<Inner>);

impl MapHandle {
    pub fn new(signals: MapSignals, show_perf: bool, test: Option<Test>, fragment: &Fragment, seed: u64) -> Self {
        let bounds = camera::default_bounds();
        let vp = Viewport::new(800.0, 600.0, 1.0);
        // the model after 2025, asked for by the address or by its measuring
        // run: the picture waits at the end of 2025 until its file is loaded
        let model_wanted = fragment.model || test == Some(Test::Model);
        let year = if model_wanted { LAST_YEAR } else { fragment.year.unwrap_or(LAST_YEAR).min(LAST_YEAR) };
        let core = MapCore {
            signals,
            show_perf,
            test,
            canvas: None,
            renderer: None,
            cam: Camera::widest(&bounds, &vp),
            vp,
            bounds,
            have_outlines: false,
            have_highways: false,
            island_centre: bounds.centre(),
            wide_scale: dots::video_wide_scale(&bounds),
            follow_widest: true,
            wanted: Some((fragment.centre, fragment.scale)),
            t: year as f64 + 1.0,
            playing: false,
            values: None,
            living: None,
            year0: FIRST_YEAR as u32,
            dirty: true,
            scheduled: false,
            last_frame_ms: None,
            last_continuous: false,
            pointers: Vec::new(),
            press: None,
            last_tap: None,
            zoom_anim: None,
            script: None,
            test_result: None,
            intervals: VecDeque::with_capacity(PERF_FRAMES),
            perf_sent_ms: 0.0,
            stats: DrawStats::default(),
            load: None,
            notes: Vec::new(),
            fine_requested: false,
            sent_bar: None,
            ready_flagged: false,
            seed,
            grid_bytes: None,
            shapes: [None, None],
            highway_shapes: None,
            selection: fragment.selection.clone(),
            before_tap: None,
            markers: Vec::new(),
            markers_mask: 0,
            model_wanted,
            model_ready: false,
            model_loading: false,
            model_year_wanted: if model_wanted { fragment.year } else { None },
            fade: 1.0,
            fade_anim: None,
            model_counts: None,
            model_load: None,
            context_lost: false,
            active: fragment.tab.on_canvas(),
            frames: Rc::new(Cell::new(0)),
            density_tab: fragment.tab == Tab::Density,
            density_cells: None,
            density_loading: false,
            density_surface: Surface::new(),
            density_t: None,
            density_top: 0.0,
            density_ms: (0.0, 0.0, 0.0),
            density_frames: Rc::new(Cell::new(0)),
            density_tops: Vec::new(),
            whole: oblique::Whole::new((bounds.x0, bounds.y0, bounds.x1, bounds.y1), &[]),
            dcam: None,
            dcam_for: Camera::widest(&bounds, &vp),
            view: fragment.view.map(|(az, el)| Oblique::new(az, el)).unwrap_or(Oblique::FIRST),
            turn_anim: None,
            drag_pans: false,
            told_view: None,
            roads: None,
            roads_requested: false,
            labels: None,
            labels_cam: None,
            labels_hidden: true,
            label_layouts: 0,
            label_widths: std::collections::HashMap::new(),
            sat: fragment.sat.unwrap_or(true),
            names: fragment.names.unwrap_or(true),
            sat_water: gl::Water::default(),
            sat_veil: underlay::VEIL,
            underlay_requested: false,
            tiles_in_flight: Vec::new(),
            tiles_arrived: Vec::new(),
            underlay_frames: Rc::new(Cell::new(0)),
            told_underlay: None,
        };
        // for test drivers: the number of frames drawn so far, of the map of dots and of the density view
        // (and of the frames that drew the satellite image)
        for (name, frames) in [("gmvFrames", core.frames.clone()), ("gmvDensityFrames", core.density_frames.clone()), ("gmvUnderlayFrames", core.underlay_frames.clone())] {
            let counter = Closure::<dyn Fn() -> f64>::new(move || frames.get() as f64);
            set_global(name, counter.as_ref());
            counter.forget();
        }
        let handle = MapHandle(Rc::new(Inner {
            core: RefCell::new(core),
            raf: RefCell::new(None),
            url_cb: RefCell::new(None),
            url_timer: Cell::new(None),
            labels_cb: RefCell::new(None),
            labels_timer: Cell::new(None),
            listeners: RefCell::new(Vec::new()),
            observer: RefCell::new(None),
            reload: RefCell::new(None),
        }));
        let weak = Rc::downgrade(&handle.0);
        *handle.0.raf.borrow_mut() = Some(Closure::new(move |now: f64| {
            if let Some(inner) = weak.upgrade() {
                MapHandle(inner).frame(now);
            }
        }));
        let weak = Rc::downgrade(&handle.0);
        *handle.0.url_cb.borrow_mut() = Some(Closure::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.url_timer.set(None);
                MapHandle(inner).write_address();
            }
        }));
        let weak = Rc::downgrade(&handle.0);
        *handle.0.labels_cb.borrow_mut() = Some(Closure::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.labels_timer.set(None);
                MapHandle(inner).layout_labels();
            }
        }));
        handle
    }

    fn request_frame(&self) {
        {
            let mut core = self.0.core.borrow_mut();
            // with another tab on screen no frame is asked for
            if core.scheduled || !core.active {
                return;
            }
            core.scheduled = true;
        }
        if let (Some(w), Some(cb)) = (web_sys::window(), self.0.raf.borrow().as_ref()) {
            let _ = w.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }

    fn frame(&self, now: f64) {
        let ui = {
            let mut core = self.0.core.borrow_mut();
            core.scheduled = false;
            if !core.active {
                // a frame asked for just before the tab changed
                return;
            }
            core.step(now)
        };
        self.apply(ui);
    }

    /// A tab is shown. The Map and the Density tabs show the canvas; under
    /// the others the canvas is hidden and draws nothing. Leaving the canvas
    /// completes a year in play, as a pause does, and stops every animation;
    /// coming back fits the canvas again and draws one frame. Between the
    /// Map and the Density tabs the camera, the time and play are kept.
    pub fn set_view(&self, tab: Tab) {
        let (on, density) = (tab.on_canvas(), tab == Tab::Density);
        let (signals, year) = {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if core.active == on && core.density_tab == density {
                return;
            }
            let was_on = core.active;
            core.active = on;
            core.density_tab = density;
            core.pointers.clear();
            core.press = None;
            if on {
                core.dirty = true;
                if !was_on {
                    core.last_continuous = false;
                }
            } else {
                if core.playing {
                    core.playing = false;
                    let last = core.year_range().1;
                    core.t = (core.t - 1e-9).ceil().min(last as f64 + 1.0);
                }
                core.zoom_anim = None;
                core.turn_anim = None;
            }
            // the scale bar is the tab's own (the density view zooms in less far)
            core.sent_bar = None;
            // the names belong to the map of dots: they are laid out again, or cleared
            core.labels_cam = None;
            (core.signals, core.year())
        };
        if on {
            self.on_resize();
            self.request_frame();
            if density {
                self.load_density_cells();
            } else {
                // the satellite image, if it was switched on while another tab was shown
                self.ensure_underlay();
            }
        } else {
            if signals.playing.get_untracked() {
                signals.playing.set(false);
            }
            if signals.year.get_untracked() != year {
                signals.year.set(year);
            }
        }
        self.hide_labels();
        self.schedule_labels();
        self.schedule_address();
    }

    /// Tell the page what a frame changed, and ask for the next one.
    fn apply(&self, ui: Ui) {
        let signals = self.0.core.borrow().signals;
        let mut address = ui.view_changed;
        if let Some(y) = ui.year {
            if signals.year.get_untracked() != y {
                signals.year.set(y);
                address = true;
            }
        }
        if let Some(p) = ui.playing {
            if signals.playing.get_untracked() != p {
                signals.playing.set(p);
            }
        }
        if let Some(bar) = ui.scale_bar {
            signals.scale_bar.set(bar);
        }
        if let Some(lines) = ui.perf {
            signals.perf.set(lines);
        }
        if let Some(mask) = ui.markers {
            signals.markers_shown.set(mask);
        }
        if let Some(angles) = ui.angles {
            if signals.angles.get_untracked() != angles {
                signals.angles.set(angles);
            }
        }
        if let Some(first) = ui.first_view {
            if signals.first_view.get_untracked() != first {
                signals.first_view.set(first);
            }
        }
        if ui.fetch_fine {
            self.load_fine_outlines();
        }
        if ui.fetch_roads {
            self.load_roads();
        }
        if ui.labels_stale {
            // the camera moved: the names fade, and are laid out again once it rests
            self.hide_labels();
            self.schedule_labels();
        }
        if ui.fetch_tiles {
            self.request_tiles();
        }
        if ui.fetch_underlay {
            self.ensure_underlay();
        }
        if address {
            self.schedule_address();
        }
        if ui.again {
            self.request_frame();
        }
    }

    fn note(&self, text: String) {
        web_sys::console::log_1(&JsValue::from_str(&text));
        self.0.core.borrow_mut().notes.push(text);
        self.touch();
    }

    /// Mark the map as changed and ask for a frame.
    fn touch(&self) {
        self.0.core.borrow_mut().dirty = true;
        self.request_frame();
    }

    // ------------------------------------------------------------ the address

    fn schedule_address(&self) {
        let Some(w) = web_sys::window() else {
            return;
        };
        if let Some(id) = self.0.url_timer.take() {
            w.clear_timeout_with_handle(id);
        }
        if let Some(cb) = self.0.url_cb.borrow().as_ref() {
            if let Ok(id) = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), URL_DELAY_MS) {
                self.0.url_timer.set(Some(id));
            }
        }
    }

    /// Keep the year, the view and the language in the address's fragment.
    pub fn write_address(&self) {
        let fragment = {
            let core = self.0.core.borrow();
            if core.script.is_some() || core.playing {
                return;
            }
            let (centre, scale) = if core.follow_widest {
                (None, None)
            } else {
                (Some(core.cam.centre_map()), Some(core.cam.scale))
            };
            Fragment {
                year: Some(core.year()),
                centre,
                scale,
                lang: Some(core.signals.lang.get_untracked()),
                model: core.model_wanted,
                selection: core.selection.clone(),
                tab: core.signals.tab.get_untracked(),
                // the density view's two angles, when they are not the first view's
                view: (!core.view.is_first()).then_some((core.view.az, core.view.el)),
                sat: Some(core.sat),
                names: Some(core.names),
            }
        };
        if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&fragment.format()));
        }
    }

    /// Restore a view from the address (on load, and when the address is edited).
    pub fn apply_fragment(&self, fragment: &Fragment) {
        if self.0.core.borrow().model_wanted != fragment.model {
            self.set_model(fragment.model);
        }
        // an address that says nothing of a switch leaves it as it is
        if let Some(sat) = fragment.sat {
            self.set_satellite(sat);
        }
        if let Some(names) = fragment.names {
            self.set_names(names);
        }
        {
            let mut core = self.0.core.borrow_mut();
            if let Some(y) = fragment.year {
                if core.model_wanted && !core.model_ready {
                    core.model_year_wanted = Some(y);
                } else {
                    let (first, last) = core.year_range();
                    core.t = y.clamp(first, last) as f64 + 1.0;
                }
                core.playing = false;
            }
            core.wanted = Some((fragment.centre, fragment.scale));
            core.zoom_anim = None;
            core.turn_anim = None;
            core.view = fragment.view.map(|(az, el)| Oblique::new(az, el)).unwrap_or(Oblique::FIRST);
            core.refit();
        }
        self.select(fragment.selection.clone());
        self.request_frame();
    }

    // ------------------------------------------------------------ the canvas

    /// Take the canvas: create the WebGL context, listen to the pointer, the
    /// wheel and the size.
    pub fn attach(&self, canvas: HtmlCanvasElement) {
        {
            let mut core = self.0.core.borrow_mut();
            if core.canvas.is_some() {
                return;
            }
            match Renderer::new(&canvas) {
                Ok(r) => {
                    web_sys::console::log_1(&JsValue::from_str(&format!("WebGL 2 renderer: {}", r.renderer_name())));
                    core.renderer = Some(r);
                }
                Err(e) => {
                    web_sys::console::error_1(&JsValue::from_str(&format!("WebGL 2: {e}")));
                    core.signals.webgl.set(false);
                    // without the dots there is no picture of the model after 2025
                    if core.model_wanted {
                        core.model_wanted = false;
                        core.model_year_wanted = None;
                        core.signals.model.set(ModelStatus::Off);
                    }
                }
            }
            core.canvas = Some(canvas.clone());
        }
        self.measure_panels();
        self.0.core.borrow_mut().resize();

        let mut listeners = self.0.listeners.borrow_mut();
        let mut listen = |target: &web_sys::EventTarget, name: &str, passive: bool, f: Box<dyn FnMut(web_sys::Event)>| {
            let closure = Closure::wrap(f);
            let options = web_sys::AddEventListenerOptions::new();
            options.set_passive(passive);
            let _ = target.add_event_listener_with_callback_and_add_event_listener_options(name, closure.as_ref().unchecked_ref(), &options);
            listeners.push(closure);
        };
        let target: &web_sys::EventTarget = canvas.as_ref();
        for name in ["pointerdown", "pointermove", "pointerup", "pointercancel"] {
            let handle = self.clone();
            listen(
                target,
                name,
                true,
                Box::new(move |ev: web_sys::Event| {
                    if let Ok(ev) = ev.dyn_into::<PointerEvent>() {
                        handle.on_pointer(&ev);
                    }
                }),
            );
        }
        let handle = self.clone();
        listen(
            target,
            "wheel",
            false,
            Box::new(move |ev: web_sys::Event| {
                ev.prevent_default();
                if let Ok(ev) = ev.dyn_into::<WheelEvent>() {
                    handle.on_wheel(&ev);
                }
            }),
        );
        // under the density view a drag with the right button moves the view: no menu then
        let handle = self.clone();
        listen(
            target,
            "contextmenu",
            false,
            Box::new(move |ev: web_sys::Event| {
                if handle.0.core.borrow().density_tab {
                    ev.prevent_default();
                }
            }),
        );
        if let Some(w) = web_sys::window() {
            let handle = self.clone();
            listen(
                w.as_ref(),
                "resize",
                true,
                Box::new(move |_| {
                    handle.on_resize();
                }),
            );
        }
        drop(listeners);

        // the browser can take the WebGL context away (the graphics card
        // was reset, the tab was long in the background) and give it back
        let mut listeners = self.0.listeners.borrow_mut();
        for (name, lost) in [("webglcontextlost", true), ("webglcontextrestored", false)] {
            let handle = self.clone();
            let closure: Closure<dyn FnMut(web_sys::Event)> = Closure::wrap(Box::new(move |ev: web_sys::Event| {
                if lost {
                    // without this the browser never restores the context
                    ev.prevent_default();
                    handle.on_context_lost();
                } else {
                    handle.on_context_restored();
                }
            }));
            let _ = target.add_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
            listeners.push(closure);
        }
        drop(listeners);

        // the canvas can change size without the window doing so
        let handle = self.clone();
        let cb: Closure<dyn FnMut(JsValue)> = Closure::new(move |_| handle.on_resize());
        if let Ok(observer) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            observer.observe(&canvas);
            // the header too: when its height changes (in a narrow window the
            // model's fixed line is a line longer than the longest status
            // line; another language), the panels are measured again
            if let Some(header) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("gmv-header")) {
                observer.observe(&header);
            }
            *self.0.observer.borrow_mut() = Some((observer, cb));
        }
        self.watch_pixel_ratio();
        self.request_frame();
    }

    /// The device's pixels a CSS pixel can change without any change of size
    /// (a window moved to another screen): a media query on the present
    /// ratio tells when it no longer holds; the canvas is then fitted again
    /// and a new query is set for the new ratio.
    fn watch_pixel_ratio(&self) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let query = format!("(resolution: {}dppx)", window.device_pixel_ratio());
        if let Ok(Some(list)) = window.match_media(&query) {
            let handle = self.clone();
            let cb = Closure::once_into_js(move |_: web_sys::Event| {
                handle.on_resize();
                handle.watch_pixel_ratio();
            });
            let options = web_sys::AddEventListenerOptions::new();
            options.set_once(true);
            let _ = list.add_event_listener_with_callback_and_add_event_listener_options("change", cb.unchecked_ref(), &options);
        }
    }

    /// The WebGL context is gone: nothing can be drawn until it is restored.
    fn on_context_lost(&self) {
        let mut core = self.0.core.borrow_mut();
        web_sys::console::warn_1(&JsValue::from_str("the WebGL context was lost"));
        core.renderer = None;
        core.context_lost = true;
        core.playing = false;
        core.zoom_anim = None;
        core.script = None;
    }

    /// The WebGL context is back, empty: make the programs again and load
    /// the data files again (the browser has them; the grid's bytes are kept).
    fn on_context_restored(&self) {
        let status = {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            let Some(canvas) = core.canvas.clone() else {
                return;
            };
            match Renderer::new(&canvas) {
                Ok(mut r) => {
                    if let Some(values) = &core.values {
                        set_class_colours(&mut r, values);
                    }
                    core.renderer = Some(r);
                }
                Err(e) => {
                    web_sys::console::error_1(&JsValue::from_str(&format!("WebGL 2 after the context was restored: {e}")));
                    return;
                }
            }
            web_sys::console::log_1(&JsValue::from_str("the WebGL context was restored: loading the map again"));
            core.context_lost = false;
            core.have_outlines = false;
            core.have_highways = false;
            core.fine_requested = false;
            // the leaving times of the model are gone with the context: the
            // model waits, at the year it showed, until they are loaded again
            if core.model_ready {
                core.model_ready = false;
                if core.model_wanted {
                    core.model_year_wanted = Some(((core.t + 1e-9).floor() as i32 - 1).max(LAST_YEAR));
                    core.t = BASE_T;
                }
                core.fade = 1.0;
                core.fade_anim = None;
            }
            core.rebuild_highlight();
            // the roads' lines again (their data are kept); the density view makes its textures again by itself
            if let (Some(r), Some(data)) = (&mut core.renderer, &core.roads) {
                if let Err(e) = r.roads.set(&r.gl, data) {
                    web_sys::console::error_1(&JsValue::from_str(&e));
                }
            }
            core.density_t = None;
            // the satellite image is gone with the context: its files are asked for again with the map's
            core.underlay_requested = false;
            core.tiles_in_flight.clear();
            core.tiles_arrived.clear();
            core.dirty = true;
            core.model_status()
        };
        self.0.core.borrow().signals.model.set(status);
        let reload = self.0.reload.borrow().clone();
        if let Some(reload) = reload {
            reload();
        }
        self.request_frame();
    }

    /// What loads the data files again after the WebGL context was restored.
    pub fn set_reload(&self, reload: Rc<dyn Fn()>) {
        *self.0.reload.borrow_mut() = Some(reload);
    }

    /// The strips of the window the panels cover, read from the page.
    pub fn measure_panels(&self) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let (w, h) = (
            window.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(0.0),
            window.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(0.0),
        );
        let rect = |id: &str| document.get_element_by_id(id).map(|e| e.get_bounding_client_rect());
        let (Some(header), Some(legend), Some(controls)) = (rect("gmv-header"), rect("gmv-legend"), rect("gmv-controls")) else {
            return;
        };
        let root = document.document_element().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(root) = &root {
            // where the header ends and the legend starts: the selection's
            // panel and the markers' line are placed from them
            let style = root.style();
            let _ = style.set_property("--gmv-header-bottom", &format!("{}px", header.bottom()));
            let _ = style.set_property("--gmv-legend-top", &format!("{}px", legend.top()));
        }
        // a header that does not span the window is a side panel: the map's free box lies to its right
        let side = header.width() < 0.6 * w;
        let (left, top, bottom) = if side {
            (header.right().max(legend.right()), 0.0, h - controls.top())
        } else {
            // in a narrow window the markers' line lies under the header (its height does not change)
            let markers = rect("gmv-markers").map(|r| r.bottom()).unwrap_or(0.0);
            (0.0, header.bottom().max(markers), h - legend.top().min(controls.top()))
        };
        if let Some(root) = &root {
            let style = root.style();
            let _ = style.set_property("--gmv-left", &format!("{left}px"));
            let _ = style.set_property("--gmv-top", &format!("{top}px"));
            let _ = style.set_property("--gmv-bottom", &format!("{bottom}px"));
        }
        let mut core = self.0.core.borrow_mut();
        if (core.vp.inset_left, core.vp.inset_top, core.vp.inset_bottom) != (left, top, bottom) {
            core.vp.inset_left = left;
            core.vp.inset_top = top;
            core.vp.inset_bottom = bottom;
            core.refit();
        }
    }

    /// The panels changed (another tab's legend is in the page): measure
    /// them again, fit the canvas, draw.
    pub fn refresh_layout(&self) {
        self.on_resize();
        self.schedule_labels();
    }

    fn on_resize(&self) {
        if !self.0.core.borrow().active {
            // another tab is shown: the canvas is fitted when the map comes back
            return;
        }
        self.measure_panels();
        let ui = {
            let mut core = self.0.core.borrow_mut();
            core.resize();
            // draw at once: a canvas that changed size is blank until drawn
            core.step(now_ms())
        };
        self.apply(ui);
    }

    // ------------------------------------------------------------ gestures

    fn on_pointer(&self, ev: &PointerEvent) {
        let (x, y, id) = (ev.offset_x() as f64, ev.offset_y() as f64, ev.pointer_id());
        let mut zoom_at = None;
        let mut tap_at = None;
        let mut give_back = None;
        {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if core.script.is_some() {
                return;
            }
            match ev.type_().as_str() {
                "pointerdown" => {
                    if let Some(canvas) = &core.canvas {
                        let _ = canvas.set_pointer_capture(id);
                    }
                    core.zoom_anim = None;
                    core.turn_anim = None;
                    core.pointers.retain(|p| p.id != id);
                    core.pointers.push(Pointer { id, x, y });
                    core.press = if core.pointers.len() == 1 { Some(Press { at_ms: now_ms(), x, y, moved: 0.0 }) } else { None };
                    if core.pointers.len() == 1 {
                        // the density view: a drag with the shift key or the right button moves it
                        core.drag_pans = ev.shift_key() || ev.button() == 2;
                    }
                }
                "pointermove" => {
                    let Some(i) = core.pointers.iter().position(|p| p.id == id) else {
                        return;
                    };
                    let (ox, oy) = (core.pointers[i].x, core.pointers[i].y);
                    core.pointers[i].x = x;
                    core.pointers[i].y = y;
                    if let Some(press) = &mut core.press {
                        press.moved += (x - ox).abs() + (y - oy).abs();
                    }
                    if core.pointers.len() == 1 {
                        if core.density_tab && !core.drag_pans {
                            // one finger, or the mouse: turn the view. Sideways: the scene turns with the
                            // finger, as a turntable; up and down: the angle above the horizon
                            // (the angle above the horizon stops at the lowest its scale allows)
                            core.sync_density();
                            core.view = core.view.turned(-(x - ox) * oblique::TURN_DEG_PER_PX, (y - oy) * oblique::TILT_DEG_PER_PX).raised_to(core.min_elevation());
                        } else {
                            core.pan_screen(x - ox, y - oy);
                        }
                    } else if core.pointers.len() == 2 {
                        // two fingers: the view follows their middle and their spread
                        let other = &core.pointers[1 - i];
                        let (qx, qy) = (other.x, other.y);
                        let (m0x, m0y) = ((ox + qx) / 2.0, (oy + qy) / 2.0);
                        let (m1x, m1y) = ((x + qx) / 2.0, (y + qy) / 2.0);
                        let d0 = ((ox - qx).powi(2) + (oy - qy).powi(2)).sqrt().max(1.0);
                        let d1 = ((x - qx).powi(2) + (y - qy).powi(2)).sqrt().max(1.0);
                        core.pan_screen(m1x - m0x, m1y - m0y);
                        core.zoom_screen(m1x, m1y, d0 / d1);
                    }
                    core.after_camera_change();
                }
                _ => {
                    // pointerup, pointercancel
                    core.pointers.retain(|p| p.id != id);
                    let press = core.press.take();
                    if ev.type_() == "pointerup" {
                        if let Some(press) = press {
                            let now = now_ms();
                            if press.moved < TAP_MOVE_PX {
                                // a tap: a press and release that hardly moved
                                let quick = now - press.at_ms < DOUBLE_TAP_MS;
                                match core.last_tap.take() {
                                    Some((at, tx, ty)) if quick && now - at < DOUBLE_TAP_MS && (tx - press.x).abs() + (ty - press.y).abs() < DOUBLE_TAP_PX => {
                                        // the second tap of a double tap: zoom, and
                                        // give back what the first tap had selected over
                                        zoom_at = Some((press.x, press.y));
                                        give_back = core.before_tap.take();
                                    }
                                    _ => {
                                        if quick {
                                            core.last_tap = Some((now, press.x, press.y));
                                        }
                                        // the density view has no read-out and no selection: a tap does nothing there
                                        if !core.density_tab {
                                            core.before_tap = Some(core.selection.clone());
                                            tap_at = Some((press.x, press.y));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some((sx, sy)) = tap_at {
            self.tap(sx, sy);
        }
        if let Some(selection) = give_back {
            self.select(selection);
        }
        if let Some((sx, sy)) = zoom_at {
            self.zoom_step(sx, sy, 1.0 / ZOOM_STEP);
        }
        self.after_gesture();
    }

    // ------------------------------------------------------------ the selection

    /// A tap on the map: an autoroute piece open at the year shown, if the
    /// tap is on its line; otherwise the municipality that holds the point;
    /// outside the 82, nothing (and the panel closes). Only a name or an
    /// identifier comes out of this: never a count of the dots near the tap.
    fn tap(&self, sx: f64, sy: f64) {
        let selection = {
            let core = self.0.core.borrow();
            let (wx, wy) = core.cam.screen_to_world(&core.vp, sx, sy);
            let piece = core
                .highway_shapes
                .as_ref()
                .and_then(|h| h.hit(wx, wy, select::highway_tolerance_m(core.cam.scale), core.year()))
                .map(|p| Selection::Highway(p.id.clone()));
            piece.or_else(|| {
                let (x, y) = camera::from_world(wx, wy);
                core.shapes_in_use().and_then(|s| s.hit(x, y)).map(|m| Selection::Municipality(m.code.clone()))
            })
        };
        self.select(selection);
    }

    /// Select a municipality or an autoroute piece, or nothing (the panel
    /// closes).
    pub fn select(&self, selection: Option<Selection>) {
        let signals = {
            let mut core = self.0.core.borrow_mut();
            if core.selection == selection {
                return;
            }
            core.selection = selection.clone();
            core.rebuild_highlight();
            core.dirty = true;
            core.signals
        };
        signals.selection.set(selection);
        self.request_frame();
        self.schedule_address();
    }

    fn on_wheel(&self, ev: &WheelEvent) {
        {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if core.script.is_some() {
                return;
            }
            // lines or pages to pixels
            let unit = match ev.delta_mode() {
                1 => 16.0,
                2 => core.vp.h,
                _ => 1.0,
            };
            let dy = ev.delta_y() * unit;
            // a pinch on a trackpad arrives as a wheel with the control key
            let k = if ev.ctrl_key() { 0.01 } else { 0.0015 };
            let factor = (dy * k).clamp(-1.0, 1.0).exp();
            core.zoom_anim = None;
            core.zoom_screen(ev.offset_x() as f64, ev.offset_y() as f64, factor);
            core.after_camera_change();
        }
        self.after_gesture();
    }

    fn after_gesture(&self) {
        self.request_frame();
        self.schedule_address();
    }

    /// Zoom by a factor about a point of the screen, smoothly.
    pub fn zoom_step(&self, sx: f64, sy: f64, factor: f64) {
        {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if core.density_tab {
                core.sync_density();
            }
            let widest = if core.density_tab { core.density_widest() } else { Camera::widest_scale(&core.bounds, &core.vp) };
            let closest = if core.density_tab { core.density_closest() } else { CLOSEST_M_PER_PX };
            let from = core.shown_scale();
            let to = (from * factor).clamp(closest, widest);
            core.zoom_anim = Some(ZoomAnim { start_ms: None, from, to, sx, sy });
            core.dirty = true;
        }
        self.request_frame();
    }

    // ------------------------------------------------------------ the density view's point of view

    /// Turn the density view by a number of degrees (the keys « [ » and « ] »).
    pub fn turn_by(&self, d_az: f64) {
        {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if core.script.is_some() || !core.density_tab {
                return;
            }
            // a turn asked for during a turn starts from where that one was going
            let from = match core.turn_anim.take() {
                Some(a) => a.from.turned(a.d_az, a.d_el),
                None => core.view,
            };
            core.view = from;
            core.turn_anim = Some(TurnAnim { start_ms: None, from, d_az, d_el: 0.0, frame_from: None });
            core.dirty = true;
        }
        self.request_frame();
        self.schedule_address();
    }

    /// Back to the first view of the density view: its direction, its angle
    /// above the horizon and the widest scale.
    pub fn first_view(&self) {
        {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if core.script.is_some() || !core.density_tab {
                return;
            }
            core.sync_density();
            let from = core.view;
            // the shorter way round
            let d_az = (oblique::FIRST_AZIMUTH_DEG - from.az + 180.0).rem_euclid(360.0) - 180.0;
            // the place and the scale go to the first view's with the angles
            let (ground, scale) = core.density_frame();
            let frame_from = (scale < core.density_widest() * 0.999).then_some((ground, scale));
            core.zoom_anim = None;
            core.turn_anim = Some(TurnAnim { start_ms: None, from, d_az, d_el: oblique::FIRST_ELEVATION_DEG - from.el, frame_from });
            core.dirty = true;
        }
        self.request_frame();
        self.schedule_address();
    }

    // ------------------------------------------------------------ a picture of the view

    /// The view as drawn now, for a picture: a fresh frame is drawn and the
    /// canvas copied in the same task (a WebGL canvas read later is blank);
    /// on the map of dots the names' layer is laid over it when names are
    /// shown. The copy is the part of the canvas the panels leave free, at
    /// the canvas's own device pixels.
    pub fn snapshot(&self) -> Result<Snapshot, String> {
        let mut guard = self.0.core.borrow_mut();
        let core = &mut *guard;
        if core.renderer.is_none() || !core.active {
            return Err("no map is drawn".into());
        }
        let canvas = core.canvas.clone().ok_or("no canvas")?;
        core.draw(false);
        let (vp, dpr) = (core.vp, core.vp.dpr);
        // the free part, in device pixels of the canvas
        let (x0, y0) = ((vp.inset_left * dpr).round(), (vp.inset_top * dpr).round());
        let (x1, y1) = ((vp.w * dpr).round().min(canvas.width() as f64), ((vp.h - vp.inset_bottom) * dpr).round().min(canvas.height() as f64));
        let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let document = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
        let copy = document.create_element("canvas").ok().and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok()).ok_or("cannot create a canvas")?;
        copy.set_width(w as u32);
        copy.set_height(h as u32);
        let ctx = copy.get_context("2d").ok().flatten().and_then(|c| c.dyn_into::<web_sys::CanvasRenderingContext2d>().ok()).ok_or("no 2d context")?;
        ctx.draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(&canvas, x0, y0, w, h, 0.0, 0.0, w, h).map_err(|_| "the canvas could not be copied".to_string())?;
        // the names, when they are on screen for this very view
        let names = !core.density_tab && !core.labels_hidden && core.labels_cam == Some((core.cam, core.vp));
        if let (true, Some((labels, _))) = (names, &core.labels) {
            if labels.width() == canvas.width() && labels.height() == canvas.height() {
                let _ = ctx.draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(labels, x0, y0, w, h, 0.0, 0.0, w, h);
            }
        }
        let seen = if core.density_tab { core.view } else { Oblique::FLAT };
        let year = if core.density_tab { ((core.density_time() + 1e-9).floor() as i32 - 1).clamp(FIRST_YEAR, LAST_YEAR) } else { core.year() };
        Ok(Snapshot {
            canvas: copy,
            w: w / dpr,
            h: h / dpr,
            dpr,
            density: core.density_tab,
            year,
            bar: core.scale_bar(),
            north: seen.north_on_screen(camera::MAP_TURN_DEG),
            east: seen.east_on_screen(camera::MAP_TURN_DEG),
            // the roads' lines are drawn below their scale; names of boroughs only with the names' layer
            roads_shown: u8::from(!core.density_tab && core.roads.is_some() && core.cam.scale < labels::ROADS_BELOW) | if names { core.signals.roads_shown.get_untracked() & 2 } else { 0 },
            satellite: !core.density_tab && core.sat && (core.stats.underlay.wide || core.stats.underlay.tiles > 0),
        })
    }

    // ------------------------------------------------------------ the time

    /// Show the end of a year (the slider, the step buttons, the arrows).
    pub fn set_year(&self, year: i32) {
        {
            let mut core = self.0.core.borrow_mut();
            if core.script.is_some() {
                return;
            }
            let (first, last) = core.year_range();
            core.t = year.clamp(first, last) as f64 + 1.0;
            core.playing = false;
            core.dirty = true;
        }
        self.request_frame();
        self.schedule_address();
    }

    pub fn step_year(&self, by: i32) {
        let year = self.0.core.borrow().year();
        self.set_year(year + by);
    }

    /// Play from the year shown (from the start, if it is the last), or pause.
    pub fn toggle_play(&self) {
        {
            let mut core = self.0.core.borrow_mut();
            if core.script.is_some() {
                return;
            }
            let (first, last) = core.year_range();
            if first == last {
                // the model after 2025 is still loading: there is nothing to play
                return;
            }
            if core.playing {
                core.playing = false;
                // a pause completes the year in progress: the picture is then
                // exactly a year end, the one the header names
                core.t = (core.t - 1e-9).ceil().min(last as f64 + 1.0);
            } else {
                if core.t >= last as f64 + 1.0 {
                    core.t = first as f64 + 1.0;
                }
                core.playing = true;
                // the first frame of play starts the clock
                core.last_continuous = false;
            }
            core.dirty = true;
        }
        self.request_frame();
        self.schedule_address();
    }

    // ------------------------------------------------------------ the data

    pub fn set_values(&self, values: Arc<Values>) {
        {
            let mut core = self.0.core.borrow_mut();
            if let Some(r) = &mut core.renderer {
                set_class_colours(r, &values);
            }
            core.values = Some(values);
            core.rank_places();
            core.start_script_if_ready();
        }
        self.touch();
        self.schedule_labels();
    }

    /// The windows of the markers: the map tells the page which are listed
    /// at the time shown.
    pub fn set_markers(&self, markers: &Markers) {
        self.0.core.borrow_mut().markers = markers.markers.iter().map(|m| (m.start, m.end)).collect();
        self.touch();
    }

    /// The municipalities' outlines of one level, for taps and for the
    /// selection's lines.
    pub fn set_shapes(&self, shapes: Shapes) {
        {
            let mut core = self.0.core.borrow_mut();
            let level = usize::from(shapes.fine);
            core.shapes[level] = Some(shapes);
            if core.selection.is_some() {
                core.rebuild_highlight();
            }
        }
        self.touch();
    }

    // ------------------------------------------------------------ the model after 2025

    /// Switch the model after 2025 on or off. On: the picture goes to the
    /// end of 2025 and the model's file is fetched if it has not been (never
    /// before); once its leaving times are on the graphics card, the dots
    /// that are not in the model's picture fade out and the years run to the
    /// model's last. Off: back to the end of 2025 as it was.
    pub fn set_model(&self, on: bool) {
        let (signals, status, load) = {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if core.script.is_some() || core.model_wanted == on {
                return;
            }
            if on && core.renderer.is_none() && !core.context_lost {
                // no WebGL 2: there are no dots, and no picture of the model
                return;
            }
            core.model_wanted = on;
            core.playing = false;
            core.t = BASE_T;
            core.model_year_wanted = None;
            if core.model_ready {
                core.fade_anim = Some(FadeAnim { start_ms: None, from: core.fade, to: if on { 0.0 } else { 1.0 } });
            } else {
                core.fade = 1.0;
                core.fade_anim = None;
            }
            core.dirty = true;
            (core.signals, core.model_status(), on && !core.model_ready)
        };
        signals.model.set(status);
        signals.year.set(LAST_YEAR);
        if load {
            self.load_model();
        }
        self.request_frame();
        self.schedule_address();
    }

    /// Fetch the model's file and bring its leaving times to the graphics
    /// card, step by step, letting the page breathe between the steps. Waits
    /// for the dots: `set_dots` calls it again.
    fn load_model(&self) {
        let (bytes, seed, tile_first) = {
            let mut core = self.0.core.borrow_mut();
            if core.model_loading || core.model_ready || !core.model_wanted {
                return;
            }
            let (Some(bytes), Some(tile_first)) = (core.grid_bytes.clone(), core.renderer.as_ref().and_then(|r| r.dots.as_ref()).map(|d| d.tile_first().to_vec())) else {
                return;
            };
            core.model_loading = true;
            (bytes, core.seed, tile_first)
        };
        let handle = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            use crate::data::loader::{breathe, fetch_bytes, MODEL};
            use crate::data::{grid, model};
            let result: Result<(), String> = async {
                let mut times = ModelTimes::default();
                let t = now_ms();
                let gz = fetch_bytes(MODEL).await?;
                times.fetch = now_ms() - t;
                times.gz_bytes = gz.len();
                breathe().await;

                let t = now_ms();
                // a server that declares the file's compression has the browser expand it
                let raw = if gz.starts_with(b"GMVM") { gz } else { grid::gunzip(&gz)? };
                times.raw_bytes = raw.len();
                let the_model = model::decode(&raw)?;
                drop(raw);
                times.decode = now_ms() - t;
                breathe().await;

                // the lives of the grid again (they are not kept in memory)
                let t = now_ms();
                let grid_raw = if bytes.starts_with(b"GMVG") { bytes.as_ref().clone() } else { grid::gunzip(&bytes)? };
                if !the_model.names_grid(&grid_raw) {
                    return Err("the model file was not built for this grid file (CRC-32)".into());
                }
                breathe().await;
                let the_grid = grid::decode(&grid_raw)?;
                drop(grid_raw);
                times.grid = now_ms() - t;
                breathe().await;

                let t = now_ms();
                let leave = dots::leaving_times(&the_grid, &the_model, seed, &tile_first)?;
                let counts: Vec<u64> = the_model.remaining_by_year().iter().map(|c| c.iter().sum()).collect();
                drop(the_grid);
                drop(the_model);
                times.pair = now_ms() - t;
                times.leave_bytes = std::mem::size_of_val(leave.as_slice());
                breathe().await;

                let t = now_ms();
                handle.install_leaving_times(&leave)?;
                times.upload = now_ms() - t;
                drop(leave);
                handle.model_loaded(counts, times);
                Ok(())
            }
            .await;
            if let Err(e) = result {
                handle.model_failed(&e);
            }
        });
    }

    fn install_leaving_times(&self, leave: &[u16]) -> Result<(), String> {
        let mut guard = self.0.core.borrow_mut();
        let r = guard.renderer.as_mut().ok_or("no WebGL 2 context")?;
        let layer = r.dots.as_mut().ok_or("the dots are not on the graphics card")?;
        layer.set_leaving_times(&r.gl, leave)?;
        r.gl.finish();
        Ok(())
    }

    fn model_loaded(&self, counts: Vec<u64>, times: ModelTimes) {
        let json = serde_json::json!({
            "model_load_ms": { "fetch": times.fetch.round(), "expand_and_decode": times.decode.round(), "grid_again": times.grid.round(), "pair": times.pair.round(), "upload": times.upload.round() },
            "model_bytes_gzip": times.gz_bytes,
            "model_bytes_expanded": times.raw_bytes,
            "leaving_times_bytes": times.leave_bytes,
            "wasm_memory_bytes": wasm_memory_bytes(),
        })
        .to_string();
        web_sys::console::log_1(&JsValue::from_str(&json));
        set_global("gmvModel", &JsValue::from_str(&json));
        let (signals, status) = {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            core.model_loading = false;
            core.model_ready = true;
            core.model_counts = Some(counts);
            core.model_load = Some(times);
            if core.model_wanted {
                // the dots that are not in the model's picture now fade out
                core.fade_anim = Some(FadeAnim { start_ms: None, from: core.fade, to: 0.0 });
            }
            core.start_script_if_ready();
            core.dirty = true;
            (core.signals, core.model_status())
        };
        signals.model.set(status);
        self.request_frame();
        self.schedule_address();
    }

    fn model_failed(&self, error: &str) {
        web_sys::console::error_1(&JsValue::from_str(&format!("the model after 2025: {error}")));
        let (signals, wanted) = {
            let mut core = self.0.core.borrow_mut();
            core.model_loading = false;
            let wanted = core.model_wanted;
            core.model_wanted = false;
            core.model_year_wanted = None;
            core.t = BASE_T;
            core.fade = 1.0;
            core.dirty = true;
            (core.signals, wanted)
        };
        if wanted {
            signals.model.set(ModelStatus::Failed);
        }
        self.request_frame();
        self.schedule_address();
    }

    /// The seed of the dots, and the grid file's bytes if they were fetched
    /// already.
    pub fn seed(&self) -> u64 {
        self.0.core.borrow().seed
    }

    pub fn grid_bytes(&self) -> Option<Rc<Vec<u8>>> {
        self.0.core.borrow().grid_bytes.clone()
    }

    pub fn set_grid_bytes(&self, bytes: Rc<Vec<u8>>) {
        self.0.core.borrow_mut().grid_bytes = Some(bytes);
    }

    /// Fetch the detailed outlines and prepare them a slice at a time, so
    /// that the map keeps moving meanwhile.
    fn load_fine_outlines(&self) {
        let handle = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            use crate::data::loader::{breathe, fetch_bytes, OUTLINES_FINE};
            let t0 = now_ms();
            let bytes = match fetch_bytes(OUTLINES_FINE).await {
                Ok(b) => b,
                Err(e) => return web_sys::console::warn_1(&JsValue::from_str(&e)),
            };
            let fetch = now_ms() - t0;
            breathe().await;
            let t1 = now_ms();
            let outlines: Outlines = match serde_json::from_slice(&bytes) {
                Ok(o) => o,
                Err(e) => return web_sys::console::warn_1(&JsValue::from_str(&e.to_string())),
            };
            let parse = now_ms() - t1;
            drop(bytes);
            let shapes = Shapes::from_outlines(&outlines);
            let mut builder = LevelBuilder::new(outlines);
            loop {
                breathe().await;
                if builder.step(FINE_SLICE_MS, &now_ms) {
                    break;
                }
            }
            let stats = builder.stats();
            breathe().await;
            let t2 = now_ms();
            handle.install_level(builder);
            handle.set_shapes(shapes);
            handle.note(format!(
                "fine outlines: fetch {fetch:.0} ms, parse {parse:.0} ms, triangles {:.0} ms in {} slices (longest {:.0} ms), upload {:.0} ms",
                stats.total_ms,
                stats.slices,
                stats.longest_slice_ms,
                now_ms() - t2
            ));
        });
    }

    /// Put a prepared level of the base map on the graphics card. The coarse
    /// level also gives the bounds of the 82 together.
    pub fn install_level(&self, builder: LevelBuilder) {
        {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            let fine = builder.is_fine();
            let stats = builder.stats();
            let (bounds, island) = builder.bounds();
            if let Some(r) = &mut core.renderer {
                match r.basemap.install(&r.gl, builder) {
                    Ok(()) => web_sys::console::log_1(&JsValue::from_str(&format!(
                        "base map ({}): {} triangles, {} line segments, prepared in {:.0} ms",
                        if fine { "fine" } else { "coarse" },
                        stats.triangles,
                        stats.line_segments,
                        stats.total_ms
                    ))),
                    Err(e) => web_sys::console::error_1(&JsValue::from_str(&e)),
                }
            }
            if !fine {
                if !bounds.is_empty() {
                    core.bounds = bounds;
                    core.wide_scale = dots::video_wide_scale(&bounds);
                    core.rebuild_whole();
                }
                core.island_centre = if island.is_empty() { core.bounds.centre() } else { island.centre() };
                core.have_outlines = true;
                core.refit();
            }
            core.start_script_if_ready();
        }
        self.touch();
    }

    pub fn set_highways(&self, highways: &Highways) {
        {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if let Some(r) = &mut core.renderer {
                if let Err(e) = r.highways.set(&r.gl, highways) {
                    web_sys::console::error_1(&JsValue::from_str(&e));
                }
            }
            core.highway_shapes = Some(HighwayShapes::from_highways(highways));
            if matches!(core.selection, Some(Selection::Highway(_))) {
                core.rebuild_highlight();
            }
            core.have_highways = true;
            core.start_script_if_ready();
        }
        self.touch();
    }

    /// Put the dots on the graphics card. Returns the time the upload took,
    /// in milliseconds.
    pub fn set_dots(&self, buffer: &DotBuffer, living: Vec<u32>, year0: u32) -> Result<f64, String> {
        let t0 = now_ms();
        {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            let r = core.renderer.as_mut().ok_or("no WebGL 2 context")?;
            let layer = DotsLayer::new(&r.gl, buffer)?;
            r.gl.finish();
            r.dots = Some(layer);
            core.living = Some(living);
            core.year0 = year0;
        }
        let ms = now_ms() - t0;
        self.touch();
        // the model after 2025 was asked for before the dots were there
        self.load_model();
        // and so was the density view, if its tab is the one shown
        if self.0.core.borrow().density_tab {
            self.load_density_cells();
        }
        Ok(ms)
    }

    /// Record the times of the loading steps (shown by the measuring overlay).
    pub fn set_load_times(&self, load: LoadTimes) {
        let json = serde_json::json!({
            "dots_load_ms": { "fetch": load.fetch.round(), "expand": load.expand.round(), "decode": load.decode.round(), "place": load.place.round(), "upload": load.upload.round() },
            "grid_bytes_gzip": load.gz_bytes,
            "grid_bytes_expanded": load.raw_bytes,
            "vertices": load.vertices,
            "vertex_bytes": 16,
            "buffer_bytes": load.buffer_bytes,
            "time_units_a_year": TIME_UNITS,
            // the memory of the WebAssembly module never shrinks: its size is the most it needed
            "wasm_memory_bytes": wasm_memory_bytes(),
        })
        .to_string();
        web_sys::console::log_1(&JsValue::from_str(&json));
        set_global("gmvLoad", &JsValue::from_str(&json));
        {
            let mut core = self.0.core.borrow_mut();
            core.load = Some(load);
            core.start_script_if_ready();
        }
        self.touch();
    }

    pub fn has_renderer(&self) -> bool {
        self.0.core.borrow().renderer.is_some()
    }

    // ------------------------------------------------------------ the density view

    /// Build the cells of the density view from the grid file's bytes (kept
    /// since the dots were loaded): the lives are decoded again and summed
    /// into cells of 250 m, year end by year end; the dots are not built
    /// again. Once, when the Density tab is first shown.
    fn load_density_cells(&self) {
        let bytes = {
            let mut core = self.0.core.borrow_mut();
            if core.density_cells.is_some() || core.density_loading || core.renderer.is_none() {
                return;
            }
            let Some(bytes) = core.grid_bytes.clone() else {
                return;
            };
            core.density_loading = true;
            bytes
        };
        let handle = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            use crate::data::grid;
            use crate::data::loader::breathe;
            let mut times = [0.0f64; 4];
            let result: Result<(DensityCells, Vec<(f32, f32, f32)>), String> = async {
                breathe().await;
                let t = now_ms();
                let raw = if bytes.starts_with(b"GMVG") { bytes.as_ref().clone() } else { grid::gunzip(&bytes)? };
                times[0] = now_ms() - t;
                breathe().await;
                let t = now_ms();
                let the_grid = grid::decode(&raw)?;
                drop(raw);
                times[1] = now_ms() - t;
                breathe().await;
                let t = now_ms();
                let cells = DensityCells::build(&the_grid)?;
                times[2] = now_ms() - t;
                drop(the_grid);
                // the highest value of each cell at any year end: what the first view must hold
                let t = now_ms();
                let mut envelope = Envelope::new();
                let mut surface = Surface::new();
                let mut from = 0;
                while from < cells.n_years {
                    breathe().await;
                    envelope.add_years(&cells, &mut surface, from, from + 16);
                    from += 16;
                }
                let tops = envelope
                    .tops()
                    .into_iter()
                    .map(|(x, y, level)| {
                        let (wx, wy) = camera::to_world(x, y);
                        (wx as f32, wy as f32, (level * density::METRES_PER_VEHICLE_PER_KM2) as f32)
                    })
                    .collect();
                times[3] = now_ms() - t;
                Ok((cells, tops))
            }
            .await;
            match result {
                Ok((cells, tops)) => {
                    let json = serde_json::json!({
                        "density_cells_ms": { "expand": times[0].round(), "decode": times[1].round(), "build": times[2].round(), "tops_of_every_year": times[3].round() },
                        "cells_that_reach_a_level_in_some_year": tops.len(),
                        "cells_of_250_m": cells.place.len(),
                        "year_ends": cells.n_years,
                        "table_bytes": cells.counts.len() * 2,
                        "wasm_memory_bytes": wasm_memory_bytes(),
                    })
                    .to_string();
                    set_global("gmvDensity", &JsValue::from_str(&json));
                    let note = format!(
                        "density view: the grid's lives again: expand {:.0} ms, decode {:.0} ms; summed into {} cells of 250 m in {:.0} ms ({:.1} MB); the tops of the terraces of every year end in {:.0} ms",
                        times[0],
                        times[1],
                        crate::i18n::group_digits(cells.place.len() as i64, ","),
                        times[2],
                        (cells.counts.len() * 2) as f64 / 1e6,
                        times[3]
                    );
                    // the levels reached at the end of the record's last year: the legend's list
                    let mut last = Surface::new();
                    last.set_time(&cells, BASE_T);
                    let levels = level_index(last.max).map(|k| k + 1).unwrap_or(0);
                    drop(last);
                    let signals = {
                        let mut core = handle.0.core.borrow_mut();
                        core.density_cells = Some(cells);
                        core.density_loading = false;
                        core.density_t = None;
                        core.density_tops = tops;
                        core.rebuild_whole();
                        core.signals
                    };
                    signals.density_levels.set(levels);
                    handle.note(note);
                }
                Err(e) => {
                    web_sys::console::error_1(&JsValue::from_str(&format!("the density view: {e}")));
                    handle.0.core.borrow_mut().density_loading = false;
                }
            }
        });
    }

    // ------------------------------------------------------------ the satellite image under the map

    /// Switch the names on the map of dots (streets, municipalities,
    /// boroughs) on or off. The roads' lines stay.
    pub fn set_names(&self, on: bool) {
        let signals = {
            let mut core = self.0.core.borrow_mut();
            if core.names == on {
                return;
            }
            core.names = on;
            core.labels_cam = None;
            core.signals
        };
        if signals.names.get_untracked() != on {
            signals.names.set(on);
        }
        self.layout_labels();
        self.schedule_address();
    }

    /// Switch the satellite image under the map of dots on or off. Its files
    /// are fetched the first time it is switched on and the first frame with
    /// dots has been drawn, not before.
    pub fn set_satellite(&self, on: bool) {
        let signals = {
            let mut core = self.0.core.borrow_mut();
            if core.sat == on {
                return;
            }
            core.sat = on;
            core.dirty = true;
            if !on {
                core.tell_underlay();
            }
            core.signals
        };
        if signals.satellite.get_untracked() != on {
            signals.satellite.set(on);
        }
        if on {
            self.ensure_underlay();
            self.request_tiles();
        }
        self.request_frame();
        self.schedule_address();
    }

    /// With the satellite image: the app's own water over it, or the image's
    /// own water (`?satwater=image`, for comparing the two).
    pub fn set_underlay_water(&self, water: gl::Water) {
        let mut core = self.0.core.borrow_mut();
        core.sat_water = water;
        core.dirty = true;
    }

    /// Another strength for the veil over the satellite image outside the 82 (`?satveil=`, for comparing).
    pub fn set_underlay_veil(&self, veil: f64) {
        let mut core = self.0.core.borrow_mut();
        core.sat_veil = veil.clamp(0.0, 1.0);
        core.dirty = true;
    }

    /// Fetch the satellite image's description and its 40 m image and hand
    /// them to the graphics card: once, and only if the image is switched on,
    /// the map of dots is the tab shown and its first frame with dots has
    /// been drawn (the image is on by default: it never delays that frame).
    pub fn ensure_underlay(&self) {
        {
            let mut core = self.0.core.borrow_mut();
            if !core.sat || core.density_tab || !core.active || core.underlay_requested || core.renderer.is_none() || !core.ready_flagged {
                return;
            }
            core.underlay_requested = true;
        }
        let handle = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let result: Result<((String, String), [f64; 3]), String> = async {
                let t0 = now_ms();
                // the build's stamp is added to the address so that a browser never pairs this program with an
                // earlier copy of the description it kept (the description gained a level on December 14, 2026)
                let meta_url = format!("{}?v={}", underlay::META, crate::components::charts::BUILD_STAMP);
                let meta: underlay::Meta = crate::data::loader::fetch_json(&meta_url).await?;
                let t1 = now_ms();
                let image = load_image(&meta.wide_path()).await?;
                let t2 = now_ms();
                let credit = (meta.credit.clone(), meta.date.clone());
                let mut guard = handle.0.core.borrow_mut();
                let core = &mut *guard;
                let r = core.renderer.as_mut().ok_or("no WebGL 2 context")?;
                let mut layer = UnderlayLayer::new(&r.gl, meta)?;
                layer.set_wide(&r.gl, &image)?;
                r.gl.finish();
                r.underlay = Some(layer);
                Ok((credit, [t1 - t0, t2 - t1, now_ms() - t2]))
            }
            .await;
            match result {
                Ok(((credit, date), ms)) => {
                    let signals = handle.0.core.borrow().signals;
                    signals.sat_date.set(Some(date));
                    signals.sat_credit.set(Some(credit));
                    handle.note(format!("satellite image: its description in {:.0} ms, the 40 m image fetched and decoded in {:.0} ms, to the graphics card in {:.0} ms", ms[0], ms[1], ms[2]));
                    handle.0.core.borrow_mut().start_script_if_ready();
                    handle.request_tiles();
                    handle.touch();
                }
                Err(e) => {
                    // the image cannot be shown: the switch goes back to off
                    web_sys::console::warn_1(&JsValue::from_str(&format!("the satellite image: {e}")));
                    let signals = {
                        let mut core = handle.0.core.borrow_mut();
                        core.underlay_requested = false;
                        core.sat = false;
                        core.dirty = true;
                        core.tell_underlay();
                        core.signals
                    };
                    signals.satellite.set(false);
                    handle.request_frame();
                    handle.schedule_address();
                }
            }
        });
    }

    /// Fetch the tiles of the view as it is that are not on the graphics
    /// card yet (the 20 m tiles, and from `FINE_BELOW` and closer the 10 m
    /// tiles): called when the camera has come to rest (with the
    /// names), and only inside each level's range of scales. Nothing is
    /// cancelled: a tile asked for arrives, waits for its frame (two are
    /// handed to the graphics card a frame), and the cache drops the tiles
    /// drawn longest ago.
    pub fn request_tiles(&self) {
        let wanted: Vec<(underlay::Key, String)> = {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if !core.sat || core.density_tab || !core.active || !underlay::tiles_wanted(core.cam.scale) {
                return;
            }
            let view = core.cam.view(&core.vp);
            let Some(layer) = core.renderer.as_ref().and_then(|r| r.underlay.as_ref()).filter(|l| l.has_wide()) else {
                return;
            };
            let wanted: Vec<(underlay::Key, String)> = layer
                .meta
                .wanted(&view, core.cam.scale)
                .into_iter()
                .filter(|&k| !layer.has_tile(k) && !core.tiles_in_flight.contains(&k))
                .map(|k| (k, layer.meta.tile_path(k)))
                .collect();
            for (k, _) in &wanted {
                core.tiles_in_flight.push(*k);
            }
            wanted
        };
        for (tile, path) in wanted {
            let handle = self.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let image = load_image(&path).await;
                {
                    // a tile that has arrived waits for its frame: a few are handed to the graphics card a frame
                    let mut core = handle.0.core.borrow_mut();
                    match image {
                        Ok(image) => core.tiles_arrived.push((tile, image)),
                        Err(e) => {
                            core.tiles_in_flight.retain(|t| *t != tile);
                            web_sys::console::warn_1(&JsValue::from_str(&e));
                        }
                    }
                }
                handle.touch();
            });
        }
    }

    // ------------------------------------------------------------ the roads and the names

    /// Fetch `roads.json` (once): the roads' lines go to the graphics card,
    /// the names and the place names are kept for the canvas of the names.
    /// The page also asks for it when its method view is shown (the file
    /// carries its own credits).
    pub fn load_roads(&self) {
        {
            let mut core = self.0.core.borrow_mut();
            if core.roads.is_some() {
                return;
            }
            core.roads_requested = true;
        }
        let handle = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            use crate::data::loader::{breathe, fetch_bytes, ROADS};
            let t0 = now_ms();
            let bytes = match fetch_bytes(ROADS).await {
                Ok(b) => b,
                Err(e) => return web_sys::console::warn_1(&JsValue::from_str(&e)),
            };
            let fetch = now_ms() - t0;
            breathe().await;
            let t1 = now_ms();
            let roads: Roads = match serde_json::from_slice(&bytes) {
                Ok(r) => r,
                Err(e) => return web_sys::console::warn_1(&JsValue::from_str(&format!("{ROADS}: {e}"))),
            };
            drop(bytes);
            let data = LabelData::new(&roads);
            let parse = now_ms() - t1;
            breathe().await;
            let t2 = now_ms();
            let signals = {
                let mut guard = handle.0.core.borrow_mut();
                let core = &mut *guard;
                if core.roads.is_some() {
                    return;
                }
                if let Some(r) = &mut core.renderer {
                    if let Err(e) = r.roads.set(&r.gl, &data) {
                        web_sys::console::error_1(&JsValue::from_str(&e));
                    }
                }
                core.roads = Some(data);
                core.rank_places();
                core.labels_cam = None;
                core.signals
            };
            crate::i18n::register_data_texts(&roads.fr);
            signals.credit.set(Some((roads.credit.roads.clone(), roads.credit.boroughs.clone())));
            handle.note(format!(
                "roads and names: fetch {fetch:.0} ms, parse and prepare {parse:.0} ms, upload {:.0} ms; {} roads, {} places",
                now_ms() - t2,
                roads.roads.len(),
                roads.places.municipalities.len() + roads.places.boroughs.len()
            ));
            handle.schedule_labels();
        });
    }

    /// Take the canvas of the names (it lies over the map and lets the
    /// pointer through).
    pub fn attach_labels(&self, canvas: HtmlCanvasElement) {
        let ctx = canvas.get_context("2d").ok().flatten().and_then(|c| c.dyn_into::<web_sys::CanvasRenderingContext2d>().ok());
        if let Some(ctx) = ctx {
            let mut core = self.0.core.borrow_mut();
            core.labels = Some((canvas, ctx));
            core.labels_cam = None;
        }
        self.schedule_labels();
    }

    /// The names fade while the camera moves (one change of style, not one a frame).
    fn hide_labels(&self) {
        let mut core = self.0.core.borrow_mut();
        if core.labels_hidden {
            return;
        }
        core.labels_hidden = true;
        if let Some((canvas, _)) = &core.labels {
            let _ = web_sys::HtmlElement::style(canvas).set_property("opacity", "0");
        }
    }

    /// Lay the names out a moment from now (again from the start if asked
    /// again meanwhile).
    pub fn schedule_labels(&self) {
        let Some(w) = web_sys::window() else {
            return;
        };
        if let Some(id) = self.0.labels_timer.take() {
            w.clear_timeout_with_handle(id);
        }
        if let Some(cb) = self.0.labels_cb.borrow().as_ref() {
            if let Ok(id) = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), LABELS_DELAY_MS) {
                self.0.labels_timer.set(Some(id));
            }
        }
    }

    /// Lay the names out for the camera as it is, and draw them on their
    /// canvas. Under the density view, under another tab and during a
    /// measuring run the canvas is left empty.
    fn layout_labels(&self) {
        if self.0.core.borrow().playing_gesture() {
            // a finger is still down, or a zoom step is running: wait for it
            self.schedule_labels();
            return;
        }
        // the camera rests: the satellite image's tiles of this view, if it is switched on
        self.request_tiles();
        let (signals, shown) = {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            let Some((canvas, ctx)) = &core.labels else {
                return;
            };
            let (vp, cam) = (core.vp, core.cam);
            let (pw, ph) = ((vp.w * vp.dpr).round() as u32, (vp.h * vp.dpr).round() as u32);
            if canvas.width() != pw || canvas.height() != ph {
                canvas.set_width(pw);
                canvas.set_height(ph);
            }
            let _ = ctx.set_transform(vp.dpr, 0.0, 0.0, vp.dpr, 0.0, 0.0);
            ctx.clear_rect(0.0, 0.0, vp.w, vp.h);
            core.labels_cam = Some((cam, vp));
            let t0 = now_ms();
            let mut placed: Vec<labels::Label> = Vec::new();
            let show = core.active && !core.density_tab && core.script.is_none() && core.renderer.is_some();
            if let (true, Some(data)) = (show && core.names, &core.roads) {
                // the free part of the canvas, and the panels that lie over it
                let area = labels::Rect { x0: vp.inset_left as f32 + 2.0, y0: vp.inset_top as f32 + 2.0, x1: vp.w as f32 - 2.0, y1: (vp.h - vp.inset_bottom) as f32 - 2.0 };
                let mut obstacles: Vec<labels::Rect> = Vec::new();
                if let Some(document) = web_sys::window().and_then(|w| w.document()) {
                    let origin = canvas.get_bounding_client_rect();
                    for selector in ["#gmv-header", "#gmv-legend", "#gmv-controls", "#gmv-markers", "#gmv-panel", "#gmv-tabs", "#gmv-credit", "#gmv-tools", ".north", ".perf", ".loading"] {
                        if let Ok(Some(e)) = document.query_selector(selector) {
                            let r = e.get_bounding_client_rect();
                            if r.width() > 0.0 && r.height() > 0.0 {
                                obstacles.push(labels::Rect {
                                    x0: (r.left() - origin.left()) as f32 - 3.0,
                                    y0: (r.top() - origin.top()) as f32 - 3.0,
                                    x1: (r.right() - origin.left()) as f32 + 3.0,
                                    y1: (r.bottom() - origin.top()) as f32 + 3.0,
                                });
                            }
                        }
                    }
                }
                let widths = &mut core.label_widths;
                let mut measure = |style: labels::Style, text: &str| -> f32 {
                    let px = style.font_px(cam.scale);
                    let key = (style, (px * 10.0) as u32, text.to_string());
                    if let Some(w) = widths.get(&key) {
                        return *w;
                    }
                    ctx.set_font(&label_font(style, px));
                    let w = ctx.measure_text(text).map(|m| m.width()).unwrap_or(0.0) as f32;
                    widths.insert(key, w);
                    w
                };
                placed = labels::layout(data, &cam, &vp, &area, &obstacles, &mut measure);
                ctx.set_text_align("center");
                ctx.set_text_baseline("middle");
                ctx.set_line_join("round");
                for label in &placed {
                    let px = label.style.font_px(cam.scale);
                    ctx.set_font(&label_font(label.style, px));
                    let (ink, halo, halo_px) = match label.style {
                        labels::Style::Road => ("#3c3c3c", "rgba(255,255,255,0.92)", 3.0),
                        labels::Style::Municipality => ("#2e2e2e", "rgba(255,255,255,0.88)", 3.2),
                        labels::Style::Borough => ("#5a5a5a", "rgba(255,255,255,0.88)", 3.0),
                    };
                    ctx.set_fill_style_str(ink);
                    ctx.set_stroke_style_str(halo);
                    ctx.set_line_width(halo_px);
                    // the halos of a name first, then its letters (a letter is never cut by its neighbour's halo)
                    for pass in 0..2 {
                        for run in &label.runs {
                            ctx.save();
                            let _ = ctx.translate(run.x as f64, run.y as f64);
                            if run.angle != 0.0 {
                                let _ = ctx.rotate(run.angle as f64);
                            }
                            if pass == 0 {
                                let _ = ctx.stroke_text(&run.text, 0.0, 0.0);
                            } else {
                                let _ = ctx.fill_text(&run.text, 0.0, 0.0);
                            }
                            ctx.restore();
                        }
                    }
                }
            }
            let ms = now_ms() - t0;
            let _ = web_sys::HtmlElement::style(canvas).set_property("opacity", "1");
            core.labels_hidden = false;
            // for test drivers: what was laid out
            let list: Vec<serde_json::Value> = placed
                .iter()
                .map(|l| {
                    let style = match l.style {
                        labels::Style::Road => "road",
                        labels::Style::Municipality => "municipality",
                        labels::Style::Borough => "borough",
                    };
                    serde_json::json!({
                        "name": l.name, "style": style,
                        "runs": l.runs.iter().map(|r| serde_json::json!([r.text, (r.x * 10.0).round() / 10.0, (r.y * 10.0).round() / 10.0, (r.angle.to_degrees() * 10.0).round() / 10.0])).collect::<Vec<_>>(),
                        "discs": l.discs.iter().map(|d| serde_json::json!([(d.0 * 10.0).round() / 10.0, (d.1 * 10.0).round() / 10.0, (d.2 * 10.0).round() / 10.0])).collect::<Vec<_>>(),
                        "world": [l.world.0.round(), l.world.1.round()],
                    })
                })
                .collect();
            core.label_layouts += 1;
            set_global("gmvLabels", &JsValue::from_str(&serde_json::json!({ "names": core.names, "scale": cam.scale, "layouts": core.label_layouts, "layout_ms": (ms * 100.0).round() / 100.0, "labels": list }).to_string()));
            let roads_on = show && core.roads.is_some() && cam.scale < labels::ROADS_BELOW;
            let boroughs_on = placed.iter().any(|l| l.style == labels::Style::Borough);
            (core.signals, u8::from(roads_on) | (u8::from(boroughs_on) << 1))
        };
        if signals.roads_shown.get_untracked() != shown {
            signals.roads_shown.set(shown);
            // the line of credits appears, changes or goes: the names keep clear of it
            self.schedule_labels();
        }
    }
}

/// An image of the page's own origin, fetched and decoded (off the page's
/// thread where the browser can).
async fn load_image(path: &str) -> Result<web_sys::HtmlImageElement, String> {
    let image = web_sys::HtmlImageElement::new().map_err(|_| "cannot create an image".to_string())?;
    image.set_decoding("async");
    image.set_src(path);
    wasm_bindgen_futures::JsFuture::from(image.decode()).await.map_err(|_| format!("{path}: the image could not be loaded"))?;
    Ok(image)
}

/// The type of a name on the canvas of the names: the page's own fonts; the
/// place names in small capitals so that they do not compete with the dots.
fn label_font(style: labels::Style, px: f32) -> String {
    const FAMILY: &str = "system-ui, -apple-system, \"Segoe UI\", Roboto, \"Helvetica Neue\", Arial, sans-serif";
    match style {
        labels::Style::Road => format!("500 {px}px {FAMILY}"),
        labels::Style::Municipality => format!("small-caps 600 {px}px {FAMILY}"),
        labels::Style::Borough => format!("small-caps 500 {px}px {FAMILY}"),
    }
}

/// The classes' colours as the data file gives them.
fn set_class_colours(r: &mut Renderer, values: &Values) {
    for (i, name) in values.fuel.class_order.iter().take(3).enumerate() {
        if let Some(c) = values.fuel.classes.get(name).and_then(|c| crate::data::types::parse_hex_colour(&c.colour)) {
            r.class_colours[i] = c;
        }
    }
}

/// The canvas of the map. Everything else of the map happens in `MapHandle`.
#[component]
pub fn MapCanvas() -> impl IntoView {
    let state = expect_context::<crate::state::AppState>();
    let canvas_ref = NodeRef::<leptos::html::Canvas>::new();
    Effect::new(move |_| {
        if let Some(canvas) = canvas_ref.get() {
            state.map.with_value(|map| map.attach(canvas));
        }
    });
    // the canvas of the road and place names, over the map: it lets the pointer through
    let labels_ref = NodeRef::<leptos::html::Canvas>::new();
    Effect::new(move |_| {
        if let Some(canvas) = labels_ref.get() {
            state.map.with_value(|map| map.attach_labels(canvas));
        }
    });
    view! {
        <canvas
            node_ref=canvas_ref
            class="map"
            aria-label=move || {
                let t = state.lang.get().t();
                if state.tab.get() == Tab::Density { t.density_label } else { t.map_label }
            }
        ></canvas>
        <canvas node_ref=labels_ref class="labels" aria-hidden="true"></canvas>
    }
}
