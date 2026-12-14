//! The camera: where the map is centred and how many metres a pixel shows.
//!
//! Three systems of coordinates:
//! - **map**: metres of EPSG:32188 (the data files), `y` to the north;
//! - **world**: the map turned as in the videos and moved to a nearby
//!   origin, in metres, `y` up. Everything the graphics card receives is in
//!   world coordinates, as 32-bit numbers (near the origin they are exact to
//!   a centimetre);
//! - **screen**: CSS pixels from the top left corner of the canvas.
//!
//! No web dependency here: plain arithmetic.

/// The map is turned by this angle, clockwise, as in the videos (the island
/// of Montréal then lies roughly horizontal). The only place the angle is
/// written.
pub const MAP_TURN_DEG: f64 = 34.0;

/// The origin of the world coordinates, in map coordinates: the centre of the
/// frame of the outline files.
pub const ORIGIN_X: f64 = 292_000.0;
pub const ORIGIN_Y: f64 = 5_051_500.0;

/// The closest zoom: the video's close view, 3.399 km across 1,920 pixels.
pub const CLOSEST_M_PER_PX: f64 = 3399.0 / 1920.0;

/// The margin kept around the 82 municipalities in the widest view, in CSS
/// pixels (the video keeps 12 pixels a side).
pub const FIT_MARGIN_PX: f64 = 12.0;

/// One step of zoom (double click, double tap).
pub const ZOOM_STEP: f64 = 2.0;

fn turn() -> (f64, f64) {
    let a = MAP_TURN_DEG.to_radians();
    (a.sin(), a.cos())
}

/// Map coordinates to world coordinates.
#[inline]
pub fn to_world(x: f64, y: f64) -> (f64, f64) {
    let (s, c) = turn();
    let (dx, dy) = (x - ORIGIN_X, y - ORIGIN_Y);
    (dx * c + dy * s, -dx * s + dy * c)
}

/// World coordinates to map coordinates.
#[inline]
pub fn from_world(wx: f64, wy: f64) -> (f64, f64) {
    let (s, c) = turn();
    (wx * c - wy * s + ORIGIN_X, wx * s + wy * c + ORIGIN_Y)
}

/// A rectangle in world coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Bounds {
    pub const EMPTY: Bounds = Bounds { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };

    pub fn add(&mut self, wx: f64, wy: f64) {
        self.x0 = self.x0.min(wx);
        self.y0 = self.y0.min(wy);
        self.x1 = self.x1.max(wx);
        self.y1 = self.y1.max(wy);
    }

    pub fn is_empty(&self) -> bool {
        self.x1 < self.x0 || self.y1 < self.y0
    }

    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    pub fn centre(&self) -> (f64, f64) {
        ((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }
}

/// The bounds of the frame of the outline files, turned: used until the
/// outlines are loaded.
pub fn default_bounds() -> Bounds {
    let mut b = Bounds::EMPTY;
    // the 82 lie inside the frame less its margin of 15 km
    for (x, y) in [(244_000.0, 5_009_000.0), (340_000.0, 5_009_000.0), (340_000.0, 5_094_000.0), (244_000.0, 5_094_000.0)] {
        let (wx, wy) = to_world(x, y);
        b.add(wx, wy);
    }
    b
}

/// The canvas: its size in CSS pixels, the device's pixels a CSS pixel, and
/// the strips covered by the panels (the widest view fits between them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub w: f64,
    pub h: f64,
    pub dpr: f64,
    pub inset_left: f64,
    pub inset_top: f64,
    pub inset_bottom: f64,
}

impl Viewport {
    pub fn new(w: f64, h: f64, dpr: f64) -> Self {
        Viewport { w: w.max(1.0), h: h.max(1.0), dpr: dpr.max(0.5), inset_left: 0.0, inset_top: 0.0, inset_bottom: 0.0 }
    }

    /// The free box between the panels, less the margin: (width, height,
    /// centre x, centre y) in CSS pixels.
    fn free_box(&self) -> (f64, f64, f64, f64) {
        let left = self.inset_left + FIT_MARGIN_PX;
        let w = (self.w - FIT_MARGIN_PX - left).max(40.0);
        let top = self.inset_top + FIT_MARGIN_PX;
        let bottom = self.h - self.inset_bottom - FIT_MARGIN_PX;
        let h = (bottom - top).max(40.0);
        (w, h, left + w / 2.0, top + h / 2.0)
    }

    /// The size of the free box between the panels, less the margin, in CSS pixels.
    pub fn free_size(&self) -> (f64, f64) {
        let (w, h, _, _) = self.free_box();
        (w, h)
    }

