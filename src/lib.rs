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
//! Four tabs (`components/tabs.rs`): the map; the density view, on the same
//! canvas (`data/density.rs`, `map/density.rs`); the charts (`charts.rs`,
//! `components/charts.rs`); the method view (`components/method.rs`). The
//! canvas draws only while the Map or the Density tab is shown. Without
//! WebGL 2 the Map tab shows the plain map of the municipalities
//! (`components/fallback.rs`), and there is no density view.
//!
//! The density view can be turned and seen from higher or lower
//! (`map/oblique.rs`); small buttons beside the north arrow copy or save a
//! picture of the Map or of the Density view (`picture.rs`,
//! `components/picture.rs`).
//!
//! On zooming in, the Map tab shows the main roads and, on a canvas of their
//! own, road and place names (`map/roads.rs`, `map/labels.rs`).
//!
//! A satellite image can be switched on under the map of dots
//! (`map/underlay.rs`): on by default, and nothing of it is fetched before
//! the first frame with dots has been drawn. The names on the map are a
//! second switch, on by default too.
//!
//! Kept for a later phase: the French interface (`i18n.rs`, the table `FR`).

pub mod charts;
pub mod components;
pub mod data;
pub mod i18n;
pub mod map;
pub mod picture;
pub mod state;

use std::rc::Rc;
use std::sync::Arc;

use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

use components::charts::ChartsView;
use components::controls::Controls;
use components::fallback::FallbackMap;
use components::header::Header;
use components::legend::{Credits, DensityLegend, Legend, NorthArrow};
use components::markers::MarkersPanel;
use components::method::MethodView;
use components::panel::SelectionPanel;
use components::picture::ViewTools;
use components::tabs::{set_tab, PageBar, TabBar};
use data::grid;
use data::loader::{self, breathe, fetch_bytes, fetch_json, now_ms};
use data::types::{Highways, Markers, Outlines, Values};
use i18n::Lang;
use map::basemap::LevelBuilder;
use map::dots::DotBuffer;
use map::select::Shapes;
use map::{LoadTimes, MapCanvas, MapHandle, MapSignals};
use state::{AppState, DotsStatus, Fragment, ModelStatus, Params, ScaleBar, Selection, Tab};

/// A window narrower than this is a narrow window (a phone held upright).
const NARROW_BELOW_PX: f64 = 700.0;

fn window_is_narrow() -> bool {
    web_sys::window().and_then(|w| w.inner_width().ok()).and_then(|v| v.as_f64()).is_some_and(|w| w < NARROW_BELOW_PX)
}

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
                i18n::register_data_texts(&values.fr);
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
                i18n::register_data_texts(&highways.fr);
                m.set_highways(&highways);
                state.highways.set(Some(Arc::new(highways)));
            }
            Err(e) => log_error("autoroutes", &e),
        }
    });

    // the satellite image is asked for by the map itself, once its first frame with dots is drawn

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

