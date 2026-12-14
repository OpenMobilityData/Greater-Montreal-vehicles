//! The point of view of the density view: the direction one looks from and
//! the angle above the horizon, and the arithmetic that takes a point of the
//! ground, or a height, to the screen and back.
//!
//! No web dependency here: plain arithmetic, tested natively.
//!
//! The view is a parallel one (no perspective). Its three steps:
//! 1. the ground is **turned** about the ground point at the view's centre
//!    (a rotation: lengths on the ground are kept). With the direction 0 the
//!    turned map is seen from its bottom edge, as in the fourth review copy;
//!    a direction of `az` degrees is the place one looks from, moved by that
//!    angle around the centre, counter-clockwise as seen from above;
//! 2. up the screen the ground's distance is **shortened** by the sine of the
//!    angle above the horizon; across the screen it keeps its length;
//! 3. a **height** is added straight up, multiplied by the cosine of the
//!    angle above the horizon over the cosine of the first view's angle. At
//!    the first view's angle the factor is 1: the picture is then the fourth
//!    review copy's (a terrace of level L rises L × the density view's metres
//!    for a vehicle per km², as a ground length). Seen from higher up the
//!    terraces flatten, from lower they rise, as a solid's would.
//!
//! The centre of the view (the pivot) is the middle of the part of the canvas
//! the panels leave free: the ground point there stays there while turning.

/// The first view: seen from the bottom of the turned map, at this angle
/// above the horizon (the fourth review copy's view).
pub const FIRST_AZIMUTH_DEG: f64 = 0.0;
pub const FIRST_ELEVATION_DEG: f64 = 50.0;
/// The angle above the horizon stays between these.
pub const MIN_ELEVATION_DEG: f64 = 20.0;
pub const MAX_ELEVATION_DEG: f64 = 80.0;
/// The keys « [ » and « ] » turn the view by this much.
pub const KEY_TURN_DEG: f64 = 15.0;
/// A drag turns the view by this many degrees for a CSS pixel across, and
/// changes the angle above the horizon by this many for a pixel up or down.
pub const TURN_DEG_PER_PX: f64 = 0.4;
pub const TILT_DEG_PER_PX: f64 = 0.25;
/// The density view zooms in to this scale, in metres a CSS pixel (the
/// surface is smoothed over 500 m: closer, the view is walls).
pub const CLOSEST_M_PER_PX: f64 = 30.0;
/// The light that shades the walls is fixed to the ground: it comes from the
/// left edge of the turned map (the world direction below), level with the
/// ground, whatever the direction one looks from. On the true map that is
/// the compass direction 270 less the map's turn (236 degrees: the
/// west-south-west). At the first view the walls seen face the bottom of the
/// map, from its left to its right: half of them towards the light, half
/// away from it, so that over all their directions they are as dark as the
/// fourth review copy's walls.
pub const LIGHT_WORLD: (f64, f64) = (-1.0, 0.0);
/// A wall's colour is the fourth copy's (the slab's colour × its factor)
/// × (1 + this × the cosine of the angle between the wall's outward
/// direction and the light): from 0.8 of it, facing away, to 1.2, facing the light.
pub const LIGHT_SWING: f64 = 0.2;

/// Zoomed in by this factor from its widest scale, and closer, the density
/// view may be seen from the lowest angle (`MIN_ELEVATION_DEG`); between the
/// widest scale and that one the lowest angle allowed runs, evenly on the
/// logarithm of the scale, from the lowest angle that still holds the highest
/// terrace at the widest scale down to `MIN_ELEVATION_DEG`.
pub const LOW_ANGLES_FREE_AT_ZOOM: f64 = 2.0;
/// The top of the highest terrace stays this many CSS pixels under the top of
/// the free part of the canvas at the lowest angle allowed.
pub const TOP_ROOM_MARGIN_PX: f64 = 4.0;
/// The step of the search for the lowest angle, in degrees.
const ELEVATION_STEP_DEG: f64 = 0.25;

