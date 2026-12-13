//! The dots: the vertex buffer built once from the grid, the rule of their
//! size and opacity, and the program that draws them.
//!
//! One vertex for each stretch of a life (16 bytes): where it is, from when
//! to when it is drawn, and its fuel class. The vertex shader keeps a vertex
//! only while `start <= T < end`; so moving the year changes one uniform, and
//! zooming or panning changes two. Nothing is uploaded again.
//!
//! The model after 2025 adds one number for each vertex, in a buffer of its
//! own (2 bytes a vertex): the time at which the dot leaves the model's
//! picture (`leaving_times`). It is uploaded when the mode is first switched
//! on; the buffer of the vertices is not touched.

use web_sys::{WebGlBuffer, WebGlProgram, WebGlUniformLocation, WebGlVertexArrayObject};

use super::camera::{to_world, Bounds, CLOSEST_M_PER_PX};
use super::gl::{self, Gl};
use crate::data::grid::{for_each_stretch, Grid, Rng, Stretch, NEVER, TIME_UNITS};
use crate::data::model::Model;

// ---------------------------------------------------------------- the video's style

/// The colours of the three fuel classes (other, hybrid, battery-electric),
/// as the video draws them; before the data give classes (2011) every dot is
/// in the first.
pub const CLASS_COLOURS: [[f32; 3]; 3] = [
    [0x1B as f32 / 255.0, 0x3A as f32 / 255.0, 0x6B as f32 / 255.0],
    [0xF4 as f32 / 255.0, 0x72 as f32 / 255.0, 0x30 as f32 / 255.0],
    [0x00 as f32 / 255.0, 0xB8 as f32 / 255.0, 0x94 as f32 / 255.0],
];

/// The video's wide frame: the 82 municipalities fit a box of 1,920 × 754
/// pixels less 12 pixels a side.
pub const VIDEO_FRAME_PX: f64 = 1920.0;
pub const VIDEO_MAP_BOX_PX: (f64, f64) = (1920.0, 754.0);
pub const VIDEO_MARGIN_PX: f64 = 12.0;

/// The video's opacity rule in the wide frame: full opacity up to `N_LOW`
/// living dots, then falling with the logarithm of their number to
/// `OPACITY_FLOOR` at `N_HIGH`.
pub const OPACITY_FLOOR: f64 = 0.03;
pub const N_LOW: f64 = 20_000.0;
pub const N_HIGH: f64 = 2_577_078.0;

/// The video's radius rule, in pixels of its frame: the square root of
/// 18,000 m over the width of the view in metres, kept between 1 (the wide
/// frame) and 2 (the close view).
pub const RADIUS_RULE_M: f64 = 18_000.0;
pub const WIDE_RADIUS_PX: f64 = 1.0;
pub const CLOSE_RADIUS_PX: f64 = 2.0;

/// A dot is never drawn smaller than this radius, in device pixels; below it
/// the opacity is lowered by the ratio of the areas instead.
pub const MIN_RADIUS_DEVICE_PX: f64 = 0.5;
/// The lowest opacity used: under it an 8-bit canvas no longer adds up dots.
pub const MIN_ALPHA: f64 = 0.012;

/// The scale of the video's wide frame for these bounds, in metres a pixel.
pub fn video_wide_scale(bounds: &Bounds) -> f64 {
    (bounds.width() / (VIDEO_MAP_BOX_PX.0 - 2.0 * VIDEO_MARGIN_PX)).max(bounds.height() / (VIDEO_MAP_BOX_PX.1 - 2.0 * VIDEO_MARGIN_PX))
}

/// 0 at the closest view, 1 at the video's wide frame and beyond; between
/// them, the logarithm of the scale.
pub fn wideness(scale: f64, wide_scale: f64) -> f64 {
    if wide_scale <= CLOSEST_M_PER_PX {
        return 1.0;
    }
    ((scale / CLOSEST_M_PER_PX).ln() / (wide_scale / CLOSEST_M_PER_PX).ln()).clamp(0.0, 1.0)
}

