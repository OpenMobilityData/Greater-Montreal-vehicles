//! The base map under the dots, from `outlines.json` (and, closer in, from
//! `outlines_fine.json`): the land of the 82 municipalities, the water, the
//! shores, the municipal limits and the outline of the 82 together. What lies
//! outside the 82 is the colour the canvas is cleared with.
//!
//! Also here: the program that draws lines of a width given in pixels (used
//! by the limits, the outline, the shores and the autoroutes).
//!
//! The two programs exist in a second form, made only when the density view
//! is first shown: the same shaders compiled with `TURNED` defined take a
//! matrix in place of the two scale factors, so that the ground can be turned
//! and shortened (`oblique.rs`). The map of dots uses the first form only:
//! its shaders are, once compiled, what they were.

use web_sys::{WebGlBuffer, WebGlProgram, WebGlUniformLocation, WebGlVertexArrayObject};

use super::camera::{to_world, Bounds};
use super::gl::{self, Gl, LAND, LAND_EDGE, OUTLINE, WATER};
use crate::data::types::{decode_points, DeltaPolygon, Outlines};

/// The fine outlines are fetched and used when the scale goes below this
/// many metres a CSS pixel.
pub const FINE_BELOW_M_PER_PX: f64 = 20.0;
/// The bit of the stencil buffer that marks the territory of the 82 in a
/// frame with the satellite image (the water's fill uses the bit 1).
const TERRITORY_BIT: u32 = 2;

// ---------------------------------------------------------------- lines

const LINE_VERTEX: &str = r#"#version 300 es
layout(location = 0) in vec2 a_p0;
layout(location = 1) in vec2 a_p1;
layout(location = 2) in vec2 a_corner;
layout(location = 3) in float a_year;
uniform vec2 u_centre;
#ifdef TURNED
uniform vec4 u_m;
#else
uniform vec2 u_k;
#endif
uniform vec2 u_half_px;
uniform float u_half_width;
uniform float u_t;
out float v_across;
void main() {
    if (u_t <= a_year) {
        // not open yet at this time: outside the clip volume. The end of the
        // year Y is T = Y + 1: a still picture of the end of the year Y shows
        // the lines of the years up to Y, and those of the year Y + 1 appear
        // as soon as the time moves on.
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        v_across = 0.0;
        return;
    }
    // the two ends of the segment in device pixels from the centre, y up
#ifdef TURNED
    mat2 m = mat2(u_m.xy, u_m.zw);
    vec2 s0 = (m * (a_p0 - u_centre)) * u_half_px;
    vec2 s1 = (m * (a_p1 - u_centre)) * u_half_px;
#else
    vec2 s0 = (a_p0 - u_centre) * u_k * u_half_px;
    vec2 s1 = (a_p1 - u_centre) * u_k * u_half_px;
#endif
    vec2 d = s1 - s0;
    float len = length(d);
    vec2 dir = len > 1e-6 ? d / len : vec2(1.0, 0.0);
    vec2 normal = vec2(-dir.y, dir.x);
    // half the width and one pixel for the smooth edge
    float reach = u_half_width + 1.0;
    vec2 p = mix(s0, s1, a_corner.x) + normal * a_corner.y * reach;
    v_across = a_corner.y * reach;
    gl_Position = vec4(p / u_half_px, 0.0, 1.0);
}
"#;

const LINE_FRAGMENT: &str = r#"#version 300 es
precision highp float;
uniform float u_half_width;
uniform vec4 u_colour;
in float v_across;
out vec4 o_colour;
void main() {
    float cover = clamp(u_half_width + 0.5 - abs(v_across), 0.0, 1.0);
    o_colour = vec4(u_colour.rgb, u_colour.a * cover);
}
"#;

/// One corner of the rectangle drawn for a segment: 20 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct LineVertex {
    p0: [f32; 2],
    p1: [f32; 2],
    /// 0 at the first end, 1 at the second; −1 or +1 for the side.
    corner: [i8; 2],
    /// The line is drawn from this year on (0: always).
    year: u16,
}

/// Segments gathered before they go to the graphics card.
#[derive(Default)]
pub struct LineBuilder {
    vertices: Vec<LineVertex>,
}

impl LineBuilder {
    pub fn segment(&mut self, a: (f32, f32), b: (f32, f32), year: u16) {
        if a == b {
            return;
        }
        for corner in [[0, -1], [0, 1], [1, -1], [1, -1], [0, 1], [1, 1]] {
            self.vertices.push(LineVertex { p0: [a.0, a.1], p1: [b.0, b.1], corner, year });
        }
    }

