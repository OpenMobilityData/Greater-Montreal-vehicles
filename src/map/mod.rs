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
//! And only while the Map tab is shown (`set_active`): with another tab on
//! screen no animation frame is asked for and nothing is drawn; what changes
//! meanwhile (a year or a selection restored from the address, data that
//! arrive) is drawn when the map is shown again. `window.gmvFrames()` gives
//! the number of frames drawn since the page was loaded, for test drivers.

pub mod basemap;
pub mod camera;
pub mod dots;
pub mod gl;
pub mod highways;
pub mod select;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{HtmlCanvasElement, PointerEvent, WheelEvent};

use crate::data::grid::TIME_UNITS;
use crate::data::types::{Highways, Markers, Outlines, Values};
use basemap::LevelBuilder;
use crate::state::{Fragment, ModelStatus, PerfLine, ScaleBar, Selection, Tab, Test, FIRST_YEAR, LAST_YEAR};
use camera::{Bounds, Camera, Viewport, CLOSEST_M_PER_PX, ZOOM_STEP};
use dots::{DotBuffer, DotsLayer, ModelDraw};
use gl::{DrawStats, Frame, Highlight, Marked, Renderer};
use select::{HighwayShapes, Shapes};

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
    /// `set_active`).
    pub tab: RwSignal<Tab>,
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
    markers: Option<u64>,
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
    /// The Map tab is shown: frames are asked for and drawn only then.
    active: bool,
    /// The frames drawn since the page was loaded.
    frames: Rc<Cell<u64>>,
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

    fn draw(&mut self, timed: bool) -> f64 {
        let frame = Frame {
            cam: self.cam,
            vp: self.vp,
            t: self.t,
            year0: self.year0,
            n_dots: self.n_dots(),
            wide_scale: self.wide_scale,
            model: self.model_draw(),
            marked: self.marked(),
        };
        let Some(r) = &mut self.renderer else {
            return 0.0;
        };
        let t0 = if timed { now_ms() } else { 0.0 };
        self.stats = r.draw(&frame);
        self.dirty = false;
        self.frames.set(self.frames.get() + 1);
        if timed {
            // read one pixel back: the call returns only when the graphics
            // card has drawn the frame, which times the drawing itself
            let mut px = [0u8; 4];
            let _ = r.gl.read_pixels_with_opt_u8_array(0, 0, 1, 1, gl::Gl::RGBA, gl::Gl::UNSIGNED_BYTE, Some(&mut px));
            now_ms() - t0
        } else {
            0.0
        }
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
        self.playing = false;
        self.zoom_anim = None;
        self.script = Some(Script { kind, start_ms: None, intervals: Vec::new(), draws: Vec::new(), max_vertices: 0, saved_cam: self.cam, saved_t: self.t });
        self.dirty = true;
    }

    /// Move the time and the camera along a measuring run. Returns false
    /// when the run is over.
    fn advance_script(&mut self, now: f64) -> bool {
        let widest = Camera::widest(&self.bounds, &self.vp);
        let model_last = self.model_years().1 as f64 + 1.0;
        let Some(s) = &mut self.script else {
            return false;
        };
        let start = *s.start_ms.get_or_insert(now);
        let u = ((now - start) / TEST_MS).clamp(0.0, 1.0);
        let (first, last) = (FIRST_YEAR as f64, LAST_YEAR as f64 + 1.0);
        match s.kind {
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
                let scale = widest.scale * (CLOSEST_M_PER_PX / widest.scale).powf(zoom);
                let (tx, ty) = (ix + TEST_PAN_M * pan, iy);
                // the target point comes to the centre of the canvas as the view closes in
                let w = if widest.scale > CLOSEST_M_PER_PX { (scale - CLOSEST_M_PER_PX) / (widest.scale - CLOSEST_M_PER_PX) } else { 0.0 };
                self.cam = Camera { cx: tx + (widest.cx - tx) * w, cy: ty + (widest.cy - ty) * w, scale };
            }
        }
        self.dirty = true;
        u < 1.0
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
        };
        let renderer = self.renderer.as_ref().map(|r| r.renderer_name()).unwrap_or_default();
        let json = serde_json::json!({
            "test": name,
            "seconds": TEST_MS / 1000.0,
            "frames": s.intervals.len() + 1,
            "frame_ms": { "mean": (mean * 100.0).round() / 100.0, "p95": (p95 * 100.0).round() / 100.0, "worst": (worst * 100.0).round() / 100.0 },
            "draw_and_read_back_ms": { "mean": (dmean * 100.0).round() / 100.0, "p95": (dp95 * 100.0).round() / 100.0, "worst": (dworst * 100.0).round() / 100.0 },
            "most_dot_vertices_in_a_frame": s.max_vertices,
            "canvas_css_px": [self.vp.w, self.vp.h],
            "device_pixel_ratio": self.vp.dpr,
            "renderer": renderer,
        })
        .to_string();
        web_sys::console::log_1(&JsValue::from_str(&json));
        set_global("gmvTestResult", &JsValue::from_str(&json));
        self.test_result = Some(format!(
            "test {name}: {} frames in {:.0} s; frame mean {mean:.1} ms, 95th percentile {p95:.1} ms, worst {worst:.1} ms; drawing and reading one pixel back: mean {dmean:.1} ms, 95th percentile {dp95:.1} ms, worst {dworst:.1} ms",
            s.intervals.len() + 1,
            TEST_MS / 1000.0
        ));
        self.cam = s.saved_cam;
        self.t = s.saved_t;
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
        if self.in_model() {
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
        if let (Some(v), Some(_)) = (&self.values, self.model_draw()) {
            // in the model, and while the picture fades back from it
            lines.push(line(format!(
                "dots of the end of {LAST_YEAR} that are not in the model's picture: {}, drawn at {:.2} of the others' opacity",
                crate::i18n::group_digits((v.dots_at(BASE_T) - v.model_dots_at(BASE_T)).round() as i64, ","),
                self.fade
            )));
        }
        lines.push(line(format!(
            "T = {:.3}; scale {:.2} m a CSS px; canvas {:.0} × {:.0} CSS px × {:.2}",
            self.t, self.cam.scale, self.vp.w, self.vp.h, self.vp.dpr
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
                let factor = target / self.cam.scale;
                self.cam.zoom_about(&self.bounds, &self.vp, sx, sy, factor);
                if p >= 1.0 {
                    self.zoom_anim = None;
                }
                self.after_camera_change();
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
        } else if self.renderer.is_none() && !self.context_lost {
            // without WebGL 2 nothing is drawn here (the plain map follows
            // the year by itself); the clock of play runs all the same
            self.dirty = false;
            self.last_frame_ms = Some(now);
        }

        ui.again = self.playing || self.zoom_anim.is_some() || self.script.is_some() || self.fade_anim.is_some();
        self.last_continuous = ui.again;
        ui.year = Some(self.year());
        let mask = self.markers_at();
        if mask != self.markers_mask {
            self.markers_mask = mask;
            ui.markers = Some(mask);
        }
        ui.playing = Some(self.playing);
        let (metres, px) = camera::scale_bar(self.cam.scale, SCALE_BAR_MAX_PX);
        let bar = ScaleBar { metres, px: (px * 2.0).round() / 2.0 };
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
        ui
    }
}

struct Inner {
    core: RefCell<MapCore>,
    raf: RefCell<Option<Closure<dyn FnMut(f64)>>>,
    url_cb: RefCell<Option<Closure<dyn FnMut()>>>,
    url_timer: Cell<Option<i32>>,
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
            active: fragment.tab == Tab::Map,
            frames: Rc::new(Cell::new(0)),
        };
        // for test drivers: the number of frames drawn so far
        let frames = core.frames.clone();
        let counter = Closure::<dyn Fn() -> f64>::new(move || frames.get() as f64);
        set_global("gmvFrames", counter.as_ref());
        counter.forget();
        let handle = MapHandle(Rc::new(Inner {
            core: RefCell::new(core),
            raf: RefCell::new(None),
            url_cb: RefCell::new(None),
            url_timer: Cell::new(None),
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

    /// The Map tab is shown (`true`) or another tab is (`false`). Leaving
    /// the map completes a year in play, as a pause does, and stops every
    /// animation; coming back fits the canvas again and draws one frame.
    pub fn set_active(&self, on: bool) {
        let (signals, year) = {
            let mut guard = self.0.core.borrow_mut();
            let core = &mut *guard;
            if core.active == on {
                return;
            }
            core.active = on;
            if on {
                core.dirty = true;
                core.last_continuous = false;
            } else {
                if core.playing {
                    core.playing = false;
                    let last = core.year_range().1;
                    core.t = (core.t - 1e-9).ceil().min(last as f64 + 1.0);
                }
                core.zoom_anim = None;
                core.pointers.clear();
                core.press = None;
            }
            (core.signals, core.year())
        };
        if on {
            self.on_resize();
            self.request_frame();
        } else {
            if signals.playing.get_untracked() {
                signals.playing.set(false);
            }
            if signals.year.get_untracked() != year {
                signals.year.set(year);
            }
        }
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
        if ui.fetch_fine {
            self.load_fine_outlines();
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
                    core.pointers.retain(|p| p.id != id);
                    core.pointers.push(Pointer { id, x, y });
                    core.press = if core.pointers.len() == 1 { Some(Press { at_ms: now_ms(), x, y, moved: 0.0 }) } else { None };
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
                        let (bounds, vp) = (core.bounds, core.vp);
                        core.cam.pan_px(&bounds, &vp, x - ox, y - oy);
                    } else if core.pointers.len() == 2 {
                        // two fingers: the map follows their middle and their spread
                        let other = &core.pointers[1 - i];
                        let (qx, qy) = (other.x, other.y);
                        let (m0x, m0y) = ((ox + qx) / 2.0, (oy + qy) / 2.0);
                        let (m1x, m1y) = ((x + qx) / 2.0, (y + qy) / 2.0);
                        let d0 = ((ox - qx).powi(2) + (oy - qy).powi(2)).sqrt().max(1.0);
                        let d1 = ((x - qx).powi(2) + (y - qy).powi(2)).sqrt().max(1.0);
                        let (bounds, vp) = (core.bounds, core.vp);
                        core.cam.pan_px(&bounds, &vp, m1x - m0x, m1y - m0y);
                        core.cam.zoom_about(&bounds, &vp, m1x, m1y, d0 / d1);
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
            let (bounds, vp) = (core.bounds, core.vp);
            core.cam.zoom_about(&bounds, &vp, ev.offset_x() as f64, ev.offset_y() as f64, factor);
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
            let widest = Camera::widest_scale(&core.bounds, &core.vp);
            let to = (core.cam.scale * factor).clamp(CLOSEST_M_PER_PX, widest);
            core.zoom_anim = Some(ZoomAnim { start_ms: None, from: core.cam.scale, to, sx, sy });
            core.dirty = true;
        }
        self.request_frame();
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
            core.start_script_if_ready();
        }
        self.touch();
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
    view! {
        <canvas
            node_ref=canvas_ref
            class="map"
            aria-label=move || state.lang.get().t().map_label
        ></canvas>
    }
}
