//! The density view on the graphics card: terraces of vehicles per km²,
//! stacked over the turned map and seen from the south-south-east, at a fixed
//! angle above the horizon.
//!
//! The picture is that of the stills test (`prep/density_stills_test.py`):
//! an oblique parallel view. A ground point keeps its place across the
//! screen; up the screen its distance is shortened by the sine of the angle;
//! a height is added straight up. A terrace of level L stands `L ×
//! METRES_PER_VEHICLE_PER_KM2` metres high: heights are ground lengths, so
//! they follow the zoom.
//!
//! How it is drawn: the ground first (the base map and the autoroutes, by
//! the map's own programs, with the shortened vertical scale); then one pass
//! over the canvas. For each pixel the fragment shader looks for the nearest
//! slab that covers it: it walks the ground points whose terrace could reach
//! the pixel, from the nearest to the pixel's own ground point (a higher
//! slice of a terrace always lies nearer the eye than a lower one, so the
//! first one met is the one seen). This is the stack of slices of the
//! stills test, each level a slice raised to its height with its wall under
//! it, found pixel by pixel instead of painted slice by slice: the number of
//! slices then no longer grows with the zoom. Two small textures make the
//! walk short: the surface itself (the padded 250 m grid, read between the
//! centres of its cells), and the largest value in and around each block of
//! 1 km, which lets whole stretches be skipped.
//!
//! The land of the 82: a third texture, drawn once on the graphics card from
//! the coarse outlines by the base map's own programs (the land, then the
//! water through its stencil), so the terraces are cut where the map's water
//! is, to about 26 m.
//!
//! Nothing here reads a value back: there is no read-out under the pointer.

use web_sys::{WebGlProgram, WebGlTexture, WebGlUniformLocation, WebGlVertexArrayObject};

use super::basemap::Basemap;
use super::camera::{Bounds, Camera, Viewport, MAP_TURN_DEG, ORIGIN_X, ORIGIN_Y};
use super::gl::{self, Gl};
use crate::data::density::{BCOLS, BROWS, CELL_M, PADDED_X0, PADDED_Y0, PCOLS, PROWS};

/// The view is seen from this angle above the horizon, in degrees.
pub const VIEW_ELEVATION_DEG: f64 = 50.0;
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

