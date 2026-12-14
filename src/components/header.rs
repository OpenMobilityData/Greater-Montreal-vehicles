//! The header: the title, the year, the number for the 82 together at that
//! year end and the year's status line. The number, what it counts, the name
//! of the territory and the status line all come from `values.json`.
//!
//! With the model after 2025 switched on: the number of dots in the model's
//! picture at that year end, and the model's fixed line in place of the
//! status line, exactly as `values.json` gives them.
//!
//! On the Density tab the model is not shown: with it switched on the
//! density view stays at the end of the record's last year, and the header
//! shows that year end with its number and its status line.

use leptos::prelude::*;

use crate::data::types::Values;
use crate::i18n::{group_digits, T};
use crate::state::{AppState, ModelStatus, Tab, LAST_YEAR};

/// The header's texts for a picture of the view (`components/picture.rs`),
/// by the same rules as the header on the page: the year shown, the number,
/// what it counts, and the status line (in the years of the model on the
/// map: the model's number and its fixed line; on the density view the end
/// of the record's last year).
pub struct HeaderTexts {
    pub year: i32,
    pub count: String,
    pub count_label: String,
    pub status: String,
}

pub fn header_texts(v: &Values, year: i32, model: ModelStatus, density: bool, t: &T) -> HeaderTexts {
    let frozen = density && model.switched_on();
    let in_model = model.switched_on() && !frozen;
    let year = if frozen { LAST_YEAR } else { year };
    let number = |n: Option<i64>| n.map(|n| group_digits(n, t.thousands)).unwrap_or_default();
    let count = if frozen {
        number(v.total(LAST_YEAR))
    } else {
        match model {
            ModelStatus::On => number(v.model_remaining(year)),
            ModelStatus::Loading => "…".to_string(),
            ModelStatus::Off | ModelStatus::Failed => number(v.total(year)),
        }
    };
    let count_label = if in_model { format!("{} · {}", t.model_count_label, t.d(&v.model_after_2025.territory)) } else { format!("{} · {}", t.d(&v.by_year.what_short), t.d(&v.territories.all82)) };
    let status = if in_model { t.d(&v.model_after_2025.fixed_line).into_owned() } else { v.status_line(year).map(|line| t.d(line).into_owned()).unwrap_or_default() };
    HeaderTexts { year, count, count_label, status }
}

#[component]
pub fn Header() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    // the density view in the years of the model: the end of the record's last year
    let frozen = move || state.tab.get() == Tab::Density && state.model.get().switched_on();
    let in_model = move || state.model.get().switched_on() && !frozen();
    let year = move || if frozen() { LAST_YEAR } else { state.year.get() };
    let count = move || {
        let Some(v) = state.values.get() else {
            return String::new();
        };
        if frozen() {
            return v.total(LAST_YEAR).map(|n| group_digits(n, t().thousands)).unwrap_or_default();
        }
        let n = match state.model.get() {
            ModelStatus::On => v.model_remaining(state.year.get()),
            // the model's picture is not on screen yet: no number of it
            ModelStatus::Loading => return "…".to_string(),
            ModelStatus::Off | ModelStatus::Failed => v.total(state.year.get()),
        };
        n.map(|n| group_digits(n, t().thousands)).unwrap_or_default()
    };
    let count_label = move || {
        state
            .values
            .get()
            .map(|v| {
                let t = t();
                if in_model() {
                    format!("{} · {}", t.model_count_label, t.d(&v.model_after_2025.territory))
                } else {
                    format!("{} · {}", t.d(&v.by_year.what_short), t.d(&v.territories.all82))
                }
            })
            .unwrap_or_default()
    };
    let status = move || {
        state
            .values
            .get()
            .and_then(|v| {
                let t = t();
                if in_model() {
                    Some(t.d(&v.model_after_2025.fixed_line).into_owned())
                } else {
                    v.status_line(year()).map(|line| t.d(line).into_owned())
                }
            })
            .unwrap_or_default()
    };
    let switch_language = move |_| {
        let lang = state.lang.get_untracked().other();
        state.lang.set(lang);
        state.map.with_value(|map| map.write_address());
    };
    view! {
        <header id="gmv-header" class="panel header" class:in-model=in_model>
            <div class="title-row">
                <h1>{move || t().title}</h1>
                <button class="lang" type="button" on:click=switch_language title=move || t().switch_language aria-label=move || t().switch_language>
                    {move || state.lang.get().other().short_label()}
                </button>
            </div>
            <div class="year-row">
                <p class="year">
                    <span class="end-of">{move || t().end_of}</span>
                    " "
                    <span class="year-number">{year}</span>
                </p>
                <p class="count">{count}</p>
            </div>
            <p class="count-label">{count_label}</p>
            <p class="status">{status}</p>
        </header>
    }
}
