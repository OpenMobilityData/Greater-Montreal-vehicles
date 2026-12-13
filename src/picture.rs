//! A picture of the Map or of the Density view, for the clipboard or a file:
//! what is written around the view (the caption strips), as one SVG document
//! with a window left open for the view itself. NO web dependency here: the
//! document is built from plain values and tested natively; `components/
//! picture.rs` gathers the values from the page and `components/export.rs`
//! lays the document over the copy of the canvas.
//!
//! The document, from the top: a strip with the title, « end of YEAR », the
//! number, what it counts, and the year's status line; the window of the
//! view, with the north arrow, the scale bar (the map of dots) and the
//! credits of what is drawn in it; a strip with the legend, the fixed lines
//! that are on screen with the view, and the signature with the version
//! stamp. Not in the picture: the tap panel, the controls, the tabs.
//!
//! Every text is handed in: nothing here states a fact about the data.

use std::fmt::Write;

use crate::charts::{wrap, INK};

/// The widest a text line is taken to be, for one unit of font size, in
/// CSS pixels a character (no text can be measured without a browser).
const CHAR_EM: f64 = 0.54;
const MARGIN: f64 = 14.0;
const MUTED: &str = "#555555";
const DARK: &str = "#3a3a3a";

/// A colour of a legend with its words.
#[derive(Debug, Clone, PartialEq)]
pub struct Swatch {
    pub colour: String,
    pub label: String,
    /// A square sample (a level of the density view), else a round one (a dot).
    pub square: bool,
}

/// What is written around the view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Caption {
    pub title: String,
    /// « end of », and the year.
    pub end_of: String,
    pub year: String,
    /// The number of the header, and what it counts.
    pub count: String,
    pub count_label: String,
    /// The year's status line (in the years of the model: its fixed line).
    pub status: String,
    /// The first line of the legend, in bold.
    pub legend_title: String,
    pub swatches: Vec<Swatch>,
    /// The lines under the samples: the period line of the fuel classes, the
    /// fixed lines.
    pub notes: Vec<String>,
    /// The signature and the version stamp.
    pub signature: String,
    /// The letter of the north arrow, and the directions of the north and of
    /// the east in the view: to the right, and up.
    pub north_label: String,
    pub north: (f64, f64),
    pub east: (f64, f64),
    /// The north arrow lies on a ground seen at an angle: its ring is drawn.
    pub north_ring: bool,
    /// The scale bar: its length in CSS pixels and its words.
    pub scale_bar: Option<(f64, String)>,
    /// The credits of what is drawn in the view.
    pub credits: Option<String>,
}

/// Where the view goes in the picture, in CSS pixels of the document.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `#rrggbb`, or the ink: a colour of the data file goes into an attribute.
fn safe_colour(colour: &str) -> &str {
    if colour.len() == 7 && colour.starts_with('#') && colour[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        colour
    } else {
        INK
    }
}

/// How many characters of a font size fit the width.
fn per_line(width: f64, font: f64) -> usize {
    ((width / (CHAR_EM * font)).floor() as usize).max(12)
}

/// The north arrow as SVG elements about the point (0, 0), in a disc of
/// radius 20: an arrow that lies on the ground, drawn as the view shows the
/// ground (`north` and `east`: the two directions on the screen, to the
/// right and up; on the flat map they are a rotation, and the arrow is the
/// map of dots' own). With `ring`, the circle of the ground around it.
pub fn north_arrow_svg(north: (f64, f64), east: (f64, f64), label: &str, ring: bool) -> String {
    // the arrow's own coordinates (x to the east, y to the south) to the screen (y down)
    let (a, b, c, d) = (east.0, -east.1, -north.0, north.1);
    let mut s = String::new();
    let _ = write!(s, "<g transform=\"matrix({a:.4} {b:.4} {c:.4} {d:.4} 0 0)\">");
    if ring {
        let _ = write!(s, "<circle r=\"14\" fill=\"none\" stroke=\"{DARK}\" stroke-opacity=\"0.35\" stroke-width=\"1\" vector-effect=\"non-scaling-stroke\"/>");
    }
    let _ = write!(
        s,
        "<line x1=\"0\" y1=\"12\" x2=\"0\" y2=\"-9\" stroke=\"{DARK}\" stroke-width=\"1.6\" vector-effect=\"non-scaling-stroke\"/><path d=\"M 0 -15 L 4.2 -6.5 L 0 -8.8 L -4.2 -6.5 Z\" fill=\"{DARK}\"/></g>"
    );
    // the letter: beside the tip, on the arrow's right, a little ahead; kept inside the disc
    let tip = (15.0 * north.0, -15.0 * north.1);
    let len = north.0.hypot(north.1).max(1e-6);
    let (fx, fy) = (north.0 / len, -north.1 / len);
    let (rx, ry) = (-fy, fx);
    let (mut x, mut y) = (tip.0 + 4.2 * rx + 2.6 * fx, tip.1 + 4.2 * ry + 2.6 * fy);
    let far = x.hypot(y);
    if far > 15.5 {
        (x, y) = (x * 15.5 / far, y * 15.5 / far);
    }
    let _ = write!(s, "<text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"9\" font-weight=\"600\" fill=\"{DARK}\" text-anchor=\"middle\" dominant-baseline=\"central\">{}</text>", esc(label));
    s
}

