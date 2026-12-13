//! The tabs (Map, Density, Charts, Method) and the bar at the top of the
//! tabs that are pages (Charts, Method).
//!
//! A narrow window (a phone held upright) has the tabs along its bottom
//! edge, under the thumb; a wide one at the top of the left column. The tab
//! shown is kept in the address (`tab=`).
//!
//! The map is told when it is no longer shown: it then asks for no frame
//! and draws nothing (`MapHandle::set_view`). The Map and the Density tabs
//! share the canvas, the camera, the year, play and the switch of the model.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::state::{AppState, Tab};

/// Show a tab.
pub fn set_tab(state: AppState, tab: Tab) {
    if state.tab.get_untracked() != tab {
        state.tab.set(tab);
        // the Charts and Method tabs share one scrolling page: a tab opens at its top
        // (a link to a section of the method view then brings that section into view)
        request_animation_frame(|| {
            if let Some(page) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.query_selector(".page-body").ok().flatten()) {
                page.set_scroll_top(0);
            }
        });
    }
    state.markers_open.set(false);
    state.map.with_value(|map| {
        map.set_view(tab);
        map.write_address();
    });
    if tab.on_canvas() {
        // the legend of the tab shown is in the page a moment later: the panels are measured again then
        request_animation_frame(move || state.map.with_value(|map| map.refresh_layout()));
    }
}

/// Show the method view at one of its sections.
pub fn open_method(state: AppState, section: &'static str) {
    let n = state.method_section.get_untracked().map(|(_, n)| n).unwrap_or(0);
    state.method_section.set(Some((section, n + 1)));
    set_tab(state, Tab::Method);
}

#[component]
pub fn TabBar() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    // the row of tabs as one block of HTML; a click is read from the button's own word
    let html = move || {
        let shown = state.tab.get();
        // without WebGL 2 there is no density view
        let webgl = state.webgl.get();
        Tab::ALL
            .into_iter()
            .filter(|tab| webgl || *tab != Tab::Density)
            .map(|tab| format!("<button class=\"tab\" type=\"button\" role=\"tab\" data-tab=\"{}\" aria-selected=\"{}\">{}</button>", tab.code(), tab == shown, tab.label(t())))
            .collect::<String>()
    };
    let pick = move |ev: leptos::ev::MouseEvent| {
        let code = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|e| e.get_attribute("data-tab"));
        if let Some(tab) = code.as_deref().and_then(Tab::from_code) {
            set_tab(state, tab);
        }
    };
    view! { <nav id="gmv-tabs" class="tabs" role="tablist" aria-label=move || t().tabs_label inner_html=html on:click=pick></nav> }
}

/// The bar at the top of the Charts and Method tabs: the title of the app
/// and the language button. (On the Map tab the header holds them, with the
/// year and the number.)
#[component]
pub fn PageBar() -> impl IntoView {
    let state = expect_context::<AppState>();
    let html = move || {
        let lang = state.lang.get();
        let t = lang.t();
        format!("<h1>{}</h1><button class=\"lang\" type=\"button\" title=\"{name}\" aria-label=\"{name}\">{}</button>", t.title, lang.other().short_label(), name = t.switch_language)
    };
    let switch_language = move |ev: leptos::ev::MouseEvent| {
        if ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).is_some_and(|e| e.class_name() == "lang") {
            let lang = state.lang.get_untracked().other();
            state.lang.set(lang);
            state.map.with_value(|map| map.write_address());
        }
    };
    view! { <header class="pagebar" inner_html=html on:click=switch_language></header> }
}
