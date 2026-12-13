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
}