    /// A line through the points, closed back to the first if `closed`.
    pub fn polyline(&mut self, points: &[(f32, f32)], closed: bool, year: u16) {
        for pair in points.windows(2) {
            self.segment(pair[0], pair[1], year);
        }
        if closed && points.len() > 2 {
            self.segment(points[points.len() - 1], points[0], year);
        }
    }

    pub fn segments(&self) -> usize {
        self.vertices.len() / 6
    }

    pub fn finish(self, gl: &Gl) -> Result<LineSet, String> {
        let vao = gl.create_vertex_array().ok_or("cannot create a vertex array")?;
        gl.bind_vertex_array(Some(&vao));
        let buffer = gl::static_buffer(gl, Gl::ARRAY_BUFFER, gl::bytes_of(&self.vertices))?;
        let stride = std::mem::size_of::<LineVertex>() as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, Gl::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 2, Gl::FLOAT, false, stride, 8);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_with_i32(2, 2, Gl::BYTE, false, stride, 16);
        gl.enable_vertex_attrib_array(3);
        gl.vertex_attrib_pointer_with_i32(3, 1, Gl::UNSIGNED_SHORT, false, stride, 18);
        gl.bind_vertex_array(None);
        Ok(LineSet { vao, buffer, n: self.vertices.len() as i32 })
    }
}

/// Segments on the graphics card.
pub struct LineSet {
    vao: WebGlVertexArrayObject,
    buffer: WebGlBuffer,
    n: i32,
}

impl LineSet {
    /// Free the set's buffer on the graphics card.
    pub fn delete(self, gl: &Gl) {
        gl.delete_vertex_array(Some(&self.vao));
        gl.delete_buffer(Some(&self.buffer));
    }
}

/// A shader's source with `TURNED` defined (after its version line).
fn turned_source(source: &str) -> String {
    source.replacen("#version 300 es\n", "#version 300 es\n#define TURNED\n", 1)
}

pub struct LineProgram {
    program: WebGlProgram,
    u_centre: Option<WebGlUniformLocation>,
    u_k: Option<WebGlUniformLocation>,
    /// The matrix of the turned form (none in the plain form).
    u_m: Option<WebGlUniformLocation>,
    u_half_px: Option<WebGlUniformLocation>,
    u_half_width: Option<WebGlUniformLocation>,
    u_t: Option<WebGlUniformLocation>,
    u_colour: Option<WebGlUniformLocation>,
}

impl LineProgram {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        Self::make(gl, LINE_VERTEX)
    }

    /// The form that takes a matrix (for the density view's ground).
    pub fn new_turned(gl: &Gl) -> Result<Self, String> {
        Self::make(gl, &turned_source(LINE_VERTEX))
    }

    fn make(gl: &Gl, vertex: &str) -> Result<Self, String> {
        let program = gl::program(gl, vertex, LINE_FRAGMENT)?;
        Ok(LineProgram {
            u_centre: gl::uniform(gl, &program, "u_centre"),
            u_k: gl::uniform(gl, &program, "u_k"),
            u_m: gl::uniform(gl, &program, "u_m"),
            u_half_px: gl::uniform(gl, &program, "u_half_px"),
            u_half_width: gl::uniform(gl, &program, "u_half_width"),
            u_t: gl::uniform(gl, &program, "u_t"),
            u_colour: gl::uniform(gl, &program, "u_colour"),
            program,
        })
    }

    /// Set what all the lines of a frame share. `t` is the display time in
    /// years.
    pub fn begin(&self, gl: &Gl, centre: [f32; 2], k: [f32; 2], half_px: [f32; 2], t: f32) {
        gl.use_program(Some(&self.program));
        gl.uniform2f(self.u_centre.as_ref(), centre[0], centre[1]);
        gl.uniform2f(self.u_k.as_ref(), k[0], k[1]);
        gl.uniform2f(self.u_half_px.as_ref(), half_px[0], half_px[1]);
        gl.uniform1f(self.u_t.as_ref(), t);
    }

    /// The same for the turned form: `m` is the matrix from metres of
    /// ground to clip space, columns first.
    pub fn begin_turned(&self, gl: &Gl, centre: [f32; 2], m: [f32; 4], half_px: [f32; 2], t: f32) {
        gl.use_program(Some(&self.program));
        gl.uniform2f(self.u_centre.as_ref(), centre[0], centre[1]);
        gl.uniform4f(self.u_m.as_ref(), m[0], m[1], m[2], m[3]);
        gl.uniform2f(self.u_half_px.as_ref(), half_px[0], half_px[1]);
        gl.uniform1f(self.u_t.as_ref(), t);
    }

    /// Draw a set of segments, `width_px` device pixels wide.
    pub fn draw(&self, gl: &Gl, set: &LineSet, colour: [f32; 3], width_px: f32) {
        if set.n == 0 {
            return;
        }
        gl.use_program(Some(&self.program));
        gl.uniform1f(self.u_half_width.as_ref(), width_px / 2.0);
        gl.uniform4f(self.u_colour.as_ref(), colour[0], colour[1], colour[2], 1.0);
        gl.bind_vertex_array(Some(&set.vao));
        gl.draw_arrays(Gl::TRIANGLES, 0, set.n);
    }
}

