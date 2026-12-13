//! The density view on the graphics card: terraces of vehicles per km²,
//! stacked over the turned map and seen from a direction and an angle above
//! the horizon that the reader chooses (`oblique.rs`; the first view: from
//! the bottom of the turned map, 50 degrees above the horizon).
//!
//! The picture is that of the stills test (`prep/density_stills_test.py`):
//! an oblique parallel view. The ground is turned about the ground point at
//! the view's centre; across the screen it keeps its lengths; up the screen
//! its distance is shortened by the sine of the angle; a height is added
//! straight up. A terrace of level L stands `L ×
//! METRES_PER_VEHICLE_PER_KM2` metres high at the first view's angle:
//! heights are ground lengths, so they follow the zoom (seen from another
//! angle a height is multiplied by `Oblique::height_factor`).
//!
//! How it is drawn: the ground first (the base map and the autoroutes, by
//! the map's own programs, with the view's matrix); then one pass over the
//! canvas. For each pixel the fragment shader looks for the nearest slab
//! that covers it: it walks the ground points whose terrace could reach the
//! pixel, from the nearest to the eye to the pixel's own ground point (a
//! higher slice of a terrace always lies nearer the eye than a lower one, so
//! the first one met is the one seen: slices hidden by nearer, taller ones
//! are never reached). This is the stack of slices of the stills test, each
//! level a slice raised to its height with its wall under it, found pixel by
//! pixel instead of painted slice by slice: the number of slices then no
//! longer grows with the zoom. Two small textures make the walk short: the
//! surface itself (the padded 250 m grid, read between the centres of its
//! cells), and the largest value in and around each block of 1 km, which
//! lets whole stretches be skipped (a block's value covers 750 m around the
//! block in every direction, so the walk may run in any direction).
//!
//! The walls are shaded by a light fixed to the ground (`oblique.rs`,
//! `LIGHT_WORLD`): a wall's outward direction is read from the slope of the
//! surface (or of the land texture, where the wall is the cut at the water).
//! The tops keep their colours.
//!
//! The land of the 82: a third texture, drawn once on the graphics card from
//! the coarse outlines by the base map's own programs (the land, then the
//! water through its stencil), so the terraces are cut where the map's water
//! is, to about 26 m.
//!
//! Nothing here reads a value back: there is no read-out under the pointer.

use web_sys::{WebGlProgram, WebGlTexture, WebGlUniformLocation, WebGlVertexArrayObject};

use super::basemap::Basemap;
use super::camera::{Bounds, Viewport, MAP_TURN_DEG, ORIGIN_X, ORIGIN_Y};
use super::oblique::{Oblique, FIRST_ELEVATION_DEG, LIGHT_SWING, LIGHT_WORLD};
use super::gl::{self, Gl};
use crate::data::density::{BCOLS, BROWS, CELL_M, PADDED_X0, PADDED_Y0, PCOLS, PROWS};

/// The first view is seen from this angle above the horizon, in degrees.
pub const VIEW_ELEVATION_DEG: f64 = FIRST_ELEVATION_DEG;
/// The vertical exaggeration, as one constant: a terrace stands this many
/// metres high for each vehicle per km² of its level (1,000 vehicles per km²
/// = 2,500 m of ground). At the widest view of a window of 1600 × 900 (about
/// 92 m a pixel) the tallest terrace of the end of 2025 (11,000 per km²)
/// then rises 300 pixels, a third of the canvas.
pub const METRES_PER_VEHICLE_PER_KM2: f64 = 2.5;
/// The colours of the tops are spread over this many levels, lightest to
/// the app's navy (the 20 levels of the stills test's reference): a level has
/// one colour in every year.
pub const RAMP_LEVELS: usize = 20;
/// The lowest level's top, the highest level's top (the app's navy).
pub const TOP_LOW: [f32; 3] = [208.0 / 255.0, 222.0 / 255.0, 241.0 / 255.0];
pub const TOP_HIGH: [f32; 3] = [0x1B as f32 / 255.0, 0x3A as f32 / 255.0, 0x6B as f32 / 255.0];
/// A wall is its slab's colour, darker; the thin edge of a top is its colour
/// mixed with this share of white.
pub const WALL_FACTOR: f32 = 0.78;
pub const EDGE_WHITE: f32 = 0.62;
/// The land texture: at most this many pixels on its longer side, and this
/// much room around the bounds of the 82, in metres.
const MASK_MAX_PX: i32 = 4096;
const MASK_MARGIN_M: f64 = 1500.0;

