//! The map without WebGL 2: the plain map of the 82 municipalities, drawn
//! as SVG from the coarse outlines, with a note. A tap on a municipality
//! selects it, and the panel is the one of the WebGL map; the header, the
//! slider, the markers, the charts and the method view work as they do with
//! it. No dot and no autoroute is drawn here.
//!
//! The map is turned as the WebGL map is (`camera::to_world`): the north
//! arrow holds for both.

use std::fmt::Write;

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::data::types::{decode_points, DeltaPolygon, Outlines};
use crate::map::camera::{to_world, Bounds, FIT_MARGIN_PX};
use crate::map::select::{Segment, Shapes};
use crate::state::{AppState, Selection};

/// The rings of polygons as one SVG path, in world coordinates with `y`
/// down (whole metres); the bounds grow with the points.
fn rings_path(polygons: &[DeltaPolygon], bounds: &mut Bounds) -> String {
    let mut d = String::new();
    for ring in polygons.iter().flatten() {
        for (i, (x, y)) in decode_points(ring).into_iter().enumerate() {
            let (wx, wy) = to_world(x, y);
            bounds.add(wx, -wy);
            let _ = write!(d, "{}{:.0} {:.0}", if i == 0 { "M" } else { "L" }, wx, -wy);
        }
        d.push('Z');
    }
    d
}

fn segments_path(segments: &[Segment]) -> String {
    let mut d = String::with_capacity(segments.len() * 24);
    for ((ax, ay), (bx, by)) in segments {
        let _ = write!(d, "M{:.0} {:.0}L{:.0} {:.0}", ax, -ay, bx, -by);
    }
    d
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The plain map, prepared once from the coarse outlines.
pub struct PlainMap {
    /// The municipalities, the water over them, the outline of the 82.
    pub svg: String,
    /// The frame of the drawing: the bounds of the 82.
    pub view_box: String,
    /// The outlines, for the lines that mark a selection.
    pub shapes: Shapes,
}

impl PlainMap {
    pub fn new(o: &Outlines) -> PlainMap {
        let (svg, view_box) = base_svg(o);
        PlainMap { svg, view_box, shapes: Shapes::from_outlines(o) }
    }
}

/// The base of the plain map: the municipalities (each a path that carries
/// its code), the water over them, the outline of the 82; and the frame of
/// the drawing.
fn base_svg(o: &Outlines) -> (String, String) {
    let mut bounds = Bounds::EMPTY;
    let mut s = String::with_capacity(512 * 1024);
    for m in &o.municipalities {
        let code: String = m.code.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let _ = write!(s, "<path class=\"fb-muni\" data-code=\"{code}\" fill-rule=\"evenodd\" d=\"{}\"><title>{}</title></path>", rings_path(&m.polygons, &mut bounds), esc(&m.name));
    }
    // the water does not widen the frame
    let mut ignored = Bounds::EMPTY;
    let _ = write!(s, "<path class=\"fb-water\" fill-rule=\"evenodd\" d=\"{}\"/>", rings_path(&o.water, &mut ignored));
    let _ = write!(s, "<path class=\"fb-outline\" d=\"{}\"/>", rings_path(&o.territory, &mut ignored));
    let view_box = if bounds.is_empty() { "0 0 1 1".to_string() } else { format!("{:.0} {:.0} {:.0} {:.0}", bounds.x0, bounds.y0, bounds.width(), bounds.height()) };
    (s, view_box)
}

#[component]
pub fn FallbackMap() -> impl IntoView {
    let state = expect_context::<AppState>();
    let t = move || state.lang.get().t();
    // what marks the selection: the municipality when the panel shows its
    // own count, its whole part when the panel shows the part's value
    let marked = move || {
        let Some(Selection::Municipality(code)) = state.selection.get() else {
            return String::new();
        };
        let (Some(plain), Some(v)) = (state.plain_map.get(), state.values.get()) else {
            return String::new();
        };
        let segments = match (v.municipal_count(&code, state.year.get()), v.municipality(&code)) {
            (None, Some(m)) => plain.shapes.part_outline(&m.part),
            _ => plain.shapes.municipality_outline(&code),
        };
        format!("<path class=\"fb-marked\" d=\"{}\"/>", segments_path(&segments))
    };
    // each of the two drawings is one block of HTML, with its <svg>: the
    // base is written once, the lines of the selection at each change
    let frame = move || state.plain_map.with(|p| p.as_ref().map(|p| p.view_box.clone()).unwrap_or_else(|| "0 0 1 1".to_string()));
    let base_html = move || {
        let body = state.plain_map.with(|p| p.as_ref().map(|p| p.svg.clone()).unwrap_or_default());
        format!("<svg class=\"fallback-base\" viewBox=\"{}\" preserveAspectRatio=\"xMidYMid meet\" role=\"img\" aria-label=\"{}\">{body}</svg>", frame(), esc(state.lang.get().t().map_label))
    };
    let over_html = move || format!("<svg class=\"fallback-over\" viewBox=\"{}\" preserveAspectRatio=\"xMidYMid meet\" aria-hidden=\"true\">{}</svg>", frame(), marked());
    // the legend is shorter without the dots: measure the panels again
    Effect::new(move |_| {
        request_animation_frame(move || state.map.with_value(|map| map.measure_panels()));
    });
    let tap = move |ev: leptos::ev::MouseEvent| {
        let code = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|e| e.get_attribute("data-code"));
        state.map.with_value(|map| map.select(code.map(Selection::Municipality)));
    };
    view! {
        <div id="gmv-fallback" class="fallback" style:padding=format!("{FIT_MARGIN_PX}px")>
            <p class="fallback-note" role="status">{move || t().no_webgl}" "{move || t().fallback_note}</p>
            <div class="fallback-map" on:click=tap>
                <div inner_html=base_html></div>
                <div inner_html=over_html></div>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn the_plain_map_holds_the_82() {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", "outlines.json"].iter().collect();
        let o: Outlines = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let (svg, view_box) = base_svg(&o);
        assert_eq!(svg.matches("class=\"fb-muni\"").count(), 82);
        assert!(svg.contains("data-code=\"66023\"") && svg.contains("<title>Montréal</title>") && svg.contains("<title>L'Île-Dorval</title>"));
        let frame: Vec<f64> = view_box.split(' ').map(|x| x.parse().unwrap()).collect();
        // the frame is the bounds of the 82, turned: 105.7 km by 75.6 km
        assert!((frame[2] - 105_700.0).abs() < 100.0 && (frame[3] - 75_600.0).abs() < 100.0, "{view_box}");
        println!("the plain map: {} characters of SVG, 82 municipalities; frame {view_box}", svg.len());
    }
}