// ---------------------------------------------------------------- fills

const FILL_VERTEX: &str = r#"#version 300 es
layout(location = 0) in vec2 a_pos;
uniform vec2 u_centre;
#ifdef TURNED
uniform vec4 u_m;
#else
uniform vec2 u_k;
#endif
void main() {
#ifdef TURNED
    gl_Position = vec4(mat2(u_m.xy, u_m.zw) * (a_pos - u_centre), 0.0, 1.0);
#else
    gl_Position = vec4((a_pos - u_centre) * u_k, 0.0, 1.0);
#endif
}
"#;

const FILL_FRAGMENT: &str = r#"#version 300 es
precision mediump float;
uniform vec3 u_colour;
out vec4 o_colour;
void main() {
    o_colour = vec4(u_colour, 1.0);
}
"#;

/// The rings of a polygon as world points.
fn world_rings(polygon: &DeltaPolygon) -> Vec<Vec<(f32, f32)>> {
    polygon
        .iter()
        .map(|ring| {
            decode_points(ring)
                .into_iter()
                .map(|(x, y)| {
                    let (wx, wy) = to_world(x, y);
                    (wx as f32, wy as f32)
                })
                .collect()
        })
        .collect()
}

/// Triangles of polygons, gathered in one vertex buffer and one index buffer.
#[derive(Default)]
struct FillBuilder {
    positions: Vec<f32>,
    indices: Vec<u32>,
}

impl FillBuilder {
    /// Cut a polygon (its exterior ring, then its holes) into triangles.
    fn polygon(&mut self, rings: &[Vec<(f32, f32)>]) {
        let mut flat: Vec<f64> = Vec::new();
        let mut holes: Vec<usize> = Vec::new();
        for (i, ring) in rings.iter().enumerate() {
            if ring.len() < 3 {
                continue;
            }
            if i > 0 {
                if flat.is_empty() {
                    return;
                }
                holes.push(flat.len() / 2);
            }
            for &(x, y) in ring {
                flat.push(x as f64);
                flat.push(y as f64);
            }
        }
        if flat.len() < 6 {
            return;
        }
        let Ok(triangles) = earcutr::earcut(&flat, &holes, 2) else {
            return;
        };
        let base = (self.positions.len() / 2) as u32;
        self.positions.extend(flat.iter().map(|&v| v as f32));
        self.indices.extend(triangles.iter().map(|&i| base + i as u32));
    }
}

/// One level of detail on the graphics card.
struct Level {
    land: FillSet,
    water: FillSet,
    shores: LineSet,
    limits: LineSet,
    outline: LineSet,
}

/// Indexed triangles on the graphics card.
struct FillSet {
    vao: WebGlVertexArrayObject,
    _positions: WebGlBuffer,
    _indices: WebGlBuffer,
    n: i32,
}

impl FillSet {
    fn new(gl: &Gl, fills: &FillBuilder) -> Result<Self, String> {
        let vao = gl.create_vertex_array().ok_or("cannot create a vertex array")?;
        gl.bind_vertex_array(Some(&vao));
        let positions = gl::static_buffer(gl, Gl::ARRAY_BUFFER, gl::bytes_of(&fills.positions))?;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, Gl::FLOAT, false, 8, 0);
        let indices = gl::static_buffer(gl, Gl::ELEMENT_ARRAY_BUFFER, gl::bytes_of(&fills.indices))?;
        gl.bind_vertex_array(None);
        Ok(FillSet { vao, _positions: positions, _indices: indices, n: fills.indices.len() as i32 })
    }

    fn draw(&self, gl: &Gl) {
        if self.n > 0 {
            gl.bind_vertex_array(Some(&self.vao));
            gl.draw_elements_with_i32(Gl::TRIANGLES, self.n, Gl::UNSIGNED_INT, 0);
        }
    }
}