/// One frame's point of view, as the graphics card wants it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObliqueDraw {
    /// The direction and the angle.
    pub view: Oblique,
    /// The centre of the view (the pivot), in CSS pixels from the top left of the canvas.
    pub pivot: (f64, f64),
    /// The world point of the ground at the pivot.
    pub ground: (f64, f64),
    /// Metres a CSS pixel.
    pub scale: f64,
}

impl ObliqueDraw {
    /// The world point of the ground that shows at a point of the screen (CSS pixels).
    pub fn ground_at(&self, sx: f64, sy: f64) -> (f64, f64) {
        let d = self.view.to_ground(self.scale, sx - self.pivot.0, self.pivot.1 - sy);
        (self.ground.0 + d.0, self.ground.1 + d.1)
    }

    /// The ground layers' uniforms: the world point at the centre of the
    /// canvas, and the matrix from metres of ground to clip space (columns first).
    pub fn ground_uniforms(&self, vp: &Viewport) -> ([f32; 2], [f32; 4]) {
        let centre = self.ground_at(vp.w / 2.0, vp.h / 2.0);
        let m = self.view.ground_matrix();
        let (kx, ky) = (2.0 / (self.scale * vp.w), 2.0 / (self.scale * vp.h));
        ([centre.0 as f32, centre.1 as f32], [(m[0] * kx) as f32, (m[2] * ky) as f32, (m[1] * kx) as f32, (m[3] * ky) as f32])
    }
}

/// The colour of the top of the level of index `k` (0 for 250, 1 for 1,000, …).
pub fn top_colour(k: usize) -> [f32; 3] {
    let t = (k as f32 / (RAMP_LEVELS - 1) as f32).min(1.0);
    [0, 1, 2].map(|i| TOP_LOW[i] + (TOP_HIGH[i] - TOP_LOW[i]) * t)
}

/// The same as a CSS colour, for the legend.
pub fn top_colour_css(k: usize) -> String {
    let c = top_colour(k);
    format!("#{:02x}{:02x}{:02x}", (c[0] * 255.0).round() as u8, (c[1] * 255.0).round() as u8, (c[2] * 255.0).round() as u8)
}

