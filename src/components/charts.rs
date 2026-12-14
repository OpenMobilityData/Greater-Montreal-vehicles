//! The Charts tab: four charts drawn from `values.json` (`crate::charts`
//! builds and draws them; this file puts them on the page).
//!
//! Each chart is a card: its title, what it shows, its choices, the drawing
//! with a read-out for the year pointed at, a legend, the file's notes, a
//! source line with a link to the method view, and a button that saves the
//! chart as a PNG with its title, the names of the territories or classes, a
//! source line and the signature.
//!
//! Territories are always named and never added (the 82 together is the
//! file's own named sum); the model after 2025 has a chart of its own, never
//! joined to the record.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::charts::{self, Chart, Export, Layout, LegendItem, LineKind, INK, PARTS};
use crate::components::export::save_png;
use crate::components::tabs::open_method;
use crate::i18n::{group_digits, SIGNATURE, T};
use crate::state::{AppState, Selection};

/// The version stamp of the build (`build.rs`).
pub const BUILD_STAMP: &str = env!("GMV_BUILD_STAMP");

/// The signature of an exported chart.
fn signature(t: &T) -> String {
    format!("{SIGNATURE} · {} {BUILD_STAMP}", t.version)
}

/// A source line before its link: a line whose words introduce the link
/// (« …; see ») takes the link's word after a space, any other line after a
/// middle dot. Which is which is said by the chart, not read from the words.
fn joiner(inline: bool) -> &'static str {
    if inline {
        " "
    } else {
        " · "
    }
}