/// What building a level gave and cost, for the report.
#[derive(Debug, Clone, Copy, Default)]
pub struct LevelStats {
    pub triangles: usize,
    pub line_segments: usize,
    /// The number of slices the work was cut into, and the longest, in ms.
    pub slices: usize,
    pub longest_slice_ms: f64,
    pub total_ms: f64,
}

/// Turns an outline file into triangles and segments, a slice at a time, so
/// that the page keeps drawing while a detailed file is prepared.
///
/// The land of the municipalities is cut into triangles polygon by polygon
/// (holes included). The water is cut ring by ring, each ring on its own:
/// its holes (the islands) are not joined to it, which would take ten times
/// longer for the one polygon of the river and its lakes. The water is then
/// drawn with the even-odd rule (see `Basemap::draw_fills`).
pub struct LevelBuilder {
    outlines: Outlines,
    stage: u8,
    i: usize,
    j: usize,
    land: FillBuilder,
    water: FillBuilder,
    limits: LineBuilder,
    shores: LineBuilder,
    outline: LineBuilder,
    stats: LevelStats,
}

impl LevelBuilder {
    pub fn new(outlines: Outlines) -> Self {
        LevelBuilder {
            outlines,
            stage: 0,
            i: 0,
            j: 0,
            land: FillBuilder::default(),
            water: FillBuilder::default(),
            limits: LineBuilder::default(),
            shores: LineBuilder::default(),
            outline: LineBuilder::default(),
            stats: LevelStats::default(),
        }
    }

    pub fn is_fine(&self) -> bool {
        self.outlines.level == "fine"
    }

    /// Work for about `budget_ms` milliseconds (`clock` gives the time in
    /// milliseconds). Returns true when everything is done.
    pub fn step(&mut self, budget_ms: f64, clock: &dyn Fn() -> f64) -> bool {
        let start = clock();
        let done = loop {
            match self.stage {
                0 => {
                    // the land: one polygon of one municipality
                    match self.outlines.municipalities.get(self.i) {
                        None => (self.stage, self.i, self.j) = (1, 0, 0),
                        Some(m) => match m.polygons.get(self.j) {
                            None => (self.i, self.j) = (self.i + 1, 0),
                            Some(polygon) => {
                                let rings = world_rings(polygon);
                                self.land.polygon(&rings);
                                for ring in &rings {
                                    self.limits.polyline(ring, true, 0);
                                }
                                self.j += 1;
                            }
                        },
                    }
                }
                1 => {
                    // the water: one ring of one polygon
                    match self.outlines.water.get(self.i) {
                        None => (self.stage, self.i, self.j) = (2, 0, 0),
                        Some(polygon) => match polygon.get(self.j) {
                            None => (self.i, self.j) = (self.i + 1, 0),
                            Some(ring) => {
                                let [fx0, fy0, fx1, fy1] = self.outlines.frame;
                                // a side that lies on the edge of the frame is a cut, not a shore
                                let on_frame = |a: (f64, f64), b: (f64, f64)| {
                                    (a.0 == b.0 && (a.0 == fx0 || a.0 == fx1)) || (a.1 == b.1 && (a.1 == fy0 || a.1 == fy1))
                                };
                                let pts = decode_points(ring);
                                let world: Vec<(f32, f32)> = pts
                                    .iter()
                                    .map(|&(x, y)| {
                                        let (wx, wy) = to_world(x, y);
                                        (wx as f32, wy as f32)
                                    })
                                    .collect();
                                for k in 0..pts.len() {
                                    let l = (k + 1) % pts.len();
                                    if !on_frame(pts[k], pts[l]) {
                                        self.shores.segment(world[k], world[l], 0);
                                    }
                                }
                                self.water.polygon(&[world]);
                                self.j += 1;
                            }
                        },
                    }
                }
                2 => {
                    for polygon in &self.outlines.territory {
                        for ring in &world_rings(polygon) {
                            self.outline.polyline(ring, true, 0);
                        }
                    }
                    self.stage = 3;
                }
                _ => break true,
            }
            if clock() - start >= budget_ms {
                break self.stage >= 3;
            }
        };
        let took = clock() - start;
        self.stats.slices += 1;
        self.stats.total_ms += took;
        self.stats.longest_slice_ms = self.stats.longest_slice_ms.max(took);
        done
    }