const VERTEX: &str = r#"#version 300 es
layout(location = 0) in vec2 a_pos;
void main() {
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
"#;

const FRAGMENT: &str = r#"#version 300 es
precision highp float;
precision highp sampler2D;
// the centre of the view (the pivot), in device pixels from the bottom left of the canvas
uniform vec2 u_pivot;
// the world point of the ground at the pivot
uniform vec2 u_centre;
// the world directions that run across the screen (to the right) and up it (away from the eye)
uniform vec2 u_ex;
uniform vec2 u_ey;
// metres a device pixel
uniform float u_px;
// the sine of the angle above the horizon
uniform float u_sin;
// the sine and the cosine of the map's turn; the origin of the world
// coordinates less the corner of the grid; the grid's size (all in metres)
uniform vec2 u_turn;
uniform vec2 u_grid_off;
uniform vec2 u_grid_size;
// the land texture: its corner and its size, in world metres
uniform vec2 u_mask_min;
uniform vec2 u_mask_size;
// metres up the screen for one vehicle per km2 (the height, by the angle's
// factor); the same for the tallest terrace
uniform float u_e;
uniform float u_zmax;
// the width of the light edge of a top, in metres across the screen
uniform float u_edge;
uniform vec3 u_low;
uniform vec3 u_high;
uniform float u_ramp;
uniform float u_wall;
uniform float u_edge_white;
// the world direction towards the light, and how much it lightens and darkens a wall
uniform vec2 u_light;
uniform float u_swing;
uniform sampler2D u_density;
uniform sampler2D u_blocks;
uniform sampler2D u_mask;
out vec4 o_colour;

// the stretch skipped or walked at a time, and the step of the walk, in
// metres of ground (the blocks' values cover a stretch of COARSE about its
// middle, in any direction: see data/density.rs)
const float COARSE = 1000.0;
const float FINE = 125.0;

// the level a density reaches, in vehicles per km2: 250, 1,000, 2,000, …; 0 under the lowest
float level_of(float d) {
    return d < 250.0 ? 0.0 : (d < 1000.0 ? 250.0 : floor(d * 0.001) * 1000.0);
}

// the world point of the ground at u metres across the screen from the pivot and v metres away from the eye
vec2 world(float u, float v) {
    return u_centre + u * u_ex + v * u_ey;
}

vec2 grid_uv(vec2 w) {
    vec2 m = vec2(w.x * u_turn.y - w.y * u_turn.x, w.x * u_turn.x + w.y * u_turn.y) + u_grid_off;
    return m / u_grid_size;
}

float land(vec2 w) {
    return textureLod(u_mask, (w - u_mask_min) / u_mask_size, 0.0).r;
}

// the land averaged over about 100 m (a smaller copy of the texture): for the direction of a shore
float land_wide(vec2 w) {
    return textureLod(u_mask, (w - u_mask_min) / u_mask_size, 2.0).r;
}

// how far up the screen the terrace that stands on a ground point rises, in metres; 0 where there is none
float height(vec2 w) {
    float l = level_of(texture(u_density, grid_uv(w)).r);
    if (l == 0.0) return 0.0;
    if (land(w) < 0.5) return 0.0;
    return l * u_e;
}

bool covers(float u, float v, float s) {
    float h = height(world(u, v));
    return h > 0.0 && h >= s - v * u_sin;
}

void main() {
    vec2 fc = gl_FragCoord.xy - u_pivot;
    // the pixel: its place across, and up the screen, in metres from the pivot
    float u = fc.x * u_px;
    float s = fc.y * u_px;
    // a ground point at v shows at this pixel at the height s - v sin: from
    // the nearest point whose terrace could be tall enough, to the pixel's own ground point
    float v_end = s / u_sin;
    float va = (s - u_zmax - 1.0) / u_sin;
    // only the part of that stretch that lies over the grid
    vec2 a = grid_uv(world(u, va));
    vec2 d = grid_uv(world(u, v_end)) - a;
    float t0 = 0.0;
    float t1 = 1.0;
    if (abs(d.x) < 1e-7) {
        if (a.x < 0.0 || a.x > 1.0) discard;
    } else {
        float p = -a.x / d.x;
        float q = (1.0 - a.x) / d.x;
        t0 = max(t0, min(p, q));
        t1 = min(t1, max(p, q));
    }
    if (abs(d.y) < 1e-7) {
        if (a.y < 0.0 || a.y > 1.0) discard;
    } else {
        float p = -a.y / d.y;
        float q = (1.0 - a.y) / d.y;
        t0 = max(t0, min(p, q));
        t1 = min(t1, max(p, q));
    }
    if (t0 >= t1) discard;
    float span = v_end - va;
    v_end = va + span * t1;
    va = va + span * t0;
    float lo = va;
    float hi = va;
    bool found = false;
    // the grid is 131 km from corner to corner
    for (int i = 0; i < 136; i++) {
        if (va >= v_end) break;
        float vb = min(va + COARSE, v_end);
        float hb = level_of(texture(u_blocks, grid_uv(world(u, 0.5 * (va + vb)))).r) * u_e;
        if (hb > 0.0 && hb >= s - vb * u_sin) {
            // nothing here is taller than hb: start where the pixel's height comes down to it
            float vs = max(va, (s - hb) / u_sin - 1.0);
            lo = vs;
            for (int j = 1; j <= 8; j++) {
                float vj = min(vs + float(j) * FINE, vb);
                if (covers(u, vj, s)) {
                    found = true;
                    hi = vj;
                    break;
                }
                lo = vj;
                if (vj >= vb) break;
            }
            if (found) break;
        }
        va = vb;
    }
    if (!found) discard;
    // where exactly the slab starts to cover the pixel: between a point that does not and one that does
    for (int b = 0; b < 7; b++) {
        float mid = 0.5 * (lo + hi);
        if (covers(u, mid, s)) hi = mid; else lo = mid;
    }
    vec2 q = world(u, hi);
    float h = height(q);
    float z = s - hi * u_sin;
    float v = z / u_e;
    vec3 colour;
    if (z >= h - 1.5) {
        // the top of a terrace
        float l = h / u_e;
        float k = l < 500.0 ? 0.0 : floor(l * 0.001 + 0.5);
        colour = mix(u_low, u_high, min(k / u_ramp, 1.0));
        // its thin light edge: where the terrace ends within the edge's width
        vec2 ex = u_edge * u_ex;
        vec2 ey = (u_edge / u_sin) * u_ey;
        float lower = min(min(height(q + ex), height(q - ex)), min(height(q + ey), height(q - ey)));
        if (lower < h - 0.5) colour = mix(colour, vec3(1.0), u_edge_white);
    } else {
        // the wall of the slab this height belongs to
        float k = v <= 250.0 ? 0.0 : ceil(v * 0.001 - 1e-4);
        colour = mix(u_low, u_high, min(k / u_ramp, 1.0)) * u_wall;
        // which way the wall faces: down the slope of the surface, or of the land where the wall is the
        // cut at the water (the ground point just before the wall is then not land)
        vec2 g;
        if (land(world(u, lo)) < 0.5) {
            g = vec2(land_wide(q + vec2(100.0, 0.0)) - land_wide(q - vec2(100.0, 0.0)), land_wide(q + vec2(0.0, 100.0)) - land_wide(q - vec2(0.0, 100.0)));
        } else {
            g = vec2(texture(u_density, grid_uv(q + vec2(125.0, 0.0))).r - texture(u_density, grid_uv(q - vec2(125.0, 0.0))).r,
                     texture(u_density, grid_uv(q + vec2(0.0, 125.0))).r - texture(u_density, grid_uv(q - vec2(0.0, 125.0))).r);
        }
        float gg = dot(g, g);
        // the light fixed to the ground: a wall that faces it is lighter, one that faces away darker
        float lit = gg > 0.0 ? -dot(g, u_light) * inversesqrt(gg) : 0.0;
        colour *= 1.0 + u_swing * lit;
    }
    o_colour = vec4(colour, 1.0);
}
"#;

/// The land of the 82 as a texture, in world coordinates.
struct LandMask {
    texture: WebGlTexture,
    min: [f32; 2],
    size: [f32; 2],
    pub px: (i32, i32),
}

pub struct DensityLayer {
    program: WebGlProgram,
    vao: WebGlVertexArrayObject,
    density: WebGlTexture,
    blocks: WebGlTexture,
    mask: Option<LandMask>,
    u: Uniforms,
    /// Whether a surface has been handed over.
    pub has_surface: bool,
}

struct Uniforms {
    pivot: Option<WebGlUniformLocation>,
    centre: Option<WebGlUniformLocation>,
    ex: Option<WebGlUniformLocation>,
    ey: Option<WebGlUniformLocation>,
    light: Option<WebGlUniformLocation>,
    swing: Option<WebGlUniformLocation>,
    px: Option<WebGlUniformLocation>,
    sin: Option<WebGlUniformLocation>,
    turn: Option<WebGlUniformLocation>,
    grid_off: Option<WebGlUniformLocation>,
    grid_size: Option<WebGlUniformLocation>,
    mask_min: Option<WebGlUniformLocation>,
    mask_size: Option<WebGlUniformLocation>,
    e: Option<WebGlUniformLocation>,
    zmax: Option<WebGlUniformLocation>,
    edge: Option<WebGlUniformLocation>,
    low: Option<WebGlUniformLocation>,
    high: Option<WebGlUniformLocation>,
    ramp: Option<WebGlUniformLocation>,
    wall: Option<WebGlUniformLocation>,
    edge_white: Option<WebGlUniformLocation>,
    density: Option<WebGlUniformLocation>,
    blocks: Option<WebGlUniformLocation>,
    mask: Option<WebGlUniformLocation>,
}

/// A texture of one channel of 16-bit floating-point numbers (the graphics
/// card reads between its values without any extension).
fn float_texture(gl: &Gl, w: usize, h: usize, filter: u32) -> Result<WebGlTexture, String> {
    let texture = gl.create_texture().ok_or("cannot create a texture")?;
    gl.bind_texture(Gl::TEXTURE_2D, Some(&texture));
    gl.tex_storage_2d(Gl::TEXTURE_2D, 1, Gl::R16F, w as i32, h as i32);
    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, filter as i32);
    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MAG_FILTER, filter as i32);
    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE as i32);
    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE as i32);
    Ok(texture)
}

