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
//!
//! The panel is meant to be read at a glance: a count is labelled with the
//! file's short words for what is counted and the name of its unit; the fuel
//! classes are whole numbers (the file's expected counts, rounded) under the
//! status line of their period; and each source is ONE short line with a
//! link that opens the method view at the right section. The paths of the
//! public tables are in the method view's table of sources.

use leptos::prelude::*;

use wasm_bindgen::JsCast;

use crate::charts::municipal_source_line;
use crate::components::method::SECTIONS;
use crate::components::tabs::open_method;
use crate::data::types::Values;
use crate::i18n::{group_digits, T};
use crate::state::{AppState, Selection};

/// A short line of the panel that ends with a link to the method view.
#[derive(Clone, PartialEq, Default)]
struct SourceLine {
    /// The words before the link.
    text: String,
    /// The section of the method view the link opens.
    section: &'static str,
}

/// A value with what it is and where it comes from.
#[derive(Clone, PartialEq, Default)]
struct Block {
    /// « the ring · end of 1958 », or « end of 2016 » for the municipality itself.
    heading: String,
    value: String,
    /// What the value counts: the file's short words and the unit's name.
    what: String,
    /// (label, text): the status.
    notes: Vec<(&'static str, String)>,
    source: SourceLine,
}

/// The fuel classes of a unit and year.
#[derive(Clone, PartialEq, Default)]
struct FuelBlock {
    /// The heading of the block.
    what: String,
    /// (colour, the class's name in the legend, the value as a whole number).
    rows: Vec<(String, String, String)>,
    /// The line of the year's status.
    status: String,
    source: SourceLine,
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
        what: t.fuel_heading.to_string(),
        // the file's expected counts, as whole numbers
        rows: counts.into_iter().map(|(legend, colour, n)| (colour.to_string(), legend.to_string(), group_digits(n.round() as i64, t.thousands))).collect(),
        status: v.fuel_line(year).unwrap_or_default().to_string(),
        source: SourceLine { text: t.src_fuel_lead.to_string(), section: "fuel" },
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
                what: format!("{} · {}", v.by_year.what_short, m.name),
                notes: Vec::new(),
                source: SourceLine { text: municipal_source_line(year, t).to_string(), section: "sources" },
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
                    what: format!("{} · {territory}", v.by_year.what_short),
                    notes: vec![(t.status, status.to_string())],
                    source: SourceLine { text: t.src_part_lead.to_string(), section: "sources" },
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

/// A source line as HTML: its words, then the link to the method view (a
/// line that ends with « see » takes the link's word after a space, any
/// other after a middle dot). The link is a button that carries the
/// section's identifier; the panel listens for it.
fn source_html(line: &SourceLine, method: &str) -> String {
    let joiner = if line.text.ends_with("see") { " " } else { " · " };
    format!("<p class=\"info-note info-source\">{}{joiner}<button type=\"button\" class=\"link\" data-section=\"{}\">{}</button></p>", esc(&line.text), esc(line.section), esc(method))
}

/// The body of the panel as HTML. Every text is escaped: the panel is
/// written in one go at each change (a year step with a panel open replaces
/// one block of text, not forty nodes one by one).
fn body_html(d: &PanelData, method: &str) -> String {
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
        h.push_str(&source_html(&b.source, method));
        h.push_str("</section>");
    }
    if let Some(f) = &d.fuel {
        let _ = write!(h, "<section class=\"info-block\"><p class=\"info-heading\">{}</p><ul class=\"info-fuel\">", esc(&f.what));
        for (colour, legend, value) in &f.rows {
            let _ = write!(
                h,
                "<li><span class=\"swatch\" style=\"background-color:{}\"></span><span class=\"info-fuel-name\">{}</span><span class=\"info-fuel-value\">{}</span></li>",
                safe_colour(colour),
                esc(legend),
                esc(value)
            );
        }
        let _ = write!(h, "</ul><p class=\"info-note\">{}</p>{}</section>", esc(&f.status), source_html(&f.source, method));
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
    let body = move || data.with(|d| d.as_ref().map(|d| body_html(d, t().tab_method)).unwrap_or_default());
    // a link of the body: open the method view at its section
    let follow = move |ev: leptos::ev::MouseEvent| {
        let section = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|e| e.get_attribute("data-section"));
        if let Some(id) = section.and_then(|s| SECTIONS.into_iter().find(|id| *id == s)) {
            open_method(state, id);
        }
    };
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
                <div class="info-body" inner_html=body on:click=follow></div>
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
        let html = body_html(&d, "Method");
        assert!(html.contains("&lt;script&gt;") && !html.contains("<script>") && html.contains("a &amp; b"));
    }

    #[test]
    fn the_panel_reads_at_a_glance() {
        use crate::i18n::EN;
        use std::path::PathBuf;
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", "values.json"].iter().collect();
        let v: Values = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        // a municipal count: the short words and the unit's name; whole numbers; one short source line with its link
        let d = municipality_panel(&v, "58227", 2016, false, &EN).unwrap();
        let html = body_html(&d, EN.tab_method);
        println!("{html}");
        assert!(html.contains("registered motor vehicles of every kind · Longueuil"));
        assert!(html.contains("153,533") && html.contains("151,951") && html.contains("1,382") && html.contains(">201<"));
        assert!(html.contains("SAAQ, vehicles in circulation: open data · <button type=\"button\" class=\"link\" data-section=\"sources\">Method</button>"));
        assert!(html.contains("SAAQ, fuel field of the vehicle files; see <button type=\"button\" class=\"link\" data-section=\"fuel\">Method</button>"));
        assert!(html.contains(v.fuel_line(2016).unwrap()));
        // no path of a table, no technical sentence of the file
        assert!(!html.contains(".csv") && !html.contains(&v.by_municipality.what) && !html.contains(&v.fuel.what) && !html.contains("151,950.574"));
        // the later years: the files released under the Act
        let html = body_html(&municipality_panel(&v, "58227", 2024, false, &EN).unwrap(), EN.tab_method);
        assert!(html.contains("SAAQ, files released under the Act (03.06.34729) · <button"));
        // the value of a part: the year's status and « sources: see Method »
        let html = body_html(&municipality_panel(&v, "58227", 1958, false, &EN).unwrap(), EN.tab_method);
        assert!(html.contains("registered motor vehicles of every kind · the ring") && html.contains("61,649"));
        assert!(html.contains("Status:</span> estimate from published counts of a larger area"));
        assert!(html.contains("sources: see <button type=\"button\" class=\"link\" data-section=\"sources\">Method</button>") && !html.contains(".csv"));
        for block in d.blocks.iter().map(|b| b.source.section).chain(d.fuel.iter().map(|f| f.source.section)) {
            assert!(SECTIONS.contains(&block));
        }
    }
}