    /// The middle of the part of the canvas the panels leave free, in CSS
    /// pixels: the centre the density view turns about.
    pub fn pivot(&self) -> (f64, f64) {
        let (_, _, x, y) = self.free_box();
        (x, y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// The world point at the centre of the canvas.
    pub cx: f64,
    pub cy: f64,
    /// Metres a CSS pixel.
    pub scale: f64,
}

impl Camera {
    /// The widest scale: the bounds fit the free box of the window.
    pub fn widest_scale(bounds: &Bounds, vp: &Viewport) -> f64 {
        let (w, h, _, _) = vp.free_box();
        (bounds.width() / w).max(bounds.height() / h).max(CLOSEST_M_PER_PX)
    }

    /// The widest view: the bounds in the middle of the free box.
    pub fn widest(bounds: &Bounds, vp: &Viewport) -> Camera {
        let scale = Self::widest_scale(bounds, vp);
        let (_, _, fx, fy) = vp.free_box();
        let (bx, by) = bounds.centre();
        Camera { cx: bx - (fx - vp.w / 2.0) * scale, cy: by + (fy - vp.h / 2.0) * scale, scale }
    }

    pub fn is_widest(&self, bounds: &Bounds, vp: &Viewport) -> bool {
        self.scale >= Self::widest_scale(bounds, vp) * 0.999
    }

    /// Keep the scale between the closest and the widest, and the centre
    /// inside the frame of the data. At the widest scale the view is the
    /// widest view itself.
    pub fn clamp(&mut self, bounds: &Bounds, vp: &Viewport) {
        let widest = Self::widest_scale(bounds, vp);
        if !self.scale.is_finite() {
            self.scale = widest;
        }
        self.scale = self.scale.clamp(CLOSEST_M_PER_PX, widest);
        if self.scale >= widest * 0.999 {
            *self = Self::widest(bounds, vp);
            return;
        }
        if !self.cx.is_finite() || !self.cy.is_finite() {
            let (bx, by) = bounds.centre();
            self.cx = bx;
            self.cy = by;
        }
        self.cx = self.cx.clamp(bounds.x0, bounds.x1);
        self.cy = self.cy.clamp(bounds.y0, bounds.y1);
    }

    pub fn screen_to_world(&self, vp: &Viewport, sx: f64, sy: f64) -> (f64, f64) {
        (self.cx + (sx - vp.w / 2.0) * self.scale, self.cy - (sy - vp.h / 2.0) * self.scale)
    }

    pub fn world_to_screen(&self, vp: &Viewport, wx: f64, wy: f64) -> (f64, f64) {
        ((wx - self.cx) / self.scale + vp.w / 2.0, vp.h / 2.0 - (wy - self.cy) / self.scale)
    }

    /// Multiply the scale by `factor`, keeping the world point under the
    /// screen point (sx, sy) where it is.
    pub fn zoom_about(&mut self, bounds: &Bounds, vp: &Viewport, sx: f64, sy: f64, factor: f64) {
        let widest = Self::widest_scale(bounds, vp);
        let new_scale = (self.scale * factor).clamp(CLOSEST_M_PER_PX, widest);
        let (wx, wy) = self.screen_to_world(vp, sx, sy);
        self.scale = new_scale;
        self.cx = wx - (sx - vp.w / 2.0) * new_scale;
        self.cy = wy + (sy - vp.h / 2.0) * new_scale;
        self.clamp(bounds, vp);
    }

    /// Move the map by a number of CSS pixels (the map follows the finger).
    pub fn pan_px(&mut self, bounds: &Bounds, vp: &Viewport, dx: f64, dy: f64) {
        self.cx -= dx * self.scale;
        self.cy += dy * self.scale;
        self.clamp(bounds, vp);
    }

    /// The part of the world the canvas shows.
    pub fn view(&self, vp: &Viewport) -> Bounds {
        let (hw, hh) = (vp.w / 2.0 * self.scale, vp.h / 2.0 * self.scale);
        Bounds { x0: self.cx - hw, y0: self.cy - hh, x1: self.cx + hw, y1: self.cy + hh }
    }

    /// The centre in map coordinates (metres of EPSG:32188).
    pub fn centre_map(&self) -> (f64, f64) {
        from_world(self.cx, self.cy)
    }
}

/// A round length for the scale bar: the largest of 1, 2, 5 × 10ⁿ metres
/// that is at most `max_px` pixels long. Returns (metres, pixels).
pub fn scale_bar(scale: f64, max_px: f64) -> (f64, f64) {
    let max_m = (scale * max_px).max(1.0);
    let pow = 10f64.powf(max_m.log10().floor());
    let m = [5.0, 2.0, 1.0].iter().map(|k| k * pow).find(|&m| m <= max_m).unwrap_or(pow);
    (m, m / scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_and_map_are_inverse() {
        for (x, y) in [(297_822.0, 5_041_878.0), (245_000.0, 5_010_100.0), (338_950.0, 5_092_850.0)] {
            let (wx, wy) = to_world(x, y);
            let (bx, by) = from_world(wx, wy);
            assert!((bx - x).abs() < 1e-6 && (by - y).abs() < 1e-6);
        }
        // north points up and to the right on the screen: the map is turned clockwise
        let (ax, ay) = to_world(ORIGIN_X, ORIGIN_Y);
        let (nx, ny) = to_world(ORIGIN_X, ORIGIN_Y + 1000.0);
        assert!(nx - ax > 0.0 && ny - ay > 0.0);
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let b = default_bounds();
        let vp = Viewport::new(1600.0, 900.0, 1.0);
        let mut cam = Camera::widest(&b, &vp);
        cam.zoom_about(&b, &vp, 800.0, 450.0, 0.25);
        let before = cam.screen_to_world(&vp, 1000.0, 300.0);
        cam.zoom_about(&b, &vp, 1000.0, 300.0, 0.5);
        let after = cam.screen_to_world(&vp, 1000.0, 300.0);
        assert!((before.0 - after.0).abs() < 1e-6 && (before.1 - after.1).abs() < 1e-6);
        cam.zoom_about(&b, &vp, 10.0, 10.0, 1e-9);
        assert_eq!(cam.scale, CLOSEST_M_PER_PX);
        cam.zoom_about(&b, &vp, 10.0, 10.0, 1e9);
        assert_eq!(cam, Camera::widest(&b, &vp));
    }

    #[test]
    fn round_scale_bars() {
        assert_eq!(scale_bar(1.77, 120.0).0, 200.0);
        assert_eq!(scale_bar(100.0, 120.0).0, 10_000.0);
        assert_eq!(scale_bar(40.0, 120.0).0, 2_000.0);
    }
}
