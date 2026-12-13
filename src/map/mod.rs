//! The map: the canvas, the camera, the display time, the gestures, the frame
//! loop and the measuring of frame times.
//!
//! `MapHandle` is the one object the rest of the page talks to. It owns the
//! state that changes many times a second (camera, time) outside the page's
//! signals; after each frame it tells the signals what the components need
//! (the year reached, the scale bar, the measuring overlay).
//!
//! A frame is drawn only when something changed: every change marks the map
//! dirty and asks for one animation frame; play, gestures and the measuring
//! runs draw every frame.

pub mod basemap;
pub mod camera;
pub mod dots;
pub mod gl;
pub mod highways;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{HtmlCanvasElement, PointerEvent, WheelEvent};

use crate::data::grid::TIME_UNITS;
use crate::data::types::{Highways, Outlines, Values};
use basemap::LevelBuilder;
use crate::state::{Fragment, PerfLine, ScaleBar, Test, FIRST_YEAR, LAST_YEAR};
use camera::{Bounds, Camera, Viewport, CLOSEST_M_PER_PX, ZOOM_STEP};
use dots::{DotBuffer, DotsLayer};
use gl::{DrawStats, Frame, Renderer};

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

/// The signals the map writes to.
#[derive(Clone, Copy)]
pub struct MapSignals {
    pub year: RwSignal<i32>,
    pub playing: RwSignal<bool>,
    pub scale_bar: RwSignal<ScaleBar>,
    pub perf: RwSignal<Vec<PerfLine>>,
    pub webgl: RwSignal<bool>,
    pub lang: RwSignal<crate::i18n::Lang>,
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
}

fn now_ms() -> f64 {
    crate::data::loader::now_ms()
}