/// The sine of the angle of view: the ground's shortening up the screen.
pub fn sin_elevation() -> f64 {
    VIEW_ELEVATION_DEG.to_radians().sin()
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
// half the canvas, in device pixels
uniform vec2 u_half;
// the world point at the centre of the canvas, on the ground
uniform vec2 u_centre;
// metres a device pixel
uniform float u_px;
// the sine of the angle of view
uniform float u_sin;
// the sine and the cosine of the map's turn; the origin of the world
// coordinates less the corner of the grid; the grid's size (all in metres)
uniform vec2 u_turn;
uniform vec2 u_grid_off;
uniform vec2 u_grid_size;
// the land texture: its corner and its size, in world metres
uniform vec2 u_mask_min;
uniform vec2 u_mask_size;
// metres of height for one vehicle per km2; the height of the tallest terrace
uniform float u_e;
uniform float u_zmax;
// the width of the light edge of a top, in metres across the screen
uniform float u_edge;
uniform vec3 u_low;
uniform vec3 u_high;
uniform float u_ramp;
uniform float u_wall;
uniform float u_edge_white;
uniform sampler2D u_density;
uniform sampler2D u_blocks;
uniform sampler2D u_mask;
out vec4 o_colour;

// the stretch skipped or walked at a time, and the step of the walk, in
// metres of ground (the blocks' values cover a stretch of COARSE about its
// middle: see data/density.rs)
const float COARSE = 1000.0;
const float FINE = 125.0;

// the level a density reaches, in vehicles per km2: 250, 1,000, 2,000, …; 0 under the lowest
float level_of(float d) {
    return d < 250.0 ? 0.0 : (d < 1000.0 ? 250.0 : floor(d * 0.001) * 1000.0);
}

vec2 grid_uv(vec2 w) {
    vec2 m = vec2(w.x * u_turn.y - w.y * u_turn.x, w.x * u_turn.x + w.y * u_turn.y) + u_grid_off;
    return m / u_grid_size;
}

// the height of the terrace that stands on a ground point, in metres; 0 where there is none
float height(vec2 w) {
    float l = level_of(texture(u_density, grid_uv(w)).r);
    if (l == 0.0) return 0.0;
    if (texture(u_mask, (w - u_mask_min) / u_mask_size).r < 0.5) return 0.0;
    return l * u_e;
}

bool covers(float x, float y, float s) {
    float h = height(vec2(x, y));
    return h > 0.0 && h >= s - y * u_sin;
}

void main() {
    vec2 fc = gl_FragCoord.xy - u_half;
    // the pixel: its place across, and up the screen, in metres
    float x = u_centre.x + fc.x * u_px;
    float s = u_centre.y * u_sin + fc.y * u_px;
    // a ground point at y shows at this pixel at the height s - y sin: from
    // the nearest point whose terrace could be tall enough, to the pixel's own ground point
    float y_end = s / u_sin;
    float ya = (s - u_zmax - 1.0) / u_sin;
    float lo = ya;
    float hi = ya;
    bool found = false;
    for (int i = 0; i < 80; i++) {
        if (ya >= y_end) break;
        float yb = min(ya + COARSE, y_end);
        float hb = level_of(texture(u_blocks, grid_uv(vec2(x, 0.5 * (ya + yb)))).r) * u_e;
        if (hb > 0.0 && hb >= s - yb * u_sin) {
            // nothing here is taller than hb: start where the pixel's height comes down to it
            float ys = max(ya, (s - hb) / u_sin - 1.0);
            lo = ys;
            for (int j = 1; j <= 8; j++) {
                float yj = min(ys + float(j) * FINE, yb);
                if (covers(x, yj, s)) {
                    found = true;
                    hi = yj;
                    break;
                }
                lo = yj;
                if (yj >= yb) break;
            }
            if (found) break;
        }
        ya = yb;
    }
    if (!found) discard;
    // where exactly the slab starts to cover the pixel: between a point that does not and one that does
    for (int b = 0; b < 7; b++) {
        float mid = 0.5 * (lo + hi);
        if (covers(x, mid, s)) hi = mid; else lo = mid;
    }
    vec2 q = vec2(x, hi);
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
        float ey = u_edge / u_sin;
        float lower = min(min(height(q + vec2(u_edge, 0.0)), height(q - vec2(u_edge, 0.0))), min(height(q + vec2(0.0, ey)), height(q - vec2(0.0, ey))));
        if (lower < h - 0.5) colour = mix(colour, vec3(1.0), u_edge_white);
    } else {
        // the wall of the slab this height belongs to
        float k = v <= 250.0 ? 0.0 : ceil(v * 0.001 - 1e-4);
        colour = mix(u_low, u_high, min(k / u_ramp, 1.0)) * u_wall;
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
    half: Option<WebGlUniformLocation>,
    centre: Option<WebGlUniformLocation>,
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
            half: name("u_half"),
            centre: name("u_centre"),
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
        gl.tex_storage_2d(Gl::TEXTURE_2D, 1, Gl::R8, w, h);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, Gl::LINEAR as i32);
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
    pub fn draw(&self, gl: &Gl, cam: &Camera, vp: &Viewport, top_level: f64) {
        let Some(mask) = &self.mask else {
            return;
        };
        if !self.has_surface || top_level <= 0.0 {
            return;
        }
        let (w, h) = ((vp.w * vp.dpr).round() as f32, (vp.h * vp.dpr).round() as f32);
        let turn = MAP_TURN_DEG.to_radians();
        let cell = CELL_M as f64;
        gl.disable(Gl::BLEND);
        gl.use_program(Some(&self.program));
        gl.uniform2f(self.u.half.as_ref(), w / 2.0, h / 2.0);
        gl.uniform2f(self.u.centre.as_ref(), cam.cx as f32, cam.cy as f32);
        gl.uniform1f(self.u.px.as_ref(), (cam.scale / vp.dpr) as f32);
        gl.uniform1f(self.u.sin.as_ref(), sin_elevation() as f32);
        gl.uniform2f(self.u.turn.as_ref(), turn.sin() as f32, turn.cos() as f32);
        gl.uniform2f(self.u.grid_off.as_ref(), (ORIGIN_X - PADDED_X0 as f64) as f32, (ORIGIN_Y - PADDED_Y0 as f64) as f32);
        gl.uniform2f(self.u.grid_size.as_ref(), (PCOLS as f64 * cell) as f32, (PROWS as f64 * cell) as f32);
        gl.uniform2f(self.u.mask_min.as_ref(), mask.min[0], mask.min[1]);
        gl.uniform2f(self.u.mask_size.as_ref(), mask.size[0], mask.size[1]);
        gl.uniform1f(self.u.e.as_ref(), METRES_PER_VEHICLE_PER_KM2 as f32);
        gl.uniform1f(self.u.zmax.as_ref(), (top_level * METRES_PER_VEHICLE_PER_KM2) as f32);
        // one CSS pixel
        gl.uniform1f(self.u.edge.as_ref(), cam.scale as f32);
        gl.uniform3f(self.u.low.as_ref(), TOP_LOW[0], TOP_LOW[1], TOP_LOW[2]);
        gl.uniform3f(self.u.high.as_ref(), TOP_HIGH[0], TOP_HIGH[1], TOP_HIGH[2]);
        gl.uniform1f(self.u.ramp.as_ref(), (RAMP_LEVELS - 1) as f32);
        gl.uniform1f(self.u.wall.as_ref(), WALL_FACTOR);
        gl.uniform1f(self.u.edge_white.as_ref(), EDGE_WHITE);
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
