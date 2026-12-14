//! Road and place names for the Map tab: where each name goes on the screen.
//!
//! No web dependency here: plain geometry, tested natively. The page gives
//! the camera, the free area, the rectangles of the panels and a function
//! that measures a text; this gives back the names to draw, each as one or
//! several runs of text (a run has a place and an angle). The names
//! themselves are never changed: they are the strings of `roads.json`.
//!
//! The rules:
//! - place names first (they are few): the 82 municipalities at wide and
//!   middle scales, the larger ones only at the widest views and the others
//!   as one zooms in (`municipal_names_at`); the 19 boroughs of Montréal
//!   from about 40 m a pixel;
//! - road names from about 6 m a pixel, in the file's order (by class, the
//!   longest first), as many as the scale allows; a name is set along its
//!   road, on a stretch of it that is on the screen; along a line nearer
//!   horizontal than vertical it reads from left to right, along a line
//!   nearer vertical it reads from the bottom of the screen upward
//!   (`reading_angle`); the rule is the screen's, not the north's;
//! - a name already placed within 800 m is not placed again (a divided
//!   boulevard is two roads of the same name);
//! - no name overlaps another, a panel, or the edge of the free area.

use std::collections::HashMap;

use super::camera::{to_world, Camera, Viewport};
use crate::data::types::{decode_points, Roads};

/// The roads are drawn below these scales, in metres a CSS pixel: trunk and
/// primary roads; secondary roads; tertiary roads.
/// (Each a little above its round number, so that a view at 25, 12 or 6 m a
/// pixel shows what « from about 25, 12, 6 » promises.)
pub const ROADS_BELOW: f64 = 25.5;
pub const SECONDARY_BELOW: f64 = 12.5;
pub const TERTIARY_BELOW: f64 = 6.5;
/// Road names are set below this scale.
pub const ROAD_NAMES_BELOW: f64 = 6.5;
/// The boroughs' names below this scale; the municipalities' from this scale up.
pub const BOROUGHS_BELOW: f64 = 40.5;
pub const MUNICIPALITIES_FROM: f64 = 6.5;
/// How many of the 82 municipalities may be named at a scale (metres a CSS
/// pixel), counted from the largest by its vehicles of the last year the
/// public table has: the larger ones only at the widest views, the others as
/// one zooms in, all 82 well before the road names appear.
pub const MUNICIPAL_NAMES: [(f64, usize); 3] = [(70.0, 12), (45.0, 24), (28.0, 45)];

pub fn municipal_names_at(scale: f64) -> usize {
    MUNICIPAL_NAMES.iter().find(|(from, _)| scale >= *from).map(|(_, n)| *n).unwrap_or(usize::MAX)
}

/// A name is not placed again within this distance, in metres.
pub const SAME_NAME_M: f64 = 800.0;
/// A place name longer than this many characters is set on two lines.
const WRAP_OVER: usize = 18;

/// A road, ready for the screen: its lines in world coordinates.
pub struct RoadGeom {
    pub name: String,
    /// 0 trunk, 1 primary, 2 secondary, 3 tertiary.
    pub class: u8,
    pub length_m: u32,
    pub lines: Vec<Vec<(f32, f32)>>,
    /// The same lines joined end to end where they meet and run on (a
    /// road's lines end wherever three of its ways meet): the names are set
    /// along these.
    pub chains: Vec<Vec<(f32, f32)>>,
    /// x0, y0, x1, y1 in world coordinates.
    pub bounds: [f32; 4],
}

/// Join lines end to end: a line is continued by the line that starts or
/// ends where it ends and turns the least (by less than 50°).
fn chain(lines: &[Vec<(f32, f32)>]) -> Vec<Vec<(f32, f32)>> {
    let key = |p: (f32, f32)| (p.0.round() as i32, p.1.round() as i32);
    let mut ends: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, l) in lines.iter().enumerate() {
        if l.len() < 2 {
            continue;
        }
        ends.entry(key(l[0])).or_default().push(i);
        ends.entry(key(l[l.len() - 1])).or_default().push(i);
    }
    let heading = |a: (f32, f32), b: (f32, f32)| (b.1 - a.1).atan2(b.0 - a.0);
    let turn = |a: f32, b: f32| {
        let d = (b - a).rem_euclid(std::f32::consts::TAU);
        d.min(std::f32::consts::TAU - d)
    };
    let mut used = vec![false; lines.len()];
    let mut out = Vec::new();
    for start in 0..lines.len() {
        if used[start] || lines[start].len() < 2 {
            continue;
        }
        used[start] = true;
        let mut pts = lines[start].clone();
        // grow at the tail, then turn the chain round and grow at what was its head
        for _ in 0..2 {
            loop {
                let n = pts.len();
                let (tail, dir) = (pts[n - 1], heading(pts[n - 2], pts[n - 1]));
                let mut best: Option<(f32, usize, bool)> = None;
                for &i in ends.get(&key(tail)).map(Vec::as_slice).unwrap_or(&[]) {
                    if used[i] {
                        continue;
                    }
                    let l = &lines[i];
                    for reversed in [false, true] {
                        let (a, b) = if reversed { (l[l.len() - 1], l[l.len() - 2]) } else { (l[0], l[1]) };
                        if key(a) != key(tail) {
                            continue;
                        }
                        let t = turn(dir, heading(a, b));
                        if t < 0.87 && best.is_none_or(|(bt, _, _)| t < bt) {
                            best = Some((t, i, reversed));
                        }
                    }
                }
                let Some((_, i, reversed)) = best else {
                    break;
                };
                used[i] = true;
                if reversed {
                    pts.extend(lines[i].iter().rev().skip(1));
                } else {
                    pts.extend(lines[i].iter().skip(1));
                }
            }
            pts.reverse();
        }
        out.push(pts);
    }
    out
}

