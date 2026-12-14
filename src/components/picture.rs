//! The small buttons over the view, beside the north arrow: on the Density
//! tab « First view »; on the Map and Density tabs « Copy image » and « Save
//! image », which make a picture of the view as drawn now with what is
//! written around it on the page (`crate::picture` lays it out,
//! `components/export.rs` puts it together).
//!
//! In the picture: the title; « end of YEAR »; the number, what it counts
//! and the year's status line (the header's own rules: `header_texts`); the
//! legend (the fuel classes with the line of their period, or the density
//! view's levels); the fixed lines that are on screen with the view; the
//! scale bar (the map of dots); the north arrow; the credits of the roads
//! and of the names when they are drawn; the signature with the version
//! stamp. Not in it: the tap panel, the controls, the tabs.
//!
//! On the Map tab the group also holds the two switches « Satellite image »
//! and « Names » (both on by default; their states are kept in the address
//! as `sat=1`, `names=1`, `0` for off, and a reader's click is remembered in
//! the browser's local storage). A picture taken with the image under the
//! dots carries the image's credit and its day in the strip under the view,
//! with the legend's lines.
//!
//! The clipboard exists only on a secure page (https, or localhost): where
//! it is missing the copy button is shown as unavailable (greyed, with
//! `aria-disabled`), with the reason as its title; a click or a tap on it
//! shows the reason for a few seconds in a line under the buttons (a title is
//! not seen on a phone), and the save button works.

use std::time::Duration;

use leptos::prelude::*;

use crate::components::charts::BUILD_STAMP;
use crate::components::export::{clipboard, copy_picture, save_picture, Clipboard, Picture};
use crate::components::header::header_texts;
use crate::components::legend::{bar_words, fuel_legend};
use crate::data::density::level_value;
use crate::i18n::{group_digits, SIGNATURE};
use crate::map::density::top_colour_css;
use crate::map::Snapshot;
use crate::picture::{file_name, picture_svg, pixel_scale, Caption, Swatch, LONG_SIDE_PX};
use crate::state::{AppState, Tab};

/// What is written around a picture of the view, read from the page's state.
fn caption(state: AppState, snap: &Snapshot) -> Caption {
    let t = state.lang.get_untracked().t();
    let mut c = Caption {
        title: t.title.to_string(),
        end_of: t.end_of.to_string(),
        year: snap.year.to_string(),
        signature: format!("{SIGNATURE} · {} {BUILD_STAMP}", t.version),
        north_label: t.north.to_string(),
        north: snap.north,
        east: snap.east,
        north_ring: snap.density,
        ..Caption::default()
    };
    let values = state.values.get_untracked();
    if let Some(v) = &values {
        let h = header_texts(v, snap.year, state.model.get_untracked(), snap.density, t);
        (c.year, c.count, c.count_label, c.status) = (h.year.to_string(), h.count, h.count_label, h.status);
    }
    if snap.density {
        c.legend_title = t.density_unit.to_string();
        c.swatches = (0..state.density_levels.get_untracked()).map(|k| Swatch { colour: top_colour_css(k), label: group_digits(level_value(k) as i64, t.thousands), square: true }).collect();
        c.notes = vec![t.density_steps.to_string(), t.density_line_1.to_string(), t.density_line_2.to_string()];
    } else {
        c.legend_title = t.one_dot_one_vehicle.to_string();
        if let Some(v) = &values {
            let (samples, line) = fuel_legend(v, snap.year, state.playing.get_untracked(), t);
            c.swatches = samples.into_iter().map(|(colour, label)| Swatch { colour, label, square: false }).collect();
            c.notes.extend(line);
        }
        c.notes.push(t.position_is_illustration.to_string());
        c.scale_bar = Some((snap.bar.px, bar_words(snap.bar.metres, t)));
        // the credits of what is drawn in the picture, as the data file gives them
        if let Some((roads, boroughs)) = state.credit.get_untracked() {
            let roads = t.d(&roads).into_owned();
            c.credits = match (snap.roads_shown & 1 != 0, snap.roads_shown & 2 != 0) {
                (true, true) => Some(format!("{roads} · {boroughs}")),
                (true, false) => Some(roads),
                (false, true) => Some(boroughs),
                (false, false) => None,
            };
        }
        // the satellite image's credit, when the image is in the picture: in the strip under the view,
        // with the legend's lines (on the page it is a line of the legend)
        if let (true, Some(credit)) = (snap.satellite, state.sat_credit.get_untracked()) {
            // with the image's day, as in the legend
            let day = state.sat_date.get_untracked().and_then(|iso| state.lang.get_untracked().image_day_line(&iso));
            c.notes.push(match day {
                Some(day) => format!("{credit} · {day}"),
                None => credit,
            });
        }
    }
    c
}