/// Without WebGL 2: fetch what the plain map and the texts need (the coarse
/// outlines; the autoroutes' table, for the method view). The dots are not
/// fetched.
fn load_fallback(state: AppState) {
    spawn_local(async move {
        match fetch_json::<Outlines>(loader::OUTLINES).await {
            Ok(outlines) => state.plain_map.set(Some(Arc::new(components::fallback::PlainMap::new(&outlines)))),
            Err(e) => log_error("outlines", &e),
        }
    });
    spawn_local(async move {
        match fetch_json::<Highways>(loader::HIGHWAYS).await {
            Ok(highways) => {
                i18n::register_data_texts(&highways.fr);
                state.highways.set(Some(Arc::new(highways)));
            }
            Err(e) => log_error("autoroutes", &e),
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
            // the plain map carries its own note
            return None;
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
    let mut fragment = Fragment::from_location();
    if params.test == Some(state::Test::Density) {
        // the measuring run of the density view runs on its tab
        fragment.tab = Tab::Density;
    }
    let lang = RwSignal::new(fragment.lang.unwrap_or_else(Lang::from_browser));
    // the model after 2025 asked for by the address (or by its measuring
    // run): it waits at the end of 2025 until its file is loaded
    let model_wanted = fragment.model || params.test == Some(state::Test::Model);
    // the two switches of the map of dots: the address, else the choice kept in the browser, else on
    let switches = state::Switches::from_browser(&fragment);
    fragment.sat = Some(switches.sat);
    fragment.names = Some(switches.names);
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
        tab: RwSignal::new(fragment.tab),
        credit: RwSignal::new(None),
        roads_shown: RwSignal::new(0),
        density_levels: RwSignal::new(0),
        angles: RwSignal::new(fragment.view.unwrap_or((map::oblique::FIRST_AZIMUTH_DEG, map::oblique::FIRST_ELEVATION_DEG))),
        first_view: RwSignal::new(true),
        satellite: RwSignal::new(switches.sat),
        sat_credit: RwSignal::new(None),
        names: RwSignal::new(switches.names),
        sat_date: RwSignal::new(None),
    };
    let show_perf = params.fps || params.test.is_some();
    let seed = params.seed.unwrap_or_else(fresh_seed);
    let map = MapHandle::new(signals, params.fps, params.test, &fragment, seed);
    if params.sat_water_image {
        map.set_underlay_water(map::gl::Water::Image);
    }
    if let Some(veil) = params.sat_veil {
        map.set_underlay_veil(veil);
    }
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
        tab: signals.tab,
        credit: signals.credit,
        roads_shown: signals.roads_shown,
        density_levels: signals.density_levels,
        angles: signals.angles,
        first_view: signals.first_view,
        satellite: signals.satellite,
        sat_credit: signals.sat_credit,
        names: signals.names,
        sat_date: signals.sat_date,
        method_section: RwSignal::new(None),
        plain_map: RwSignal::new(None),
        narrow: RwSignal::new(window_is_narrow()),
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
            // the description of the page follows the language, as its title does
            if let Ok(Some(tag)) = document.query_selector("meta[name=\"description\"]") {
                let _ = tag.set_attribute("content", lang.t().description);
            }
        }
    });

    // a selection in the address that names no municipality and no
    // autoroute piece is dropped (and the address written again); without
    // WebGL 2 no piece is drawn, and none is selected
    Effect::new(move |_| {
        let known = match state.selection.get() {
            Some(Selection::Municipality(code)) => state.values.get().is_none_or(|v| v.municipality(&code).is_some()),
            Some(Selection::Highway(id)) => state.webgl.get() && state.highways.get().is_none_or(|h| h.pieces.iter().any(|p| p.piece_id == id)),
            None => true,
        };
        if !known {
            state.map.with_value(|map| map.select(None));
        }
    });

    // the arrows step the year; the space bar plays and pauses; Escape closes the panel;
    // on the density view « [ » and « ] » turn the view
    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.ctrl_key() || ev.meta_key() {
            return;
        }
        // the keys of the map act only while the canvas is shown (the map, or the density view)
        let tab = state.tab.get_untracked();
        if !tab.on_canvas() {
            return;
        }
        // « [ » and « ] » turn the density view. Read before the option key is looked at: on some
        // keyboards (the Canadian French one among them) the two brackets are typed with it
        if tab == Tab::Density && matches!(ev.key().as_str(), "[" | "]") {
            let in_field = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).is_some_and(|e| e.tag_name().eq_ignore_ascii_case("INPUT"));
            if !in_field {
                ev.prevent_default();
                let by = if ev.key() == "]" { map::oblique::KEY_TURN_DEG } else { -map::oblique::KEY_TURN_DEG };
                state.map.with_value(|map| map.turn_by(by));
            }
            return;
        }
        if ev.alt_key() {
            return;
        }
        // in the years of the model the density view stays at the end of 2025: its years do not move
        let frozen = tab == Tab::Density && state.model.get_untracked().switched_on();
        let tag = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).map(|e| e.tag_name().to_uppercase()).unwrap_or_default();
        // a focused slider or button handles its own keys
        match (ev.key().as_str(), tag.as_str()) {
            ("ArrowLeft" | "ArrowRight" | " ", _) if frozen => {}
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
        set_tab(state, fragment.tab);
    });
    // the charts are drawn for the width of the window
    let resize = window_event_listener(leptos::ev::resize, move |_| {
        let narrow = window_is_narrow();
        if state.narrow.get_untracked() != narrow {
            state.narrow.set(narrow);
        }
    });
    on_cleanup(move || {
        keys.remove();
        hash.remove();
        resize.remove();
    });

    // the data are fetched once the canvas has had the chance to give a context
    request_animation_frame(move || {
        let has_renderer = state.map.with_value(|map| map.has_renderer());
        load_texts(state);
        if has_renderer {
            load_map(state);
            state.map.with_value(|map| map.set_reload(Rc::new(move || load_map(state))));
        } else {
            // no WebGL 2: the plain map of the municipalities, with a note;
            // the header, the slider, the charts and the method view work;
            // there is no density view (its tab is not offered)
            state.webgl.set(false);
            if state.tab.get_untracked() == Tab::Density {
                set_tab(state, Tab::Map);
            }
            load_fallback(state);
        }
    });

    // the Map and the Density tabs show the canvas and its panels
    let on_map = move || state.tab.get().on_canvas();
    let density = move || state.tab.get() == Tab::Density;
    view! {
        <main class="app" class:no-webgl=move || !state.webgl.get() data-tab=move || state.tab.get().code()>
            // the map and its panels stay in the page under the other tabs
            // (the graphics card keeps the dots); they are hidden, and the
            // map draws no frame meanwhile
            <div class="map-view" class:away=move || !on_map() class:density=density aria-hidden=move || if on_map() { "false" } else { "true" }>
                <MapCanvas />
                <Show when=move || !state.webgl.get()>
                    <FallbackMap />
                </Show>
                <Header />
                <NorthArrow />
                <ViewTools />
                <MarkersPanel />
                // the density view has no read-out and no selection
                <Show when=move || !density()>
                    <SelectionPanel />
                    <Credits />
                </Show>
                <div class="bottom">
                    <Show when=move || !density() fallback=|| view! { <DensityLegend /> }>
                        <Legend />
                    </Show>
                    <Controls />
                </div>
                <LoadingIndicator />
                <Show when=move || show_perf>
                    <PerfOverlay />
                </Show>
            </div>
            <Show when=move || !on_map()>
                <div class="page" id="gmv-page">
                    <PageBar />
                    <div class="page-body">
                        {move || match state.tab.get() {
                            Tab::Charts => view! { <ChartsView /> }.into_any(),
                            Tab::Method => view! { <MethodView /> }.into_any(),
                            Tab::Map | Tab::Density => ().into_any(),
                        }}
                    </div>
                </div>
            </Show>
            <TabBar />
        </main>
    }
}