pub struct PlaceGeom {
    pub name: String,
    pub code: String,
    pub wx: f32,
    pub wy: f32,
    /// The order in which the places are tried: the lowest first.
    pub rank: u32,
}

/// What the labels are made from.
pub struct LabelData {
    pub roads: Vec<RoadGeom>,
    pub municipalities: Vec<PlaceGeom>,
    pub boroughs: Vec<PlaceGeom>,
}

/// The index of a class name in the file's order; `None` for another word.
pub fn class_index(class: &str) -> Option<u8> {
    ["trunk", "primary", "secondary", "tertiary"].iter().position(|c| *c == class).map(|i| i as u8)
}

impl LabelData {
    pub fn new(roads: &Roads) -> LabelData {
        let world = |p: &[i32; 2]| {
            let (wx, wy) = to_world(p[0] as f64, p[1] as f64);
            (wx as f32, wy as f32)
        };
        let road_geoms = roads
            .roads
            .iter()
            .filter_map(|r| {
                let class = class_index(&r.class)?;
                let lines: Vec<Vec<(f32, f32)>> = r
                    .lines
                    .iter()
                    .map(|l| {
                        decode_points(l)
                            .into_iter()
                            .map(|(x, y)| {
                                let (wx, wy) = to_world(x, y);
                                (wx as f32, wy as f32)
                            })
                            .collect()
                    })
                    .collect();
                let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
                for &(x, y) in lines.iter().flatten() {
                    b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                }
                let chains = if r.name.is_empty() { Vec::new() } else { chain(&lines) };
                Some(RoadGeom { name: r.name.clone(), class, length_m: r.length_m, lines, chains, bounds: b })
            })
            .collect();
        let municipalities = roads
            .places
            .municipalities
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let (wx, wy) = world(&m.point);
                PlaceGeom { name: m.name.clone(), code: m.code.clone(), wx, wy, rank: i as u32 }
            })
            .collect();
        let boroughs = roads
            .places
            .boroughs
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let (wx, wy) = world(&b.point);
                PlaceGeom { name: b.name.clone(), code: String::new(), wx, wy, rank: i as u32 }
            })
            .collect();
        LabelData { roads: road_geoms, municipalities, boroughs }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    Road,
    Municipality,
    Borough,
}

impl Style {
    /// The size of the type, in CSS pixels, at a scale.
    pub fn font_px(self, scale: f64) -> f32 {
        match self {
            Style::Road => 11.5,
            Style::Municipality => {
                if scale >= 60.0 {
                    11.0
                } else {
                    12.5
                }
            }
            Style::Borough => 11.0,
        }
    }
}

/// A piece of a name: a text set at a point (its middle), turned by an
/// angle (radians, clockwise on the screen).
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub style: Style,
    pub name: String,
    pub runs: Vec<Run>,
    /// The discs the name covers on the screen (x, y, radius), for the test
    /// of overlap.
    pub discs: Vec<(f32, f32, f32)>,
    /// The middle of the name, in world coordinates.
    pub world: (f32, f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    fn holds_disc(&self, d: &(f32, f32, f32)) -> bool {
        d.0 - d.2 >= self.x0 && d.0 + d.2 <= self.x1 && d.1 - d.2 >= self.y0 && d.1 + d.2 <= self.y1
    }

    fn touches_disc(&self, d: &(f32, f32, f32)) -> bool {
        let (nx, ny) = (d.0.clamp(self.x0, self.x1), d.1.clamp(self.y0, self.y1));
        (d.0 - nx).powi(2) + (d.1 - ny).powi(2) < d.2 * d.2
    }
}

/// The discs already taken, in squares of the screen for a quick look-up.
struct Taken {
    cell: f32,
    cols: i32,
    rows: i32,
    buckets: Vec<Vec<(f32, f32, f32)>>,
}

impl Taken {
    fn new(w: f32, h: f32) -> Taken {
        let cell = 40.0;
        let (cols, rows) = ((w / cell).ceil() as i32 + 1, (h / cell).ceil() as i32 + 1);
        Taken { cell, cols, rows, buckets: vec![Vec::new(); (cols * rows) as usize] }
    }

    fn range(&self, d: &(f32, f32, f32), pad: f32) -> (i32, i32, i32, i32) {
        let r = d.2 + pad;
        (
            (((d.0 - r) / self.cell).floor() as i32).clamp(0, self.cols - 1),
            (((d.1 - r) / self.cell).floor() as i32).clamp(0, self.rows - 1),
            (((d.0 + r) / self.cell).floor() as i32).clamp(0, self.cols - 1),
            (((d.1 + r) / self.cell).floor() as i32).clamp(0, self.rows - 1),
        )
    }