/// The year whose end the picture has reached at display time `t`.
pub fn year_reached(t: f64) -> i32 {
    ((t + 1e-9).floor() as i32 - 1).clamp(FIRST_YEAR, LAST_YEAR)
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
    fn n_dots(&self) -> f64 {
        if let Some(v) = &self.values {
            return v.dots_at(self.t);
        }
        match &self.living {
            Some(l) if !l.is_empty() => {
                let i = (year_reached(self.t) - self.year0 as i32).clamp(0, l.len() as i32 - 1) as usize;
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
        let frame = Frame { cam: self.cam, vp: self.vp, t: self.t, year0: self.year0, n_dots: self.n_dots(), wide_scale: self.wide_scale };
        let Some(r) = &mut self.renderer else {
            return 0.0;
        };
        let t0 = if timed { now_ms() } else { 0.0 };
        self.stats = r.draw(&frame);
        self.dirty = false;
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
        self.playing = false;
        self.zoom_anim = None;
        self.script = Some(Script { kind, start_ms: None, intervals: Vec::new(), draws: Vec::new(), max_vertices: 0, saved_cam: self.cam, saved_t: self.t });
        self.dirty = true;
    }

    /// Move the time and the camera along a measuring run. Returns false
    /// when the run is over.
    fn advance_script(&mut self, now: f64) -> bool {
        let widest = Camera::widest(&self.bounds, &self.vp);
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
        let year = year_reached(self.t);
        let from_grid = self.living.as_ref().and_then(|l| l.get((year - self.year0 as i32) as usize).copied());
        let from_values = self.values.as_ref().and_then(|v| v.total(year));
        let show = |v: Option<i64>| v.map(|n| crate::i18n::group_digits(n, ",")).unwrap_or_else(|| "…".into());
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
                let end = LAST_YEAR as f64 + 1.0;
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
        }

        ui.again = self.playing || self.zoom_anim.is_some() || self.script.is_some();
        self.last_continuous = ui.again;
        ui.year = Some(year_reached(self.t));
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
}

/// The map, as the rest of the page holds it.
#[derive(Clone)]
pub struct MapHandle(Rc<Inner>);

impl MapHandle {
    pub fn new(signals: MapSignals, show_perf: bool, test: Option<Test>, fragment: &Fragment) -> Self {
        let bounds = camera::default_bounds();
        let vp = Viewport::new(800.0, 600.0, 1.0);
        let year = fragment.year.unwrap_or(LAST_YEAR);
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
        };
        let handle = MapHandle(Rc::new(Inner {
            core: RefCell::new(core),
            raf: RefCell::new(None),
            url_cb: RefCell::new(None),
            url_timer: Cell::new(None),
            listeners: RefCell::new(Vec::new()),
            observer: RefCell::new(None),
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
            if core.scheduled {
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
            core.step(now)
        };
        self.apply(ui);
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
            Fragment { year: Some(year_reached(core.t)), centre, scale, lang: Some(core.signals.lang.get_untracked()) }
        };
        if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&fragment.format()));
        }
    }

    /// Restore a view from the address (on load, and when the address is edited).
    pub fn apply_fragment(&self, fragment: &Fragment) {
        {
            let mut core = self.0.core.borrow_mut();
            if let Some(y) = fragment.year {
                core.t = y as f64 + 1.0;
                core.playing = false;
            }
            core.wanted = Some((fragment.centre, fragment.scale));
            core.zoom_anim = None;
            core.refit();
        }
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

        // the canvas can change size without the window doing so
        let handle = self.clone();
        let cb: Closure<dyn FnMut(JsValue)> = Closure::new(move |_| handle.on_resize());
        if let Ok(observer) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            observer.observe(&canvas);
            *self.0.observer.borrow_mut() = Some((observer, cb));
        }
        self.request_frame();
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
        // a header that does not span the window is a side panel: the map's free box lies to its right
        let side = header.width() < 0.6 * w;
        let (left, top, bottom) = if side {
            (header.right().max(legend.right()), 0.0, h - controls.top())
        } else {
            (0.0, header.bottom(), h - legend.top().min(controls.top()))
        };
        if let Some(root) = document.document_element().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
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
                            if press.moved < TAP_MOVE_PX && now - press.at_ms < DOUBLE_TAP_MS {
                                match core.last_tap.take() {
                                    Some((at, tx, ty)) if now - at < DOUBLE_TAP_MS && (tx - press.x).abs() + (ty - press.y).abs() < DOUBLE_TAP_PX => {
                                        zoom_at = Some((press.x, press.y));
                                    }
                                    _ => core.last_tap = Some((now, press.x, press.y)),
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some((sx, sy)) = zoom_at {
            self.zoom_step(sx, sy, 1.0 / ZOOM_STEP);
        }
        self.after_gesture();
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
            core.t = year.clamp(FIRST_YEAR, LAST_YEAR) as f64 + 1.0;
            core.playing = false;
            core.dirty = true;
        }
        self.request_frame();
        self.schedule_address();
    }

    pub fn step_year(&self, by: i32) {
        let year = year_reached(self.0.core.borrow().t);
        self.set_year(year + by);
    }

    /// Play from the year shown (from the start, if it is the last), or pause.
    pub fn toggle_play(&self) {
        {
            let mut core = self.0.core.borrow_mut();
            if core.script.is_some() {
                return;
            }
            if core.playing {
                core.playing = false;
                // a pause completes the year in progress: the picture is then
                // exactly a year end, the one the header names
                core.t = (core.t - 1e-9).ceil().min(LAST_YEAR as f64 + 1.0);
            } else {
                if core.t >= LAST_YEAR as f64 + 1.0 {
                    core.t = FIRST_YEAR as f64 + 1.0;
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
                // the classes' colours as the data file gives them
                for (i, name) in values.fuel.class_order.iter().take(3).enumerate() {
                    if let Some(c) = values.fuel.classes.get(name).and_then(|c| crate::data::types::parse_hex_colour(&c.colour)) {
                        r.class_colours[i] = c;
                    }
                }
            }
            core.values = Some(values);
        }
        self.touch();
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
