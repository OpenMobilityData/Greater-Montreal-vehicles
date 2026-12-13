//! The controls at the bottom: one year back, play or pause, one year
//! forward, and the slider of the years. The picture follows the slider at
//! every step of a drag.

use leptos::prelude::*;

use crate::state::{AppState, FIRST_YEAR, LAST_YEAR};

#[component]
pub fn Controls() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    let step = move |by: i32| state.map.with_value(|map| map.step_year(by));
    let on_slide = move |ev: leptos::ev::Event| {
        if let Ok(year) = event_target_value(&ev).parse::<i32>() {
            state.map.with_value(|map| map.set_year(year));
            // show the year at once; the map confirms it with its next frame
            state.year.set(year.clamp(FIRST_YEAR, LAST_YEAR));
        }
    };
    let play_label = move || if state.playing.get() { t().pause } else { t().play };
    view! {
        <footer id="gmv-controls" class="panel controls">
            <div class="buttons">
                <button class="btn" type="button" on:click=move |_| step(-1) title=move || t().previous_year aria-label=move || t().previous_year>
                    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
                        <path d="M7 5h2.2v14H7zM19 5v14l-9-7z" />
                    </svg>
                </button>
                <button
                    class="btn play"
                    type="button"
                    on:click=move |_| state.map.with_value(|map| map.toggle_play())
                    title=play_label
                    aria-label=play_label
                >
                    <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
                        <path d=move || if state.playing.get() { "M6 5h4.2v14H6zM13.8 5H18v14h-4.2z" } else { "M7 4.5v15l13-7.5z" } />
                    </svg>
                </button>
                <button class="btn" type="button" on:click=move |_| step(1) title=move || t().next_year aria-label=move || t().next_year>
                    <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
                        <path d="M14.8 5H17v14h-2.2zM5 5v14l9-7z" />
                    </svg>
                </button>
            </div>
            <div class="slider">
                <span class="slider-end">{FIRST_YEAR}</span>
                <input
                    type="range"
                    min=FIRST_YEAR
                    max=LAST_YEAR
                    step="1"
                    prop:value=move || state.year.get().to_string()
                    on:input=on_slide
                    aria-label=move || t().year_slider
                />
                <span class="slider-end">{LAST_YEAR}</span>
            </div>
        </footer>
    }
}
