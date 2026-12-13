//! Cars in Greater Montréal, 1899–2025: one dot for each registered motor
//! vehicle in the 82 municipalities of the Communauté métropolitaine de
//! Montréal, year by year.
//!
//! The page, the WebGL 2 map (land, water, autoroutes by year, dots), the
//! slider and play, zoom and pan, the scale line; taps on a municipality or
//! an autoroute piece (`map/select.rs`, `components/panel.rs`); the markers
//! (`components/markers.rs`); the model after 2025 as a separate mode, off by
//! default (`data/model.rs`, `map/dots.rs`); and the means to measure the
//! frame rate.
//!
//! Places kept for later phases, not built here: the charts, the method
//! view, road names, the French interface (`i18n.rs`, the table `FR`), a
//! fallback without WebGL (the message of `LoadingIndicator`).

pub mod components;
pub mod data;
pub mod i18n;
pub mod map;
pub mod state;

use std::rc::Rc;
use std::sync::Arc;

use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use components::controls::Controls;
use components::header::Header;
use components::legend::{Legend, NorthArrow};
use components::markers::MarkersPanel;
use components::panel::SelectionPanel;
use data::grid;
use data::loader::{self, breathe, fetch_bytes, fetch_json, now_ms};
use data::types::{Highways, Markers, Outlines, Values};
use i18n::Lang;
use map::basemap::LevelBuilder;
use map::dots::DotBuffer;
use map::select::Shapes;
use map::{LoadTimes, MapCanvas, MapHandle, MapSignals};
use state::{AppState, DotsStatus, Fragment, ModelStatus, Params, ScaleBar};

#[wasm_bindgen(start)]
pub fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

fn log_error(what: &str, e: &str) {
    web_sys::console::error_1(&JsValue::from_str(&format!("{what}: {e}")));
}

/// A seed for this visit, when the address gives none.
fn fresh_seed() -> u64 {
    (js_sys::Math::random() * 9_007_199_254_740_992.0) as u64 ^ (now_ms() as u64).rotate_left(40)
}

/// Fetch the texts and the numbers (`values.json`, `markers.json`): once.
fn load_texts(state: AppState) {
    let map: MapHandle = state.map.get_value();
    let m = map.clone();
    spawn_local(async move {
        match fetch_json::<Values>(loader::VALUES).await {
            Ok(values) => {
                let values = Arc::new(values);
                m.set_values(values.clone());
                state.values.set(Some(values));
                // the header and the legend now have their texts: measure them
                breathe().await;
                m.measure_panels();
            }
            Err(e) => log_error("values", &e),
        }
    });
    spawn_local(async move {
        match fetch_json::<Markers>(loader::MARKERS).await {
            Ok(markers) => {
                map.set_markers(&markers);
                state.markers.set(Some(Arc::new(markers)));
            }
            Err(e) => log_error("markers", &e),
        }
    });
}