/// The source line of an exported picture: the line without its link to the
/// method view (a picture has no tabs). A line that introduces the link
/// loses its last clause, from the last semicolon (« …; see »), in any
/// language.
fn source_for_export(lead: &str, inline: bool) -> String {
    match lead.rsplit_once(';') {
        Some((before, _)) if inline => before.trim_end_matches([' ', '\u{a0}', crate::i18n::NNBSP]).to_string(),
        _ => lead.to_string(),
    }
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The number an element of a list carries (`data-index`), for a click on it.
fn clicked_index(ev: &leptos::ev::MouseEvent) -> Option<usize> {
    ev.target()?.dyn_into::<web_sys::Element>().ok()?.get_attribute("data-index")?.parse().ok()
}

/// A choice among a few options, as a row of buttons. (Written as one block
/// of HTML, as the panels are: fewer nodes for the framework to handle.)
#[component]
fn Choice(#[prop(into)] label: Signal<String>, #[prop(into)] options: Signal<Vec<String>>, value: RwSignal<usize>) -> impl IntoView {
    let html = move || {
        let chosen = value.get();
        options
            .get()
            .iter()
            .enumerate()
            .map(|(i, text)| format!("<button type=\"button\" class=\"choice-option\" data-index=\"{i}\" aria-pressed=\"{}\">{}</button>", i == chosen, esc(text)))
            .collect::<String>()
    };
    let pick = move |ev: leptos::ev::MouseEvent| {
        if let Some(i) = clicked_index(&ev) {
            value.set(i);
        }
    };
    view! { <div class="choice" role="group" aria-label=move || label.get() inner_html=html on:click=pick></div> }
}

/// One chart on the page.
#[component]
fn ChartCard(
    id: &'static str,
    #[prop(into)] title: Signal<String>,
    /// Under the title: what is shown, the territory, a fixed line.
    #[prop(into)]
    lead: Signal<Vec<String>>,
    #[prop(into)] chart: Signal<Option<Chart>>,
    #[prop(into)] legend: Signal<Vec<LegendItem>>,
    /// The styles of the lines, one to a row, under the legend.
    #[prop(into)]
    styles: Signal<Vec<LegendItem>>,
    #[prop(into)] notes: Signal<Vec<String>>,
    /// The source line, before the link to the method view.
    #[prop(into)]
    source: Signal<String>,
    /// The section of the method view the link opens.
    section: &'static str,
    /// The source line's words introduce the link (« …; see »).
    inline: bool,
    children: Children,
) -> AnyView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    let layout = move || if state.narrow.get() { Layout::NARROW } else { Layout::WIDE };
    let hover_year = RwSignal::new(None::<i32>);
    // (a plain derived value, not a memo: it is cheap, and each kind of memo costs code)
    let hover = Signal::derive(move || {
        let year = hover_year.get()?;
        let l = layout();
        chart.with(|c| c.as_ref()?.hover(&l, year))
    });
    // the drawing, with its <svg> (the whole plot is one block of HTML:
    // fewer nodes and attributes for the framework to handle)
    let plot_html = move || {
        let l = layout();
        let body = chart.with(|c| c.as_ref().map(|c| c.svg_body(&l, t())).unwrap_or_default());
        format!("<svg class=\"chart-svg\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"{}\">{body}</svg>", l.w, l.h, esc(&title.get()))
    };
    let point = move |ev: web_sys::PointerEvent| {
        let Some(el) = ev.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
            return;
        };
        let rect = el.get_bounding_client_rect();
        let l = layout();
        let x = (ev.client_x() as f64 - rect.left()) / rect.width().max(1.0) * l.w;
        let year = chart.with(|c| c.as_ref().map(|c| c.year_at(&l, x)));
        if hover_year.get_untracked() != year {
            hover_year.set(year);
        }
    };
    let leave = move |ev: web_sys::PointerEvent| {
        // a finger leaves when it is lifted: the read-out stays
        if ev.pointer_type() != "touch" {
            hover_year.set(None);
        }
    };
    // the read-out: the line of the year and the rings over the drawing, and
    // the values, beside the year's line in a wide window, under the plot in
    // a narrow one
    let hover_html = move || {
        use std::fmt::Write;
        let l = layout();
        let Some(h) = hover.get() else {
            return format!("<div class=\"chart-tip\" role=\"status\"><p class=\"tip-hint\">{}</p></div>", esc(t().chart_hint));
        };
        let over = chart.with(|c| c.as_ref().map(|c| c.svg_hover(&l, &h)).unwrap_or_default());
        let pct = h.x / l.w * 100.0;
        let side = if pct > 55.0 { format!("right: calc({:.2}% + 12px);", 100.0 - pct) } else { format!("left: calc({pct:.2}% + 12px);") };
        let mut s = format!(
            "<svg class=\"chart-over\" viewBox=\"0 0 {} {}\" aria-hidden=\"true\">{over}</svg><div class=\"chart-tip shown\" style=\"{side}\" role=\"status\"><p class=\"tip-year\">{}</p>",
            l.w, l.h, h.year
        );
        for row in &h.rows {
            let _ = write!(
                s,
                "<p class=\"tip-row\"><span class=\"swatch\" style=\"background-color:{}\"></span><span class=\"tip-label\">{}</span><span class=\"tip-value\">{}</span>{}</p>",
                esc(&row.colour),
                esc(&row.label),
                esc(&row.value),
                if row.detail.is_empty() { String::new() } else { format!("<span class=\"tip-detail\">{}</span>", esc(&row.detail)) }
            );
        }
        for note in &h.notes {
            let _ = write!(s, "<p class=\"tip-note\">{}</p>", esc(note));
        }
        s.push_str("</div>");
        s
    };
    // the sample of a line on a light plate with a thin dark outline: it reads on a light or on a dark ground
    let sample = |item: &LegendItem| {
        format!(
            "<svg viewBox=\"0 0 34 12\" width=\"34\" height=\"12\" aria-hidden=\"true\"><rect x=\"0.5\" y=\"1.5\" width=\"33\" height=\"9\" rx=\"4.5\" fill=\"#ffffff\" stroke=\"#555555\" stroke-width=\"1\"/>{}</svg>",
            item.sample(5.0, 6.0, 24.0)
        )
    };
    // what is under the title, and what is under the drawing, each as one block of HTML
    let top_html = move || format!("<h2>{}</h2>{}", esc(&title.get()), lead.get().iter().map(|line| format!("<p class=\"chart-lead\">{}</p>", esc(line))).collect::<String>());
    // the source line, with its link to the method view
    let source_html = move || {
        let text = source.get();
        format!("{}{}<button class=\"link\" type=\"button\">{}</button>", esc(&text), joiner(inline), esc(t().tab_method))
    };
    let follow = move |ev: leptos::ev::MouseEvent| {
        if ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).is_some_and(|e| e.class_name() == "link") {
            open_method(state, section);
        }
    };
    let below_html = move || {
        use std::fmt::Write;
        let mut s = String::from("<ul class=\"chart-legend\">");
        for item in legend.get() {
            let _ = write!(s, "<li><span class=\"legend-sample\">{}</span>{}</li>", sample(&item), esc(&item.label));
        }
        s.push_str("</ul><ul class=\"chart-styles\">");
        for item in styles.get() {
            let _ = write!(s, "<li><span class=\"legend-sample\">{}</span><span>{}</span></li>", sample(&item), esc(&item.label));
        }
        s.push_str("</ul>");
        for line in notes.get() {
            let _ = write!(s, "<p class=\"chart-note\">{}</p>", esc(&line));
        }
        s
    };
    let save = move |_| {
        let t = t();
        let Some(c) = chart.get_untracked() else {
            return;
        };
        let lead_text = source.get_untracked();
        let e = Export {
            title: title.get_untracked(),
            lead: lead.get_untracked(),
            legend: legend.get_untracked(),
            styles: styles.get_untracked(),
            notes: notes.get_untracked(),
            source: source_for_export(&lead_text, inline),
            signature: signature(t),
        };
        // for test drivers: the words of the exported picture
        if let Some(window) = web_sys::window() {
            let labels = |items: &[LegendItem]| items.iter().map(|i| i.label.clone()).collect::<Vec<_>>();
            let words = serde_json::json!({ "title": e.title, "lead": e.lead, "legend": labels(&e.legend), "styles": labels(&e.styles), "notes": e.notes, "source": e.source, "signature": e.signature });
            let _ = js_sys::Reflect::set(&window, &wasm_bindgen::JsValue::from_str("gmvExportWords"), &wasm_bindgen::JsValue::from_str(&words.to_string()));
        }
        let (doc, w, h) = charts::export_svg(&c, &e, t);
        save_png(doc, w, h, format!("greater-montreal-vehicles_{id}.png"));
    };
    view! {
        <section class="chart-card" id=format!("chart-{id}")>
            <button class="chart-save" type="button" on:click=save>
                <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
                    <path d="M12 4V15M7 11l5 5 5-5M5 20h14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
                <span>{move || t().export_png}</span>
            </button>
            <div class="chart-top" inner_html=top_html></div>
            <div class="chart-choices">{children()}</div>
            <div class="chart-area">
                <div class="chart-plot" on:pointermove=point on:pointerdown=point on:pointerleave=leave inner_html=plot_html></div>
                <div class="chart-hover" inner_html=hover_html></div>
            </div>
            <div class="chart-below" inner_html=below_html></div>
            <p class="chart-source" inner_html=source_html on:click=follow></p>
        </section>
    }
    .into_any()
}