/// The picture's caption strips and what lies over the view, as one SVG
/// document `view_w` CSS pixels wide (the view is `view_w` × `view_h`), with
/// the window of the view left open (nothing is painted there but the north
/// arrow, the scale bar and the credits). Returns the document, its width and
/// height, and the window.
pub fn picture_svg(c: &Caption, view_w: f64, view_h: f64) -> (String, f64, f64, Window) {
    let w = view_w.max(240.0);
    let text_w = w - 2.0 * MARGIN;
    let mut top = String::with_capacity(4 * 1024);
    // ---- the strip above the view
    let mut y: f64 = 24.0;
    let title_size = if text_w < CHAR_EM * 17.0 * c.title.chars().count() as f64 { 14.5 } else { 17.0 };
    for line in wrap(&c.title, per_line(text_w, title_size)) {
        let _ = write!(top, "<text x=\"{MARGIN}\" y=\"{y}\" font-size=\"{title_size}\" font-weight=\"650\" fill=\"{INK}\">{}</text>", esc(&line));
        y += title_size + 4.0;
    }
    y += 6.0;
    // « end of YEAR » on the left, the number on the right
    let _ = write!(
        top,
        "<text x=\"{MARGIN}\" y=\"{y}\" font-size=\"21\" font-weight=\"650\" fill=\"{INK}\"><tspan font-size=\"13\" font-weight=\"400\" fill=\"{MUTED}\">{} </tspan>{}</text>",
        esc(&c.end_of),
        esc(&c.year)
    );
    let _ = write!(top, "<text x=\"{:.1}\" y=\"{y}\" font-size=\"21\" font-weight=\"650\" fill=\"{INK}\" text-anchor=\"end\">{}</text>", w - MARGIN, esc(&c.count));
    for line in wrap(&c.count_label, per_line(text_w, 11.5)) {
        y += 15.0;
        let _ = write!(top, "<text x=\"{:.1}\" y=\"{y}\" font-size=\"11.5\" fill=\"{MUTED}\" text-anchor=\"end\">{}</text>", w - MARGIN, esc(&line));
    }
    y += 4.0;
    for line in wrap(&c.status, per_line(text_w, 12.0)) {
        y += 16.0;
        let _ = write!(top, "<text x=\"{MARGIN}\" y=\"{y}\" font-size=\"12\" fill=\"{INK}\">{}</text>", esc(&line));
    }
    let top_h = (y + 12.0).ceil();

    // ---- the strip under the view
    let mut bottom = String::with_capacity(4 * 1024);
    let mut y: f64 = 19.0;
    for line in wrap(&c.legend_title, per_line(text_w, 12.0)) {
        let _ = write!(bottom, "<text x=\"{MARGIN}\" y=\"{y}\" font-size=\"12\" font-weight=\"600\" fill=\"{INK}\">{}</text>", esc(&line));
        y += 16.0;
    }
    // the samples: as many to a row as fit; a long label has a row of its own, on several lines
    let mut x = MARGIN;
    let mut row_used = false;
    for item in &c.swatches {
        let (sample_w, gap) = (if item.square { 13.0 } else { 9.0 }, 6.0);
        let lines = wrap(&item.label, per_line(text_w - sample_w - gap, 12.0));
        let width = sample_w + gap + lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64 * CHAR_EM * 12.0 + 14.0;
        if row_used && (x + width > w - MARGIN || lines.len() > 1) {
            x = MARGIN;
            y += 17.0;
        }
        // a thin light ring, then a thin dark line, as on the page
        let colour = safe_colour(&item.colour);
        if item.square {
            let _ = write!(bottom, "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"17\" height=\"13\" rx=\"3.5\" fill=\"#222222\" fill-opacity=\"0.62\"/><rect x=\"{:.1}\" y=\"{:.1}\" width=\"15\" height=\"11\" rx=\"2.8\" fill=\"#ffffff\"/><rect x=\"{:.1}\" y=\"{:.1}\" width=\"13\" height=\"9\" rx=\"2\" fill=\"{colour}\"/>", x - 2.0, y - 10.5, x - 1.0, y - 9.5, x, y - 8.5);
        } else {
            let (cx, cy) = (x + 4.5, y - 4.0);
            let _ = write!(bottom, "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"6.5\" fill=\"#222222\" fill-opacity=\"0.62\"/><circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"5.5\" fill=\"#ffffff\"/><circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"4.5\" fill=\"{colour}\"/>");
        }
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                y += 15.0;
            }
            let _ = write!(bottom, "<text x=\"{:.1}\" y=\"{y}\" font-size=\"12\" fill=\"{INK}\">{}</text>", x + sample_w + gap, esc(line));
        }
        if lines.len() > 1 {
            x = MARGIN;
            y += 17.0;
            row_used = false;
        } else {
            x += width;
            row_used = true;
        }
    }
    if row_used {
        y += 17.0;
    }
    for note in &c.notes {
        for line in wrap(note, per_line(text_w, 11.5)) {
            let _ = write!(bottom, "<text x=\"{MARGIN}\" y=\"{y}\" font-size=\"11.5\" fill=\"{MUTED}\">{}</text>", esc(&line));
            y += 15.0;
        }
        y += 1.0;
    }
    y += 5.0;
    for line in wrap(&c.signature, per_line(text_w, 11.0)) {
        let _ = write!(bottom, "<text x=\"{MARGIN}\" y=\"{y}\" font-size=\"11\" fill=\"{MUTED}\" letter-spacing=\"0.2\">{}</text>", esc(&line));
        y += 14.0;
    }
    let bottom_h = (y - 14.0 + 12.0).ceil();

    // ---- over the view: the north arrow, the scale bar, the credits
    let window = Window { x: 0.0, y: top_h, w, h: view_h };
    let mut over = String::with_capacity(2 * 1024);
    let (nx, ny) = (w - 28.0, top_h + 28.0);
    let _ = write!(over, "<g transform=\"translate({nx:.1} {ny:.1})\"><circle r=\"20\" fill=\"#ffffff\" fill-opacity=\"0.8\"/>{}</g>", north_arrow_svg(c.north, c.east, &c.north_label, c.north_ring));
    let base = top_h + view_h - 8.0;
    let credits_right = w - 6.0;
    let mut credits_w = (w * 0.7).min(560.0);
    if let Some((px, label)) = &c.scale_bar {
        let plate_w = px + 14.0 + label.chars().count() as f64 * CHAR_EM * 11.5 + 12.0;
        let _ = write!(over, "<rect x=\"8\" y=\"{:.1}\" width=\"{plate_w:.1}\" height=\"22\" rx=\"3\" fill=\"#ffffff\" fill-opacity=\"0.85\"/>", base - 22.0);
        // the bar: a line with its two ends turned up, as on the page
        let (x0, yb) = (15.0, base - 7.5);
        let _ = write!(over, "<path d=\"M {x0:.1} {:.1} V {yb:.1} H {:.1} V {:.1}\" fill=\"none\" stroke=\"{DARK}\" stroke-width=\"1.5\"/>", yb - 5.0, x0 + px, yb - 5.0);
        let _ = write!(over, "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11.5\" fill=\"{INK}\">{}</text>", x0 + px + 7.0, base - 7.0, esc(label));
        // the credits keep clear of the plate
        credits_w = credits_w.min(w - plate_w - 26.0).max(120.0);
    }
    if let Some(credits) = &c.credits {
        let lines = wrap(credits, per_line(credits_w - 12.0, 10.0));
        let widest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64 * CHAR_EM * 10.0 + 12.0;
        let height = lines.len() as f64 * 12.5 + 5.0;
        let _ = write!(over, "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{widest:.1}\" height=\"{height:.1}\" rx=\"3\" fill=\"#ffffff\" fill-opacity=\"0.82\"/>", credits_right - widest, base + 4.0 - height);
        for (i, line) in lines.iter().enumerate() {
            let ly = base + 4.0 - height + 11.5 + i as f64 * 12.5;
            let _ = write!(over, "<text x=\"{:.1}\" y=\"{ly:.1}\" font-size=\"10\" fill=\"{MUTED}\" text-anchor=\"end\">{}</text>", credits_right - 6.0, esc(line));
        }
    }

    let h = top_h + view_h + bottom_h;
    let doc = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" font-family=\"system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif\"><rect width=\"{w}\" height=\"{top_h}\" fill=\"#ffffff\"/>{top}<rect x=\"0\" y=\"{:.1}\" width=\"{w}\" height=\"{bottom_h}\" fill=\"#ffffff\"/><g transform=\"translate(0 {:.1})\">{bottom}</g><rect x=\"0\" y=\"{top_h}\" width=\"{w}\" height=\"1\" fill=\"#cfcfcf\"/><rect x=\"0\" y=\"{:.1}\" width=\"{w}\" height=\"1\" fill=\"#cfcfcf\"/>{over}</svg>",
        top_h + view_h,
        top_h + view_h,
        top_h + view_h - 1.0
    );
    (doc, w, h, window)
}