/// 0 up to `N_LOW` living dots, 1 at `N_HIGH`; between them, the logarithm
/// of their number (the video's rule).
pub fn crowding(n_dots: f64) -> f64 {
    ((n_dots.max(1.0) / N_LOW).ln() / (N_HIGH / N_LOW).ln()).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DotStyle {
    /// Radius in device pixels.
    pub radius_px: f32,
    pub alpha: f32,
}

/// The size and the opacity of the dots at a scale (metres a CSS pixel).
///
/// - Opacity: `OPACITY_FLOOR ^ (crowding × wideness)`: the video's value in
///   its wide frame, 1 in the close view, and continuous between the two.
/// - Radius: the video's rule, with the width of its frame taken as 1,920
///   pixels at this scale: 2 pixels up to 2.34 m a pixel, 1 pixel from
///   9.4 m a pixel.
/// - Wider than the video's wide frame (a small window), the radius shrinks
///   with the scale, as far as the dots are crowded, so that the picture keeps
///   the video's look; under half a device pixel the opacity takes over.
pub fn dot_style(scale: f64, wide_scale: f64, n_dots: f64, dpr: f64) -> DotStyle {
    let crowd = crowding(n_dots);
    let mut alpha = OPACITY_FLOOR.powf(crowd * wideness(scale, wide_scale));
    let mut radius = (RADIUS_RULE_M / (VIDEO_FRAME_PX * scale)).sqrt().clamp(WIDE_RADIUS_PX, CLOSE_RADIUS_PX);
    if scale > wide_scale {
        radius *= (wide_scale / scale).powf(crowd);
    }
    let mut radius_device = radius * dpr;
    if radius_device < MIN_RADIUS_DEVICE_PX {
        alpha *= (radius_device / MIN_RADIUS_DEVICE_PX).powi(2);
        radius_device = MIN_RADIUS_DEVICE_PX;
    }
    DotStyle { radius_px: radius_device as f32, alpha: alpha.max(MIN_ALPHA) as f32 }
}

// ---------------------------------------------------------------- the vertex buffer

/// One stretch of a life, as the graphics card receives it: 16 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vertex {
    /// World coordinates (see `camera.rs`), metres.
    pub x: f32,
    pub y: f32,
    /// Drawn while `start <= T < end`, in `grid::TIME_UNITS` a year from the
    /// start of the record's first year.
    pub start: u16,
    pub end: u16,
    /// 0 other, 1 hybrid, 2 battery-electric.
    pub class: u8,
    pub pad: [u8; 3],
}

/// The side of a tile, in metres: the vertices are stored tile after tile so
/// that a close view draws only the tiles it shows.
pub const TILE_M: f64 = 5000.0;
/// The tiles form a square lattice of this many tiles a side, centred on the
/// origin of the world coordinates (320 km across: far more than the data).
pub const TILES_SIDE: usize = 64;

fn tile_coord(w: f64) -> usize {
    ((w / TILE_M).floor() as i64 + TILES_SIDE as i64 / 2).clamp(0, TILES_SIDE as i64 - 1) as usize
}

fn tile_of(wx: f32, wy: f32) -> usize {
    tile_coord(wy as f64) * TILES_SIDE + tile_coord(wx as f64)
}

pub struct DotBuffer {
    /// Sorted by tile (rows of the lattice from the south, each from the
    /// west); inside a tile, in a random order.
    pub vertices: Vec<Vertex>,
    /// The vertices of tile `i` are `tile_first[i] .. tile_first[i + 1]`.
    pub tile_first: Vec<u32>,
}

fn world_f32(x: f64, y: f64) -> (f32, f32) {
    let (wx, wy) = to_world(x, y);
    (wx as f32, wy as f32)
}

/// Walk the stretches in the file's order of the lives and give each its
/// slot in the buffer, before the shuffle: the next free slot of its tile.
/// `f` receives the stretch, its slot and its world coordinates.
fn place(grid: &Grid, seed: u64, tile_first: &[u32], mut f: impl FnMut(&Stretch, usize, f32, f32)) {
    let mut cursor: Vec<u32> = tile_first[..TILES_SIDE * TILES_SIDE].to_vec();
    for_each_stretch(grid, seed, |s| {
        let (wx, wy) = world_f32(s.x, s.y);
        let slot = &mut cursor[tile_of(wx, wy)];
        f(s, *slot as usize, wx, wy);
        *slot += 1;
    });
}

/// The shuffle inside each tile, as a sequence of swaps of two slots. The
/// same seed and the same tiles always give the same swaps: whatever is
/// stored slot by slot (the vertices, the leaving times) is shuffled alike.
fn shuffle_tiles(tile_first: &[u32], seed: u64, mut swap: impl FnMut(usize, usize)) {
    let mut rng = Rng::new(seed ^ 0x5DEE_CE66_D1CE_4E5B);
    for tile in 0..TILES_SIDE * TILES_SIDE {
        let first = tile_first[tile] as usize;
        let len = tile_first[tile + 1] as usize - first;
        for i in (1..len).rev() {
            let j = rng.below(i as u32 + 1) as usize;
            swap(first + i, first + j);
        }
    }
}

impl DotBuffer {
    /// Build the buffer from the decoded grid. The same seed gives the same
    /// buffer.
    ///
    /// Two passes over the lives with the same seed: the first counts the
    /// vertices of each tile, the second writes each vertex straight into its
    /// tile's slots (no second copy of the buffer is ever held). Then each
    /// tile is shuffled: where dots overlap, the one drawn last shows, and a
    /// fixed order would always favour the same lives (the newest, so the
    /// newer fuel classes).
    pub fn build(grid: &Grid, seed: u64) -> DotBuffer {
        let n_tiles = TILES_SIDE * TILES_SIDE;
        let mut tile_first = vec![0u32; n_tiles + 1];
        for_each_stretch(grid, seed, |s| {
            let (wx, wy) = world_f32(s.x, s.y);
            tile_first[tile_of(wx, wy) + 1] += 1;
        });
        for i in 0..n_tiles {
            tile_first[i + 1] += tile_first[i];
        }
        let total = tile_first[n_tiles] as usize;
        let mut vertices = vec![Vertex::default(); total];
        place(grid, seed, &tile_first, |s, slot, wx, wy| {
            vertices[slot] = Vertex { x: wx, y: wy, start: s.start, end: s.end, class: s.class, pad: [0; 3] };
        });
        shuffle_tiles(&tile_first, seed, |i, j| vertices.swap(i, j));
        DotBuffer { vertices, tile_first }
    }

