//! The dots: the vertex buffer built once from the grid, the rule of their
//! size and opacity, and the program that draws them.
//!
//! One vertex for each stretch of a life (16 bytes): where it is, from when
//! to when it is drawn, and its fuel class. The vertex shader keeps a vertex
//! only while `start <= T < end`; so moving the year changes one uniform, and
//! zooming or panning changes two. Nothing is uploaded again.

use web_sys::{WebGlBuffer, WebGlProgram, WebGlUniformLocation, WebGlVertexArrayObject};

use super::camera::{to_world, Bounds, CLOSEST_M_PER_PX};
use super::gl::{self, Gl};
use crate::data::grid::{for_each_stretch, Grid, Rng};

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
        let world = |x: f64, y: f64| {
            let (wx, wy) = to_world(x, y);
            (wx as f32, wy as f32)
        };
        for_each_stretch(grid, seed, |s| {
            let (wx, wy) = world(s.x, s.y);
            tile_first[tile_of(wx, wy) + 1] += 1;
        });
        for i in 0..n_tiles {
            tile_first[i + 1] += tile_first[i];
        }
        let total = tile_first[n_tiles] as usize;
        let mut vertices = vec![Vertex::default(); total];
        let mut cursor: Vec<u32> = tile_first[..n_tiles].to_vec();
        for_each_stretch(grid, seed, |s| {
            let (wx, wy) = world(s.x, s.y);
            let slot = &mut cursor[tile_of(wx, wy)];
            vertices[*slot as usize] = Vertex { x: wx, y: wy, start: s.start, end: s.end, class: s.class, pad: [0; 3] };
            *slot += 1;
        });
        let mut rng = Rng::new(seed ^ 0x5DEE_CE66_D1CE_4E5B);
        for tile in 0..n_tiles {
            let part = &mut vertices[tile_first[tile] as usize..tile_first[tile + 1] as usize];
            for i in (1..part.len()).rev() {
                let j = rng.below(i as u32 + 1) as usize;
                part.swap(i, j);
            }
        }
        DotBuffer { vertices, tile_first }
    }

    pub fn byte_len(&self) -> usize {
        std::mem::size_of_val(self.vertices.as_slice())
    }

    pub fn tiles_used(&self) -> usize {
        self.tile_first.windows(2).filter(|w| w[1] > w[0]).count()
    }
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

pub struct DotsLayer {
    vao: WebGlVertexArrayObject,
    _buffer: WebGlBuffer,
    program: WebGlProgram,
    u_centre: Option<WebGlUniformLocation>,
    u_k: Option<WebGlUniformLocation>,
    u_t: Option<WebGlUniformLocation>,
    u_size: Option<WebGlUniformLocation>,
    u_radius: Option<WebGlUniformLocation>,
    u_alpha: Option<WebGlUniformLocation>,
    u_colours: Option<WebGlUniformLocation>,
    tile_first: Vec<u32>,
    pub n_vertices: u32,
    pub byte_len: usize,
}

impl DotsLayer {
    /// Put the buffer on the graphics card (once).
    pub fn new(gl: &Gl, buf: &DotBuffer) -> Result<Self, String> {
        let program = gl::program(gl, VERTEX_SHADER, FRAGMENT_SHADER)?;
        let vao = gl.create_vertex_array().ok_or("cannot create a vertex array")?;
        gl.bind_vertex_array(Some(&vao));
        let buffer = gl::static_buffer(gl, Gl::ARRAY_BUFFER, gl::bytes_of(&buf.vertices))?;
        let stride = std::mem::size_of::<Vertex>() as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, Gl::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 2, Gl::UNSIGNED_SHORT, false, stride, 8);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_with_i32(2, 1, Gl::UNSIGNED_BYTE, false, stride, 12);
        gl.bind_vertex_array(None);
        Ok(DotsLayer {
            u_centre: gl::uniform(gl, &program, "u_centre"),
            u_k: gl::uniform(gl, &program, "u_k"),
            u_t: gl::uniform(gl, &program, "u_t"),
            u_size: gl::uniform(gl, &program, "u_size"),
            u_radius: gl::uniform(gl, &program, "u_radius"),
            u_alpha: gl::uniform(gl, &program, "u_alpha"),
            u_colours: gl::uniform(gl, &program, "u_colours"),
            vao,
            _buffer: buffer,
            program,
            tile_first: buf.tile_first.clone(),
            n_vertices: buf.vertices.len() as u32,
            byte_len: buf.byte_len(),
        })
    }

    /// Draw the tiles the view touches. Returns the number of vertices
    /// handed to the graphics card and the number of draw calls.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, gl: &Gl, view: &Bounds, centre: [f32; 2], k: [f32; 2], t_units: f32, style: &DotStyle, colours: &[[f32; 3]; 3]) -> (u32, u32) {
        gl.use_program(Some(&self.program));
        gl.bind_vertex_array(Some(&self.vao));
        gl.uniform2f(self.u_centre.as_ref(), centre[0], centre[1]);
        gl.uniform2f(self.u_k.as_ref(), k[0], k[1]);
        gl.uniform1f(self.u_t.as_ref(), t_units);
        // the square that holds the dot and its smooth edge
        let size = (2.0 * style.radius_px + 1.0).ceil();
        gl.uniform1f(self.u_size.as_ref(), size);
        gl.uniform1f(self.u_radius.as_ref(), style.radius_px);
        gl.uniform1f(self.u_alpha.as_ref(), style.alpha);
        let flat: Vec<f32> = colours.iter().flatten().copied().collect();
        gl.uniform3fv_with_f32_array(self.u_colours.as_ref(), &flat);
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
    use crate::data::grid::{decode, gunzip, NEVER, TIME_UNITS};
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
    /// pixel) centred on avenue du Parc at avenue du Mont-Royal. The test of
    /// the cell size counted 13,733 dots there at the end of 2025 and 10,960
    /// at the end of 1958, in its picture drawn from 50 m cells; only the
    /// places inside the cells on the edge of the view differ.
    #[test]
    fn the_close_view_holds_the_dots_of_the_cell_size_test() {
        let grid = decode(&gunzip(&data_file("grid.bin.gz")).unwrap()).unwrap();
        let buf = DotBuffer::build(&grid, 1);
        let (cx, cy) = to_world(297_822.0, 5_041_878.0);
        let (hw, hh) = (960.0 * CLOSEST_M_PER_PX, 540.0 * CLOSEST_M_PER_PX);
        for (year, counted) in [(1958u32, 10_960i64), (2025, 13_733)] {
            let t = ((year + 1 - grid.header.year0) * TIME_UNITS) as u16;
            let n = buf
                .vertices
                .iter()
                .filter(|v| v.start <= t && t < v.end && (v.x as f64 - cx).abs() <= hw && (v.y as f64 - cy).abs() <= hh)
                .count() as i64;
            println!("close view at avenue du Parc and avenue du Mont-Royal, end of {year}: {n} dots in view; the test of the cell size counted {counted}");
            assert!((n - counted).abs() * 100 <= counted, "end of {year}: {n} against {counted}");
        }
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
