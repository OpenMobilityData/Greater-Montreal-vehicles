//! What a tap on the map points at: an autoroute piece or one of the 82
//! municipalities, found on the processor in the outlines and lines already
//! loaded; and the lines that mark the selection (the outline of a
//! municipality, the outline of a whole part, a piece).
//!
//! A tap never returns anything about the dots near the pointer: it names a
//! municipality or a piece, and the panel then shows that unit's own values
//! from the data files.
//!
//! No web dependency here: plain geometry, tested natively.

use std::collections::HashMap;

use super::camera::to_world;
use crate::data::types::{decode_points, Highways, Outlines};

/// A tap selects an autoroute piece when it falls within this many CSS
/// pixels of its line …
pub const TAP_HIGHWAY_PX: f64 = 6.0;
/// … and within this many metres: in a wide view six pixels are more than a
/// kilometre, and the municipalities under the autoroutes could no longer be
/// chosen.
pub const TAP_HIGHWAY_MAX_M: f64 = 350.0;

/// A line segment in world coordinates.
pub type Segment = ((f32, f32), (f32, f32));

fn world_f32(x: f64, y: f64) -> (f32, f32) {
    let (wx, wy) = to_world(x, y);
    (wx as f32, wy as f32)
}

/// A delta-encoded ring or line as whole metres of EPSG:32188.
fn decode_ints(deltas: &[i32]) -> Vec<(i32, i32)> {
    let mut out = Vec::with_capacity(deltas.len() / 2);
    let (mut x, mut y) = (0i32, 0i32);
    for pair in deltas.chunks_exact(2) {
        x += pair[0];
        y += pair[1];
        out.push((x, y));
    }
    out
}

/// One municipality's rings, in whole metres of EPSG:32188 (the points of
/// the outline file, which neighbours share exactly).
pub struct MunicipalityShape {
    pub code: String,
    pub part: String,
    /// xmin, ymin, xmax, ymax.
    bbox: [i32; 4],
    /// Every ring of every polygon: exteriors and holes alike (the even-odd
    /// rule tells inside from outside).
    rings: Vec<Vec<(i32, i32)>>,
}

impl MunicipalityShape {
    fn contains(&self, x: f64, y: f64) -> bool {
        if x < self.bbox[0] as f64 || x > self.bbox[2] as f64 || y < self.bbox[1] as f64 || y > self.bbox[3] as f64 {
            return false;
        }
        let mut inside = false;
        for ring in &self.rings {
            let n = ring.len();
            let mut j = n - 1;
            for i in 0..n {
                let (xi, yi) = (ring[i].0 as f64, ring[i].1 as f64);
                let (xj, yj) = (ring[j].0 as f64, ring[j].1 as f64);
                if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                    inside = !inside;
                }
                j = i;
            }
        }
        inside
    }
}

/// The municipalities of one outline file (coarse or fine).
pub struct Shapes {
    pub fine: bool,
    pub municipalities: Vec<MunicipalityShape>,
}

impl Shapes {
    pub fn from_outlines(o: &Outlines) -> Shapes {
        let municipalities = o
            .municipalities
            .iter()
            .map(|m| {
                let rings: Vec<Vec<(i32, i32)>> = m.polygons.iter().flatten().map(|r| decode_ints(r)).filter(|r| r.len() >= 3).collect();
                let mut bbox = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
                for &(x, y) in rings.iter().flatten() {
                    bbox = [bbox[0].min(x), bbox[1].min(y), bbox[2].max(x), bbox[3].max(y)];
                }
                MunicipalityShape { code: m.code.clone(), part: m.part.clone(), bbox, rings }
            })
            .collect();
        Shapes { fine: o.level == "fine", municipalities }
    }

    /// The municipality that holds a point given in metres of EPSG:32188, if
    /// the point is inside the 82.
    pub fn hit(&self, x: f64, y: f64) -> Option<&MunicipalityShape> {
        self.municipalities.iter().find(|m| m.contains(x, y))
    }

    pub fn get(&self, code: &str) -> Option<&MunicipalityShape> {
        self.municipalities.iter().find(|m| m.code == code)
    }

