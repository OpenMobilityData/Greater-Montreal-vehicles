//! The Method tab: what the map shows, the status of each value, where the
//! dots are, the fuel classes, the model after 2025, the autoroutes, the
//! markers, the sources and licences, the limits, the signature and the
//! version of the build.
//!
//! The sentences are in `i18n.rs` (the table `M`): each is built from
//! sentences of the public method pages of the three videos and of
//! `prep/FORMAT.md` and `prep/FORMAT_GRID.md`, abridged. The numbers that
//! go with them (years by status, pieces by status, the fuel periods, the
//! vehicles left out of the model, the paths of the public tables) are read
//! from the data files here. Every section ends with links to the method
//! pages.
//!
//! The view is written as one block of HTML, every text escaped.

use std::fmt::Write;

use leptos::prelude::*;

use crate::charts::{status_kind, LineKind, PARTS};
use crate::components::charts::BUILD_STAMP;
use crate::data::types::{Highways, Markers, Values};
use crate::i18n::{group_digits, SIGNATURE, T};
use crate::state::AppState;

/// The public method pages: the folders of the three videos in the public
/// repository of the figures.
const PAGES_BASE: &str = "https://github.com/OpenMobilityData/Quebec-vehicle-registrations/tree/main/";
/// The public repository of the figures.
pub const REPOSITORY: &str = "OpenMobilityData/Quebec-vehicle-registrations";
/// This application's own repository: its code and its data files.
pub const OWN_REPOSITORY: &str = "https://github.com/OpenMobilityData/Greater-Montreal-vehicles";
const PAGE_REGION: &str = "video-cars-in-greater-montreal-1899-2025";
const PAGE_ISLANDS: &str = "video-cars-in-montreal-and-laval-1899-2025";
const PAGE_ISLAND: &str = "video-cars-in-montreal-1899-2025";

/// The identifiers of the sections (a link from the map's panel or from a
/// chart opens the view at one of them).
pub const SECTIONS: [&str; 11] = ["map", "status", "dots", "density", "fuel", "model", "autoroutes", "markers", "sources", "limits", "signature"];

fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Which of the three pages a section ends with.
#[derive(Clone, Copy)]
enum Pages {
    Region,
    All,
}

fn open_section(h: &mut String, id: &str, heading: &str) {
    let _ = write!(h, "<section class=\"method-section\" id=\"m-{id}\"><h2>{}</h2>", esc(heading));
}

fn close_section(h: &mut String, t: &T, pages: Pages) {
    let link = |folder: &str, title: &str| format!("<a href=\"{PAGES_BASE}{folder}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>", esc(title));
    let mut links = vec![link(PAGE_REGION, t.m.page_region)];
    if let Pages::All = pages {
        links.push(link(PAGE_ISLANDS, t.m.page_islands));
        links.push(link(PAGE_ISLAND, t.m.page_island));
    }
    let _ = write!(h, "<p class=\"method-pages\">{} {}</p></section>", esc(t.m.pages_lead), links.join(" · "));
}

fn paragraphs(h: &mut String, texts: &[&str]) {
    for text in texts {
        let _ = write!(h, "<p>{}</p>", esc(text));
    }
}

/// The distinct statuses of a series with their numbers of years, in the
/// order they first appear.
pub fn years_by_status(status: &[String]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for s in status {
        match out.iter_mut().find(|(text, _)| text == s) {
            Some((_, n)) => *n += 1,
            None => out.push((s.clone(), 1)),
        }
    }
    out
}