/// The name of the file a picture is saved as.
pub fn file_name(density: bool, year: i32) -> String {
    format!("cars-in-greater-montreal_{}_{year}.png", if density { "density" } else { "map" })
}

/// The picture is at the canvas's own device pixels, unless its longer side
/// would then pass `limit` pixels: the number of pixels of the picture for a
/// CSS pixel of the document.
pub fn pixel_scale(w: f64, h: f64, dpr: f64, limit: f64) -> f64 {
    let long = w.max(h).max(1.0);
    dpr.min(limit / long)
}

/// The longest side of a picture, in pixels.
pub const LONG_SIDE_PX: f64 = 4096.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::camera::MAP_TURN_DEG;
    use crate::map::oblique::Oblique;

    fn caption() -> Caption {
        Caption {
            title: "Cars in Greater Montréal, 1899–2025".into(),
            end_of: "end of".into(),
            year: "1958".into(),
            count: "441,461".into(),
            count_label: "what is counted · the territory".into(),
            status: "A status line that is long enough to be cut into several lines when the picture is as narrow as a phone held upright, which it is in one of the two cases of this test.".into(),
            legend_title: "one dot = one vehicle".into(),
            swatches: vec![
                Swatch { colour: "#1b3a6b".into(), label: "a first class".into(), square: false },
                Swatch { colour: "#f47230".into(), label: "a second <class>".into(), square: false },
                Swatch { colour: "not a colour".into(), label: "a third & last".into(), square: false },
            ],
            notes: vec!["a period line".into(), "the position of a dot is an illustration".into()],
            signature: "OpenMobilityData MTL · version 2026-12-13-00-00-00".into(),
            north_label: "N".into(),
            north: Oblique::FLAT.north_on_screen(MAP_TURN_DEG),
            east: Oblique::FLAT.east_on_screen(MAP_TURN_DEG),
            north_ring: false,
            scale_bar: Some((92.5, "10 km".into())),
            credits: Some("map data © OpenStreetMap contributors".into()),
        }
    }

    /// The texts of a document, in order.
    fn texts(doc: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = doc;
        while let Some(i) = rest.find("<text") {
            let after = &rest[i..];
            let open = after.find('>').unwrap();
            let close = after.find("</text>").unwrap();
            // without the elements inside (the small « end of »)
            let inner = &after[open + 1..close];
            let mut plain = String::new();
            let mut in_tag = false;
            for ch in inner.chars() {
                match ch {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    c if !in_tag => plain.push(c),
                    _ => {}
                }
            }
            out.push(plain.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\""));
            rest = &after[close + 7..];
        }
        out
    }

    #[test]
    fn the_picture_carries_every_line() {
        for (view_w, view_h) in [(1234.0, 840.0), (390.0, 353.0)] {
            let c = caption();
            let (doc, w, h, window) = picture_svg(&c, view_w, view_h);
            assert_eq!(w, view_w);
            assert_eq!((window.x, window.w, window.h), (0.0, view_w, view_h));
            assert!(window.y > 60.0 && h > window.y + view_h + 60.0, "the strips have a height: {window:?}, {h}");
            assert!(doc.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\"") && doc.ends_with("</svg>"));
            let all = texts(&doc);
            let joined = all.join(" ");
            for wanted in [c.title.as_str(), c.count.as_str(), c.count_label.as_str(), c.legend_title.as_str(), c.signature.as_str(), "a second <class>", "a third & last", "a period line", "the position of a dot is an illustration", "10 km", "N"] {
                assert!(all.iter().any(|t| t == wanted) || joined.contains(wanted), "« {wanted} » is not in the picture {view_w} wide");
            }
            assert!(all.iter().any(|t| t == "end of 1958"));
            // the status line, whole, on as many lines as it takes
            for word in c.status.split(' ') {
                assert!(joined.contains(word));
            }
            let status_lines = all.iter().filter(|t| c.status.contains(t.as_str()) && t.len() > 20).count();
            assert!(if view_w < 500.0 { status_lines >= 3 } else { status_lines >= 1 });
            assert!(joined.contains("OpenStreetMap contributors"));
            // nothing is painted over the window but the arrow's disc, the two plates and the two rules
            assert_eq!(doc.matches("fill=\"#ffffff\"/>").count() - doc.matches("r=\"5.5\" fill=\"#ffffff\"/>").count(), 2, "two white strips");
            // a colour that is not one is not written into the document
            assert!(!doc.contains("not a colour"));
            // no line is longer than the picture is wide, by the width a character is taken to have
            for t in &all {
                assert!(t.chars().count() as f64 * CHAR_EM * 10.0 <= view_w, "« {t} » is too long for {view_w}");
            }
            println!("picture {view_w} x {view_h}: the document is {w} x {h}; the view's window at y {}; {} texts", window.y, all.len());
        }
        // without a scale bar and without credits (the density view)
        let mut c = caption();
        (c.scale_bar, c.credits, c.north_ring) = (None, None, true);
        let (doc, ..) = picture_svg(&c, 800.0, 600.0);
        assert!(!doc.contains("10 km") && !doc.contains("OpenStreetMap"));
        assert!(doc.contains("<circle r=\"14\""));
    }

    #[test]
    fn the_north_arrow_follows_the_view() {
        // on the flat map: the map of dots' own arrow, turned by the map's turn
        let flat = north_arrow_svg(Oblique::FLAT.north_on_screen(MAP_TURN_DEG), Oblique::FLAT.east_on_screen(MAP_TURN_DEG), "N", false);
        let (s, c) = (MAP_TURN_DEG.to_radians().sin(), MAP_TURN_DEG.to_radians().cos());
        assert!(flat.contains(&format!("matrix({c:.4} {s:.4} {:.4} {c:.4} 0 0)", -s)), "{flat}");
        assert!(!flat.contains("<circle"));
        // seen from the other side the arrow points down and to the left, and it is shortened
        let view = Oblique::new(180.0, 30.0);
        let (n, e) = (view.north_on_screen(MAP_TURN_DEG), view.east_on_screen(MAP_TURN_DEG));
        let turned = north_arrow_svg(n, e, "N", true);
        assert!(n.0 < 0.0 && n.1 < 0.0 && n.0.hypot(n.1) < 1.0);
        assert!(turned.contains("<circle r=\"14\""));
        // the letter stays inside the disc
        for az in [0.0, 60.0, 135.0, 200.0, 290.0] {
            for el in [20.0, 50.0, 80.0] {
                let v = Oblique::new(az, el);
                let svg = north_arrow_svg(v.north_on_screen(MAP_TURN_DEG), v.east_on_screen(MAP_TURN_DEG), "N", true);
                let at = svg.find("<text x=\"").unwrap() + 9;
                let x: f64 = svg[at..].split('"').next().unwrap().parse().unwrap();
                let at = svg.find("\" y=\"").unwrap() + 5;
                let y: f64 = svg[at..].split('"').next().unwrap().parse().unwrap();
                assert!(x.hypot(y) <= 15.6, "direction {az}, angle {el}: the letter at {x}, {y}");
            }
        }
    }

    #[test]
    fn names_and_sizes() {
        assert_eq!(file_name(false, 1958), "cars-in-greater-montreal_map_1958.png");
        assert_eq!(file_name(true, 2025), "cars-in-greater-montreal_density_2025.png");
        // at the canvas's device pixels, up to the limit on the longer side
        assert_eq!(pixel_scale(1234.0, 1100.0, 1.0, LONG_SIDE_PX), 1.0);
        assert_eq!(pixel_scale(1234.0, 1100.0, 2.0, LONG_SIDE_PX), 2.0);
        assert_eq!(pixel_scale(390.0, 600.0, 3.0, LONG_SIDE_PX), 3.0);
        let k = pixel_scale(2400.0, 1500.0, 2.0, LONG_SIDE_PX);
        assert!((2400.0 * k - 4096.0).abs() < 1e-9 && k < 2.0);
    }
}