/// A picture of the view as drawn now. Called in a click: the canvas is
/// drawn afresh and copied before the click's task ends.
fn take_picture(state: AppState) -> Option<Picture> {
    let snap = match state.map.with_value(|map| map.snapshot()) {
        Ok(snap) => snap,
        Err(e) => {
            web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&format!("a picture of the view: {e}")));
            return None;
        }
    };
    let c = caption(state, &snap);
    let (svg, w, h, window) = picture_svg(&c, snap.w, snap.h);
    let filename = file_name(snap.density, c.year.parse().unwrap_or(snap.year));
    // for test drivers: the words of the picture
    if let Some(window) = web_sys::window() {
        let words = serde_json::json!({
            "title": c.title, "end_of": c.end_of, "year": c.year, "count": c.count, "count_label": c.count_label, "status": c.status,
            "legend_title": c.legend_title, "swatches": c.swatches.iter().map(|s| serde_json::json!([s.colour, s.label])).collect::<Vec<_>>(),
            "notes": c.notes, "signature": c.signature, "scale_bar": c.scale_bar.as_ref().map(|(px, words)| serde_json::json!([px, words])), "credits": c.credits,
            "north": [c.north.0, c.north.1], "density": snap.density, "file": filename, "satellite": snap.satellite,
        });
        let _ = js_sys::Reflect::set(&window, &wasm_bindgen::JsValue::from_str("gmvPictureWords"), &wasm_bindgen::JsValue::from_str(&words.to_string()));
    }
    Some(Picture { view: snap.canvas, svg, w, h, window, scale: pixel_scale(w, h, snap.dpr, LONG_SIDE_PX), filename })
}

#[component]
pub fn ViewTools() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    let can_copy = clipboard(state.params.with_value(|p| p.insecure));
    // after a click on « Copy image »: whether the copy was made, for a moment
    let copied = RwSignal::new(None::<bool>);
    // after a click on the copy button where a picture cannot be copied: the reason shows for a few seconds
    let why_not = RwSignal::new(false);
    let why_not_shown = StoredValue::new(0u32);
    let on_copy = move |_| {
        if can_copy != Clipboard::Available {
            let turn = why_not_shown.get_value() + 1;
            why_not_shown.set_value(turn);
            why_not.set(true);
            set_timeout(
                move || {
                    if why_not_shown.get_value() == turn {
                        why_not.set(false);
                    }
                },
                Duration::from_millis(4000),
            );
            return;
        }
        if let Some(picture) = take_picture(state) {
            copy_picture(picture, move |ok| {
                copied.set(Some(ok));
                set_timeout(move || copied.set(None), Duration::from_millis(1800));
            });
        }
    };
    let on_save = move |_| {
        if let Some(picture) = take_picture(state) {
            save_picture(picture, |_| {});
        }
    };
    let copy_words = move || match copied.get() {
        Some(true) => t().image_copied,
        Some(false) => t().image_not_copied,
        None => t().copy_image,
    };
    let copy_title = move || match can_copy {
        Clipboard::Available => t().copy_image,
        Clipboard::NotSecure => t().copy_needs_secure,
        Clipboard::Missing => t().copy_missing,
    };
    let density = move || state.tab.get() == Tab::Density;
    view! {
        <Show when=move || state.webgl.get()>
            <div id="gmv-tools" class="tools" role="group" aria-label=move || t().tools_label>
                // first in the group: with the rows wrapping upward it is the line under the buttons
                <Show when=move || why_not.get()>
                    <p class="tools-note" role="status"><span>{copy_title}</span></p>
                </Show>
                <Show when=density>
                    <button
                        class="tool first-view"
                        type="button"
                        disabled=move || state.first_view.get()
                        title=move || t().first_view
                        on:click=move |_| state.map.with_value(|map| map.first_view())
                    >
                        <svg viewBox="0 0 24 24" width="15" height="15" aria-hidden="true">
                            <path d="M5 12a7 7 0 1 0 2.2-5.1M5 4.5v4h4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
                        </svg>
                        <span>{move || t().first_view}</span>
                    </button>
                </Show>
                <Show when=move || !density()>
                    <button
                        id="gmv-sat"
                        class="tool sat-switch"
                        type="button"
                        role="switch"
                        aria-checked=move || if state.satellite.get() { "true" } else { "false" }
                        on:click=move |_| {
                            let on = state.satellite.get_untracked();
                            state.map.with_value(|map| map.set_satellite(!on));
                            // the reader's choice, kept for the next visit
                            crate::state::store_choice(crate::state::SAT_KEY, !on);
                        }
                    >
                        <span class="switch-track" aria-hidden="true">
                            <span class="switch-knob"></span>
                        </span>
                        <span>{move || t().satellite_switch}</span>
                    </button>
                    <button
                        id="gmv-names"
                        class="tool sat-switch"
                        type="button"
                        role="switch"
                        aria-checked=move || if state.names.get() { "true" } else { "false" }
                        on:click=move |_| {
                            let on = state.names.get_untracked();
                            state.map.with_value(|map| map.set_names(!on));
                            crate::state::store_choice(crate::state::NAMES_KEY, !on);
                        }
                    >
                        <span class="switch-track" aria-hidden="true">
                            <span class="switch-knob"></span>
                        </span>
                        <span>{move || t().names_switch}</span>
                    </button>
                </Show>
                <button
                    class="tool copy-image"
                    class:unavailable=can_copy != Clipboard::Available
                    type="button"
                    aria-disabled=if can_copy != Clipboard::Available { "true" } else { "false" }
                    title=copy_title
                    on:click=on_copy
                >
                    <svg viewBox="0 0 24 24" width="15" height="15" aria-hidden="true">
                        <path d="M9 8.5h10v11H9zM5 15.5V4.5h10" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
                    </svg>
                    <span aria-live="polite">{copy_words}</span>
                </button>
                <button class="tool save-image" type="button" title=move || t().save_image on:click=on_save>
                    <svg viewBox="0 0 24 24" width="15" height="15" aria-hidden="true">
                        <path d="M12 4V15M7 11l5 5 5-5M5 20h14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
                    </svg>
                    <span>{move || t().save_image}</span>
                </button>
            </div>
        </Show>
    }
}