/// Fetch what the map draws and hand it to the graphics card: the outlines
/// and the autoroutes, which are small, then the dot grid, step by step,
/// letting the page breathe between the steps. Run at the start, and again
/// when the browser gives back a WebGL context it had taken away (the
/// browser then has the files; the grid's bytes are kept by the map).
///
/// The file of the model after 2025 is not fetched here: the map fetches it
/// when the mode is first switched on.
fn load_map(state: AppState) {
    let map: MapHandle = state.map.get_value();
    let seed = map.seed();

    let m = map.clone();
    spawn_local(async move {
        match fetch_json::<Outlines>(loader::OUTLINES).await {
            Ok(outlines) => {
                let shapes = Shapes::from_outlines(&outlines);
                // the coarse outlines are small: prepared in one go
                let mut builder = LevelBuilder::new(outlines);
                while !builder.step(f64::INFINITY, &now_ms) {}
                m.install_level(builder);
                m.set_shapes(shapes);
            }
            Err(e) => log_error("outlines", &e),
        }
    });

    let m = map.clone();
    spawn_local(async move {
        match fetch_json::<Highways>(loader::HIGHWAYS).await {
            Ok(highways) => {
                m.set_highways(&highways);
                state.highways.set(Some(Arc::new(highways)));
            }
            Err(e) => log_error("autoroutes", &e),
        }
    });

    state.dots.set(DotsStatus::Loading);
    spawn_local(async move {
        let result: Result<(), String> = async {
            let mut times = LoadTimes::default();
            let t = now_ms();
            let gz = match map.grid_bytes() {
                Some(bytes) => bytes,
                None => {
                    let bytes = Rc::new(fetch_bytes(loader::GRID).await?);
                    map.set_grid_bytes(bytes.clone());
                    bytes
                }
            };
            times.fetch = now_ms() - t;
            times.gz_bytes = gz.len();
            breathe().await;

            let t = now_ms();
            // a server that declares the file's compression has the browser
            // expand it: the bytes then already start with the grid's magic
            let raw = if gz.starts_with(b"GMVG") { gz.as_ref().clone() } else { grid::gunzip(&gz)? };
            drop(gz);
            times.expand = now_ms() - t;
            times.raw_bytes = raw.len();
            breathe().await;

            let t = now_ms();
            let decoded = grid::decode(&raw)?;
            let living = decoded.living_total();
            times.decode = now_ms() - t;
            drop(raw);
            breathe().await;

            let t = now_ms();
            let buffer = DotBuffer::build(&decoded, seed);
            times.place = now_ms() - t;
            times.vertices = buffer.vertices.len();
            times.buffer_bytes = buffer.byte_len();
            let year0 = decoded.header.year0;
            drop(decoded);
            breathe().await;

            times.upload = map.set_dots(&buffer, living, year0)?;
            drop(buffer);
            map.set_load_times(times);
            Ok(())
        }
        .await;
        match result {
            Ok(()) => state.dots.set(DotsStatus::Ready),
            Err(e) => {
                log_error("dots", &e);
                state.dots.set(DotsStatus::Failed(e));
            }
        }
    });
}

/// The measuring overlay (`?fps=1`, `?test=`).
#[component]
fn PerfOverlay() -> impl IntoView {
    let state = expect_context::<AppState>();
    view! {
        <div class="perf">
            <For each=move || state.perf.get().into_iter().enumerate() key=|(i, line)| (*i, line.clone().text, line.alert) let:item>
                <p class:alert=item.1.alert>{item.1.text.clone()}</p>
            </For>
        </div>
    }
}

/// The small indicator shown until the dots are on the graphics card, and
/// while the model after 2025 is on its way there; and the messages when
/// they cannot be.
#[component]
fn LoadingIndicator() -> impl IntoView {
    let state = expect_context::<AppState>();
    let text = move || {
        let t = state.lang.get().t();
        if !state.webgl.get() {
            return Some(t.no_webgl);
        }
        match (state.dots.get(), state.model.get()) {
            (DotsStatus::Loading, _) => Some(t.loading_dots),
            (DotsStatus::Failed(_), _) => Some(t.dots_failed),
            (DotsStatus::Ready, ModelStatus::Loading) => Some(t.loading_model),
            (DotsStatus::Ready, ModelStatus::Failed) => Some(t.model_failed),
            (DotsStatus::Ready, _) => None,
        }
    };
    view! {
        <Show when=move || text().is_some()>
            <div class="loading" role="status">{move || text().unwrap_or_default()}</div>
        </Show>
    }
}