/// The whole surface of the density view: the ground of the 82 and the tops
/// of the terraces of every year, as the first view must hold them.
///
/// At the first view (direction 0, the first angle) a ground point of world
/// coordinates (x, y) with a height z shows at x across the screen and at
/// y sin(angle) + z up it, in metres. The box of the whole surface in those
/// two lengths is `2 × half_across` by `2 × half_up`; the ground point shown
/// at its middle is `ground`.
#[derive(Debug, Clone, PartialEq)]
pub struct Whole {
    /// The ground point shown at the centre of the first view (world metres).
    pub ground: (f64, f64),
    pub half_across: f64,
    pub half_up: f64,
    /// For each height of a terrace (metres, at the first view's angle): the
    /// distance from `ground` of the farthest cell that reaches it in some year.
    pub reach: Vec<(f64, f64)>,
}

impl Whole {
    /// From the bounds of the ground (world metres: x0, y0, x1, y1) and the
    /// tops of the terraces of every year (world x, world y, height in metres).
    pub fn new(bounds: (f64, f64, f64, f64), tops: &[(f32, f32, f32)]) -> Whole {
        let sin = FIRST_ELEVATION_DEG.to_radians().sin();
        let (x0, y0, x1, y1) = bounds;
        // up the screen: from the near edge of the ground to its far edge, or to the highest top
        let highest = tops.iter().map(|&(_, y, z)| y as f64 * sin + z as f64).fold(f64::NEG_INFINITY, f64::max);
        let (lo, hi) = (y0 * sin, (y1 * sin).max(highest));
        let ground = ((x0 + x1) / 2.0, (lo + hi) / 2.0 / sin);
        let mut reach: Vec<(f64, f64)> = Vec::new();
        for &(x, y, z) in tops {
            let d = (x as f64 - ground.0).hypot(y as f64 - ground.1);
            match reach.iter_mut().find(|(height, _)| *height == z as f64) {
                Some((_, far)) => *far = far.max(d),
                None => reach.push((z as f64, d)),
            }
        }
        reach.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        Whole { ground, half_across: (x1 - x0) / 2.0, half_up: (hi - lo) / 2.0, reach }
    }

    /// How far up the screen from the centre the highest point of a terrace
    /// can show, in metres, seen from `el` degrees above the horizon, for a
    /// view centred as the first view, whatever the direction: a cell at the
    /// distance d shows at most d sin(el) away, and its top stands the
    /// height × the angle's factor above that.
    pub fn rise(&self, el: f64) -> f64 {
        let view = Oblique { az: 0.0, el };
        self.reach.iter().map(|&(z, d)| d * view.sin_el() + z * view.height_factor()).fold(0.0, f64::max)
    }

    /// The scale of the first view, which is the density view's widest, in
    /// metres a CSS pixel: the largest of
    /// - the scale at which the whole surface fits a free box of `free_w` by
    ///   `free_h` CSS pixels (the box already leaves its margin);
    /// - the scale at which, at the first view's angle and turned to any
    ///   direction, no top of a terrace shows more than `room_px` CSS pixels
    ///   above the centre (the far ends of the territory, turned to run up
    ///   the screen, would otherwise leave the top of the canvas);
    /// - the density view's closest scale.
    pub fn scale(&self, free_w: f64, free_h: f64, room_px: f64) -> f64 {
        self.fit_scale(free_w, free_h).max(self.rise(FIRST_ELEVATION_DEG) / room_px.max(1.0)).max(CLOSEST_M_PER_PX)
    }

    /// The first of the three: the whole surface fits the free box at the first view.
    pub fn fit_scale(&self, free_w: f64, free_h: f64) -> f64 {
        (2.0 * self.half_across / free_w.max(1.0)).max(2.0 * self.half_up / free_h.max(1.0))
    }

    /// The lowest angle above the horizon at the widest scale: going down
    /// from the first view's angle, the last angle at which the top of every
    /// terrace still shows no more than `room_px` CSS pixels above the centre,
    /// whatever the direction; not under `MIN_ELEVATION_DEG`. (The first
    /// view's angle itself where even that does not fit.)
    pub fn lowest_elevation_at_widest(&self, widest: f64, room_px: f64) -> f64 {
        let room = room_px * widest;
        let mut el = FIRST_ELEVATION_DEG;
        while el - ELEVATION_STEP_DEG >= MIN_ELEVATION_DEG - 1e-9 && self.rise(el - ELEVATION_STEP_DEG) <= room {
            el -= ELEVATION_STEP_DEG;
        }
        el.max(MIN_ELEVATION_DEG)
    }