    pub fn stats(&self) -> LevelStats {
        LevelStats {
            triangles: (self.land.indices.len() + self.water.indices.len()) / 3,
            line_segments: self.limits.segments() + self.shores.segments() + self.outline.segments(),
            ..self.stats
        }
    }

    /// The bounds of the 82 together and of the island of Montréal, in world
    /// coordinates.
    pub fn bounds(&self) -> (Bounds, Bounds) {
        (
            world_bounds(self.outlines.territory.iter()),
            world_bounds(self.outlines.municipalities.iter().filter(|m| m.part == "island").flat_map(|m| m.polygons.iter())),
        )
    }
}

/// The program of the fills, in one of its two forms.
struct FillProgram {
    program: WebGlProgram,
    u_centre: Option<WebGlUniformLocation>,
    u_k: Option<WebGlUniformLocation>,
    u_m: Option<WebGlUniformLocation>,
    u_colour: Option<WebGlUniformLocation>,
}

impl FillProgram {
    fn new(gl: &Gl, vertex: &str) -> Result<Self, String> {
        let program = gl::program(gl, vertex, FILL_FRAGMENT)?;
        Ok(FillProgram {
            u_centre: gl::uniform(gl, &program, "u_centre"),
            u_k: gl::uniform(gl, &program, "u_k"),
            u_m: gl::uniform(gl, &program, "u_m"),
            u_colour: gl::uniform(gl, &program, "u_colour"),
            program,
        })
    }
}

/// How the ground is placed in a frame: the map of dots' two scale factors,
/// or the density view's matrix (columns first).
#[derive(Clone, Copy)]
enum Placing {
    Flat([f32; 2]),
    Turned([f32; 4]),
}

pub struct Basemap {
    program: FillProgram,
    /// The form that takes a matrix: made when the density view is first drawn.
    turned: Option<FillProgram>,
    /// Two triangles over the whole canvas, in clip coordinates.
    cover: FillSet,
    coarse: Option<Level>,
    fine: Option<Level>,
}

impl Basemap {
    pub fn new(gl: &Gl) -> Result<Self, String> {
        let program = FillProgram::new(gl, FILL_VERTEX)?;
        let cover = FillSet::new(gl, &FillBuilder { positions: vec![-1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0], indices: vec![0, 1, 2, 0, 2, 3] })?;
        Ok(Basemap {
            program,
            turned: None,
            cover,
            coarse: None,
            fine: None,
        })
    }

    pub fn has_fine(&self) -> bool {
        self.fine.is_some()
    }

    pub fn has_coarse(&self) -> bool {
        self.coarse.is_some()
    }

    /// The land of the 82 in white and everything else in black, from the
    /// coarse level: the land, then the water over it through the stencil,
    /// as in `draw_fills`. For the density view's land texture: the target
    /// must have a stencil buffer, cleared.
    pub fn draw_land_mask(&self, gl: &Gl, centre: [f32; 2], k: [f32; 2]) {
        if let Some(level) = &self.coarse {
            self.fill_level(gl, &self.program, level, centre, Placing::Flat(k), [1.0, 1.0, 1.0], [0.0, 0.0, 0.0]);
        }
    }

    /// Put a finished level on the graphics card.
    pub fn install(&mut self, gl: &Gl, builder: LevelBuilder) -> Result<(), String> {
        let level = Level {
            land: FillSet::new(gl, &builder.land)?,
            water: FillSet::new(gl, &builder.water)?,
            shores: builder.shores.finish(gl)?,
            limits: builder.limits.finish(gl)?,
            outline: builder.outline.finish(gl)?,
        };
        if builder.outlines.level == "fine" {
            self.fine = Some(level);
        } else {
            self.coarse = Some(level);
        }
        Ok(())
    }

    fn level(&self, scale: f64) -> Option<&Level> {
        if scale < FINE_BELOW_M_PER_PX {
            self.fine.as_ref().or(self.coarse.as_ref())
        } else {
            self.coarse.as_ref().or(self.fine.as_ref())
        }
    }