fn series_legend(chart: &Option<Chart>) -> Vec<LegendItem> {
    chart.as_ref().map(LegendItem::of_chart).unwrap_or_default()
}

/// The Charts tab.
#[component]
pub fn ChartsView() -> AnyView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    let scales = Signal::derive(move || vec![t().scale_linear.to_string(), t().scale_log.to_string()]);
    let scale_label = Signal::derive(move || t().scale.to_string());

    // ------------------------------------------------ (a) the long record
    let log_a = RwSignal::new(0usize);
    let ticks_a = RwSignal::new(false);
    let selected = Signal::derive(move || match state.selection.get() {
        Some(Selection::Municipality(code)) => Some(code),
        _ => None,
    });
    let chart_a = Memo::new(move |_| {
        let v = state.values.get()?;
        let markers = if ticks_a.get() { state.markers.get() } else { None };
        Some(charts::long_record(&v, selected.get().as_deref(), log_a.get() == 1, markers.as_deref(), state.lang.get()))
    });
    let title_a = Signal::derive(move || match state.values.get() {
        Some(v) => format!("{}, {}–{}", t().chart_a_title, v.first_year(), v.last_year()),
        None => t().chart_a_title.to_string(),
    });
    let lead_a = Signal::derive(move || state.values.get().map(|v| vec![format!("{} {}", t().d(&v.by_year.what_short), t().at_year_end)]).unwrap_or_default());
    let legend_a = Signal::derive(move || {
        let mut items = chart_a.with(series_legend);
        // the fifth line: the municipality, with the years of its counts
        if let (Some(v), Some(item)) = (state.values.get(), items.get_mut(PARTS.len())) {
            if let Some((first, last)) = v.municipal_years() {
                item.label = format!("{} · {first}–{last}", item.label);
            }
        }
        items
    });
    let styles_a = Signal::derive(move || {
        let Some(v) = state.values.get() else {
            return Vec::new();
        };
        charts::styles_in_the_file(&v)
            .into_iter()
            .filter(|(_, words)| !words.is_empty())
            .map(|(kind, words)| {
                // the file's statuses in the language of the page, each between guillemets
                let t = t();
                let mut label = words.iter().map(|w| format!("«\u{a0}{}\u{a0}»", t.d(w))).collect::<Vec<_>>().join(" · ");
                if kind == LineKind::Dotted {
                    label.push_str(t.colon);
                    label.push(' ');
                    label.push_str(t.model_not_forecast);
                }
                LegendItem::line(INK.to_string(), kind, t.set(label))
            })
            .collect()
    });
    let notes_a = Signal::derive(move || {
        let mut notes = vec![t().segment_rule.to_string()];
        if log_a.get() == 1 {
            notes.push(t().log_zero_note.to_string());
        }
        if ticks_a.get() {
            if let Some(m) = state.markers.get() {
                notes.push(format!("| {}{} {}", t().markers, t().colon, m.note.text(state.lang.get())));
            }
        }
        notes
    });
    let markers_label = move || match state.markers.get() {
        Some(m) => format!("{} ({})", t().markers, m.note.text(state.lang.get())),
        None => t().markers.to_string(),
    };

    // ------------------------------------------------ (b) the fuel classes
    let part_b = RwSignal::new(0usize);
    let parts_b = Signal::derive(move || state.values.get().map(|v| PARTS.iter().filter_map(|p| v.part_series(p).map(|s| t().d(&s.territory).into_owned())).collect::<Vec<String>>()).unwrap_or_default());
    let chart_b = Memo::new(move |_| {
        let v = state.values.get()?;
        Some(charts::fuel_shares(&v, PARTS[part_b.get().min(PARTS.len() - 1)], t()))
    });
    let title_b = Signal::derive(move || match state.values.get() {
        Some(v) => format!("{}, {}–{}", t().chart_b_title, v.first_fuel_year(), v.last_fuel_year()),
        None => t().chart_b_title.to_string(),
    });
    let lead_b = Signal::derive(move || {
        let territory = parts_b.get().get(part_b.get()).cloned().unwrap_or_default();
        vec![format!("{} · {territory}", t().share_of_all)]
    });
    let notes_b = Signal::derive(move || {
        let mut notes: Vec<String> = chart_b.with(|c| c.as_ref().map(|c| c.bands.iter().map(|b| format!("{}{} {}", b.label, t().colon, b.text)).collect()).unwrap_or_default());
        notes.push(t().fuel_counts_note.to_string());
        notes
    });

    // ------------------------------------------------ (c) per 1,000 residents
    let table_c = RwSignal::new(0usize);
    let tables_c = Signal::derive(move || state.values.get().map(|v| v.per_1000_residents.series.iter().map(|s| format!("{} · {}", t().d(&s.territory), t().d(&s.residents))).collect::<Vec<_>>()).unwrap_or_default());
    let chart_c = Memo::new(move |_| {
        let v = state.values.get()?;
        charts::rates(&v, table_c.get(), t())
    });
    let lead_c = Signal::derive(move || tables_c.get().get(table_c.get()).cloned().into_iter().collect::<Vec<_>>());
    let notes_c = Signal::derive(move || state.values.get().map(|v| vec![t().d(&v.per_1000_residents.what).into_owned(), t().d(&v.per_1000_residents.note).into_owned()]).unwrap_or_default());
    let source_c = Signal::derive(move || {
        let path = state.values.get().and_then(|v| v.per_1000_residents.series.get(table_c.get()).map(|s| s.source.split(':').next().unwrap_or("").to_string())).unwrap_or_default();
        format!("{} {}, {path}", t().src_table_lead, crate::components::method::REPOSITORY)
    });
    let options_c = move || {
        let chosen = table_c.get();
        tables_c.get().iter().enumerate().map(|(i, text)| format!("<option value=\"{i}\"{}>{}</option>", if i == chosen { " selected" } else { "" }, esc(text))).collect::<String>()
    };
    let pick_table = move |ev: leptos::ev::Event| {
        if let Ok(i) = event_target_value(&ev).parse::<usize>() {
            table_c.set(i);
        }
    };

    // ------------------------------------------------ (d) the model after 2025
    let log_d = RwSignal::new(0usize);
    let chart_d = Memo::new(move |_| {
        let v = state.values.get()?;
        Some(charts::model(&v, log_d.get() == 1, t()))
    });
    let lead_d = Signal::derive(move || {
        state
            .values
            .get()
            .map(|v| {
                let m = &v.model_after_2025;
                // the model's fixed line, then the scenario's, wherever the scenario's numbers are shown
                let mut lead = vec![t().d(&m.fixed_line).into_owned()];
                lead.extend(m.additions_scenario.as_ref().map(|s| t().d(&s.fixed_line).into_owned()));
                lead.push(format!("{} · {} · {}", t().model_count_label, t().d(&m.territory), t().at_year_end));
                lead
            })
            .unwrap_or_default()
    });
    let notes_d = Signal::derive(move || {
        let Some(v) = state.values.get() else {
            return Vec::new();
        };
        let d = &v.model_after_2025.dots_in_the_picture;
        let mut notes = Vec::new();
        if let (Some(year), Some(n)) = (d.years.first(), d.leaving_age40_at_start.first()) {
            notes.push(format!("{} {year}, {}, {}", t().left_out_a, group_digits(*n, t().thousands), t().left_out_b));
        }
        if let Some(s) = &v.model_after_2025.additions_scenario {
            // the numbers added each year, read in the file; then that the two traces are not added
            notes.push(charts::scenario_rates_line(s, t()));
            notes.push(t().d(&s.traces_note).into_owned());
        }
        if log_d.get() == 1 {
            notes.push(t().log_zero_note.to_string());
        }
        notes
    });
    let none = Signal::derive(Vec::<LegendItem>::new);

    view! {
        <div class="charts">
            <ChartCard
                id="long-record"
                title=title_a
                lead=lead_a
                chart=chart_a
                legend=legend_a
                styles=styles_a
                notes=notes_a
                source=Signal::derive(move || t().src_counts.to_string())
                section="status"
                inline=true
            >
                <Choice label=scale_label options=scales value=log_a />
                <label class="check">
                    <input type="checkbox" prop:checked=move || ticks_a.get() on:change=move |ev| ticks_a.set(event_target_checked(&ev)) />
                    {markers_label}
                </label>
            </ChartCard>
            <ChartCard
                id="fuel-classes"
                title=title_b
                lead=lead_b
                chart=chart_b
                legend=Signal::derive(move || chart_b.with(series_legend))
                styles=none
                notes=notes_b
                source=Signal::derive(move || t().src_fuel_lead.to_string())
                section="fuel"
                inline=true
            >
                <Choice label=Signal::derive(move || t().part_label.to_string()) options=parts_b value=part_b />
            </ChartCard>
            <ChartCard
                id="per-1000-residents"
                title=Signal::derive(move || t().chart_c_title.to_string())
                lead=lead_c
                chart=chart_c
                legend=Signal::derive(move || chart_c.with(series_legend))
                styles=none
                notes=notes_c
                source=source_c
                section="sources"
                inline=false
            >
                <select class="chart-select" aria-label=move || t().table_label on:change=pick_table inner_html=options_c></select>
            </ChartCard>
            <ChartCard
                id="model-after-2025"
                title=Signal::derive(move || t().chart_d_title.to_string())
                lead=lead_d
                chart=chart_d
                legend=Signal::derive(move || chart_d.with(series_legend))
                styles=none
                notes=notes_d
                source=Signal::derive(move || t().src_model_lead.to_string())
                section="model"
                inline=true
            >
                <Choice label=scale_label options=scales value=log_d />
            </ChartCard>
        </div>
    }
    .into_any()
}