fn upload(gl: &Gl, texture: &WebGlTexture, w: usize, h: usize, values: &[f32]) -> Result<(), String> {
    debug_assert_eq!(values.len(), w * h);
    gl.bind_texture(Gl::TEXTURE_2D, Some(texture));
    // SAFETY: the view is used by this one call, during which nothing is allocated in the module's memory
    let view = unsafe { js_sys::Float32Array::view(values) };
    gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_array_buffer_view(Gl::TEXTURE_2D, 0, 0, 0, w as i32, h as i32, Gl::RED, Gl::FLOAT, Some(&view))
        .map_err(|_| "cannot hand the surface to the graphics card".to_string())
}

impl DensityLayer {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = gl::program(gl, VERTEX, FRAGMENT)?;
        let vao = gl.create_vertex_array().ok_or("cannot create a vertex array")?;
        gl.bind_vertex_array(Some(&vao));
        // one triangle that covers the canvas
        let corners: [f32; 6] = [-1.0, -1.0, 3.0, -1.0, -1.0, 3.0];
        gl::static_buffer(gl, Gl::ARRAY_BUFFER, gl::bytes_of(&corners))?;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, Gl::FLOAT, false, 8, 0);
        gl.bind_vertex_array(None);
        let density = float_texture(gl, PCOLS, PROWS, Gl::LINEAR)?;
        let blocks = float_texture(gl, BCOLS, BROWS, Gl::NEAREST)?;
        let name = |n: &str| gl::uniform(gl, &program, n);
        let u = Uniforms {
            pivot: name("u_pivot"),
            centre: name("u_centre"),
            ex: name("u_ex"),
            ey: name("u_ey"),
            light: name("u_light"),
            swing: name("u_swing"),
            px: name("u_px"),
            sin: name("u_sin"),
            turn: name("u_turn"),
            grid_off: name("u_grid_off"),
            grid_size: name("u_grid_size"),
            mask_min: name("u_mask_min"),
            mask_size: name("u_mask_size"),
            e: name("u_e"),
            zmax: name("u_zmax"),
            edge: name("u_edge"),
            low: name("u_low"),
            high: name("u_high"),
            ramp: name("u_ramp"),
            wall: name("u_wall"),
            edge_white: name("u_edge_white"),
            density: name("u_density"),
            blocks: name("u_blocks"),
            mask: name("u_mask"),
        };
        Ok(DensityLayer { program, vao, density, blocks, mask: None, u, has_surface: false })
    }

    pub fn has_mask(&self) -> bool {
        self.mask.is_some()
    }

    /// The size of the land texture, in pixels, and the metres one of them covers.
    pub fn mask_info(&self) -> Option<(i32, i32, f64)> {
        self.mask.as_ref().map(|m| (m.px.0, m.px.1, m.size[0] as f64 / m.px.0 as f64))
    }

    /// Draw the land of the 82 (the coarse outlines: the land, less the
    /// water) into a texture of its own, once. Returns false while the base
    /// map has no coarse level yet.
    pub fn make_mask(&mut self, gl: &Gl, basemap: &Basemap, bounds: &Bounds) -> Result<bool, String> {
        if !basemap.has_coarse() || bounds.is_empty() {
            return Ok(false);
        }
        let (x0, y0) = (bounds.x0 - MASK_MARGIN_M, bounds.y0 - MASK_MARGIN_M);
        let (w_m, h_m) = (bounds.width() + 2.0 * MASK_MARGIN_M, bounds.height() + 2.0 * MASK_MARGIN_M);
        let limit = gl.get_parameter(Gl::MAX_TEXTURE_SIZE).ok().and_then(|v| v.as_f64()).unwrap_or(2048.0) as i32;
        let long = MASK_MAX_PX.min(limit);
        let (w, h) = if w_m >= h_m { (long, ((long as f64 * h_m / w_m).ceil() as i32).max(1)) } else { (((long as f64 * w_m / h_m).ceil() as i32).max(1), long) };
        let texture = gl.create_texture().ok_or("cannot create a texture")?;
        gl.bind_texture(Gl::TEXTURE_2D, Some(&texture));
        // with its smaller copies: the shader reads the land itself for the cut (the largest copy, always),
        // and a copy averaged over about 100 m for the direction a shore faces
        let levels = 32 - (w.max(h) as u32).leading_zeros() as i32;
        gl.tex_storage_2d(Gl::TEXTURE_2D, levels, Gl::R8, w, h);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, Gl::LINEAR_MIPMAP_LINEAR as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MAG_FILTER, Gl::LINEAR as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE as i32);
        let frame = gl.create_framebuffer().ok_or("cannot create a framebuffer")?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&frame));
        gl.framebuffer_texture_2d(Gl::FRAMEBUFFER, Gl::COLOR_ATTACHMENT0, Gl::TEXTURE_2D, Some(&texture), 0);
        let stencil = gl.create_renderbuffer().ok_or("cannot create a renderbuffer")?;
        gl.bind_renderbuffer(Gl::RENDERBUFFER, Some(&stencil));
        gl.renderbuffer_storage(Gl::RENDERBUFFER, Gl::STENCIL_INDEX8, w, h);
        gl.framebuffer_renderbuffer(Gl::FRAMEBUFFER, Gl::STENCIL_ATTACHMENT, Gl::RENDERBUFFER, Some(&stencil));
        let complete = gl.check_framebuffer_status(Gl::FRAMEBUFFER) == Gl::FRAMEBUFFER_COMPLETE;
        if complete {
            gl.viewport(0, 0, w, h);
            gl.disable(Gl::BLEND);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear_stencil(0);
            gl.stencil_mask(0xFF);
            gl.clear(Gl::COLOR_BUFFER_BIT | Gl::STENCIL_BUFFER_BIT);
            let centre = [(x0 + w_m / 2.0) as f32, (y0 + h_m / 2.0) as f32];
            let k = [(2.0 / w_m) as f32, (2.0 / h_m) as f32];
            basemap.draw_land_mask(gl, centre, k);
        }
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        gl.bind_renderbuffer(Gl::RENDERBUFFER, None);
        gl.delete_framebuffer(Some(&frame));
        gl.delete_renderbuffer(Some(&stencil));
        if complete {
            gl.bind_texture(Gl::TEXTURE_2D, Some(&texture));
            gl.generate_mipmap(Gl::TEXTURE_2D);
        }
        if !complete {
            gl.delete_texture(Some(&texture));
            return Err("the graphics card cannot draw the land into a texture".into());
        }
        if let Some(old) = self.mask.take() {
            gl.delete_texture(Some(&old.texture));
        }
        self.mask = Some(LandMask { texture, min: [x0 as f32, y0 as f32], size: [w_m as f32, h_m as f32], px: (w, h) });
        Ok(true)
    }

    /// Hand over the surface of one moment: the smoothed grid and the
    /// largest value around each block (`data::density::Surface`).
    pub fn set_surface(&mut self, gl: &Gl, texels: &[f32], blocks: &[f32]) -> Result<(), String> {
        upload(gl, &self.density, PCOLS, PROWS, texels)?;
        upload(gl, &self.blocks, BCOLS, BROWS, blocks)?;
        self.has_surface = true;
        Ok(())
    }

    /// Draw the terraces over the ground already drawn. `top_level` is the
    /// highest level the surface reaches, in vehicles per km² (0: none).
    pub fn draw(&self, gl: &Gl, o: &ObliqueDraw, vp: &Viewport, top_level: f64) {
        let Some(mask) = &self.mask else {
            return;
        };
        if !self.has_surface || top_level <= 0.0 {
            return;
        }
        let turn = MAP_TURN_DEG.to_radians();
        let cell = CELL_M as f64;
        let (ex, ey) = (o.view.ex(), o.view.ey());
        // metres up the screen for one vehicle per km2
        let e = METRES_PER_VEHICLE_PER_KM2 * o.view.height_factor();
        gl.disable(Gl::BLEND);
        gl.use_program(Some(&self.program));
        gl.uniform2f(self.u.pivot.as_ref(), (o.pivot.0 * vp.dpr) as f32, ((vp.h - o.pivot.1) * vp.dpr) as f32);
        gl.uniform2f(self.u.centre.as_ref(), o.ground.0 as f32, o.ground.1 as f32);
        gl.uniform2f(self.u.ex.as_ref(), ex.0 as f32, ex.1 as f32);
        gl.uniform2f(self.u.ey.as_ref(), ey.0 as f32, ey.1 as f32);
        gl.uniform1f(self.u.px.as_ref(), (o.scale / vp.dpr) as f32);
        gl.uniform1f(self.u.sin.as_ref(), o.view.sin_el() as f32);
        gl.uniform2f(self.u.turn.as_ref(), turn.sin() as f32, turn.cos() as f32);
        gl.uniform2f(self.u.grid_off.as_ref(), (ORIGIN_X - PADDED_X0 as f64) as f32, (ORIGIN_Y - PADDED_Y0 as f64) as f32);
        gl.uniform2f(self.u.grid_size.as_ref(), (PCOLS as f64 * cell) as f32, (PROWS as f64 * cell) as f32);
        gl.uniform2f(self.u.mask_min.as_ref(), mask.min[0], mask.min[1]);
        gl.uniform2f(self.u.mask_size.as_ref(), mask.size[0], mask.size[1]);
        gl.uniform1f(self.u.e.as_ref(), e as f32);
        gl.uniform1f(self.u.zmax.as_ref(), (top_level * e) as f32);
        // one CSS pixel
        gl.uniform1f(self.u.edge.as_ref(), o.scale as f32);
        gl.uniform3f(self.u.low.as_ref(), TOP_LOW[0], TOP_LOW[1], TOP_LOW[2]);
        gl.uniform3f(self.u.high.as_ref(), TOP_HIGH[0], TOP_HIGH[1], TOP_HIGH[2]);
        gl.uniform1f(self.u.ramp.as_ref(), (RAMP_LEVELS - 1) as f32);
        gl.uniform1f(self.u.wall.as_ref(), WALL_FACTOR);
        gl.uniform1f(self.u.edge_white.as_ref(), EDGE_WHITE);
        gl.uniform2f(self.u.light.as_ref(), LIGHT_WORLD.0 as f32, LIGHT_WORLD.1 as f32);
        gl.uniform1f(self.u.swing.as_ref(), LIGHT_SWING as f32);
        gl.active_texture(Gl::TEXTURE0);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.density));
        gl.uniform1i(self.u.density.as_ref(), 0);
        gl.active_texture(Gl::TEXTURE1);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.blocks));
        gl.uniform1i(self.u.blocks.as_ref(), 1);
        gl.active_texture(Gl::TEXTURE2);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&mask.texture));
        gl.uniform1i(self.u.mask.as_ref(), 2);
        gl.bind_vertex_array(Some(&self.vao));
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        gl.active_texture(Gl::TEXTURE0);
        gl.enable(Gl::BLEND);
    }
}