    /// The land of the 82, then the water over it.
    ///
    /// The water's rings were cut into triangles one by one, so a point of
    /// the water lies under an odd number of them (in the river: 1; on an
    /// island: 2, the river's ring and the island's; in a lake on an island:
    /// 3). A first pass only flips a bit of the stencil buffer under each
    /// triangle; a second pass paints the water where the bit is set, and
    /// clears it.
    pub fn draw_fills(&self, gl: &Gl, scale: f64, centre: [f32; 2], k: [f32; 2]) {
        let Some(level) = self.level(scale) else {
            return;
        };
        self.fill_level(gl, &self.program, level, centre, Placing::Flat(k), LAND, WATER);
    }

    /// The two halves of `draw_fills`, for the map of dots with the satellite
    /// image under it and the app's own water kept over the image: the land
    /// of the 82 first, then (the image drawn meanwhile) the water.
    /// The land's fill here also sets a bit of the stencil buffer over the
    /// territory of the 82 (the municipalities' polygons hold the water
    /// inside their limits: together they are the territory), for `draw_veil`.
    pub fn draw_land(&self, gl: &Gl, scale: f64, centre: [f32; 2], k: [f32; 2]) {
        let Some(level) = self.level(scale) else {
            return;
        };
        gl.enable(Gl::STENCIL_TEST);
        gl.stencil_mask(TERRITORY_BIT);
        gl.stencil_func(Gl::ALWAYS, TERRITORY_BIT as i32, TERRITORY_BIT);
        gl.stencil_op(Gl::KEEP, Gl::KEEP, Gl::REPLACE);
        self.fill_land(gl, &self.program, level, centre, Placing::Flat(k), LAND);
        gl.disable(Gl::STENCIL_TEST);
    }

    /// A veil of one colour at an opacity over the whole canvas but the
    /// territory of the 82 (where `draw_land` set its bit in this frame):
    /// over the satellite image, so that the territory stays distinct.
    /// Blending must be on; the blend function is the frame's again after it.
    pub fn draw_veil(&self, gl: &Gl, colour: [f32; 3], opacity: f32) {
        if opacity <= 0.0 {
            return;
        }
        gl.use_program(Some(&self.program.program));
        gl.uniform2f(self.program.u_centre.as_ref(), 0.0, 0.0);
        gl.uniform2f(self.program.u_k.as_ref(), 1.0, 1.0);
        gl.uniform3f(self.program.u_colour.as_ref(), colour[0], colour[1], colour[2]);
        gl.enable(Gl::STENCIL_TEST);
        gl.stencil_mask(0);
        gl.stencil_func(Gl::NOTEQUAL, TERRITORY_BIT as i32, TERRITORY_BIT);
        gl.stencil_op(Gl::KEEP, Gl::KEEP, Gl::KEEP);
        // the fills' program writes an opaque colour: the opacity is the blend's constant
        gl.blend_color(0.0, 0.0, 0.0, opacity.min(1.0));
        gl.blend_func(Gl::CONSTANT_ALPHA, Gl::ONE_MINUS_CONSTANT_ALPHA);
        self.cover.draw(gl);
        gl.blend_func_separate(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA, Gl::ONE, Gl::ONE_MINUS_SRC_ALPHA);
        gl.disable(Gl::STENCIL_TEST);
    }

    pub fn draw_water(&self, gl: &Gl, scale: f64, centre: [f32; 2], k: [f32; 2]) {
        let Some(level) = self.level(scale) else {
            return;
        };
        gl.use_program(Some(&self.program.program));
        gl.uniform2f(self.program.u_centre.as_ref(), centre[0], centre[1]);
        gl.uniform2f(self.program.u_k.as_ref(), k[0], k[1]);
        self.fill_water(gl, &self.program, level, Placing::Flat(k), WATER);
    }

    /// Make the turned form of the fills' program, if it is not made yet.
    pub fn ensure_turned(&mut self, gl: &Gl) -> Result<(), String> {
        if self.turned.is_none() {
            self.turned = Some(FillProgram::new(gl, &turned_source(FILL_VERTEX))?);
        }
        Ok(())
    }

    /// The same as `draw_fills` for the density view's ground: `m` is the
    /// matrix from metres of ground to clip space, columns first.
    /// `ensure_turned` must have succeeded.
    pub fn draw_fills_turned(&self, gl: &Gl, scale: f64, centre: [f32; 2], m: [f32; 4]) {
        let (Some(level), Some(program)) = (self.level(scale), &self.turned) else {
            return;
        };
        self.fill_level(gl, program, level, centre, Placing::Turned(m), LAND, WATER);
    }