    pub fn byte_len(&self) -> usize {
        std::mem::size_of_val(self.vertices.as_slice())
    }

    pub fn tiles_used(&self) -> usize {
        self.tile_first.windows(2).filter(|w| w[1] > w[0]).count()
    }
}

// ---------------------------------------------------------------- the model after 2025

/// The leaving time of a vertex that is not a dot living at the end of the
/// record's last year: it has none.
pub const NO_LEAVING_TIME: u16 = 0;

/// The time, in `TIME_UNITS` a year from the start of the record's first
/// year, of the end of the record's last year (T = 2026 for a record that
/// ends in 2025): the moment at which the model after 2025 starts.
pub fn base_time_units(grid_n_years: u32) -> u16 {
    (grid_n_years * TIME_UNITS) as u16
}

/// Whether a vertex is in the model's picture at time `t` (in time units),
/// exactly as the vertex shader decides it with the model switched on and its
/// opening fade over: `leave` is the vertex's leaving time, `base` the time of
/// the end of the record's last year.
#[inline]
pub fn in_model_picture(v: &Vertex, leave: u16, t: u16, base: u16) -> bool {
    let mut show = v.start <= t && t < v.end;
    if show && leave != NO_LEAVING_TIME {
        // a leaving time in the record's last year: not in the model's picture at all
        show = leave > base && t < leave;
    }
    show
}

/// The leaving times of the model after 2025, one for each vertex of the
/// buffer built from the same grid with the same seed, in the buffer's order.
///
/// The pairing is that of `prep/FORMAT_GRID.md`, part 2: for each record (a
/// cell and a part) and each class at the end of the last year, the record's
/// lives living at that year end, in the grid file's order of the lives, take
/// the leaving years of the model file's group in its order. The pairing is
/// made from the decoded lives; the buffer's order plays no part in it: each
/// leaving time is written in the slot its vertex had before the shuffle, and
/// the same shuffle is then applied.
///
/// A dot that leaves at the year end X disappears during the year X: its
/// leaving time is X + u, u drawn in (0, 1]. At every whole T the vertices
/// with T < leaving time are therefore the model's dots of the year end
/// T − 1. The dots with X = the last year of the record (the vehicles already
/// aged 40 or more) get a time in that year: they are in the record's last
/// picture and not in the model's.
///
/// A vertex that is not a dot living at the end of the last year (a life that
/// has left, or an earlier stretch of a life that changed class) gets
/// `NO_LEAVING_TIME`.
pub fn leaving_times(grid: &Grid, model: &Model, seed: u64, tile_first: &[u32]) -> Result<Vec<u16>, String> {
    let h = &grid.header;
    let base_index = h.n_years - 1;
    if model.header.year_base != h.year0 + base_index || model.header.n_records != h.n_records {
        return Err("the model file was not built for this grid file".into());
    }
    if (base_index + model.header.n_exit_years) * TIME_UNITS >= NEVER as u32 {
        return Err("the model's years do not fit the time scale of the dots".into());
    }
    let total = *tile_first.last().ok_or("no tiles")? as usize;
    let mut leave = vec![NO_LEAVING_TIME; total];
    // a generator of its own: the places and times of the dots do not depend on the model
    let mut rng = Rng::new(seed ^ 0xA076_1D64_78BD_642F);
    let mut rec = u32::MAX;
    let mut exits = None;
    let mut paired = 0u64;
    let mut error: Option<&'static str> = None;
    place(grid, seed, tile_first, |s, slot, _, _| {
        if s.rec != rec {
            if exits.as_ref().is_some_and(|e: &crate::data::model::RecordExits| !e.exhausted()) {
                error.get_or_insert("the model file has more dots than the grid file for a record");
            }
            rec = s.rec;
            exits = Some(model.record(rec as usize));
        }
        if s.end != NEVER {
            return;
        }
        // the last stretch of a life that never leaves: a dot living at the
        // end of the last year, in its class of that year end
        match exits.as_mut().and_then(|e| e.next(s.class)) {
            Some(x) => {
                leave[slot] = ((base_index + x as u32) * TIME_UNITS + 1 + rng.below(TIME_UNITS)) as u16;
                paired += 1;
            }
            None => {
                error.get_or_insert("the grid file has more dots than the model file for a record and class");
            }
        }
    });
    if exits.as_ref().is_some_and(|e| !e.exhausted()) {
        error.get_or_insert("the model file has more dots than the grid file for a record");
    }
    if let Some(e) = error {
        return Err(e.into());
    }
    if paired != model.header.n_dots as u64 {
        return Err("the pairing does not use every leaving year of the model file".into());
    }
    shuffle_tiles(tile_first, seed, |i, j| leave.swap(i, j));
    Ok(leave)
}

