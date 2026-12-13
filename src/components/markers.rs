//! The markers: historical events and openings of autoroutes, listed while
//! the time shown is inside their window, under the fixed note of
//! `markers.json` (« for orientation only »). Their texts and the note are
//! shown unchanged, in the language of the page (the file has both).
//!
//! Wide windows: a small panel at the top right of the map, under the north
//! arrow, lying over the map (nothing moves when markers come and go).
//! Narrow windows: one line of a fixed height under the header, with the most
//! recent marker; a tap opens the list of all those shown.
//!
//! Which markers are listed is decided by the map, from its own time (see
//! `MapCore::markers_at`); this component only reads the result.

use leptos::prelude::*;

use crate::state::AppState;

#[component]
pub fn MarkersPanel() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    // (the label of the years, the text), in the table's order
    let shown = Memo::new(move |_| {
        let Some(markers) = state.markers.get() else {
            return Vec::new();
        };
        let mask = state.markers_shown.get();
        let lang = state.lang.get();
        markers.markers.iter().enumerate().filter(|(i, _)| *i < 64 && (mask >> i) & 1 == 1).map(|(_, m)| (m.years.clone(), m.text(lang).to_string())).collect::<Vec<_>>()
    });
    let note = move || state.markers.get().map(|m| m.note.text(state.lang.get()).to_string()).unwrap_or_default();
    let latest = move || shown.get().last().cloned();
    let others = move || shown.get().len().saturating_sub(1);
    let has_others = move || others() != 0;
    let no_others = move || others() == 0;
    // the list closes when it has nothing more to show
    Effect::new(move |_| {
        if shown.get().len() < 2 {
            state.markers_open.set(false);
        }
    });
    view! {
        <aside
            id="gmv-markers"
            class="markers"
            class:empty=move || shown.get().is_empty()
            class:open=move || state.markers_open.get()
            aria-label=move || t().markers
        >
            <p class="markers-note">{note}</p>
            <button
                class="markers-line"
                type="button"
                disabled=no_others
                on:click=move |_| state.markers_open.update(|open| *open = !*open)
                aria-expanded=move || if state.markers_open.get() { "true" } else { "false" }
                title=move || t().all_markers
            >
                <span class="markers-latest">
                    {move || latest().map(|(years, text)| view! { <span class="marker-years">{years}</span>" "{text} })}
                </span>
                <Show when=has_others>
                    <span class="markers-more">"+"{others}</span>
                </Show>
            </button>
            <ul class="markers-list">
                <For each=move || shown.get() key=|(years, text)| format!("{years}{text}") let:item>
                    <li>
                        <span class="marker-years">{item.0.clone()}</span>
                        " "
                        {item.1.clone()}
                    </li>
                </For>
            </ul>
        </aside>
    }
}
