//! The panel of a selection: what a tap on the map pointed at.
//!
//! An autoroute piece: its section names, the year it opened, the source of
//! the year, its status and, where it has one, its note on realignment, all
//! from `highways.json`.
//!
//! A municipality: its name and its part, and for the year shown
//! - its own count where the public table has one (`values.json`,
//!   `by_municipality`), with the table's own words and source;
//! - otherwise the value of its part (the island of Montréal, Laval or the
//!   ring), with that year's status and source, and a line that says why;
//! - from the first year of the fuel classes, the classes of the same unit
//!   and year, with the line of the year's status.
//! With the model after 2025 switched on: the name and the part only, with
//! the model's fixed line (the file has no model values by municipality).
//!
//! Every number here is a value of a municipality or of a named territory
//! from the data files; none is a count of dots near the tap. The panel
//! follows the slider.

use leptos::prelude::*;

use crate::data::types::Values;
use crate::i18n::{group_decimal, group_digits, T};
use crate::state::{AppState, Selection};

/// A value with what it is and where it comes from.
#[derive(Clone, PartialEq, Default)]
struct Block {
    /// « the ring · end of 1958 », or « end of 2016 » for the municipality itself.
    heading: String,
    value: String,
    /// What the value counts, in the data file's words.
    what: String,
    /// (label, text): the status, the source.
    notes: Vec<(&'static str, String)>,
}

/// The fuel classes of a unit and year.
#[derive(Clone, PartialEq, Default)]
struct FuelBlock {
    /// What the numbers are, in the data file's words.
    what: String,
    /// (colour, the class's name in the legend, the value).
    rows: Vec<(String, String, String)>,
    /// The line of the year's status.
    status: String,
    source: String,
}

#[derive(Clone, PartialEq, Default)]
struct PanelData {
    kind: &'static str,
    title: String,
    subtitle: String,
    /// Paragraphs before the values (section names; why a part's value is shown).
    lead: Vec<String>,
    /// (label, text) rows.
    rows: Vec<(&'static str, String)>,
    blocks: Vec<Block>,
    fuel: Option<FuelBlock>,
    /// A closing paragraph (a piece's note on realignment; the model's fixed line).
    closing: Option<String>,
}

fn fuel_block(v: &Values, unit: Result<&str, &str>, year: i32, t: &T) -> Option<FuelBlock> {
    let counts = v.fuel_counts(unit, year)?;
    Some(FuelBlock {
        what: v.fuel.what.clone(),
        rows: counts.into_iter().map(|(legend, colour, n)| (colour.to_string(), legend.to_string(), group_decimal(n, t.thousands, t.decimal))).collect(),
        status: v.fuel_line(year).unwrap_or_default().to_string(),
        source: match unit {
            Ok(_) => v.fuel.by_municipality_source.clone(),
            Err(_) => v.fuel.by_part_source.clone(),
        },
    })
}

fn municipality_panel(v: &Values, code: &str, year: i32, in_model: bool, t: &T) -> Option<PanelData> {
    let m = v.municipality(code)?;
    let territory = v.part_series(&m.part)?.territory.clone();
    let mut d = PanelData { kind: t.municipality, title: m.name.clone(), subtitle: territory.clone(), ..Default::default() };
    if in_model {
        // the file gives no model values by municipality: nothing more is said
        d.closing = Some(v.model_after_2025.fixed_line.clone());
        return Some(d);
    }
    match v.municipal_count(code, year) {
        Some(n) => {
            d.blocks.push(Block {
                heading: format!("{} {year}", t.end_of),
                value: group_digits(n, t.thousands),
                what: v.by_municipality.what.clone(),
                notes: vec![(t.source, v.by_municipality.source.clone())],
            });
            d.fuel = fuel_block(v, Ok(code), year, t);
        }
        None => {
            if v.is_municipal_year(year) {
                d.lead.push(t.no_count_this_year.to_string());
            } else if let Some((first, last)) = v.municipal_years() {
                d.lead.push(format!("{} {first}–{last}", t.counts_by_municipality_only_for));
            }
            if let Some((n, status)) = v.part_value(&m.part, year) {
                d.blocks.push(Block {
                    heading: format!("{territory} · {} {year}", t.end_of),
                    value: group_digits(n, t.thousands),
                    what: v.by_year.what_short.clone(),
                    notes: vec![(t.status, status.to_string()), (t.source, v.part_series(&m.part)?.source.clone())],
                });
            }
            d.fuel = fuel_block(v, Err(&m.part), year, t);
        }
    }
    Some(d)
}

/// A text of a data file as HTML text.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// `#rrggbb`, or nothing: a colour of the data file is put in a style.
fn safe_colour(colour: &str) -> &str {
    if colour.len() == 7 && colour.starts_with('#') && colour[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        colour
    } else {
        ""
    }
}

/// The body of the panel as HTML. Every text is escaped: the panel is
/// written in one go at each change (a year step with a panel open replaces
/// one block of text, not forty nodes one by one).
fn body_html(d: &PanelData, source_label: &str) -> String {
    use std::fmt::Write;
    let mut h = String::with_capacity(1024);
    if !d.title.is_empty() {
        let _ = write!(h, "<h2 class=\"info-title\">{}</h2>", esc(&d.title));
    }
    if !d.subtitle.is_empty() {
        let _ = write!(h, "<p class=\"info-part\">{}</p>", esc(&d.subtitle));
    }
    for line in &d.lead {
        let _ = write!(h, "<p class=\"info-lead\">{}</p>", esc(line));
    }
    if !d.rows.is_empty() {
        h.push_str("<dl class=\"info-rows\">");
        for (label, text) in &d.rows {
            let _ = write!(h, "<dt>{}</dt><dd>{}</dd>", esc(label), esc(text));
        }
        h.push_str("</dl>");
    }
    for b in &d.blocks {
        let _ = write!(
            h,
            "<section class=\"info-block\"><p class=\"info-heading\">{}</p><p class=\"info-value\">{}</p><p class=\"info-what\">{}</p>",
            esc(&b.heading),
            esc(&b.value),
            esc(&b.what)
        );
        for (label, text) in &b.notes {
            let _ = write!(h, "<p class=\"info-note\"><span class=\"info-label\">{}:</span> {}</p>", esc(label), esc(text));
        }
        h.push_str("</section>");
    }
    if let Some(f) = &d.fuel {
        let _ = write!(h, "<section class=\"info-block\"><p class=\"info-what\">{}</p><ul class=\"info-fuel\">", esc(&f.what));
        for (colour, legend, value) in &f.rows {
            let _ = write!(
                h,
                "<li><span class=\"swatch\" style=\"background-color:{}\"></span><span class=\"info-fuel-name\">{}</span><span class=\"info-fuel-value\">{}</span></li>",
                safe_colour(colour),
                esc(legend),
                esc(value)
            );
        }
        let _ = write!(
            h,
            "</ul><p class=\"info-note\">{}</p><p class=\"info-note\"><span class=\"info-label\">{}:</span> {}</p></section>",
            esc(&f.status),
            esc(source_label),
            esc(&f.source)
        );
    }
    if let Some(text) = &d.closing {
        let _ = write!(h, "<p class=\"info-closing\">{}</p>", esc(text));
    }
    h
}

#[component]
pub fn SelectionPanel() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    let data = Memo::new(move |_| {
        let t = state.lang.get().t();
        match state.selection.get()? {
            Selection::Municipality(code) => {
                let v = state.values.get()?;
                municipality_panel(&v, &code, state.year.get(), state.model.get().switched_on(), t)
            }
            Selection::Highway(id) => {
                let highways = state.highways.get()?;
                let p = highways.pieces.iter().find(|p| p.piece_id == id)?;
                let mut rows = Vec::new();
                if !p.autoroutes.is_empty() {
                    rows.push((t.route_numbers, p.autoroutes.join(", ")));
                }
                rows.push((t.year_opened, p.year.to_string()));
                rows.push((t.source_of_year, p.year_source.clone()));
                rows.push((t.status, p.status.clone()));
                Some(PanelData { kind: t.autoroute_piece, lead: p.sections.clone(), rows, closing: p.flag.clone(), ..Default::default() })
            }
        }
    });
    let close = move |_| state.map.with_value(|map| map.select(None));
    let shown = move || data.with(|d| d.is_some());
    let kind = move || data.with(|d| d.as_ref().map(|d| d.kind).unwrap_or_default());
    let body = move || data.with(|d| d.as_ref().map(|d| body_html(d, t().source)).unwrap_or_default());
    view! {
        <Show when=shown>
            <aside id="gmv-panel" class="panel info" aria-label=move || t().selection>
                <div class="info-head">
                    <p class="info-kind">{kind}</p>
                    <button class="info-close" type="button" on:click=close title=move || t().close aria-label=move || t().close>
                        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
                            <path d="M6 6l12 12M18 6L6 18" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" />
                        </svg>
                    </button>
                </div>
                <div class="info-body" inner_html=body></div>
            </aside>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_escaped() {
        assert_eq!(esc("L'Île-Dorval <b> & \"x\""), "L&#39;Île-Dorval &lt;b&gt; &amp; &quot;x&quot;");
        assert_eq!(safe_colour("#1b3a6b"), "#1b3a6b");
        assert_eq!(safe_colour("red;background:url(x)"), "");
        let d = PanelData { kind: "K", title: "<script>".into(), lead: vec!["a & b".into()], ..Default::default() };
        let html = body_html(&d, "Source");
        assert!(html.contains("&lt;script&gt;") && !html.contains("<script>") && html.contains("a &amp; b"));
    }
}