    /// The lowest angle above the horizon allowed at a scale: at the widest
    /// scale, `lowest_elevation_at_widest`; zoomed in by
    /// `LOW_ANGLES_FREE_AT_ZOOM` or more, `MIN_ELEVATION_DEG`; between the
    /// two, a straight line on the logarithm of the scale.
    pub fn lowest_elevation(&self, scale: f64, widest: f64, room_px: f64) -> f64 {
        let at_widest = self.lowest_elevation_at_widest(widest, room_px);
        if !(scale > 0.0) || !(widest > 0.0) {
            return at_widest;
        }
        let w = (1.0 - (widest / scale).ln() / LOW_ANGLES_FREE_AT_ZOOM.ln()).clamp(0.0, 1.0);
        MIN_ELEVATION_DEG + (at_widest - MIN_ELEVATION_DEG) * w
    }
}

/// Where one looks from: `az` degrees around the centre (0 to 360, counter-
/// clockwise seen from above, from the first view's side), `el` degrees above
/// the horizon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oblique {
    pub az: f64,
    pub el: f64,
}

impl Oblique {
    pub const FIRST: Oblique = Oblique { az: FIRST_AZIMUTH_DEG, el: FIRST_ELEVATION_DEG };

    /// The direction brought into 0 to 360 and the angle above the horizon
    /// into its limits; numbers that are not finite give the first view's.
    pub fn new(az: f64, el: f64) -> Oblique {
        let az = if az.is_finite() { az.rem_euclid(360.0) } else { FIRST_AZIMUTH_DEG };
        let el = if el.is_finite() { el.clamp(MIN_ELEVATION_DEG, MAX_ELEVATION_DEG) } else { FIRST_ELEVATION_DEG };
        // 359.99999 after a rounding is 0
        Oblique { az: if az >= 360.0 - 1e-9 { 0.0 } else { az }, el }
    }

    pub fn is_first(&self) -> bool {
        (self.az - FIRST_AZIMUTH_DEG).abs() < 1e-6 && (self.el - FIRST_ELEVATION_DEG).abs() < 1e-6
    }

    /// The same view, no lower than `min_el` degrees above the horizon.
    pub fn raised_to(&self, min_el: f64) -> Oblique {
        if self.el < min_el {
            Oblique { az: self.az, el: min_el.min(MAX_ELEVATION_DEG) }
        } else {
            *self
        }
    }

    /// The view after a change of the two angles.
    pub fn turned(&self, d_az: f64, d_el: f64) -> Oblique {
        Oblique::new(self.az + d_az, self.el + d_el)
    }

    /// The world direction that runs across the screen, to the right.
    pub fn ex(&self) -> (f64, f64) {
        let a = self.az.to_radians();
        (a.cos(), a.sin())
    }

    /// The world direction that runs up the screen, away from the eye.
    pub fn ey(&self) -> (f64, f64) {
        let a = self.az.to_radians();
        (-a.sin(), a.cos())
    }

    /// How much the ground is shortened up the screen.
    pub fn sin_el(&self) -> f64 {
        self.el.to_radians().sin()
    }

    /// What a height is multiplied by on the screen: 1 at the first view's angle.
    pub fn height_factor(&self) -> f64 {
        self.el.to_radians().cos() / FIRST_ELEVATION_DEG.to_radians().cos()
    }

    /// The ground turned, before it is shortened: a step of the ground (in
    /// world metres) as metres across the screen and metres away from the eye.
    pub fn turn(&self, d: (f64, f64)) -> (f64, f64) {
        let (ex, ey) = (self.ex(), self.ey());
        (d.0 * ex.0 + d.1 * ex.1, d.0 * ey.0 + d.1 * ey.1)
    }

