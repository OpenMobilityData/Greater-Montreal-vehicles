//! The legend: the colours of the dots, the two fixed lines, the scale bar,
//! the signature; and the north arrow. The legend of the density view: its
//! levels, in vehicles per km², and the two lines that are always shown with
//! it. The line of credits of the roads and of the names, over the map. With
//! the satellite image switched on, the legend of the dots gains the image's
//! credit line, as the image's own file gives it, and the image's day, read
//! from the same file.
//!
//! The names of the fuel classes, their colours and the line on the fuel of
//! each period come from `values.json`. They are shown from the first year
//! the data give classes; before it every dot has the single colour, with the
//! data file's own words on those years (`fuel.before_2011_note`).

use leptos::prelude::*;

use crate::data::density::level_value;
use crate::data::types::Values;
use crate::i18n::{group_digits, SIGNATURE};
use crate::map::camera::MAP_TURN_DEG;
use crate::map::density::top_colour_css;
use crate::map::oblique::Oblique;
use crate::picture::north_arrow_svg;
use crate::state::{AppState, Tab};

/// The legend of the dots for a picture of the view
/// (`components/picture.rs`), by the same rules as the legend on the page:
/// the samples (colour, words) and the line on the fuel of the period.
pub fn fuel_legend(values: &Values, year: i32, playing: bool, t: &crate::i18n::T) -> (Vec<(String, String)>, Option<String>) {
    let first = values.first_fuel_year();
    let fuel_year = if year >= first {
        Some(year)
    } else if year == first - 1 && playing {
        Some(first)
    } else {
        None
    };
    let classes: Vec<(String, String)> = values.fuel.class_order.iter().filter_map(|name| values.fuel.classes.get(name)).map(|c| (c.colour.clone(), t.d(&c.legend).into_owned())).collect();
    let samples = match fuel_year {
        Some(_) => classes,
        None => classes.into_iter().take(1).map(|(colour, _)| (colour, t.d(&values.fuel.before_2011_note).into_owned())).collect(),
    };
    let line = fuel_year.and_then(|y| values.fuel_line(y.min(values.last_fuel_year())).map(|line| t.d(line).into_owned()));
    (samples, line)
}

/// The words of a scale bar: « 10 km », « 500 m ».
pub fn bar_words(metres: f64, t: &crate::i18n::T) -> String {
    // (the decimal sign of the language: « 2.5 km », « 2,5 km »)
    if metres >= 1000.0 {
        format!("{} {}", (metres / 1000.0).to_string().replace('.', t.decimal), t.unit_km)
    } else {
        format!("{} {}", metres.to_string().replace('.', t.decimal), t.unit_m)
    }
}

#[component]
pub fn Legend() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    // The classes show from the first moment of their first year: during play
    // that is while the year before is still the last year end reached.
    let fuel_year = Memo::new(move |_| {
        let values = state.values.get()?;
        let first = values.first_fuel_year();
        let year = state.year.get();
        if year >= first {
            Some(year)
        } else if year == first - 1 && state.playing.get() {
            Some(first)
        } else {
            None
        }
    });
    let swatches = move || {
        let Some(values) = state.values.get() else {
            return Vec::new();
        };
        let t = t();
        let classes: Vec<(String, String)> = values
            .fuel
            .class_order
            .iter()
            .filter_map(|name| values.fuel.classes.get(name))
            .map(|c| (c.colour.clone(), t.d(&c.legend).into_owned()))
            .collect();
        match fuel_year.get() {
            Some(_) => classes,
            // the single colour (that of the first class), with the data file's words
            None => classes.into_iter().take(1).map(|(colour, _)| (colour, t.d(&values.fuel.before_2011_note).into_owned())).collect(),
        }
    };
    let fuel_line = move || {
        let values = state.values.get()?;
        // in the model after 2025 each dot keeps its class of the last year of the record
        let t = t();
        fuel_year.get().and_then(|y| values.fuel_line(y.min(values.last_fuel_year())).map(|line| t.d(line).into_owned()))
    };
    let bar_label = move || bar_words(state.scale_bar.get().metres, t());
    // the satellite image's credit, while it is switched on and its file is loaded
    let sat_credit = move || if state.satellite.get() { state.sat_credit.get() } else { None };
    // and the image's day, read from its file, in the page's language
    let sat_day = move || state.sat_date.get().and_then(|iso| state.lang.get().image_day_line(&iso));
    // the line changes the legend's height: the map measures its panels again (not at the first run:
    // nothing has changed then)
    Effect::new(move |before: Option<bool>| {
        let shown = sat_credit().is_some();
        if before.is_some_and(|b| b != shown) {
            request_animation_frame(move || state.map.with_value(|map| map.refresh_layout()));
        }
        shown
    });
    view! {
        <aside id="gmv-legend" class="panel legend" aria-label=move || t().legend>
            <p class="legend-fixed">{move || t().one_dot_one_vehicle}</p>
            <ul class="legend-classes">
                <For each=swatches key=|(colour, label)| format!("{colour}{label}") let:item>
                    <li>
                        <span class="swatch" style:background-color=item.0.clone()></span>
                        {item.1.clone()}
                    </li>
                </For>
            </ul>
            <p class="legend-fuel">{fuel_line}</p>
            <div class="scale-row">
                <span class="scale-bar" style:width=move || format!("{}px", state.scale_bar.get().px)></span>
                <span class="scale-label">{bar_label}</span>
                <span class="legend-note">{move || t().position_is_illustration}</span>
            </div>
            <Show when=move || sat_credit().is_some()>
                <p class="legend-credit">
                    <span id="gmv-sat-credit">{move || sat_credit().unwrap_or_default()}</span>
                    <Show when=move || sat_day().is_some()>
                        " · "
                        <span id="gmv-sat-date">{move || sat_day().unwrap_or_default()}</span>
                    </Show>
                </p>
            </Show>
            <p class="signature">{SIGNATURE}</p>
        </aside>
    }
}