/// The runs of vertices to draw for a view: one for each row of tiles the
/// view touches (first vertex, number of vertices).
pub fn ranges_in_view(tile_first: &[u32], view: &Bounds) -> Vec<(u32, u32)> {
    let (tx0, tx1) = (tile_coord(view.x0), tile_coord(view.x1));
    let (ty0, ty1) = (tile_coord(view.y0), tile_coord(view.y1));
    let mut out: Vec<(u32, u32)> = Vec::new();
    for ty in ty0..=ty1 {
        let first = tile_first[ty * TILES_SIDE + tx0];
        let end = tile_first[ty * TILES_SIDE + tx1 + 1];
        if end == first {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.0 + last.1 == first => last.1 += end - first,
            _ => out.push((first, end - first)),
        }
    }
    out
}

// ---------------------------------------------------------------- drawing

// Two programs. The first draws the record (1899–2025) and is all that runs
// while the model after 2025 is off: it reads nothing of the model. The second
// is used only while the leaving times govern (the model is on, or the picture
// is fading back from it): it reads one more attribute.

const VERTEX_SHADER: &str = r#"#version 300 es
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_times;
layout(location = 2) in float a_class;
uniform vec2 u_centre;
uniform vec2 u_k;
uniform float u_t;
uniform float u_size;
uniform vec3 u_colours[3];
out vec3 v_colour;
void main() {
    if (a_times.x <= u_t && u_t < a_times.y) {
        gl_Position = vec4((a_pos - u_centre) * u_k, 0.0, 1.0);
        gl_PointSize = u_size;
        v_colour = u_colours[int(a_class + 0.5)];
    } else {
        // not in the picture at this time: outside the clip volume
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        gl_PointSize = 0.0;
        v_colour = vec3(0.0);
    }
}
"#;

const FRAGMENT_SHADER: &str = r#"#version 300 es
precision highp float;
uniform float u_size;
uniform float u_radius;
uniform float u_alpha;
in vec3 v_colour;
out vec4 o_colour;
void main() {
    // a round dot with a smooth edge one pixel wide
    float d = length((gl_PointCoord - 0.5) * u_size);
    float cover = clamp(u_radius + 0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) discard;
    o_colour = vec4(v_colour, cover * u_alpha);
}
"#;

const MODEL_VERTEX_SHADER: &str = r#"#version 300 es
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_times;
layout(location = 2) in float a_class;
// the time at which the dot leaves the model's picture (0: the vertex is not
// a dot living at the end of the record's last year, and has none)
layout(location = 3) in float a_leave;
uniform vec2 u_centre;
uniform vec2 u_k;
uniform float u_t;
uniform float u_size;
uniform vec3 u_colours[3];
// the time of the end of the record's last year
uniform float u_base;
// the opacity of the dots that are in the record's last picture and not in
// the model's (they fade out when the model is switched on)
uniform float u_fade;
out vec4 v_colour;
void main() {
    bool show = a_times.x <= u_t && u_t < a_times.y;
    float alpha = 1.0;
    if (show && a_leave > 0.5) {
        if (a_leave <= u_base) {
            alpha = u_fade;
            show = u_fade > 0.0;
        } else {
            show = u_t < a_leave;
        }
    }
    if (show) {
        gl_Position = vec4((a_pos - u_centre) * u_k, 0.0, 1.0);
        gl_PointSize = u_size;
        v_colour = vec4(u_colours[int(a_class + 0.5)], alpha);
    } else {
        // not in the picture at this time: outside the clip volume
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        gl_PointSize = 0.0;
        v_colour = vec4(0.0);
    }
}
"#;

const MODEL_FRAGMENT_SHADER: &str = r#"#version 300 es
precision highp float;
uniform float u_size;
uniform float u_radius;
uniform float u_alpha;
in vec4 v_colour;
out vec4 o_colour;
void main() {
    // a round dot with a smooth edge one pixel wide
    float d = length((gl_PointCoord - 0.5) * u_size);
    float cover = clamp(u_radius + 0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) discard;
    o_colour = vec4(v_colour.rgb, cover * u_alpha * v_colour.a);
}
"#;

/// How a frame uses the leaving times of the model after 2025.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelDraw {
    /// The time of the end of the record's last year, in time units.
    pub base_units: f32,
    /// The opacity (0 to 1) of the dots that are in the record's last picture
    /// and not in the model's.
    pub fade: f32,
}

