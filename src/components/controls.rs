//! The controls at the bottom: one year back, play or pause, one year
//! forward, the slider of the years with a small tick at the first year of
//! each marker, and the switch of the model after 2025. The picture follows
//! the slider at every step of a drag.
//!
//! With the model switched on the slider runs over the model's years, as
//! `values.json` gives them; while its file is loading there is only the end
//! of 2025 to show, and the slider and the buttons wait.

use leptos::prelude::*;

use crate::state::{AppState, ModelStatus, Tab, FIRST_YEAR, LAST_YEAR};

/// Half the width of the slider's thumb in the browsers' own style, in CSS
/// pixels: the thumb's centre runs from this far inside the track's ends.
const THUMB_HALF_PX: f64 = 8.0;

#[component]
pub fn Controls() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    let step = move |by: i32| state.map.with_value(|map| map.step_year(by));
    // the years of the slider: the record's, or the model's
    let range = Memo::new(move |_| {
        if state.model.get().switched_on() {
            state.values.get().and_then(|v| v.model_years()).unwrap_or((LAST_YEAR, LAST_YEAR))
        } else {
            (FIRST_YEAR, LAST_YEAR)
        }
    });
    // the years wait while the model's file loads; and on the Density tab while the model is switched
    // on (that view stays at the end of the record's last year: the model is shown on the Map only)
    let waiting = move || state.model.get() == ModelStatus::Loading || (state.tab.get() == Tab::Density && state.model.get().switched_on());
    let on_slide = move |ev: leptos::ev::Event| {
        if let Ok(year) = event_target_value(&ev).parse::<i32>() {
            state.map.with_value(|map| map.set_year(year));
            // show the year at once; the map confirms it with its next frame
            let (first, last) = range.get_untracked();
            state.year.set(year.clamp(first, last));
        }
    };
    let play_label = move || if state.playing.get() { t().pause } else { t().play };
    let toggle_model = move |_| {
        let on = state.model.get_untracked().switched_on();
        state.map.with_value(|map| map.set_model(!on));
    };
    // a tick at the first year of each marker (one for the years that have two)
    let ticks = move || {
        let Some(markers) = state.markers.get() else {
            return Vec::new();
        };
        let lang = state.lang.get();
        let mut ticks: Vec<(i32, String)> = Vec::new();
        for m in &markers.markers {
            let text = format!("{} · {}", m.years, m.text(lang));
            match ticks.last_mut() {
                Some((year, title)) if *year == m.first_year => {
                    title.push_str(" — ");
                    title.push_str(&text);
                }
                _ => ticks.push((m.first_year, text)),
            }
        }
        ticks
    };
    view! {
        <footer id="gmv-controls" class="panel controls">
            <div class="buttons">
                <button class="btn" type="button" on:click=move |_| step(-1) disabled=waiting title=move || t().previous_year aria-label=move || t().previous_year>
                    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
                        <path d="M7 5h2.2v14H7zM19 5v14l-9-7z" />
                    </svg>
                </button>
                <button
                    class="btn play"
                    type="button"
                    on:click=move |_| state.map.with_value(|map| map.toggle_play())
                    disabled=waiting
                    title=play_label
                    aria-label=play_label
                >
                    <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
                        <path d=move || if state.playing.get() { "M6 5h4.2v14H6zM13.8 5H18v14h-4.2z" } else { "M7 4.5v15l13-7.5z" } />
                    </svg>
                </button>
                <button class="btn" type="button" on:click=move |_| step(1) disabled=waiting title=move || t().next_year aria-label=move || t().next_year>
                    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
                        <path d="M14.8 5H17v14h-2.2zM5 5v14l9-7z" />
                    </svg>
                </button>
                <button
                    class="model-switch"
                    type="button"
                    role="switch"
                    aria-checked=move || if state.model.get().switched_on() { "true" } else { "false" }
                    on:click=toggle_model
                >
                    <span class="switch-track" aria-hidden="true">
                        <span class="switch-knob"></span>
                    </span>
                    <span class="switch-label">{move || t().model_switch}</span>
                </button>
            </div>
            <div class="slider">
                <span class="slider-end">{move || range.get().0}</span>
                <div class="slider-track">
                    <input
                        type="range"
                        min=move || range.get().0
                        max=move || range.get().1
                        step="1"
                        prop:value=move || {
                            // read the range too: the value is set again after the range changes
                            let (first, last) = range.get();
                            state.year.get().clamp(first, last).to_string()
                        }
                        on:input=on_slide
                        disabled=waiting
                        aria-label=move || t().year_slider
                    />
                    <Show when=move || !state.model.get().switched_on()>
                        <div class="ticks" aria-hidden="true">
                            <For each=ticks key=|(year, title)| (*year, title.clone()) let:tick>
                                <span
                                    class="tick"
                                    title=tick.1.clone()
                                    style:left=format!(
                                        "calc({THUMB_HALF_PX}px + (100% - {}px) * {:.5})",
                                        2.0 * THUMB_HALF_PX,
                                        (tick.0 - FIRST_YEAR) as f64 / (LAST_YEAR - FIRST_YEAR) as f64
                                    )
                                    on:click=move |_| {
                                        state.map.with_value(|map| map.set_year(tick.0));
                                        state.year.set(tick.0);
                                    }
                                ></span>
                            </For>
                        </div>
                    </Show>
                </div>
                <span class="slider-end">{move || range.get().1}</span>
            </div>
        </footer>
    }
}