    fn fill_level(&self, gl: &Gl, p: &FillProgram, level: &Level, centre: [f32; 2], placing: Placing, land: [f32; 3], water: [f32; 3]) {
        self.fill_land(gl, p, level, centre, placing, land);
        self.fill_water(gl, p, level, placing, water);
    }

    /// The land of the 82. Leaves the program in use, placed for the frame.
    fn fill_land(&self, gl: &Gl, p: &FillProgram, level: &Level, centre: [f32; 2], placing: Placing, land: [f32; 3]) {
        gl.use_program(Some(&p.program));
        gl.uniform2f(p.u_centre.as_ref(), centre[0], centre[1]);
        match placing {
            Placing::Flat(k) => gl.uniform2f(p.u_k.as_ref(), k[0], k[1]),
            Placing::Turned(m) => gl.uniform4f(p.u_m.as_ref(), m[0], m[1], m[2], m[3]),
        }
        gl.uniform3f(p.u_colour.as_ref(), land[0], land[1], land[2]);
        level.land.draw(gl);
    }

    /// The water, through the stencil. The program must be in use and placed for the frame.
    fn fill_water(&self, gl: &Gl, p: &FillProgram, level: &Level, placing: Placing, water: [f32; 3]) {
        gl.enable(Gl::STENCIL_TEST);
        gl.stencil_mask(1);
        gl.color_mask(false, false, false, false);
        gl.stencil_func(Gl::ALWAYS, 0, 1);
        gl.stencil_op(Gl::KEEP, Gl::KEEP, Gl::INVERT);
        level.water.draw(gl);
        gl.color_mask(true, true, true, true);
        gl.stencil_func(Gl::EQUAL, 1, 1);
        gl.stencil_op(Gl::KEEP, Gl::KEEP, Gl::ZERO);
        // the water over the whole canvas, where the bit is set
        gl.uniform2f(p.u_centre.as_ref(), 0.0, 0.0);
        match placing {
            Placing::Flat(_) => gl.uniform2f(p.u_k.as_ref(), 1.0, 1.0),
            Placing::Turned(_) => gl.uniform4f(p.u_m.as_ref(), 1.0, 0.0, 0.0, 1.0),
        }
        gl.uniform3f(p.u_colour.as_ref(), water[0], water[1], water[2]);
        self.cover.draw(gl);
        gl.disable(Gl::STENCIL_TEST);
    }

    /// The shores and the municipal limits, then the outline of the 82
    /// together. `LineProgram::begin` must have been called for the frame.
    pub fn draw_lines(&self, gl: &Gl, lines: &LineProgram, scale: f64, edge_px: f32, outline_px: f32) {
        let Some(level) = self.level(scale) else {
            return;
        };
        lines.draw(gl, &level.shores, LAND_EDGE, edge_px);
        lines.draw(gl, &level.limits, LAND_EDGE, edge_px);
        lines.draw(gl, &level.outline, OUTLINE, outline_px);
    }
}