/// A program of the dots with the places of its uniforms.
struct DotProgram {
    program: WebGlProgram,
    u_centre: Option<WebGlUniformLocation>,
    u_k: Option<WebGlUniformLocation>,
    u_t: Option<WebGlUniformLocation>,
    u_size: Option<WebGlUniformLocation>,
    u_radius: Option<WebGlUniformLocation>,
    u_alpha: Option<WebGlUniformLocation>,
    u_colours: Option<WebGlUniformLocation>,
    /// Only in the program of the model after 2025.
    u_base: Option<WebGlUniformLocation>,
    u_fade: Option<WebGlUniformLocation>,
}

impl DotProgram {
    fn new(gl: &Gl, vertex: &str, fragment: &str) -> Result<Self, String> {
        let program = gl::program(gl, vertex, fragment)?;
        Ok(DotProgram {
            u_centre: gl::uniform(gl, &program, "u_centre"),
            u_k: gl::uniform(gl, &program, "u_k"),
            u_t: gl::uniform(gl, &program, "u_t"),
            u_size: gl::uniform(gl, &program, "u_size"),
            u_radius: gl::uniform(gl, &program, "u_radius"),
            u_alpha: gl::uniform(gl, &program, "u_alpha"),
            u_colours: gl::uniform(gl, &program, "u_colours"),
            u_base: gl::uniform(gl, &program, "u_base"),
            u_fade: gl::uniform(gl, &program, "u_fade"),
            program,
        })
    }
}

/// The model after 2025 on the graphics card: the leaving times, and the
/// program and the vertex array that read them.
struct ModelLayer {
    program: DotProgram,
    vao: WebGlVertexArrayObject,
    leave_buffer: WebGlBuffer,
}

pub struct DotsLayer {
    vao: WebGlVertexArrayObject,
    buffer: WebGlBuffer,
    program: DotProgram,
    /// Set when the model after 2025 is first switched on.
    model: Option<ModelLayer>,
    tile_first: Vec<u32>,
    pub n_vertices: u32,
    pub byte_len: usize,
    /// The bytes of the leaving times on the graphics card (0 until set).
    pub leave_byte_len: usize,
}

