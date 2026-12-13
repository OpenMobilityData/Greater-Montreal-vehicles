//! The header: the title, the year, the number for the 82 together at that
//! year end and the year's status line. The number, what it counts, the name
//! of the territory and the status line all come from `values.json`.

use leptos::prelude::*;

use crate::i18n::group_digits;
use crate::state::AppState;

#[component]
pub fn Header() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    let count = move || {
        state.values.get().and_then(|v| v.total(state.year.get())).map(|n| group_digits(n, t().thousands)).unwrap_or_default()
    };
    let count_label = move || state.values.get().map(|v| format!("{} · {}", v.what_is_counted(), v.territories.all82)).unwrap_or_default();
    let status = move || state.values.get().and_then(|v| v.status_line(state.year.get()).map(str::to_string)).unwrap_or_default();
    let switch_language = move |_| {
        let lang = state.lang.get_untracked().other();
        state.lang.set(lang);
        state.map.with_value(|map| map.write_address());
    };
    view! {
        <header id="gmv-header" class="panel header">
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
                    <span class="year-number">{move || state.year.get()}</span>
                </p>
                <p class="count">{count}</p>
            </div>
            <p class="count-label">{count_label}</p>
            <p class="status">{status}</p>
        </header>
    }
}