/// The bounds, in world coordinates, of polygons of an outline file.
pub fn world_bounds<'a>(polygons: impl Iterator<Item = &'a DeltaPolygon>) -> Bounds {
    let mut b = Bounds::EMPTY;
    for polygon in polygons {
        for ring in polygon {
            for (x, y) in decode_points(ring) {
                let (wx, wy) = to_world(x, y);
                b.add(wx, wy);
            }
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn outlines(name: &str) -> Outlines {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", name].iter().collect();
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap()
    }

    /// The area of triangles, to compare with the area of the polygons.
    fn triangles_area(b: &FillBuilder) -> f64 {
        b.indices
            .chunks_exact(3)
            .map(|t| {
                let p = |i: u32| (b.positions[2 * i as usize] as f64, b.positions[2 * i as usize + 1] as f64);
                let (a, c, d) = (p(t[0]), p(t[1]), p(t[2]));
                ((c.0 - a.0) * (d.1 - a.1) - (d.0 - a.0) * (c.1 - a.1)).abs() / 2.0
            })
            .sum()
    }

    fn rings_area(rings: &[Vec<(f32, f32)>]) -> f64 {
        let ring_area = |r: &Vec<(f32, f32)>| {
            let mut s = 0.0;
            for i in 0..r.len() {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                s += a.0 as f64 * b.1 as f64 - b.0 as f64 * a.1 as f64;
            }
            s.abs() / 2.0
        };
        ring_area(&rings[0]) - rings[1..].iter().map(ring_area).sum::<f64>()
    }

    #[test]
    fn the_triangles_cover_the_polygons() {
        for name in ["outlines.json", "outlines_fine.json"] {
            let o = outlines(name);
            // the land: polygons with their holes
            let mut fills = FillBuilder::default();
            let mut want = 0.0;
            let mut n = 0;
            for p in o.municipalities.iter().flat_map(|m| m.polygons.iter()) {
                let rings = world_rings(p);
                want += rings_area(&rings);
                fills.polygon(&rings);
                n += 1;
            }
            let got = triangles_area(&fills);
            println!("{name}, municipalities: {n} polygons, {} triangles; area of the triangles {:.2} km2, of the polygons {:.2} km2", fills.indices.len() / 3, got / 1e6, want / 1e6);
            assert!((got - want).abs() / want < 1e-3, "{name} municipalities: {got} against {want}");
            // the water, as the app builds it (ring by ring): with the even-odd rule the area painted is
            // the exterior rings' triangles less the holes' triangles
            let mut b = LevelBuilder::new(o.clone());
            while !b.step(f64::INFINITY, &|| 0.0) {}
            let mut exterior = FillBuilder::default();
            let mut holes = FillBuilder::default();
            let mut want = 0.0;
            for p in &o.water {
                let rings = world_rings(p);
                want += rings_area(&rings);
                exterior.polygon(&rings[..1]);
                for r in &rings[1..] {
                    holes.polygon(std::slice::from_ref(r));
                }
            }
            let got = triangles_area(&exterior) - triangles_area(&holes);
            assert_eq!(b.water.indices.len(), exterior.indices.len() + holes.indices.len());
            println!(
                "{name}, water: {} polygons, {} triangles ring by ring; area by the even-odd rule {:.2} km2, of the polygons {:.2} km2; {} line segments in all",
                o.water.len(),
                b.water.indices.len() / 3,
                got / 1e6,
                want / 1e6,
                b.stats().line_segments
            );
            assert!((got - want).abs() / want < 1e-3, "{name} water: {got} against {want}");
        }
    }

    /// How long the triangulation takes, polygon by polygon (printed; the
    /// app cuts this work into slices between frames).
    #[test]
    fn triangulation_times() {
        for name in ["outlines.json", "outlines_fine.json"] {
            let o = outlines(name);
            let polygons: Vec<&DeltaPolygon> = o.municipalities.iter().flat_map(|m| m.polygons.iter()).chain(o.water.iter()).collect();
            let mut fills = FillBuilder::default();
            let mut times: Vec<(f64, usize, usize)> = Vec::new();
            let t0 = std::time::Instant::now();
            for p in &polygons {
                let rings = world_rings(p);
                let t = std::time::Instant::now();
                fills.polygon(&rings);
                times.push((t.elapsed().as_secs_f64() * 1e3, rings.iter().map(Vec::len).sum(), rings.len()));
            }
            let total = t0.elapsed().as_secs_f64() * 1e3;
            // each ring on its own (no holes to join)
            let mut alone = FillBuilder::default();
            let t1 = std::time::Instant::now();
            let mut longest: (f64, usize) = (0.0, 0);
            for p in &polygons {
                for ring in world_rings(p) {
                    let t = std::time::Instant::now();
                    let n = ring.len();
                    alone.polygon(&[ring]);
                    let ms = t.elapsed().as_secs_f64() * 1e3;
                    if ms > longest.0 {
                        longest = (ms, n);
                    }
                }
            }
            println!("{name}: ring by ring: {:.1} ms, {} triangles; the longest ring {:?} (ms, points)", t1.elapsed().as_secs_f64() * 1e3, alone.indices.len() / 3, longest);
            times.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            println!("{name}: {} polygons triangulated in {total:.1} ms (native); the three longest: {:?} (ms, points, rings)", polygons.len(), &times[..3]);
        }
    }

    #[test]
    fn the_bounds_of_the_82() {
        let o = outlines("outlines.json");
        let b = world_bounds(o.territory.iter());
        let wide = super::super::dots::video_wide_scale(&b);
        println!(
            "the 82 together, turned {} degrees: {:.1} km by {:.1} km; the video's wide frame: {:.2} m a pixel",
            super::super::camera::MAP_TURN_DEG,
            b.width() / 1e3,
            b.height() / 1e3,
            wide
        );
        assert!(b.width() > 100_000.0 && b.height() > 60_000.0);
    }
}