impl DotsLayer {
    fn vertex_attributes(gl: &Gl) {
        let stride = std::mem::size_of::<Vertex>() as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, Gl::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 2, Gl::UNSIGNED_SHORT, false, stride, 8);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_with_i32(2, 1, Gl::UNSIGNED_BYTE, false, stride, 12);
    }

    /// Put the buffer on the graphics card (once).
    pub fn new(gl: &Gl, buf: &DotBuffer) -> Result<Self, String> {
        let program = DotProgram::new(gl, VERTEX_SHADER, FRAGMENT_SHADER)?;
        let vao = gl.create_vertex_array().ok_or("cannot create a vertex array")?;
        gl.bind_vertex_array(Some(&vao));
        let buffer = gl::static_buffer(gl, Gl::ARRAY_BUFFER, gl::bytes_of(&buf.vertices))?;
        Self::vertex_attributes(gl);
        gl.bind_vertex_array(None);
        Ok(DotsLayer {
            vao,
            buffer,
            program,
            model: None,
            tile_first: buf.tile_first.clone(),
            n_vertices: buf.vertices.len() as u32,
            byte_len: buf.byte_len(),
            leave_byte_len: 0,
        })
    }

    /// The first vertex of each tile (and, last, the number of vertices).
    pub fn tile_first(&self) -> &[u32] {
        &self.tile_first
    }

    pub fn has_leaving_times(&self) -> bool {
        self.model.is_some()
    }

    /// Put the leaving times of the model after 2025 on the graphics card:
    /// one more attribute for each vertex, in a buffer of its own, with the
    /// program that reads it. The buffer of the vertices is not uploaded
    /// again.
    pub fn set_leaving_times(&mut self, gl: &Gl, leave: &[u16]) -> Result<(), String> {
        if leave.len() != self.n_vertices as usize {
            return Err("the leaving times do not number the vertices".into());
        }
        let program = DotProgram::new(gl, MODEL_VERTEX_SHADER, MODEL_FRAGMENT_SHADER)?;
        let vao = gl.create_vertex_array().ok_or("cannot create a vertex array")?;
        gl.bind_vertex_array(Some(&vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.buffer));
        Self::vertex_attributes(gl);
        let leave_buffer = gl::static_buffer(gl, Gl::ARRAY_BUFFER, gl::bytes_of(leave))?;
        gl.enable_vertex_attrib_array(3);
        gl.vertex_attrib_pointer_with_i32(3, 1, Gl::UNSIGNED_SHORT, false, 2, 0);
        gl.bind_vertex_array(None);
        if let Some(old) = self.model.replace(ModelLayer { program, vao, leave_buffer }) {
            gl.delete_buffer(Some(&old.leave_buffer));
            gl.delete_vertex_array(Some(&old.vao));
            gl.delete_program(Some(&old.program.program));
        }
        self.leave_byte_len = std::mem::size_of_val(leave);
        Ok(())
    }

    /// Draw the tiles the view touches. Returns the number of vertices
    /// handed to the graphics card and the number of draw calls. With
    /// `model`, the leaving times decide which dots of the record's last
    /// picture are drawn (if they have been set).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, gl: &Gl, view: &Bounds, centre: [f32; 2], k: [f32; 2], t_units: f32, style: &DotStyle, colours: &[[f32; 3]; 3], model: Option<ModelDraw>) -> (u32, u32) {
        let p = match (model, &self.model) {
            (Some(m), Some(layer)) => {
                gl.use_program(Some(&layer.program.program));
                gl.bind_vertex_array(Some(&layer.vao));
                gl.uniform1f(layer.program.u_base.as_ref(), m.base_units);
                gl.uniform1f(layer.program.u_fade.as_ref(), m.fade);
                &layer.program
            }
            _ => {
                gl.use_program(Some(&self.program.program));
                gl.bind_vertex_array(Some(&self.vao));
                &self.program
            }
        };
        gl.uniform2f(p.u_centre.as_ref(), centre[0], centre[1]);
        gl.uniform2f(p.u_k.as_ref(), k[0], k[1]);
        gl.uniform1f(p.u_t.as_ref(), t_units);
        // the square that holds the dot and its smooth edge
        let size = (2.0 * style.radius_px + 1.0).ceil();
        gl.uniform1f(p.u_size.as_ref(), size);
        gl.uniform1f(p.u_radius.as_ref(), style.radius_px);
        gl.uniform1f(p.u_alpha.as_ref(), style.alpha);
        let flat: Vec<f32> = colours.iter().flatten().copied().collect();
        gl.uniform3fv_with_f32_array(p.u_colours.as_ref(), &flat);
        let mut n = 0;
        let mut calls = 0;
        for (first, count) in ranges_in_view(&self.tile_first, view) {
            gl.draw_arrays(Gl::POINTS, first as i32, count as i32);
            n += count;
            calls += 1;
        }
        (n, calls)
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::grid::{decode, gunzip, N_CLASSES};
    use crate::data::model;
    use crate::data::types::Values;
    use std::path::PathBuf;

    fn data_file(name: &str) -> Vec<u8> {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {name}: {e}"))
    }

    #[test]
    fn the_vertex_is_16_bytes() {
        assert_eq!(std::mem::size_of::<Vertex>(), 16);
        assert_eq!(std::mem::align_of::<Vertex>(), 4);
    }

    #[test]
    fn the_buffer_holds_the_year_end_counts() {
        let grid = decode(&gunzip(&data_file("grid.bin.gz")).unwrap()).unwrap();
        let values: Values = serde_json::from_slice(&data_file("values.json")).unwrap();
        let buf = DotBuffer::build(&grid, 1);
        let n = buf.vertices.len();
        let mut stretches = 0usize;
        for_each_stretch(&grid, 1, |_| stretches += 1);
        assert_eq!(n, stretches);
        assert_eq!(*buf.tile_first.last().unwrap() as usize, n);
        println!(
            "vertex buffer: {n} vertices of 16 bytes = {} bytes ({:.1} MB); {} of the {} tiles of 5 km hold vertices; the largest holds {}",
            buf.byte_len(),
            buf.byte_len() as f64 / 1e6,
            buf.tiles_used(),
            TILES_SIDE * TILES_SIDE,
            buf.tile_first.windows(2).map(|w| w[1] - w[0]).max().unwrap()
        );
        // every vertex lies in the tile it is stored under
        for tile in 0..TILES_SIDE * TILES_SIDE {
            for v in &buf.vertices[buf.tile_first[tile] as usize..buf.tile_first[tile + 1] as usize] {
                assert_eq!(tile_of(v.x, v.y), tile);
            }
        }
        // the finished buffer, as the shader reads it: at every whole T the
        // vertices with start <= T < end number the published value
        let n_years = grid.header.n_years as usize;
        let mut diff = vec![0i64; n_years + 2];
        for v in &buf.vertices {
            assert!(v.start < v.end);
            let first = (v.start as usize).div_ceil(TIME_UNITS as usize);
            let after = if v.end == NEVER { n_years + 1 } else { (v.end as usize).div_ceil(TIME_UNITS as usize) };
            diff[first] += 1;
            diff[after] -= 1;
        }
        let mut alive = 0i64;
        for (t, d) in diff.iter().enumerate().take(n_years + 1) {
            alive += d;
            let want = if t == 0 { 0 } else { values.by_year.all82.values[t - 1] };
            assert_eq!(alive, want, "T = {}", 1899 + t);
        }
        println!("the finished buffer: at each whole T from 1899 to 2026 the vertices with start <= T < end number the value of values.json (0 at T = 1899; {alive} at T = 2026)");
        // a view of the whole world draws everything in one call
        let all = Bounds { x0: -1e6, y0: -1e6, x1: 1e6, y1: 1e6 };
        assert_eq!(ranges_in_view(&buf.tile_first, &all), vec![(0, n as u32)]);
        // a close view draws only its tiles, and every vertex inside the view is among them
        let (cx, cy) = to_world(297_822.0, 5_041_878.0);
        let view = Bounds { x0: cx - 1700.0, y0: cy - 960.0, x1: cx + 1700.0, y1: cy + 960.0 };
        let ranges = ranges_in_view(&buf.tile_first, &view);
        let drawn: u32 = ranges.iter().map(|r| r.1).sum();
        let inside = |v: &Vertex| (v.x as f64) >= view.x0 && (v.x as f64) <= view.x1 && (v.y as f64) >= view.y0 && (v.y as f64) <= view.y1;
        let in_view = buf.vertices.iter().filter(|v| inside(v)).count();
        let in_ranges: usize = ranges.iter().map(|&(a, c)| buf.vertices[a as usize..(a + c) as usize].iter().filter(|v| inside(v)).count()).sum();
        assert_eq!(in_view, in_ranges);
        assert!(drawn < n as u32 / 4);
        println!("a close view at avenue du Parc and avenue du Mont-Royal: {drawn} vertices handed over in {} runs, of which {in_view} inside the view", ranges.len());
    }

    /// The dots in the video's close view (1,920 × 1,080 pixels at 1.770 m a
    /// pixel) centred on avenue du Parc at avenue du Mont-Royal, at the end of
    /// 1958 and of 2025: printed, to be compared by eye with the counts of the
    /// test of the cell size (a table that is not in this repository). Nothing
    /// is asserted about the two counts.
    #[test]
    fn the_close_view_dots_are_printed() {
        let grid = decode(&gunzip(&data_file("grid.bin.gz")).unwrap()).unwrap();
        let buf = DotBuffer::build(&grid, 1);
        let (cx, cy) = to_world(297_822.0, 5_041_878.0);
        let (hw, hh) = (960.0 * CLOSEST_M_PER_PX, 540.0 * CLOSEST_M_PER_PX);
        for year in [1958u32, 2025] {
            let t = ((year + 1 - grid.header.year0) * TIME_UNITS) as u16;
            let n = buf
                .vertices
                .iter()
                .filter(|v| v.start <= t && t < v.end && (v.x as f64 - cx).abs() <= hw && (v.y as f64 - cy).abs() <= hh)
                .count();
            println!("close view at avenue du Parc and avenue du Mont-Royal, end of {year}: {n} dots in view (printed only)");
        }
    }

    /// The model after 2025, as the shader draws it: the buffer of the
    /// vertices and their leaving times, built with the same seed.
    #[test]
    fn the_model_after_2025() {
        let grid = decode(&gunzip(&data_file("grid.bin.gz")).unwrap()).unwrap();
        let m = model::decode(&gunzip(&data_file("model_2026_2066.bin.gz")).unwrap()).unwrap();
        let values: Values = serde_json::from_slice(&data_file("values.json")).unwrap();
        let d = &values.model_after_2025.dots_in_the_picture;
        let seed = 7;
        let buf = DotBuffer::build(&grid, seed);
        let t0 = std::time::Instant::now();
        let leave = leaving_times(&grid, &m, seed, &buf.tile_first).expect("the pairing");
        let pairing_ms = t0.elapsed().as_secs_f64() * 1e3;
        assert_eq!(leave.len(), buf.vertices.len());
        println!(
            "leaving times: {} numbers of 2 bytes = {} bytes ({:.1} MB), paired and shuffled in {pairing_ms:.0} ms (native)",
            leave.len(),
            2 * leave.len(),
            2.0 * leave.len() as f64 / 1e6
        );

        // every vertex living at the end of 2025 has one leaving time, and no other vertex has one
        let base = base_time_units(grid.header.n_years);
        let living = buf.vertices.iter().filter(|v| v.start <= base && base < v.end).count();
        let never = buf.vertices.iter().filter(|v| v.end == NEVER).count();
        let with_time = leave.iter().filter(|&&l| l != NO_LEAVING_TIME).count();
        let mismatched = buf.vertices.iter().zip(&leave).filter(|(v, &l)| (v.end == NEVER) != (l != NO_LEAVING_TIME)).count();
        println!(
            "vertices living at the end of {}: {living} (those that never end: {never}); vertices with a leaving time: {with_time}; vertices where the two differ: {mismatched}",
            m.header.year_base
        );
        assert_eq!(living as i64, values.total(values.last_year()).unwrap());
        assert_eq!((never, with_time, mismatched), (living, living, 0));
        assert!(leave.iter().all(|&l| l == NO_LEAVING_TIME || l > base - TIME_UNITS as u16));

        // the 14,568: exactly the vertices whose leaving year end is the base year
        let aged = leave.iter().filter(|&&l| l != NO_LEAVING_TIME && l <= base).count();
        println!(
            "vertices whose leaving year end is {} (leaving time in ({}, {}]): {aged}; values.json, leaving_age40_at_start: {}",
            m.header.year_base,
            m.header.year_base,
            m.header.year_base + 1,
            d.leaving_age40_at_start[0]
        );
        assert_eq!(aged as i64, d.leaving_age40_at_start[0]);
        // each of them is in the record's last picture and not in the model's
        assert!(buf.vertices.iter().zip(&leave).filter(|(_, &l)| l != NO_LEAVING_TIME && l <= base).all(|(v, &l)| v.start <= base && base < v.end && !in_model_picture(v, l, base, base)));

        // at each whole T from 2026 to 2067: the vertices in the picture, in total and by class
        let mut compared = 0;
        for (i, &year) in d.years.iter().enumerate() {
            // T = year + 1 is the end of `year`
            let t = ((year + 1 - grid.header.year0 as i32) as u32 * TIME_UNITS) as u16;
            let mut by_class = [0i64; N_CLASSES];
            for (v, &l) in buf.vertices.iter().zip(&leave) {
                if in_model_picture(v, l, t, base) {
                    by_class[v.class as usize] += 1;
                }
            }
            assert_eq!(by_class, [d.remaining_other[i], d.remaining_hybrid[i], d.remaining_bev[i]], "by class at T = {}", year + 1);
            assert_eq!(by_class.iter().sum::<i64>(), d.remaining[i], "T = {}", year + 1);
            compared += 1;
        }
        println!(
            "the model's picture: at each of the {compared} whole T from {} to {} the vertices with T < leaving time number values.json's value for the year end T - 1, in total and by class ({} at T = {}, {} at T = {}, 0 at T = {})",
            d.years[0] + 1,
            d.years[d.years.len() - 1] + 1,
            d.remaining[0],
            d.years[0] + 1,
            d.remaining[22],
            d.years[22] + 1,
            d.years[d.years.len() - 1] + 1
        );

        // the pairing is by record and class: made again here without the
        // buffer, tile by tile and class by class, the leaving years must be
        // the same collection as in the shuffled buffer
        let n_tiles = TILES_SIDE * TILES_SIDE;
        let n_x = m.header.n_exit_years as usize;
        let mut want = vec![0u32; n_tiles * N_CLASSES * n_x];
        let mut rec = u32::MAX;
        let mut exits = None;
        for_each_stretch(&grid, seed, |s| {
            if s.rec != rec {
                rec = s.rec;
                exits = Some(m.record(rec as usize));
            }
            if s.end == NEVER {
                let x = exits.as_mut().unwrap().next(s.class).expect("a leaving year for every living life") as usize;
                let (wx, wy) = world_f32(s.x, s.y);
                want[(tile_of(wx, wy) * N_CLASSES + s.class as usize) * n_x + x] += 1;
            }
        });
        let mut got = vec![0u32; n_tiles * N_CLASSES * n_x];
        for tile in 0..n_tiles {
            for i in buf.tile_first[tile] as usize..buf.tile_first[tile + 1] as usize {
                if leave[i] != NO_LEAVING_TIME {
                    // leaving time X + u, u in (0, 1]: the year index is that of the time just before it
                    let x = ((leave[i] - 1) / TIME_UNITS as u16) as usize - (grid.header.n_years as usize - 1);
                    got[(tile * N_CLASSES + buf.vertices[i].class as usize) * n_x + x] += 1;
                }
            }
        }
        assert!(want == got, "the leaving years of the buffer are not those of the pairing, tile by tile and class by class");
        println!(
            "pairing: by tile of 5 km, class and leaving year, the shuffled buffer holds the leaving years of the pairing made from the lives ({} tiles x 3 classes x {} years compared)",
            buf.tiles_used(),
            n_x
        );

        // the same seed gives the same leaving times; another seed other times, the same counts
        assert!(leave == leaving_times(&grid, &m, seed, &buf.tile_first).unwrap());
        // a model file for another grid is refused
        let mut other = model::decode(&gunzip(&data_file("model_2026_2066.bin.gz")).unwrap()).unwrap();
        other.header.n_records += 1;
        assert!(leaving_times(&grid, &other, seed, &buf.tile_first).is_err());
    }

    #[test]
    fn the_style_of_the_dots() {
        let wide = 70.0;
        // the close view: the video's 2 pixels at full opacity
        let s = dot_style(CLOSEST_M_PER_PX, wide, N_HIGH, 1.0);
        assert_eq!((s.radius_px, s.alpha), (2.0, 1.0));
        // the video's wide frame at the end of 2025: 1 pixel at the floor
        let s = dot_style(wide, wide, N_HIGH, 1.0);
        assert!((s.radius_px - 1.0).abs() < 1e-6 && (s.alpha as f64 - OPACITY_FLOOR).abs() < 1e-6);
        // few dots: full opacity in the wide frame too
        let s = dot_style(wide, wide, 5_000.0, 1.0);
        assert_eq!((s.radius_px, s.alpha), (1.0, 1.0));
        // between the two views the opacity rises as the view closes in
        let mut last = 0.0;
        for i in 0..=20 {
            let scale = wide * (CLOSEST_M_PER_PX / wide).powf(i as f64 / 20.0);
            let a = dot_style(scale, wide, N_HIGH, 1.0).alpha;
            assert!(a >= last);
            last = a;
        }
    }
}