    /// The outline of a municipality: every ring, closed.
    pub fn municipality_outline(&self, code: &str) -> Vec<Segment> {
        let mut out = Vec::new();
        if let Some(m) = self.get(code) {
            for ring in &m.rings {
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    out.push((world_f32(a.0 as f64, a.1 as f64), world_f32(b.0 as f64, b.1 as f64)));
                }
            }
        }
        out
    }

    /// The outline of the municipalities for which `keep` is true, taken
    /// together: the sides that belong to one of them only. (Neighbours share
    /// their borders point for point, so a side between two of them appears
    /// twice and is left out.)
    pub fn outline_of(&self, keep: impl Fn(&MunicipalityShape) -> bool) -> Vec<Segment> {
        type Side = ((i32, i32), (i32, i32));
        let mut sides: HashMap<Side, u32> = HashMap::new();
        for m in self.municipalities.iter().filter(|m| keep(m)) {
            for ring in &m.rings {
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    *sides.entry(if a <= b { (a, b) } else { (b, a) }).or_insert(0) += 1;
                }
            }
        }
        let mut out: Vec<Side> = sides.into_iter().filter(|&(_, n)| n == 1).map(|(s, _)| s).collect();
        // a fixed order (the table's order is not)
        out.sort_unstable();
        out.into_iter().map(|(a, b)| (world_f32(a.0 as f64, a.1 as f64), world_f32(b.0 as f64, b.1 as f64))).collect()
    }

    /// The outline of a whole part (`island`, `laval`, `ring`).
    pub fn part_outline(&self, part: &str) -> Vec<Segment> {
        self.outline_of(|m| m.part == part)
    }
}

/// One autoroute piece: its lines in world coordinates.
pub struct PieceShape {
    pub id: String,
    /// The piece is open from this year on.
    pub year: i32,
    bbox: [f64; 4],
    lines: Vec<Vec<(f64, f64)>>,
}

/// The autoroute pieces, for taps.
pub struct HighwayShapes {
    pub pieces: Vec<PieceShape>,
}

fn distance_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

impl HighwayShapes {
    pub fn from_highways(h: &Highways) -> HighwayShapes {
        let pieces = h
            .pieces
            .iter()
            .map(|p| {
                let lines: Vec<Vec<(f64, f64)>> = p.lines.iter().map(|l| decode_points(l).into_iter().map(|(x, y)| to_world(x, y)).collect()).collect();
                let mut bbox = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                for &(x, y) in lines.iter().flatten() {
                    bbox = [bbox[0].min(x), bbox[1].min(y), bbox[2].max(x), bbox[3].max(y)];
                }
                PieceShape { id: p.piece_id.clone(), year: p.year, bbox, lines }
            })
            .collect();
        HighwayShapes { pieces }
    }