#[component]
pub fn App() -> impl IntoView {
    let params = Params::from_location();
    let fragment = Fragment::from_location();
    let lang = RwSignal::new(fragment.lang.unwrap_or_else(Lang::from_browser));
    // the model after 2025 asked for by the address (or by its measuring
    // run): it waits at the end of 2025 until its file is loaded
    let model_wanted = fragment.model || params.test == Some(state::Test::Model);
    let signals = MapSignals {
        year: RwSignal::new(if model_wanted { state::LAST_YEAR } else { fragment.year.unwrap_or(state::LAST_YEAR) }),
        playing: RwSignal::new(false),
        scale_bar: RwSignal::new(ScaleBar { metres: 10_000.0, px: 80.0 }),
        perf: RwSignal::new(Vec::new()),
        webgl: RwSignal::new(true),
        lang,
        selection: RwSignal::new(fragment.selection.clone()),
        model: RwSignal::new(if model_wanted { ModelStatus::Loading } else { ModelStatus::Off }),
        markers_shown: RwSignal::new(0),
    };
    let show_perf = params.fps || params.test.is_some();
    let seed = params.seed.unwrap_or_else(fresh_seed);
    let map = MapHandle::new(signals, params.fps, params.test, &fragment, seed);
    let state = AppState {
        lang,
        year: signals.year,
        playing: signals.playing,
        values: RwSignal::new(None),
        dots: RwSignal::new(DotsStatus::Loading),
        webgl: signals.webgl,
        scale_bar: signals.scale_bar,
        perf: signals.perf,
        highways: RwSignal::new(None),
        markers: RwSignal::new(None),
        markers_shown: signals.markers_shown,
        markers_open: RwSignal::new(false),
        selection: signals.selection,
        model: signals.model,
        params: StoredValue::new(params),
        map: StoredValue::new_local(map),
    };
    provide_context(state);

    // the language of the page, for the browser and for screen readers
    Effect::new(move |_| {
        let lang = state.lang.get();
        if let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) {
            let _ = root.set_attribute("lang", lang.code());
        }
        if let Some(document) = web_sys::window().and_then(|w| w.document()) {
            document.set_title(lang.t().title);
        }
    });

    // the arrows step the year; the space bar plays and pauses; Escape closes the panel
    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let tag = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).map(|e| e.tag_name().to_uppercase()).unwrap_or_default();
        // a focused slider or button handles its own keys
        match (ev.key().as_str(), tag.as_str()) {
            ("ArrowLeft", tag) if tag != "INPUT" => {
                ev.prevent_default();
                state.map.with_value(|map| map.step_year(-1));
            }
            ("ArrowRight", tag) if tag != "INPUT" => {
                ev.prevent_default();
                state.map.with_value(|map| map.step_year(1));
            }
            (" ", tag) if tag != "INPUT" && tag != "BUTTON" => {
                ev.prevent_default();
                state.map.with_value(|map| map.toggle_play());
            }
            ("Escape", _) => {
                if state.markers_open.get_untracked() {
                    state.markers_open.set(false);
                } else {
                    state.map.with_value(|map| map.select(None));
                }
            }
            _ => {}
        }
    });
    // an address edited by hand restores its view
    let hash = window_event_listener(leptos::ev::hashchange, move |_| {
        let fragment = Fragment::from_location();
        if let Some(l) = fragment.lang {
            state.lang.set(l);
        }
        state.map.with_value(|map| map.apply_fragment(&fragment));
    });
    on_cleanup(move || {
        keys.remove();
        hash.remove();
    });

    // the data are fetched once the canvas has had the chance to give a context
    request_animation_frame(move || {
        let has_renderer = state.map.with_value(|map| map.has_renderer());
        load_texts(state);
        if has_renderer {
            load_map(state);
            state.map.with_value(|map| map.set_reload(Rc::new(move || load_map(state))));
        } else {
            // no WebGL 2: the header and the controls still show the values
            state.webgl.set(false);
        }
    });

    view! {
        <main class="app">
            <MapCanvas />
            <Header />
            <NorthArrow />
            <MarkersPanel />
            <SelectionPanel />
            <div class="bottom">
                <Legend />
                <Controls />
            </div>
            <LoadingIndicator />
            <Show when=move || show_perf>
                <PerfOverlay />
            </Show>
        </main>
    }
}