    /// A step of the ground from the ground point at the pivot, and a height
    /// over it (metres), as CSS pixels from the pivot: to the right, and UP.
    pub fn to_screen(&self, scale: f64, d: (f64, f64), z: f64) -> (f64, f64) {
        let (u, v) = self.turn(d);
        (u / scale, (v * self.sin_el() + z * self.height_factor()) / scale)
    }

    /// The step of the ground (world metres, from the ground point at the
    /// pivot) that shows at CSS pixels from the pivot, to the right and UP.
    pub fn to_ground(&self, scale: f64, right: f64, up: f64) -> (f64, f64) {
        let (u, v) = (right * scale, up * scale / self.sin_el());
        let (ex, ey) = (self.ex(), self.ey());
        (u * ex.0 + v * ey.0, u * ex.1 + v * ey.1)
    }

    /// The ground's part of the view as a matrix: metres on the screen (to
    /// the right, up) = M × a step of the ground. Rows first: m00, m01, m10, m11.
    pub fn ground_matrix(&self) -> [f64; 4] {
        let (ex, ey, s) = (self.ex(), self.ey(), self.sin_el());
        [ex.0, ex.1, ey.0 * s, ey.1 * s]
    }

    /// The direction of the true north on the screen (to the right, up), on
    /// the map turned by `map_turn_deg` degrees clockwise: not of length 1
    /// (the ground is shortened up the screen).
    pub fn north_on_screen(&self, map_turn_deg: f64) -> (f64, f64) {
        let t = map_turn_deg.to_radians();
        let (u, v) = self.turn((t.sin(), t.cos()));
        (u, v * self.sin_el())
    }

    /// The same for the true east.
    pub fn east_on_screen(&self, map_turn_deg: f64) -> (f64, f64) {
        let t = map_turn_deg.to_radians();
        let (u, v) = self.turn((t.cos(), -t.sin()));
        (u, v * self.sin_el())
    }

    /// The flat map of dots as a view: seen from straight above, not turned.
    pub const FLAT: Oblique = Oblique { az: 0.0, el: 90.0 };