/// The legend of the density view: the levels the surface reaches at the end
/// of the record's last year (the same list at every year: a level keeps its
/// colour), the unit, and the two lines shown with the view always. In the
/// years of the model after 2025 it says that the model is on the Map only.
/// No number of a place is ever shown here: the levels are those of the scale.
#[component]
pub fn DensityLegend() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    let levels_html = move || {
        let thousands = t().thousands;
        (0..state.density_levels.get())
            .map(|k| format!("<li><span class=\"swatch square\" style=\"background-color:{}\"></span>{}</li>", top_colour_css(k), group_digits(level_value(k) as i64, thousands)))
            .collect::<String>()
    };
    let bar_label = move || bar_words(state.scale_bar.get().metres, t());
    view! {
        <aside id="gmv-legend" class="panel legend density-legend" aria-label=move || t().legend>
            <p class="legend-fixed">{move || t().density_unit}</p>
            <ul class="legend-levels" inner_html=levels_html></ul>
            <p class="legend-note">{move || t().density_steps}</p>
            <p class="legend-note density-hint">{move || t().density_turn_hint}</p>
            <p class="density-lines">
                <span>{move || t().density_line_1}</span>
                <span>{move || t().density_line_2}</span>
            </p>
            <Show when=move || state.model.get().switched_on()>
                <p class="density-model" role="status">{move || t().density_model_note}</p>
            </Show>
            <div class="scale-row">
                <span class="scale-bar" style:width=move || format!("{}px", state.scale_bar.get().px)></span>
                <span class="scale-label">{bar_label}</span>
            </div>
            <p class="signature">{SIGNATURE}</p>
        </aside>
    }
}

/// The credits of the roads, of their names and of the borough names, as
/// `roads.json` gives them: shown over the map wherever they are drawn.
#[component]
pub fn Credits() -> impl IntoView {
    let state = expect_context::<AppState>();
    let text = move || {
        let shown = state.roads_shown.get();
        let (roads, boroughs) = state.credit.get()?;
        // the credit of the roads in the language of the page (the file's own French); the City's title is French
        let roads = state.lang.get().t().d(&roads).into_owned();
        match (shown & 1 != 0, shown & 2 != 0) {
            (true, true) => Some(format!("{roads} · {boroughs}")),
            (true, false) => Some(roads),
            (false, true) => Some(boroughs),
            (false, false) => None,
        }
    };
    view! {
        <Show when=move || text().is_some()>
            <p id="gmv-credit" class="credit" aria-label=move || state.lang.get().t().credits_label>{move || text().unwrap_or_default()}</p>
        </Show>
    }
}

/// A small arrow that points north: on the turned map of dots, the fourth
/// copy's arrow; on the density view an arrow that lies on the ground and
/// turns with the view (its ring is the circle of the ground around it).
#[component]
pub fn NorthArrow() -> impl IntoView {
    let state = expect_context::<AppState>();
    let inner = move || {
        let label = state.lang.get().t().north;
        if state.tab.get() == Tab::Density {
            let (az, el) = state.angles.get();
            let view = Oblique::new(az, el);
            north_arrow_svg(view.north_on_screen(MAP_TURN_DEG), view.east_on_screen(MAP_TURN_DEG), label, true)
        } else {
            format!(
                "<g transform=\"rotate({MAP_TURN_DEG})\"><line x1=\"0\" y1=\"12\" x2=\"0\" y2=\"-9\" stroke=\"#3a3a3a\" stroke-width=\"1.6\"/><path d=\"M 0 -15 L 4.2 -6.5 L 0 -8.8 L -4.2 -6.5 Z\" fill=\"#3a3a3a\"/></g><text x=\"{:.1}\" y=\"{:.1}\" font-size=\"9\" font-weight=\"600\" fill=\"#3a3a3a\" text-anchor=\"middle\">{label}</text>",
                15.0 * MAP_TURN_DEG.to_radians().sin() + 3.0,
                -15.0 * MAP_TURN_DEG.to_radians().cos() + 4.0
            )
        }
    };
    view! {
        <div class="north" aria-hidden="true">
            <svg viewBox="-20 -20 40 40" width="40" height="40" inner_html=inner></svg>
        </div>
    }
}