/// The statuses of the autoroute pieces with their numbers of pieces, the
/// most frequent first (the file's order among equals).
pub fn pieces_by_status(highways: &Highways) -> Vec<(String, usize)> {
    let all: Vec<String> = highways.pieces.iter().map(|p| p.status.clone()).collect();
    let mut out = years_by_status(&all);
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

/// The method view as HTML.
pub fn method_html(t: &T, values: Option<&Values>, highways: Option<&Highways>, markers: Option<&Markers>, credit: Option<&(String, String)>, lang: crate::i18n::Lang) -> String {
    let m = &t.m;
    let mut h = String::with_capacity(24 * 1024);
    let _ = write!(h, "<p class=\"method-intro\">{}</p>", esc(m.intro));

    // ---- what the map shows
    open_section(&mut h, "map", m.map_h);
    paragraphs(&mut h, &m.map);
    close_section(&mut h, t, Pages::All);

    // ---- the status of each value
    open_section(&mut h, "status", m.status_h);
    paragraphs(&mut h, &m.status);
    if let Some(v) = values {
        let _ = write!(
            h,
            "<table class=\"method-table\"><caption>{} ({}–{})</caption><thead><tr><th>{}</th><th>{}</th><th class=\"num\">{}</th><th>{}</th></tr></thead><tbody>",
            esc(m.status_table),
            v.first_year(),
            v.last_year(),
            esc(m.col_territory),
            esc(m.col_status),
            esc(m.col_years),
            esc(m.col_drawn)
        );
        for part in PARTS {
            let Some(s) = v.part_series(part) else {
                continue;
            };
            let rows = years_by_status(&s.status);
            for (i, (status, n)) in rows.iter().enumerate() {
                let drawn = match status_kind(status).unwrap_or(LineKind::Dotted) {
                    LineKind::Solid => m.drawn_solid,
                    LineKind::Dashed => m.drawn_dashed,
                    LineKind::Dotted => m.drawn_dotted,
                };
                h.push_str("<tr>");
                if i == 0 {
                    let _ = write!(h, "<th rowspan=\"{}\" scope=\"rowgroup\">{}</th>", rows.len(), esc(&t.d(&s.territory)));
                }
                let _ = write!(h, "<td>{}</td><td class=\"num\">{n}</td><td>{}</td></tr>", esc(&t.d(status)), esc(drawn));
            }
        }
        h.push_str("</tbody></table>");
    }
    // the one year the chart and the video's line draw differently
    paragraphs(&mut h, &[m.status_1956]);
    close_section(&mut h, t, Pages::All);

    // ---- where the dots are
    open_section(&mut h, "dots", m.dots_h);
    paragraphs(&mut h, &m.dots);
    paragraphs(&mut h, &[m.dots_not_on_land]);
    close_section(&mut h, t, Pages::All);

    // ---- the density view: its two fixed lines, and the sentence on the cut at the water
    open_section(&mut h, "density", m.density_h);
    h.push_str("<ul class=\"method-list\">");
    for text in [t.density_line_1, t.density_line_2, m.density_cut] {
        let _ = write!(h, "<li>{}</li>", esc(text));
    }
    h.push_str("</ul>");
    close_section(&mut h, t, Pages::Region);

    // ---- the fuel classes
    open_section(&mut h, "fuel", m.fuel_h);
    paragraphs(&mut h, &m.fuel[..1]);
    if let Some(v) = values {
        h.push_str("<ul class=\"method-classes\">");
        for name in &v.fuel.class_order {
            if let Some(class) = v.fuel.classes.get(name) {
                let colour = if class.colour.len() == 7 && class.colour.starts_with('#') && class.colour[1..].chars().all(|c| c.is_ascii_hexdigit()) { class.colour.as_str() } else { "" };
                let _ = write!(h, "<li><span class=\"swatch\" style=\"background-color:{colour}\"></span>{}</li>", esc(&t.d(&class.legend)));
            }
        }
        h.push_str("</ul>");
    }
    paragraphs(&mut h, &m.fuel[1..]);
    if let Some(v) = values {
        let _ = write!(h, "<table class=\"method-table\"><thead><tr><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>", esc(m.col_period), esc(m.col_gives), esc(m.col_line));
        for p in &v.fuel.periods {
            let _ = write!(h, "<tr><th scope=\"row\">{}</th><td>{}</td><td>{}</td></tr>", esc(&p.years), esc(&t.d(&p.what_gives_the_counts)), esc(&t.d(&p.line_on_the_frame)));
        }
        h.push_str("</tbody></table>");
    }
    close_section(&mut h, t, Pages::Region);

    // ---- after 2025
    open_section(&mut h, "model", m.model_h);
    if let Some(v) = values {
        let _ = write!(h, "<p class=\"method-fixed\">{}</p>", esc(&t.d(&v.model_after_2025.fixed_line)));
    }
    paragraphs(&mut h, &m.model[..4]);
    if let Some(v) = values {
        let d = &v.model_after_2025.dots_in_the_picture;
        if let (Some(year), Some(left_out), Some(remaining)) = (d.years.first(), d.leaving_age40_at_start.first(), d.remaining.first()) {
            let _ = write!(
                h,
                "<p>{} {year}, {}, {} {}.</p>",
                esc(m.model[4]),
                group_digits(*left_out, t.thousands),
                esc(m.model_left_out_c),
                group_digits(*remaining, t.thousands)
            );
        }
    }
    // the scenario of vehicles added that the chart of the model also shows
    paragraphs(&mut h, &[m.model_scenario]);
    close_section(&mut h, t, Pages::Region);

    // ---- the autoroutes
    open_section(&mut h, "autoroutes", m.roads_h);
    paragraphs(&mut h, &m.roads[..2]);
    if let Some(hw) = highways {
        let _ = write!(h, "<p>{} {}</p><ul class=\"method-list\">", hw.pieces.len(), esc(m.roads_pieces));
        for (status, n) in pieces_by_status(hw) {
            let _ = write!(h, "<li>{}</li>", esc(&t.set(format!("« {} »{} {n}", t.d(&status), t.colon))));
        }
        h.push_str("</ul>");
        let realigned = hw.pieces.iter().filter(|p| p.flag.is_some()).count();
        let _ = write!(h, "<p>{} {realigned} {}</p>", esc(m.roads[2]), esc(m.roads_realigned));
    } else {
        paragraphs(&mut h, &m.roads[2..]);
    }
    paragraphs(&mut h, &[m.roads_lines]);
    close_section(&mut h, t, Pages::Region);

    // ---- the markers
    open_section(&mut h, "markers", m.markers_h);
    paragraphs(&mut h, &[m.markers]);
    if let Some(mk) = markers {
        let _ = write!(h, "<p class=\"method-fixed\">{}</p>", esc(mk.note.text(lang)));
    }
    close_section(&mut h, t, Pages::All);

    // ---- sources and licences
    open_section(&mut h, "sources", m.sources_h);
    let _ = write!(h, "<table class=\"method-table\"><thead><tr><th>{}</th><th>{}</th></tr></thead><tbody>", esc(m.col_source), esc(m.col_terms));
    for (source, terms) in &m.sources {
        let _ = write!(h, "<tr><td>{}</td><td>{}</td></tr>", esc(source), esc(terms));
    }
    // the credits the file of the roads and of the place names carries, once it is loaded (the rows' class
    // is not « credit »: that one is the line of credits over the map, which is set at the foot of the canvas)
    if let Some((roads, boroughs)) = credit {
        let _ = write!(h, "<tr class=\"credit-row\"><td>{}</td><td>{}</td></tr>", esc(m.src_road_names), esc(&t.d(roads)));
        let _ = write!(h, "<tr class=\"credit-row\"><td>{}</td><td>{}</td></tr>", esc(m.src_borough_names), esc(boroughs));
    }
    h.push_str("</tbody></table>");
    if let Some(v) = values {
        let _ = write!(h, "<h3>{}</h3><p>{}. {}</p>", esc(m.tables_h), esc(&t.d(&v.source_repository)), esc(m.tables_own));
        let _ = write!(h, "<table class=\"method-table paths\"><thead><tr><th>{}</th><th>{}</th></tr></thead><tbody>", esc(m.col_figures), esc(m.col_table));
        let mut row = |figures: String, path: &str| {
            let _ = write!(h, "<tr><td>{}</td><td class=\"path\">{}</td></tr>", esc(&figures), esc(path));
        };
        for part in PARTS {
            if let Some(s) = v.part_series(part) {
                row(format!("{}{} {}", m.fig_values, t.colon, t.d(&s.territory)), &s.source);
            }
        }
        row(m.fig_municipal.to_string(), &v.by_municipality.source);
        row(m.fig_fuel_municipal.to_string(), &v.fuel.by_municipality_source);
        row(m.fig_fuel_part.to_string(), &v.fuel.by_part_source);
        row(m.fig_model.to_string(), &v.model_after_2025.dots_in_the_picture.source);
        for s in &v.per_1000_residents.series {
            row(format!("{}{} {} · {}", m.fig_rates, t.colon, t.d(&s.territory), t.d(&s.residents)), &s.source);
        }
        if let Some(hw) = highways {
            row(m.fig_roads.to_string(), &hw.sources.table);
        }
        if let Some(mk) = markers {
            row(m.fig_markers.to_string(), mk.sources.text(lang));
        }
        h.push_str("</tbody></table>");
    }
    // the application's own repository: one link
    let _ = write!(h, "<p class=\"method-pages\"><a href=\"{OWN_REPOSITORY}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a></p>", esc(m.repo_link));
    close_section(&mut h, t, Pages::All);

    // ---- limits
    open_section(&mut h, "limits", m.limits_h);
    h.push_str("<ul class=\"method-list\">");
    for text in &m.limits {
        let _ = write!(h, "<li>{}</li>", esc(text));
    }
    h.push_str("</ul>");
    close_section(&mut h, t, Pages::All);

    // ---- the signature and the version of the build
    let _ = write!(
        h,
        "<section class=\"method-section\" id=\"m-signature\"><h2>{}</h2><p class=\"method-signature\">{SIGNATURE}</p><p class=\"method-version\">{} <span id=\"gmv-version\">{BUILD_STAMP}</span></p></section>",
        esc(m.sign_h),
        esc(t.version)
    );
    h
}

#[component]
pub fn MethodView() -> impl IntoView {
    let state = expect_context::<AppState>();
    let html = move || {
        let lang = state.lang.get();
        method_html(lang.t(), state.values.get().as_deref(), state.highways.get().as_deref(), state.markers.get().as_deref(), state.credit.get().as_ref(), lang)
    };
    // the credits of the roads and of the place names are read in their file
    state.map.with_value(|map| map.load_roads());
    // a link from the map's panel or from a chart: bring its section into view
    Effect::new(move |_| {
        let Some((section, _)) = state.method_section.get() else {
            return;
        };
        // the data may arrive after the view: the section is looked for again then
        let _ = (state.values.get().is_some(), state.highways.get().is_some());
        request_animation_frame(move || {
            if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id(&format!("m-{section}"))) {
                el.scroll_into_view();
            }
        });
    });
    view! { <article class="method" inner_html=html></article> }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, EN};
    use std::path::PathBuf;

    fn data<T: serde::de::DeserializeOwned>(name: &str) -> T {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap()
    }

    #[test]
    fn the_method_view_reads_its_numbers_in_the_files() {
        let (v, hw, mk): (Values, Highways, Markers) = (data("values.json"), data("highways.json"), data("markers.json"));
        // the years by status of each territory add up to the years of the record
        for part in PARTS {
            let s = v.part_series(part).unwrap();
            let rows = years_by_status(&s.status);
            assert_eq!(rows.iter().map(|(_, n)| n).sum::<usize>(), v.by_year.years.len());
            println!("{}: {}", s.territory, rows.iter().map(|(st, n)| format!("« {st} » {n}")).collect::<Vec<_>>().join("; "));
        }
        // the pieces by status add up to the pieces
        let pieces = pieces_by_status(&hw);
        assert_eq!(pieces.iter().map(|(_, n)| n).sum::<usize>(), hw.pieces.len());
        assert_eq!(pieces.len(), 5);
        println!("autoroutes: {} pieces: {}; realigned: {}", hw.pieces.len(), pieces.iter().map(|(st, n)| format!("« {st} » {n}")).collect::<Vec<_>>().join("; "), hw.pieces.iter().filter(|p| p.flag.is_some()).count());
        let roads: crate::data::types::Roads = data("roads.json");
        let credit = (roads.credit.roads.clone(), roads.credit.boroughs.clone());
        let html = method_html(&EN, Some(&v), Some(&hw), Some(&mk), Some(&credit), Lang::En);
        // the density view: its two lines and the sentence on the cut, word for word; the credits of the file
        assert!(html.contains("vehicles by the address of registration: not traffic, not parked cars"));
        assert!(html.contains("a model below the municipality; before 2011 the placement is modelled from building age"));
        assert!(html.contains("the smoothed surface is cut at the water: 3 to 5 % of it falls on water or outside the 82 and is not shown"));
        assert!(html.contains(&esc(&credit.0)) && html.contains(&esc(&credit.1)));
        assert!(!method_html(&EN, Some(&v), Some(&hw), Some(&mk), None, Lang::En).contains(&esc(&credit.0)));
        for id in SECTIONS {
            assert!(html.contains(&format!("id=\"m-{id}\"")), "{id}");
        }
        // the two sentences added in the sixth review copy, as given (the app's apostrophe is the typographic one)
        assert!(html.contains("For 1956 the chart follows the public table’s status, an estimate from published counts of a larger area; the video’s line draws that year as an interpolated value."));
        assert!(html.contains("Where a postal area has more registered vehicles than its households account for, the excess is placed inside the outlines of that area’s non-residential buildings: in Old Montréal this puts dots on a pier of the Old Port."));
        // the satellite image's row and its limit (PROPOSED texts): what they say is what the image's own file says
        let u: crate::map::underlay::Meta = data("underlay/underlay.json");
        let row = EN.m.sources.iter().find(|(source, _)| source.contains("Sentinel-2")).expect("a row for the satellite image");
        assert!(row.1.contains(&u.terms) && row.1.contains(&u.credit));
        assert_eq!(u.date, "2026-06-03");
        assert!(row.0.contains("June 3, 2026") && EN.m.limits.iter().any(|l| l.contains("satellite image") && l.contains("June 3, 2026")));
        assert!(u.scenes.iter().all(|id| id.contains("_20260603_")) && u.lightening > 0.0);
        assert!(html.contains(&esc(row.0)) && html.contains(&esc(&u.credit)));
        // what the first sentence says of 1956, from the file: the status of the 82 together, the chart's style, the video's strip line
        let i = v.by_year.years.iter().position(|y| *y == 1956).unwrap();
        assert_eq!(v.by_year.all82.status[i], "estimate from published counts of a larger area");
        assert_eq!(status_kind(&v.by_year.all82.status[i]), Some(LineKind::Dashed));
        assert_eq!(v.by_year.status_wording.strip_line[i], "short dashes");
        assert_eq!((v.by_year.status_wording.strip_line[i - 1].as_str(), v.by_year.status_wording.strip_line[i + 1].as_str()), ("long dashes", "long dashes"));
        println!("1956, the 82 together: status « {} » (the chart: a dashed line); the video's strip line: « {} » (1955 and 1957: « long dashes »)", v.by_year.all82.status[i], v.by_year.status_wording.strip_line[i]);
        // the sentence ruled word for word, the fixed line, the note of the markers, the stamp
        assert!(html.contains("With the positions drawn in a test, 313 of the 2,577,078 dots of the end of 2025 fell on water or outside the 82; 185 of them at one place in Oka, where the model puts 231 vehicles on a strip of land about 4 m wide"));
        assert!(html.contains(&esc(&v.model_after_2025.fixed_line)) && html.contains(&mk.note.en) && html.contains(BUILD_STAMP));
        assert!(html.contains("14,568") && html.contains("2,562,510"));
        // the paragraph on the scenario of vehicles added (a PROPOSED text), once, in the section on the model
        let scenario = "<p>The chart also shows a scenario of vehicles added after 2025 and still registered: a constant number added each year, the mean of the net additions counted by model-year cohort in 2012–2024, each leaving at the model’s rates and at the latest at 40 years of age. It is a scenario, not a forecast; the map does not show it.</p>";
        assert_eq!(html.matches(scenario).count(), 1);
        assert!((html.find("id=\"m-model\"").unwrap()..html.find("id=\"m-autoroutes\"").unwrap()).contains(&html.find(scenario).unwrap()));
        for (status, n) in &pieces {
            assert!(html.contains(&format!("« {} »: {n}", esc(status))));
        }
        // every path of the tables is in the table of paths
        for path in [&v.by_year.all82.source, &v.by_municipality.source, &v.fuel.by_part_source, &hw.sources.table, &mk.sources.en] {
            assert!(html.contains(&esc(path)), "{path}");
        }
        // the three method pages and the one link to this application's own repository, in the
        // section of the sources; no other address
        assert_eq!(html.matches("href=\"").count(), html.matches(&format!("href=\"{PAGES_BASE}video-cars-in-")).count() + 1);
        let own = format!("<a href=\"{OWN_REPOSITORY}\" target=\"_blank\" rel=\"noopener noreferrer\">Source code and data files</a>");
        assert_eq!(html.matches(&own).count(), 1);
        let (sources, limits) = (html.find("id=\"m-sources\"").unwrap(), html.find("id=\"m-limits\"").unwrap());
        assert!((sources..limits).contains(&html.find(&own).unwrap()));
        // without the files the view still has its sentences
        let bare = method_html(&EN, None, None, None, None, Lang::En);
        assert!(bare.contains(EN.m.dots_not_on_land) && !bare.contains("<table class=\"method-table paths\""));
        println!("method view: {} characters of HTML; version stamp {BUILD_STAMP}", html.len());
    }

    /// The method view in French: every text of the data files that it shows is the file's own
    /// French (the key `fr` of each file), typeset; no English text of the files is left but
    /// those the files give no French for; the numbers are written the French way.
    #[test]
    fn the_method_view_in_french() {
        use crate::i18n::{fr, register_data_texts, typeset_fr, NNBSP};
        let (v, hw, mk): (Values, Highways, Markers) = (data("values.json"), data("highways.json"), data("markers.json"));
        let roads: crate::data::types::Roads = data("roads.json");
        for texts in [&v.fr, &hw.fr, &roads.fr] {
            register_data_texts(texts);
        }
        let credit = (roads.credit.roads.clone(), roads.credit.boroughs.clone());
        let t = fr();
        let html = method_html(t, Some(&v), Some(&hw), Some(&mk), Some(&credit), Lang::Fr);
        // every text of values.json that the view shows: its French is there, its English is not
        let mut shown: Vec<&str> = vec![&v.source_repository, &v.model_after_2025.fixed_line];
        for part in PARTS {
            let s = v.part_series(part).unwrap();
            shown.push(&s.territory);
            shown.extend(s.status.iter().map(String::as_str));
        }
        shown.extend(v.fuel.classes.values().map(|c| c.legend.as_str()));
        shown.extend(v.fuel.periods.iter().flat_map(|p| [p.what_gives_the_counts.as_str(), p.line_on_the_frame.as_str()]));
        shown.extend(v.per_1000_residents.series.iter().flat_map(|s| [s.territory.as_str(), s.residents.as_str()]));
        shown.extend(hw.pieces.iter().map(|p| p.status.as_str()));
        shown.push(&credit.0);
        shown.sort();
        shown.dedup();
        for english in &shown {
            let french = v.fr.get(*english).or_else(|| hw.fr.get(*english)).or_else(|| roads.fr.get(*english)).unwrap_or_else(|| panic!("no French for « {english} »"));
            assert!(html.contains(&esc(&typeset_fr(french))), "the French of « {english} » is not in the view");
            // (« Laval » is the same word in both languages)
            assert!(french == *english || !html.contains(&format!(">{}<", esc(english))), "« {english} » is still in English");
        }
        // the numbers, the French way; the sentence with its four numbers
        assert!(html.contains(&format!("14{NNBSP}568")) && html.contains(&format!("2{NNBSP}562{NNBSP}510")) && !html.contains("14,568"));
        assert!(html.contains(&format!("313 des 2{NNBSP}577{NNBSP}078 points de la fin de 2025")));
        // a status of the pieces between guillemets, with its number
        let (status, n) = &pieces_by_status(&hw)[0];
        assert!(html.contains(&esc(&format!("«{NNBSP}{}{NNBSP}»{NNBSP}: {n}", typeset_fr(&hw.fr[status])))), "{status}");
        // the note of the markers, the City's title (already French), the terms kept in English
        assert!(html.contains(&mk.note.fr) && html.contains(&esc(&credit.1)) && html.contains("Legal Notice on the use of Copernicus Sentinel Data and Service Information"));
        // French punctuation everywhere in what is read: no ordinary space before ; ? ! » or after «
        let mut text = String::new();
        let mut in_tag = false;
        for ch in html.chars() {
            match ch {
                '<' => {
                    in_tag = true;
                    text.push('\n');
                }
                '>' => in_tag = false,
                _ if !in_tag => text.push(ch),
                _ => {}
            }
        }
        for line in text.lines().filter(|l| !l.is_empty()) {
            let chars: Vec<char> = line.chars().collect();
            for (i, c) in chars.iter().enumerate() {
                if i > 0 && matches!(c, ';' | '?' | '!' | '»' | '%') {
                    assert!(chars[i - 1] != ' ' && chars[i - 1] != '\u{a0}', "« {line} »");
                }
                if *c == '«' {
                    assert_eq!(chars.get(i + 1), Some(&NNBSP), "« {line} »");
                }
                // a colon after a space (the paths of the tables write « file: columns », without one)
                if i > 0 && *c == ':' && chars[i - 1] == ' ' {
                    panic!("an ordinary space before a colon: « {line} »");
                }
            }
        }
        for id in SECTIONS {
            assert!(html.contains(&format!("id=\"m-{id}\"")), "{id}");
        }
        // the same view in English is the view of before: nothing French in it
        let english = method_html(&EN, Some(&v), Some(&hw), Some(&mk), Some(&credit), Lang::En);
        // W17: 74 since P007 (the Métropolitaine) takes the press of the day (region protocol section 56)
        assert!(!english.contains(NNBSP) && english.contains("« Répertoire, read on the page »: 74") && english.contains("the values by year: the ring"));
        println!("method view in French: {} characters of HTML; {} texts of the data files checked", html.len(), shown.len());
    }

    /// The sentence of the method view on the fuel classes: « the dots take
    /// each municipality's shares, so their class counts differ from the
    /// table by up to 410 in a year ». Counted here from the grid file.
    #[test]
    fn the_dots_classes_against_the_table() {
        use crate::data::grid::{decode, gunzip};
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", "grid.bin.gz"].iter().collect();
        let g = decode(&gunzip(&std::fs::read(&path).unwrap()).unwrap()).unwrap();
        let v: Values = data("values.json");
        let year0 = g.header.year0 as i32;
        // dots[part][class][year of the fuel table]
        let n = v.fuel.years.len();
        let mut dots = [[vec![0i64; n], vec![0i64; n], vec![0i64; n]], [vec![0i64; n], vec![0i64; n], vec![0i64; n]], [vec![0i64; n], vec![0i64; n], vec![0i64; n]]];
        for rec in 0..g.rec_cell.len() {
            let part = g.rec_part[rec] as usize;
            for run in g.rec_first_run[rec] as usize..g.rec_first_run[rec + 1] as usize {
                for (i, &year) in v.fuel.years.iter().enumerate() {
                    let t = (year - year0) as u16;
                    if g.run_lives_at(run, t) {
                        dots[part][g.class_at(g.run_tl[run], t) as usize][i] += g.run_count[run] as i64;
                    }
                }
            }
        }
        let mut worst_part = (0.0f64, String::new());
        let mut worst_all = (0.0f64, String::new());
        for (i, &year) in v.fuel.years.iter().enumerate() {
            for (c, class) in v.fuel.class_order.iter().enumerate() {
                let mut sum = 0i64;
                for (p, part) in ["island", "laval", "ring"].iter().enumerate() {
                    let table = v.fuel.by_part[*part].vehicles[class][i];
                    let d = (dots[p][c][i] as f64 - table).abs();
                    sum += dots[p][c][i];
                    if d > worst_part.0 {
                        worst_part = (d, format!("{part}, {class}, {year}: dots {} against {table}", dots[p][c][i]));
                    }
                }
                let table = v.fuel.by_part["all82"].vehicles[class][i];
                let d = (sum as f64 - table).abs();
                if d > worst_all.0 {
                    worst_all = (d, format!("the 82 together, {class}, {year}: dots {sum} against {table}"));
                }
            }
        }
        println!("the dots' classes against the public table, 2011-2025: the largest difference for a part: {:.1} ({}); for the 82 together: {:.1} ({})", worst_part.0, worst_part.1, worst_all.0, worst_all.1);
        assert!(worst_part.0.max(worst_all.0) <= 410.5, "the method view says « up to 410 »");
    }
}