    fn free(&self, discs: &[(f32, f32, f32)], gap: f32) -> bool {
        // the largest disc kept is smaller than a square: looking one square around is enough
        for d in discs {
            let (c0, r0, c1, r1) = self.range(d, gap + self.cell * 0.5);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    for o in &self.buckets[(r * self.cols + c) as usize] {
                        let reach = d.2 + o.2 + gap;
                        if (d.0 - o.0).powi(2) + (d.1 - o.1).powi(2) < reach * reach {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    fn add(&mut self, discs: &[(f32, f32, f32)]) {
        for d in discs {
            let c = ((d.0 / self.cell).floor() as i32).clamp(0, self.cols - 1);
            let r = ((d.1 / self.cell).floor() as i32).clamp(0, self.rows - 1);
            self.buckets[(r * self.cols + c) as usize].push(*d);
        }
    }
}

/// How many road names a view may carry: more as one zooms in.
pub fn road_names_budget(scale: f64, area_px: f64) -> usize {
    if scale >= ROAD_NAMES_BELOW {
        return 0;
    }
    // about one name for 180 × 110 pixels at the closest view, a third of that at 6 m a pixel
    let closeness = ((ROAD_NAMES_BELOW / scale).ln() / (ROAD_NAMES_BELOW / super::camera::CLOSEST_M_PER_PX).ln()).clamp(0.0, 1.0);
    let per_name = 60_000.0 - 40_000.0 * closeness;
    ((area_px / per_name).round() as usize).clamp(4, 90)
}

/// The shortest road that gets a name at a scale, in metres.
pub fn shortest_named_road_m(scale: f64) -> u32 {
    if scale >= 4.5 {
        3000
    } else if scale >= 3.0 {
        1000
    } else {
        0
    }
}

/// A place name on one line or two: a long name is cut after the dash, the
/// hyphen or the space nearest its middle (an en dash first, where the name
/// has one). The characters are those of the name.
pub fn wrap_place(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= WRAP_OVER {
        return vec![name.to_string()];
    }
    let mid = chars.len() as f32 / 2.0;
    let best = |wanted: &dyn Fn(char) -> bool| {
        chars
            .iter()
            .enumerate()
            .filter(|(i, c)| wanted(**c) && *i > 2 && *i + 3 < chars.len())
            .min_by(|a, b| ((a.0 as f32 + 0.5 - mid).abs()).partial_cmp(&(b.0 as f32 + 0.5 - mid).abs()).unwrap())
            .map(|(i, _)| i)
    };
    let Some(at) = best(&|c| c == '–').or_else(|| best(&|c| c == '-' || c == ' ')) else {
        return vec![name.to_string()];
    };
    let first: String = if chars[at] == ' ' { chars[..at].iter().collect() } else { chars[..=at].iter().collect() };
    let second: String = chars[at + 1..].iter().collect();
    vec![first, second]
}

/// Cut a line of screen points at a rectangle: the pieces that lie inside.
fn clip(points: &[(f32, f32)], r: &Rect) -> Vec<Vec<(f32, f32)>> {
    let mut pieces: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut current: Vec<(f32, f32)> = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        let mut inside = true;
        for (p, q) in [(-dx, a.0 - r.x0), (dx, r.x1 - a.0), (-dy, a.1 - r.y0), (dy, r.y1 - a.1)] {
            if p == 0.0 {
                if q < 0.0 {
                    inside = false;
                }
            } else {
                let t = q / p;
                if p < 0.0 {
                    t0 = t0.max(t);
                } else {
                    t1 = t1.min(t);
                }
            }
        }
        if !inside || t0 >= t1 {
            if current.len() > 1 {
                pieces.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
            continue;
        }
        let (p0, p1) = ((a.0 + dx * t0, a.1 + dy * t0), (a.0 + dx * t1, a.1 + dy * t1));
        if current.is_empty() || t0 > 0.0 {
            if current.len() > 1 {
                pieces.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
            current.push(p0);
        }
        current.push(p1);
        if t1 < 1.0 {
            pieces.push(std::mem::take(&mut current));
        }
    }
    if current.len() > 1 {
        pieces.push(current);
    }
    pieces
}

/// A line with the length run at each of its points.
struct Path<'a> {
    pts: &'a [(f32, f32)],
    cum: Vec<f32>,
}

impl<'a> Path<'a> {
    fn new(pts: &'a [(f32, f32)]) -> Path<'a> {
        let mut cum = Vec::with_capacity(pts.len());
        let mut s = 0.0;
        cum.push(0.0);
        for pair in pts.windows(2) {
            s += ((pair[1].0 - pair[0].0).powi(2) + (pair[1].1 - pair[0].1).powi(2)).sqrt();
            cum.push(s);
        }
        Path { pts, cum }
    }

    fn len(&self) -> f32 {
        *self.cum.last().unwrap_or(&0.0)
    }

    /// The point at the length `s` along the line.
    fn at(&self, s: f32) -> (f32, f32) {
        let s = s.clamp(0.0, self.len());
        let i = match self.cum.binary_search_by(|c| c.partial_cmp(&s).unwrap()) {
            Ok(i) => i.min(self.pts.len() - 2),
            Err(i) => i.saturating_sub(1).min(self.pts.len() - 2),
        };
        let seg = self.cum[i + 1] - self.cum[i];
        let t = if seg > 0.0 { (s - self.cum[i]) / seg } else { 0.0 };
        (self.pts[i].0 + (self.pts[i + 1].0 - self.pts[i].0) * t, self.pts[i].1 + (self.pts[i + 1].1 - self.pts[i].1) * t)
    }

    /// How far the line strays from the straight line between its points at
    /// `s0` and `s1`.
    fn stray(&self, s0: f32, s1: f32) -> f32 {
        let (a, b) = (self.at(s0), self.at(s1));
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        let mut worst = 0.0f32;
        for (i, p) in self.pts.iter().enumerate() {
            if self.cum[i] > s0 && self.cum[i] < s1 {
                worst = worst.max(((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / len);
            }
        }
        worst
    }
}

/// A line this near the vertical (in degrees from it) is read from the bottom
/// upward even where it leans to the left, the letters then lying up to this
/// much past the vertical; a line that leans further to the left is read
/// downward, from left to right, which keeps its letters upright.
pub const PAST_VERTICAL_DEG: f32 = 20.0;

/// The angle at which a name is set along a line of the screen that runs at
/// `angle` (radians, clockwise on the screen, in either sense of the line):
/// - a line nearer horizontal than vertical: read from left to right
///   (between −45° and 45°);
/// - a line nearer vertical than horizontal: read from the bottom of the
///   screen upward (−90° is straight up), where that leaves the letters no
///   more than `PAST_VERTICAL_DEG` past the vertical: between −90° −
///   `PAST_VERTICAL_DEG` and −45°;
/// - a steep line that leans further to the left (it runs down to the right,
///   between 45° and 90° − `PAST_VERTICAL_DEG`): read downward, from left to
///   right; read upward its letters would be upside down.
///
/// So a name is never upside down, and never read from the top downward
/// along a line within `PAST_VERTICAL_DEG` of the vertical.
pub fn reading_angle(angle: f32) -> f32 {
    let a = upright(angle);
    let steep_down = std::f32::consts::FRAC_PI_2 - PAST_VERTICAL_DEG.to_radians();
    if a >= steep_down - 1e-6 {
        a - std::f32::consts::PI
    } else {
        a
    }
}

/// An angle between −90° (not included) and 90°: text along it is not upside down.
fn upright(angle: f32) -> f32 {
    let mut a = angle;
    while a > std::f32::consts::FRAC_PI_2 {
        a -= std::f32::consts::PI;
    }
    while a <= -std::f32::consts::FRAC_PI_2 {
        a += std::f32::consts::PI;
    }
    a
}

/// A name along a line of the screen, between the lengths `s0` and `s0 +
/// width`: one straight run where the line is straight, one run a character
/// where it bends gently; `None` where it bends too much.
fn along(path: &Path, s0: f32, width: f32, name: &str, font: f32, measure: &mut dyn FnMut(Style, &str) -> f32) -> Option<(Vec<Run>, Vec<(f32, f32, f32)>)> {
    let (a, b) = (path.at(s0), path.at(s0 + width));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < width * 0.8 {
        return None;
    }
    let radius = font * 0.55;
    // the sense in which the name is read along this stretch
    let chord_angle = dy.atan2(dx);
    let read = reading_angle(chord_angle);
    if path.stray(s0, s0 + width) <= 1.6 {
        let angle = read;
        let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let n = ((width / (font * 0.7)).ceil() as usize).max(1);
        let (ux, uy) = (angle.cos(), angle.sin());
        let discs = (0..=n).map(|i| {
            let t = (i as f32 / n as f32 - 0.5) * (width - 2.0 * radius).max(0.0);
            (mx + ux * t, my + uy * t, radius)
        });
        return Some((vec![Run { text: name.to_string(), x: mx, y: my, angle }], discs.collect()));
    }
    // along a bend: a character at a time, in the sense the rule gives for the stretch as a whole
    let forward = (read - chord_angle).cos() > 0.0;
    // a character may lean this far from upright: past the vertical where the name is read upward
    let lean = if read.abs() > std::f32::consts::FRAC_PI_2 { 2.2 } else { 1.75 };
    let mut runs = Vec::new();
    let mut discs = Vec::new();
    let mut s = 0.0f32;
    let mut last: Option<f32> = None;
    let mut turned = 0.0f32;
    let mut buf = [0u8; 4];
    for ch in name.chars() {
        let w = measure(Style::Road, ch.encode_utf8(&mut buf));
        let (p0, p1) = if forward { (s0 + s, s0 + s + w) } else { (s0 + width - s, s0 + width - s - w) };
        let (q0, q1) = (path.at(p0), path.at(p1));
        let angle = (q1.1 - q0.1).atan2(q1.0 - q0.0);
        if angle.abs() > lean || (read < -0.8 && angle > 0.35) {
            return None; // a character would lie on its back, or a name read upward would turn downward
        }
        if let Some(prev) = last {
            let d = (angle - prev).abs();
            turned += d;
            if d > 0.3 || turned > 1.2 {
                return None;
            }
        }
        last = Some(angle);
        let (x, y) = ((q0.0 + q1.0) / 2.0, (q0.1 + q1.1) / 2.0);
        if ch != ' ' {
            runs.push(Run { text: ch.to_string(), x, y, angle });
        }
        discs.push((x, y, radius.max(w * 0.5)));
        s += w;
    }
    Some((runs, discs))
}

/// What became of the roads of a view, for the tests and the report.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RoadStats {
    /// The most road names the view may carry.
    pub budget: usize,
    /// Named roads in the view, long enough for the scale, looked at before the budget ran out.
    pub looked_at: usize,
    pub placed: usize,
    /// No stretch on the screen is long enough for the name.
    pub no_room: usize,
    /// The name is already set within 800 m.
    pub same_name_near: usize,
    /// Every place tried bends too much, or meets a name or a panel.
    pub no_free_place: usize,
}

/// Lay the names out for a view. `area` is the free part of the canvas (CSS
/// pixels); `obstacles` are the panels that lie over it; `measure` gives the
/// width of a text in a style, in CSS pixels.
pub fn layout(data: &LabelData, cam: &Camera, vp: &Viewport, area: &Rect, obstacles: &[Rect], measure: &mut dyn FnMut(Style, &str) -> f32) -> Vec<Label> {
    layout_with_stats(data, cam, vp, area, obstacles, measure).0
}

pub fn layout_with_stats(data: &LabelData, cam: &Camera, vp: &Viewport, area: &Rect, obstacles: &[Rect], measure: &mut dyn FnMut(Style, &str) -> f32) -> (Vec<Label>, RoadStats) {
    let mut out: Vec<Label> = Vec::new();
    let mut stats = RoadStats::default();
    let scale = cam.scale;
    let mut taken = Taken::new(vp.w as f32, vp.h as f32);
    let screen = |wx: f32, wy: f32| (((wx as f64 - cam.cx) / scale + vp.w / 2.0) as f32, (vp.h / 2.0 - (wy as f64 - cam.cy) / scale) as f32);
    let clear = |discs: &[(f32, f32, f32)], taken: &Taken, gap: f32| discs.iter().all(|d| area.holds_disc(d) && !obstacles.iter().any(|o| o.touches_disc(d))) && taken.free(discs, gap);

    // ---- the places
    let mut places: Vec<(Style, &PlaceGeom)> = Vec::new();
    if scale < BOROUGHS_BELOW {
        places.extend(data.boroughs.iter().map(|p| (Style::Borough, p)));
    }
    if scale >= MUNICIPALITIES_FROM {
        let mut ms: Vec<&PlaceGeom> = data.municipalities.iter().collect();
        ms.sort_by_key(|p| p.rank);
        // the larger ones only at the widest views; where the boroughs are named, the municipalities come after them
        places.extend(ms.into_iter().take(municipal_names_at(scale)).map(|p| (Style::Municipality, p)));
    }
    if scale >= BOROUGHS_BELOW {
        places.sort_by_key(|(_, p)| p.rank);
    }
    for (style, place) in places {
        let (px, py) = screen(place.wx, place.wy);
        if px < area.x0 || px > area.x1 || py < area.y0 || py > area.y1 {
            continue;
        }
        let font = style.font_px(scale);
        let lines = wrap_place(&place.name);
        let line_h = font * 1.12;
        let mut runs = Vec::new();
        let mut discs = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let w = measure(style, line);
            let y = py + (i as f32 - (lines.len() as f32 - 1.0) / 2.0) * line_h;
            let radius = font * 0.6;
            let n = ((w / (font * 0.8)).ceil() as usize).max(1);
            for k in 0..=n {
                let t = (k as f32 / n as f32 - 0.5) * (w - 2.0 * radius).max(0.0);
                discs.push((px + t, y, radius));
            }
            runs.push(Run { text: line.clone(), x: px, y, angle: 0.0 });
        }
        if clear(&discs, &taken, 4.0) {
            taken.add(&discs);
            out.push(Label { style, name: place.name.clone(), runs, discs, world: (place.wx, place.wy) });
        }
    }

    // ---- the roads
    let budget = road_names_budget(scale, ((area.x1 - area.x0) * (area.y1 - area.y0)) as f64);
    stats.budget = budget;
    if budget == 0 {
        return (out, stats);
    }
    let shortest = shortest_named_road_m(scale);
    let view = cam.view(vp);
    let font = Style::Road.font_px(scale);
    let inner = Rect { x0: area.x0 + 4.0, y0: area.y0 + 4.0, x1: area.x1 - 4.0, y1: area.y1 - 4.0 };
    let mut placed_names: HashMap<&str, Vec<(f32, f32)>> = HashMap::new();
    let mut n_roads = 0usize;
    for road in &data.roads {
        if n_roads >= budget {
            break;
        }
        if road.name.is_empty() || road.length_m < shortest {
            continue;
        }
        let b = road.bounds;
        if (b[2] as f64) < view.x0 || (b[0] as f64) > view.x1 || (b[3] as f64) < view.y0 || (b[1] as f64) > view.y1 {
            continue;
        }
        stats.looked_at += 1;
        let width = measure(Style::Road, &road.name);
        let need = width + font;
        // the stretches of the road on the screen, the longest first
        let mut pieces: Vec<Vec<(f32, f32)>> = Vec::new();
        for line in &road.chains {
            let pts: Vec<(f32, f32)> = line.iter().map(|&(wx, wy)| screen(wx, wy)).collect();
            pieces.extend(clip(&pts, &inner));
        }
        let mut paths: Vec<Path> = pieces.iter().map(|p| Path::new(p)).filter(|p| p.len() >= need).collect();
        paths.sort_by(|a, b| b.len().partial_cmp(&a.len()).unwrap());
        let near = |world: (f32, f32), placed: &HashMap<&str, Vec<(f32, f32)>>| {
            placed.get(road.name.as_str()).is_some_and(|v| v.iter().any(|p| ((p.0 - world.0) as f64).hypot((p.1 - world.1) as f64) < SAME_NAME_M))
        };
        if paths.is_empty() {
            stats.no_room += 1;
            continue;
        }
        let mut done = false;
        let mut near_same = false;
        'paths: for path in paths.iter().take(3) {
            let room = path.len() - need;
            // the middle of the stretch first, then towards its ends
            for f in [0.5f32, 0.3, 0.7, 0.15, 0.85] {
                let s0 = font * 0.5 + room * f;
                let mid = path.at(s0 + width / 2.0);
                let world = ((cam.cx + (mid.0 as f64 - vp.w / 2.0) * scale) as f32, (cam.cy - (mid.1 as f64 - vp.h / 2.0) * scale) as f32);
                if near(world, &placed_names) {
                    // this name is already set close by: nowhere on this road is tried again
                    near_same = true;
                    break 'paths;
                }
                let Some((runs, discs)) = along(path, s0, width, &road.name, font, measure) else {
                    continue;
                };
                if !clear(&discs, &taken, 3.0) {
                    continue;
                }
                taken.add(&discs);
                placed_names.entry(road.name.as_str()).or_default().push(world);
                out.push(Label { style: Style::Road, name: road.name.clone(), runs, discs, world });
                n_roads += 1;
                done = true;
                break 'paths;
            }
        }
        if near_same {
            stats.same_name_near += 1;
        } else if !done {
            stats.no_free_place += 1;
        }
    }
    stats.placed = n_roads;
    (out, stats)
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::camera::{Camera, Viewport};
    use std::path::PathBuf;

    fn data() -> (Roads, LabelData) {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", "roads.json"].iter().collect();
        let roads: Roads = serde_json::from_slice(&std::fs::read(&path).unwrap()).expect("roads.json parses");
        let geoms = LabelData::new(&roads);
        (roads, geoms)
    }

    /// A measure of text for the tests: so many pixels a character.
    fn measure(style: Style, text: &str) -> f32 {
        text.chars().count() as f32 * if style == Style::Road { 6.2 } else { 6.8 }
    }

    #[test]
    fn the_roads_file_parses() {
        let (roads, geoms) = data();
        assert_eq!(roads.roads.len(), geoms.roads.len(), "every class is one of the four");
        assert_eq!(roads.places.municipalities.len(), 82);
        assert_eq!(roads.places.boroughs.len(), 19);
        assert_eq!(roads.credit.roads, "map data © OpenStreetMap contributors (ODbL)");
        assert!(roads.credit.boroughs.starts_with("Ville de Montréal"));
        // the six compound names carry an en dash; the City file's spelling is kept beside
        let dashed: Vec<&str> = roads.places.boroughs.iter().filter(|b| b.name != b.name_source).map(|b| b.name.as_str()).collect();
        assert_eq!(dashed.len(), 6);
        for b in &roads.places.boroughs {
            assert_eq!(b.name.replace('–', "-"), b.name_source);
        }
        assert!(dashed.contains(&"Côte-des-Neiges–Notre-Dame-de-Grâce"));
        // the classes in the file's order
        let classes: Vec<u8> = geoms.roads.iter().map(|r| r.class).collect();
        assert!(classes.windows(2).all(|w| w[0] <= w[1]));
        // the lines joined end to end for the names: every point is kept
        for r in geoms.roads.iter().filter(|r| !r.name.is_empty()) {
            let (a, b): (usize, usize) = (r.lines.iter().map(Vec::len).sum(), r.chains.iter().map(Vec::len).sum());
            assert_eq!(a - r.lines.len(), b - r.chains.len(), "{}: the chains do not hold the lines' segments", r.name);
        }
        println!(
            "roads.json: {} roads ({} lines, joined end to end into {} for the names; {} points), 82 municipalities, 19 boroughs; with an en dash: {}",
            geoms.roads.len(),
            geoms.roads.iter().map(|r| r.lines.len()).sum::<usize>(),
            geoms.roads.iter().map(|r| r.chains.len()).sum::<usize>(),
            geoms.roads.iter().flat_map(|r| r.lines.iter()).map(Vec::len).sum::<usize>(),
            dashed.join("; ")
        );
    }

    #[test]
    fn long_place_names_take_two_lines() {
        assert_eq!(wrap_place("Laval"), ["Laval"]);
        assert_eq!(wrap_place("Côte-des-Neiges–Notre-Dame-de-Grâce"), ["Côte-des-Neiges–", "Notre-Dame-de-Grâce"]);
        assert_eq!(wrap_place("Villeray–Saint-Michel–Parc-Extension"), ["Villeray–Saint-Michel–", "Parc-Extension"]);
        assert_eq!(wrap_place("Rivière-des-Prairies–Pointe-aux-Trembles"), ["Rivière-des-Prairies–", "Pointe-aux-Trembles"]);
        assert_eq!(wrap_place("Saint-Bruno-de-Montarville"), ["Saint-Bruno-", "de-Montarville"]);
        assert_eq!(wrap_place("Dollard-Des Ormeaux"), ["Dollard-", "Des Ormeaux"]);
        assert_eq!(wrap_place("Sainte-Anne-de-Bellevue"), ["Sainte-Anne-", "de-Bellevue"]);
        // the characters of the name are all there, in order (a space at the cut is the line break)
        let (roads, _) = data();
        for name in roads.places.municipalities.iter().map(|m| &m.name).chain(roads.places.boroughs.iter().map(|b| &b.name)) {
            let lines = wrap_place(name);
            assert!(lines.len() <= 2);
            let joined = lines.join("");
            assert!(joined == *name || lines.join(" ") == *name, "{name}: {lines:?}");
        }
    }

    /// The rule of item 5: never upside down; along a line nearer vertical than horizontal, from the
    /// bottom of the screen upward. The angles are the screen's (clockwise, y down).
    #[test]
    fn names_read_left_to_right_or_bottom_to_top() {
        let mut shown = Vec::new();
        for deg in (0..360).step_by(5) {
            let line = deg as f32;
            let a = reading_angle(line.to_radians()).to_degrees();
            // the name lies along the line (in one of its two senses)
            let d = (a - line).rem_euclid(180.0);
            assert!(d < 1e-3 || d > 179.999, "{line} -> {a}");
            // the slope of the line, as an angle between −90° and 90°
            let slope = { let u = line.rem_euclid(180.0); if u > 90.0 { u - 180.0 } else { u } };
            let (reads_right, reads_up) = (a.to_radians().cos() > 1e-4, a.to_radians().sin() < -1e-4);
            if slope.abs() < 45.0 - 1e-3 {
                // nearer horizontal: left to right, the letters upright
                assert!(reads_right && a.abs() <= 45.001, "{line} -> {a}");
            } else if slope.abs() > 45.0 + 1e-3 {
                if slope < 0.0 || slope >= 90.0 - PAST_VERTICAL_DEG - 1e-3 {
                    // nearer vertical, leaning to the right or within 20° of the vertical: from the bottom upward
                    assert!(reads_up, "{line} -> {a}: a line nearer vertical than horizontal reads upward");
                    assert!((-90.0 - PAST_VERTICAL_DEG - 1e-3..=-44.999).contains(&a), "{line} -> {a}");
                } else {
                    // steep and leaning well to the left: read upward it would be upside down
                    assert!(reads_right && !reads_up && a < 90.0 - PAST_VERTICAL_DEG, "{line} -> {a}");
                }
            }
            // never upside down: the letters' tops never point down by more than the allowance past the vertical
            assert!(a > -90.0 - PAST_VERTICAL_DEG - 1e-3 && a < 90.0 - PAST_VERTICAL_DEG + 1e-3, "{line} -> {a}");
            if deg % 45 == 0 || deg == 70 || deg == 80 || deg == 100 || deg == 110 {
                shown.push(format!("{deg}° -> {a:.0}°"));
            }
        }
        // straight up and straight down the screen: both read from the bottom upward
        assert!((reading_angle(std::f32::consts::FRAC_PI_2).to_degrees() + 90.0).abs() < 1e-3);
        assert!((reading_angle(-std::f32::consts::FRAC_PI_2).to_degrees() + 90.0).abs() < 1e-3);
        // a north–south road on the turned map: the north is 34° to the right of straight up on the screen
        let north = (-90.0f32 + crate::map::camera::MAP_TURN_DEG as f32).to_radians();
        for line in [north, north + std::f32::consts::PI] {
            let a = reading_angle(line).to_degrees();
            assert!((a - (-56.0)).abs() < 1e-3, "a north–south road reads at {a}°");
        }
        println!("the angle a name is set at, for a line of the screen at (clockwise, 0° = to the right): {}", shown.join(", "));
        println!("a north–south road on the turned map reads at −56° (from the bottom left upward to the right); a line straight up the screen at −90° (from the bottom upward)");
    }

    #[test]
    fn the_larger_municipalities_first() {
        assert_eq!(municipal_names_at(289.0), 12);
        assert_eq!(municipal_names_at(92.0), 12);
        assert_eq!(municipal_names_at(70.0), 12);
        assert_eq!(municipal_names_at(69.9), 24);
        assert_eq!(municipal_names_at(45.0), 24);
        assert_eq!(municipal_names_at(44.0), 45);
        assert_eq!(municipal_names_at(28.0), 45);
        // all 82 from under 28 m a pixel: well before the road names (6.5 m a pixel)
        assert!(municipal_names_at(27.9) >= 82 && 27.9 > ROAD_NAMES_BELOW);
        // never more names when one zooms out
        let mut before = usize::MAX;
        for scale in [1.77, 6.0, 12.0, 27.0, 30.0, 50.0, 80.0, 300.0] {
            let n = municipal_names_at(scale);
            assert!(n <= before);
            before = n;
        }
    }

    #[test]
    fn upright_angles() {
        for deg in [-179.0f32, -135.0, -91.0, -90.0, -45.0, 0.0, 45.0, 90.0, 91.0, 135.0, 180.0] {
            let a = upright(deg.to_radians()).to_degrees();
            assert!(a > -90.001 && a <= 90.001, "{deg} -> {a}");
            let d = (a - deg).rem_euclid(180.0);
            assert!(d < 1e-3 || d > 179.999, "{deg} -> {a}");
        }
    }

    /// The names of a view, with the checks the brief asks to look for: no
    /// overlap, no name twice within 800 m, none upside down, none over a
    /// panel or outside the free area.
    fn check(geoms: &LabelData, cam: Camera, vp: Viewport, obstacles: &[Rect], what: &str) -> Vec<Label> {
        let area = Rect { x0: vp.inset_left as f32, y0: vp.inset_top as f32, x1: vp.w as f32, y1: (vp.h - vp.inset_bottom) as f32 };
        let (labels, stats) = layout_with_stats(geoms, &cam, &vp, &area, obstacles, &mut measure);
        if stats.budget > 0 {
            println!("    {what}: {stats:?}");
        }
        for (i, a) in labels.iter().enumerate() {
            for run in &a.runs {
                assert!(run.angle.abs() <= 2.2, "{what}: « {} » has a run at {:.0} degrees", a.name, run.angle.to_degrees());
            }
            if a.runs.len() == 1 && a.style == Style::Road {
                // a straight name is set at the angle the rule gives for its own line
                let angle = a.runs[0].angle;
                assert!((reading_angle(angle) - angle).abs() < 1e-4, "{what}: « {} » is set at {:.1} degrees", a.name, angle.to_degrees());
                assert!(angle.to_degrees() < 90.0 - PAST_VERTICAL_DEG + 0.01 && angle.to_degrees() > -90.0 - PAST_VERTICAL_DEG - 0.01);
            }
            if a.style == Style::Municipality {
                // a municipality named is among those its scale allows, counted from the first of the order
                let rank = geoms.municipalities.iter().find(|m| m.name == a.name).map(|m| m.rank as usize).unwrap();
                assert!(rank < municipal_names_at(cam.scale), "{what}: « {} » (rank {rank}) is named at {} m a pixel", a.name, cam.scale);
            }
            for d in &a.discs {
                assert!(area.holds_disc(d), "{what}: « {} » leaves the free area", a.name);
                assert!(!obstacles.iter().any(|o| o.touches_disc(d)), "{what}: « {} » lies over a panel", a.name);
            }
            for b in &labels[i + 1..] {
                for da in &a.discs {
                    for db in &b.discs {
                        let reach = da.2 + db.2;
                        assert!((da.0 - db.0).powi(2) + (da.1 - db.1).powi(2) >= reach * reach, "{what}: « {} » and « {} » overlap", a.name, b.name);
                    }
                }
                if a.style == Style::Road && b.style == Style::Road && a.name == b.name {
                    let d = ((a.world.0 - b.world.0) as f64).hypot((a.world.1 - b.world.1) as f64);
                    assert!(d >= SAME_NAME_M, "{what}: « {} » twice within {d:.0} m", a.name);
                }
            }
            // the text drawn is the name itself
            let drawn: String = a.runs.iter().map(|r| r.text.as_str()).collect();
            if a.style == Style::Road {
                assert_eq!(drawn.replace(' ', ""), a.name.replace(' ', ""), "{what}");
            } else {
                assert!(drawn == a.name || a.runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ") == a.name, "{what}: {drawn}");
            }
        }
        labels
    }

    #[test]
    fn the_names_of_some_views() {
        let (_, geoms) = data();
        let mut vp = Viewport::new(1600.0, 900.0, 1.0);
        vp.inset_left = 366.0;
        vp.inset_bottom = 52.0;
        let panel = [Rect { x0: 1552.0, y0: 8.0, x1: 1592.0, y1: 48.0 }];
        let t0 = std::time::Instant::now();
        let mut n_views = 0;
        // avenue du Parc at avenue du Mont-Royal, and a suburb (the middle of Laval's label point)
        let parc = to_world(297_822.0, 5_041_878.0);
        let laval = geoms.municipalities.iter().find(|m| m.name == "Laval").map(|m| (m.wx as f64, m.wy as f64)).unwrap();
        for (place, centre) in [("avenue du Parc at avenue du Mont-Royal", parc), ("Laval", laval)] {
            for scale in [92.0, 41.0, 40.0, 25.0, 12.0, 7.0, 6.0, 3.0, 1.77] {
                let cam = Camera { cx: centre.0, cy: centre.1, scale };
                let labels = check(&geoms, cam, vp, &panel, &format!("{place}, {scale} m a pixel"));
                n_views += 1;
                let count = |s: Style| labels.iter().filter(|l| l.style == s).count();
                let roads: Vec<&str> = labels.iter().filter(|l| l.style == Style::Road).map(|l| l.name.as_str()).collect();
                println!(
                    "{place}, {scale} m a pixel: {} municipalities, {} boroughs, {} road names{}",
                    count(Style::Municipality),
                    count(Style::Borough),
                    roads.len(),
                    if roads.is_empty() { String::new() } else { format!(": {}", roads.iter().take(8).copied().collect::<Vec<_>>().join(", ")) + if roads.len() > 8 { ", …" } else { "" } }
                );
                // the rules of scale
                assert_eq!(count(Style::Road) > 0, scale < ROAD_NAMES_BELOW, "{place}, {scale}");
                assert!(count(Style::Borough) == 0 || scale < BOROUGHS_BELOW);
                assert!(count(Style::Municipality) == 0 || scale >= MUNICIPALITIES_FROM);
                if place.starts_with("avenue") && scale < 4.0 {
                    assert!(roads.contains(&"Avenue du Parc"), "avenue du Parc is named at {scale} m a pixel");
                }
            }
        }
        println!("{n_views} views laid out in {:.1} ms (native)", t0.elapsed().as_secs_f64() * 1e3);
        // a phone held upright
        let mut vp = Viewport::new(390.0, 844.0, 3.0);
        vp.inset_top = 182.0;
        vp.inset_bottom = 259.0;
        for scale in [289.0, 12.0, 3.0, 1.77] {
            let labels = check(&geoms, Camera { cx: parc.0, cy: parc.1, scale }, vp, &[], &format!("phone, {scale} m a pixel"));
            println!("phone, avenue du Parc at avenue du Mont-Royal, {scale} m a pixel: {} names", labels.len());
        }
    }
}