    /// The compass direction the light comes from on the true map, in
    /// degrees clockwise from the north, on the map turned by `map_turn_deg`
    /// degrees clockwise.
    pub fn light_compass_deg(map_turn_deg: f64) -> f64 {
        // a world direction back to the true map (east, north)
        let t = map_turn_deg.to_radians();
        let (e, n) = (LIGHT_WORLD.0 * t.cos() - LIGHT_WORLD.1 * t.sin(), LIGHT_WORLD.0 * t.sin() + LIGHT_WORLD.1 * t.cos());
        e.atan2(n).to_degrees().rem_euclid(360.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::camera::{to_world, MAP_TURN_DEG};

    const DIRECTIONS: [f64; 8] = [0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0];
    const ANGLES: [f64; 3] = [20.0, 50.0, 80.0];
    const STEPS: [(f64, f64); 5] = [(1000.0, 0.0), (0.0, 1000.0), (-3200.0, 4100.0), (57_000.0, -23_000.0), (0.25, -0.75)];

    #[test]
    fn the_view_is_a_rotation_of_the_ground() {
        for az in DIRECTIONS {
            for el in ANGLES {
                let view = Oblique::new(az, el);
                let (ex, ey) = (view.ex(), view.ey());
                // the two directions are of length 1, at a right angle, and not mirrored
                assert!((ex.0 * ex.0 + ex.1 * ex.1 - 1.0).abs() < 1e-12);
                assert!((ey.0 * ey.0 + ey.1 * ey.1 - 1.0).abs() < 1e-12);
                assert!((ex.0 * ey.0 + ex.1 * ey.1).abs() < 1e-12);
                assert!((ex.0 * ey.1 - ex.1 * ey.0 - 1.0).abs() < 1e-12);
                for a in STEPS {
                    // lengths on the ground are kept, and so are the distances between two points
                    let ta = view.turn(a);
                    assert!((ta.0.hypot(ta.1) - a.0.hypot(a.1)).abs() < 1e-9 * a.0.hypot(a.1).max(1.0), "direction {az}, angle {el}: a length changed");
                    for b in STEPS {
                        let tb = view.turn(b);
                        let (d0, d1) = ((a.0 - b.0).hypot(a.1 - b.1), (ta.0 - tb.0).hypot(ta.1 - tb.1));
                        assert!((d0 - d1).abs() < 1e-9 * d0.max(1.0));
                    }
                    // on the screen: across, the turned ground as it is; up, shortened by the sine of the angle
                    let (right, up) = view.to_screen(10.0, a, 0.0);
                    assert!((right - ta.0 / 10.0).abs() < 1e-9 && (up - ta.1 * el.to_radians().sin() / 10.0).abs() < 1e-9);
                    // and back
                    let back = view.to_ground(10.0, right, up);
                    assert!((back.0 - a.0).abs() < 1e-6 && (back.1 - a.1).abs() < 1e-6);
                    // the matrix says the same
                    let m = view.ground_matrix();
                    assert!((m[0] * a.0 + m[1] * a.1 - right * 10.0).abs() < 1e-6 && (m[2] * a.0 + m[3] * a.1 - up * 10.0).abs() < 1e-6);
                }
                // a height goes straight up, whatever the direction
                let (right, up) = view.to_screen(10.0, (0.0, 0.0), 2500.0);
                assert_eq!(right, 0.0);
                assert!((up - 250.0 * view.height_factor()).abs() < 1e-9);
            }
        }
        println!("the view at 8 directions and 3 angles above the horizon: the ground is turned (lengths kept), shortened up the screen by the sine of the angle; a height goes straight up");
    }

    #[test]
    fn the_first_view_is_the_fourth_copy_s() {
        // the fourth copy: across the screen the world's x; up the screen the world's y shortened by
        // sin 50°, and the height added as it is
        let sin50 = 50f64.to_radians().sin();
        let view = Oblique::FIRST;
        assert!(view.is_first());
        assert_eq!(view.height_factor(), 1.0);
        assert_eq!(view.ex(), (1.0, 0.0));
        assert_eq!(view.ey(), (-0.0, 1.0));
        for scale in [91.8, 288.7, 30.0] {
            for d in STEPS {
                for z in [0.0, 625.0, 27_500.0] {
                    let (right, up) = view.to_screen(scale, d, z);
                    assert_eq!(right, d.0 / scale);
                    assert_eq!(up, (d.1 * sin50 + z) / scale);
                }
            }
        }
        assert_eq!(view.ground_matrix(), [1.0, 0.0, -0.0 * sin50, sin50]);
        println!("the first view (direction 0, 50° above the horizon): across = x, up = y sin 50° + height, as in the fourth copy; sin 50° = {sin50:.6}");
    }

    #[test]
    fn the_ground_at_the_centre_stays_while_turning() {
        // a point of the ground: avenue du Parc at avenue du Mont-Royal
        let g = to_world(297_822.0, 5_041_878.0);
        let far = to_world(280_000.0, 5_060_000.0);
        let mut seen = Vec::new();
        for az in DIRECTIONS {
            for el in ANGLES {
                let view = Oblique::new(az, el);
                // the ground point at the pivot is at the pivot: no step, no height
                assert_eq!(view.to_screen(91.8, (g.0 - g.0, g.1 - g.1), 0.0), (0.0, 0.0));
                // another point moves around it, at the distance the angles give
                let (right, up) = view.to_screen(91.8, (far.0 - g.0, far.1 - g.1), 0.0);
                seen.push((right, up));
                let d = (far.0 - g.0).hypot(far.1 - g.1) / 91.8;
                assert!((right.hypot(up / view.sin_el()) - d).abs() < 1e-9);
            }
        }
        // the far point is not where it was at the first view once the view is turned
        assert!((seen[1].0 - seen[4].0).abs() > 10.0);
        // a full turn in steps of the key brings the first view back
        let mut view = Oblique::FIRST;
        for _ in 0..24 {
            view = view.turned(KEY_TURN_DEG, 0.0);
        }
        assert!(view.is_first(), "24 steps of 15 degrees: {view:?}");
        assert_eq!(Oblique::new(-15.0, 95.0), Oblique { az: 345.0, el: MAX_ELEVATION_DEG });
        assert_eq!(Oblique::new(f64::NAN, 5.0), Oblique { az: 0.0, el: MIN_ELEVATION_DEG });
        println!("the ground point at the view's centre stays at the centre at 8 directions and 3 angles; 24 turns of {KEY_TURN_DEG}° bring the first view back");
    }

    #[test]
    fn north_and_the_light() {
        // on the flat turned map the north points up and to the right, 34 degrees from the vertical
        let n = Oblique::FLAT.north_on_screen(MAP_TURN_DEG);
        let e = Oblique::FLAT.east_on_screen(MAP_TURN_DEG);
        assert!((e.0 - n.1).abs() < 1e-12 && (e.1 + n.0).abs() < 1e-12);
        assert!((n.0.atan2(n.1).to_degrees() - MAP_TURN_DEG).abs() < 1e-9);
        // at the first view the ground is shortened: the arrow leans further
        let n = Oblique::FIRST.north_on_screen(MAP_TURN_DEG);
        let lean = n.0.atan2(n.1).to_degrees();
        assert!(lean > MAP_TURN_DEG && lean < 45.0, "{lean}");
        // seen from the other side the north points down and to the left
        let n = Oblique::new(180.0, 50.0).north_on_screen(MAP_TURN_DEG);
        assert!(n.0 < 0.0 && n.1 < 0.0);
        // the light: of length 1, from the left edge of the turned map: the west-south-west of the true map
        assert!((LIGHT_WORLD.0.hypot(LIGHT_WORLD.1) - 1.0).abs() < 1e-12);
        let compass = Oblique::light_compass_deg(MAP_TURN_DEG);
        assert!((compass - (270.0 - MAP_TURN_DEG)).abs() < 1e-9);
        // at the first view the walls seen face the bottom of the map: their outward directions run from the
        // left (-1, 0) by the bottom (0, -1) to the right (1, 0); over them the light's cosine is 0 on average
        let n = 1800;
        let mean: f64 = (0..n).map(|i| { let a = std::f64::consts::PI * (i as f64 + 0.5) / n as f64; let (nx, ny) = (-a.cos(), -a.sin()); nx * LIGHT_WORLD.0 + ny * LIGHT_WORLD.1 }).sum::<f64>() / n as f64;
        assert!(mean.abs() < 1e-9);
        println!("north on the screen at the first view: {lean:.1}° from the vertical (34° on the flat map); the light comes from the left edge of the turned map: compass {compass:.0}° on the true map");
    }

    /// The whole surface, from the data files: the bounds of the 82 (the coarse outlines) and the tops of
    /// the terraces of every year end.
    fn whole_from_the_files() -> (Whole, (f64, f64, f64, f64), Vec<(f32, f32, f32)>, f64) {
        use crate::data::density::{DensityCells, Envelope, Surface};
        use crate::data::grid::{decode, gunzip};
        use crate::data::types::{decode_points, Outlines};
        use crate::map::density::METRES_PER_VEHICLE_PER_KM2;
        let file = |name: &str| {
            let path: std::path::PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
            std::fs::read(&path).unwrap()
        };
        let outlines: Outlines = serde_json::from_slice(&file("outlines.json")).unwrap();
        let mut b = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for polygon in &outlines.territory {
            for ring in polygon {
                for (x, y) in decode_points(ring) {
                    let (wx, wy) = to_world(x, y);
                    b = (b.0.min(wx), b.1.min(wy), b.2.max(wx), b.3.max(wy));
                }
            }
        }
        let grid = decode(&gunzip(&file("grid.bin.gz")).unwrap()).unwrap();
        let cells = DensityCells::build(&grid).unwrap();
        let mut envelope = Envelope::new();
        let mut surface = Surface::new();
        let t0 = std::time::Instant::now();
        envelope.add_years(&cells, &mut surface, 0, cells.n_years);
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        assert_eq!(envelope.years, 127);
        let top = envelope.top_level().unwrap();
        // the highest level of any year, beside that of the end of the record's last year
        surface.set_time(&cells, 2026.0);
        let last = crate::data::density::level_value(crate::data::density::level_index(surface.max).unwrap());
        let tops: Vec<(f32, f32, f32)> = envelope
            .tops()
            .into_iter()
            .map(|(x, y, level)| {
                let (wx, wy) = to_world(x, y);
                (wx as f32, wy as f32, (level * METRES_PER_VEHICLE_PER_KM2) as f32)
            })
            .collect();
        println!(
            "the terraces of every year: {} cells of 250 m reach a level at some year end (found in {ms:.0} ms, native); the highest level of any year: {top} per km2 (at the end of 2025: {last}); its height {} m",
            tops.len(),
            top * METRES_PER_VEHICLE_PER_KM2
        );
        (Whole::new(b, &tops), b, tops, top * METRES_PER_VEHICLE_PER_KM2)
    }

    /// The canvases the brief names, with the strips the panels cover as measured on the page
    /// (width, height, left, top, bottom), in CSS pixels.
    const CANVASES: [(f64, f64, f64, f64, f64); 4] = [(1568.0, 756.0, 366.0, 0.0, 52.0), (1280.0, 720.0, 366.0, 0.0, 52.0), (1024.0, 1366.0, 366.0, 0.0, 52.0), (390.0, 844.0, 0.0, 182.0, 325.0)];

    #[test]
    fn the_first_view_holds_the_whole_surface() {
        use crate::map::camera::{Viewport, FIT_MARGIN_PX};
        let (whole, b, tops, top_height) = whole_from_the_files();
        let sin = FIRST_ELEVATION_DEG.to_radians().sin();
        println!(
            "the whole surface at the first view: {:.1} km across, {:.1} km up the screen (the ground alone: {:.1} km); the ground point at its middle: world ({:.0}, {:.0})",
            2.0 * whole.half_across / 1e3,
            2.0 * whole.half_up / 1e3,
            (b.3 - b.1) * sin / 1e3,
            whole.ground.0,
            whole.ground.1
        );
        assert_eq!(whole.reach.last().unwrap().0, top_height);
        for (w, h, left, top, bottom) in CANVASES {
            let mut vp = Viewport::new(w, h, 1.0);
            (vp.inset_left, vp.inset_top, vp.inset_bottom) = (left, top, bottom);
            let (fw, fh) = vp.free_size();
            let (px, py) = vp.pivot();
            let room = py - top - TOP_ROOM_MARGIN_PX;
            let scale = whole.scale(fw, fh, room);
            let tight = whole.fit_scale(fw, fh);
            let o = Oblique::FIRST;
            // every corner of the ground and every top of every year lies inside the free box
            let mut edges = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
            let mut see = |x: f64, y: f64, z: f64| {
                let (right, up) = o.to_screen(scale, (x - whole.ground.0, y - whole.ground.1), z);
                let (sx, sy) = (px + right, py - up);
                edges = (edges.0.min(sx), edges.1.max(sx), edges.2.min(sy), edges.3.max(sy));
            };
            for (x, y) in [(b.0, b.1), (b.2, b.1), (b.2, b.3), (b.0, b.3)] {
                see(x, y, 0.0);
            }
            for &(x, y, z) in &tops {
                see(x as f64, y as f64, 0.0);
                see(x as f64, y as f64, z as f64);
            }
            let free = (left + FIT_MARGIN_PX, w - FIT_MARGIN_PX, top + FIT_MARGIN_PX, h - bottom - FIT_MARGIN_PX);
            println!(
                "canvas {w} x {h} (panels: left {left}, top {top}, bottom {bottom}): first view at {scale:.1} m a pixel (the surface alone would fit at {tight:.1}); the surface from x {:.1} to {:.1} and y {:.1} to {:.1}; the free box less its margin: x {} to {}, y {} to {}",
                edges.0, edges.1, edges.2, edges.3, free.0, free.1, free.2, free.3
            );
            assert!(edges.0 >= free.0 - 1e-6 && edges.1 <= free.1 + 1e-6 && edges.2 >= free.2 - 1e-6 && edges.3 <= free.3 + 1e-6, "the surface leaves the free box");
            // it is not smaller than it need be: it fills the box in one direction, or the scale is the one
            // that keeps every top under the top of the canvas when the view is turned
            assert!(scale >= tight);
            if scale == tight {
                assert!((edges.1 - edges.0 - (free.1 - free.0)).abs() < 1e-6 || (edges.3 - edges.2 - (free.3 - free.2)).abs() < 1e-6);
            } else {
                assert!((whole.rise(FIRST_ELEVATION_DEG) / scale - room).abs() < 1e-6);
            }
            // the top of the highest terrace is inside, with the margin
            assert!(edges.2 >= top + FIT_MARGIN_PX - 1e-6);
        }
    }

    #[test]
    fn the_lowest_angle_follows_the_zoom() {
        use crate::map::camera::Viewport;
        let (whole, _, tops, _) = whole_from_the_files();
        for (w, h, left, top, bottom) in CANVASES {
            let mut vp = Viewport::new(w, h, 1.0);
            (vp.inset_left, vp.inset_top, vp.inset_bottom) = (left, top, bottom);
            let (fw, fh) = vp.free_size();
            let (_, py) = vp.pivot();
            // the room above the centre: to the top of the free part of the canvas, less a small margin
            let room = py - top - TOP_ROOM_MARGIN_PX;
            let widest = whole.scale(fw, fh, room);
            let lowest = whole.lowest_elevation_at_widest(widest, room);
            assert!((MIN_ELEVATION_DEG..=FIRST_ELEVATION_DEG).contains(&lowest));
            // at the lowest angle the top of every terrace of every year fits, at eight directions (cell by cell)
            let mut worst = f64::NEG_INFINITY;
            for az in [0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
                let view = Oblique { az, el: lowest };
                for &(x, y, z) in &tops {
                    let (_, up) = view.to_screen(widest, (x as f64 - whole.ground.0, y as f64 - whole.ground.1), z as f64);
                    worst = worst.max(up);
                }
            }
            assert!(worst <= room + 1e-6, "canvas {w} x {h}: at {lowest}° a top shows {worst:.1} px above the centre, the room is {room:.1}");
            assert!(whole.rise(lowest) <= room * widest + 1e-6);
            // and one step lower it would not (unless the lowest angle is the lowest of all)
            if lowest > MIN_ELEVATION_DEG {
                assert!(whole.rise(lowest - 0.25) > room * widest, "canvas {w} x {h}: {lowest}° is not the lowest angle that fits");
            }
            // at the first view's angle it fits (the first view is allowed)
            assert!(whole.rise(FIRST_ELEVATION_DEG) <= room * widest + 1e-6, "canvas {w} x {h}: at the first view's angle a top could leave the canvas at some direction");
            // the rule along the zoom: at the widest scale the angle above; zoomed in twice or more, the lowest of all; never rising on the way in
            assert_eq!(whole.lowest_elevation(widest, widest, room), lowest);
            assert_eq!(whole.lowest_elevation(widest / LOW_ANGLES_FREE_AT_ZOOM, widest, room), MIN_ELEVATION_DEG);
            assert_eq!(whole.lowest_elevation(CLOSEST_M_PER_PX, widest, room), MIN_ELEVATION_DEG);
            let mut before = lowest;
            for i in 1..=40 {
                let scale = widest * (1.0 / LOW_ANGLES_FREE_AT_ZOOM).powf(i as f64 / 40.0);
                let now = whole.lowest_elevation(scale, widest, room);
                assert!(now <= before + 1e-12 && now >= MIN_ELEVATION_DEG);
                before = now;
            }
            // a view is raised to the limit, never lowered; the angle of the first view is kept
            assert_eq!(Oblique::new(135.0, 20.0).raised_to(lowest), Oblique { az: 135.0, el: lowest });
            assert_eq!(Oblique::FIRST.raised_to(lowest), Oblique::FIRST);
            println!(
                "canvas {w} x {h}: widest {widest:.1} m a pixel; room above the centre {room:.0} px; the lowest angle at the widest scale: {lowest}° (the highest top then shows {worst:.1} px above the centre at the worst of eight directions); at {:.1} m a pixel and closer: {MIN_ELEVATION_DEG}°",
                widest / LOW_ANGLES_FREE_AT_ZOOM
            );
        }
    }
}