    /// The piece nearest to a world point, among the pieces open at the end
    /// of `year` and within `tolerance_m` metres of the point.
    pub fn hit(&self, wx: f64, wy: f64, tolerance_m: f64, year: i32) -> Option<&PieceShape> {
        let mut best: Option<(f64, &PieceShape)> = None;
        for piece in self.pieces.iter().filter(|p| p.year <= year) {
            let b = piece.bbox;
            if wx < b[0] - tolerance_m || wx > b[2] + tolerance_m || wy < b[1] - tolerance_m || wy > b[3] + tolerance_m {
                continue;
            }
            for line in &piece.lines {
                for pair in line.windows(2) {
                    let d = distance_to_segment((wx, wy), pair[0], pair[1]);
                    if d <= tolerance_m && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                        best = Some((d, piece));
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// The lines of a piece.
    pub fn piece_lines(&self, id: &str) -> Vec<Segment> {
        let mut out = Vec::new();
        if let Some(p) = self.pieces.iter().find(|p| p.id == id) {
            for line in &p.lines {
                for pair in line.windows(2) {
                    out.push(((pair[0].0 as f32, pair[0].1 as f32), (pair[1].0 as f32, pair[1].1 as f32)));
                }
            }
        }
        out
    }
}

/// The tolerance of a tap on an autoroute, in metres, at a scale in metres a
/// CSS pixel.
pub fn highway_tolerance_m(scale: f64) -> f64 {
    (TAP_HIGHWAY_PX * scale).min(TAP_HIGHWAY_MAX_M)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn data_file(name: &str) -> Vec<u8> {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {name}: {e}"))
    }

    fn length_km(segments: &[Segment]) -> f64 {
        segments.iter().map(|(a, b)| ((a.0 - b.0) as f64).hypot((a.1 - b.1) as f64)).sum::<f64>() / 1e3
    }

    #[test]
    fn taps_find_municipalities() {
        for name in ["outlines.json", "outlines_fine.json"] {
            let o: Outlines = serde_json::from_slice(&data_file(name)).unwrap();
            let s = Shapes::from_outlines(&o);
            assert_eq!(s.municipalities.len(), 82);
            let name_of = |code: &str| o.municipalities.iter().find(|m| m.code == code).map(|m| m.name.clone()).unwrap_or_default();
            // avenue du Parc at avenue du Mont-Royal; the centre of Laval's bounds; a point outside the 82
            let parc = s.hit(297_822.0, 5_041_878.0).expect("a municipality at avenue du Parc");
            assert_eq!((name_of(&parc.code).as_str(), parc.part.as_str()), ("Montréal", "island"));
            let laval = s.get("65005").unwrap();
            let (lx, ly) = ((laval.bbox[0] + laval.bbox[2]) as f64 / 2.0, (laval.bbox[1] + laval.bbox[3]) as f64 / 2.0);
            assert_eq!(s.hit(lx, ly).map(|m| m.code.as_str()), Some("65005"));
            assert!(s.hit(o.frame[0] + 10.0, o.frame[1] + 10.0).is_none(), "the corner of the frame is outside the 82");
            // every municipality holds a point of its own, and no point is in two of them
            let mut in_two = 0;
            for m in &s.municipalities {
                let mut found = false;
                'search: for ring in &m.rings {
                    for i in 0..ring.len() {
                        // a point just inside the ring, off the middle of a side
                        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                        let (mx, my) = ((a.0 + b.0) as f64 / 2.0, (a.1 + b.1) as f64 / 2.0);
                        let (nx, ny) = ((b.1 - a.1) as f64, -(b.0 - a.0) as f64);
                        let len = nx.hypot(ny);
                        for side in [1.0, -1.0] {
                            let (px, py) = (mx + side * 2.0 * nx / len, my + side * 2.0 * ny / len);
                            if m.contains(px, py) {
                                found = true;
                                in_two += s.municipalities.iter().filter(|other| other.contains(px, py)).count() - 1;
                                assert_eq!(s.hit(px, py).map(|h| h.code.as_str()), Some(m.code.as_str()));
                                break 'search;
                            }
                        }
                    }
                }
                assert!(found, "{} ({}): no inside point found", name_of(&m.code), m.code);
            }
            assert_eq!(in_two, 0);
            // the outline of the 82 together, from the shared sides: the same length as the file's own
            let all = length_km(&s.outline_of(|_| true));
            let territory: f64 = o
                .territory
                .iter()
                .flatten()
                .map(|ring| {
                    let p = decode_points(ring);
                    (0..p.len()).map(|i| (p[i].0 - p[(i + 1) % p.len()].0).hypot(p[i].1 - p[(i + 1) % p.len()].1)).sum::<f64>()
                })
                .sum::<f64>()
                / 1e3;
            let parts: Vec<String> = ["island", "laval", "ring"].iter().map(|p| format!("{p} {:.1} km", length_km(&s.part_outline(p)))).collect();
            println!(
                "{name}: a tap finds each of the 82 at a point of its own, and no point is in two; outline of the 82 from the sides that belong to one municipality only: {all:.1} km; the file's own outline: {territory:.1} km; outlines of the parts: {}",
                parts.join(", ")
            );
            assert!((all - territory).abs() < 0.002 * territory, "{name}: {all} km against {territory} km");
            assert!((length_km(&s.part_outline("laval")) - length_km(&s.municipality_outline("65005"))).abs() < 1e-6);
        }
    }

    #[test]
    fn taps_find_autoroute_pieces() {
        let h: Highways = serde_json::from_slice(&data_file("highways.json")).unwrap();
        let s = HighwayShapes::from_highways(&h);
        assert_eq!(s.pieces.len(), 98);
        let mut found = 0;
        for (piece, shape) in h.pieces.iter().zip(&s.pieces) {
            // the middle of the piece's first segment: on its line
            let (a, b) = (shape.lines[0][0], shape.lines[0][1]);
            let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            // not open the year before: never returned
            assert!(s.hit(mx, my, 50.0, piece.year - 1).is_none_or(|p| p.id != piece.piece_id));
            // open in its year: this piece or one that shares the point
            let hit = s.hit(mx, my, 50.0, piece.year).expect("a piece on its own line");
            assert!(hit.year <= piece.year);
            if hit.id == piece.piece_id {
                found += 1;
            }
            assert!(!s.piece_lines(&piece.piece_id).is_empty());
        }
        // far from every line: nothing
        assert!(s.hit(1e7, 1e7, 350.0, 2025).is_none());
        assert_eq!(highway_tolerance_m(10.0), 60.0);
        assert_eq!(highway_tolerance_m(100.0), TAP_HIGHWAY_MAX_M);
        println!("autoroutes: a tap on the middle of the first segment of each of the 98 pieces finds a piece open that year ({found} times the piece itself; the others share the point with another piece), and none the year before");
    }
}
