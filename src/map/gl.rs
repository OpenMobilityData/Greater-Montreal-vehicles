//! WebGL 2: the context, the shader helpers, and the renderer that draws one
//! frame (base map, autoroutes, dots) from buffers that are already on the
//! graphics card.

use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext, WebGlBuffer, WebGlProgram, WebGlShader, WebGlUniformLocation};

use super::basemap::{Basemap, LineBuilder, LineProgram, LineSet, FINE_BELOW_M_PER_PX};
use super::camera::{Bounds, Camera, Viewport};
use super::density::{DensityLayer, ObliqueDraw};
use super::dots::{dot_style, DotsLayer, ModelDraw};
use super::highways::HighwaysLayer;
use super::roads::RoadsLayer;
use super::select::Segment;
use super::underlay::{UnderlayLayer, UnderlayStats};

pub type Gl = WebGl2RenderingContext;

/// The video's colours of the base map.
pub const LAND: [f32; 3] = [0xEE as f32 / 255.0, 0xEE as f32 / 255.0, 0xEE as f32 / 255.0];
pub const LAND_EDGE: [f32; 3] = [0xA6 as f32 / 255.0, 0xA6 as f32 / 255.0, 0xA6 as f32 / 255.0];
pub const OUTLINE: [f32; 3] = [0x6A as f32 / 255.0, 0x6A as f32 / 255.0, 0x6A as f32 / 255.0];
pub const WATER: [f32; 3] = [1.0, 1.0, 1.0];
/// What lies outside the 82 municipalities.
pub const OUTSIDE: [f32; 3] = [0xF4 as f32 / 255.0, 0xEC as f32 / 255.0, 0xDC as f32 / 255.0];
/// The autoroutes.
pub const HIGHWAY: [f32; 3] = [0x3A as f32 / 255.0, 0x3A as f32 / 255.0, 0x3A as f32 / 255.0];

/// The video's line widths, in pixels of its 1,920-pixel frame (it gives them
/// in points at 100 dots an inch): in the wide view and in the close view.
pub const LAND_EDGE_PX: (f64, f64) = (0.45 * 100.0 / 72.0, 0.6 * 100.0 / 72.0);
pub const OUTLINE_PX: (f64, f64) = (0.9 * 100.0 / 72.0, 1.3 * 100.0 / 72.0);
pub const HIGHWAY_PX: f64 = 1.1 * 100.0 / 72.0;
/// In a view wider than the video's wide frame the lines are thinned by the
/// ratio of the scales, down to this factor.
pub const MIN_LINE_FACTOR: f64 = 0.3;

/// The selection (not in the video): the outline of the selected
/// municipality, or of its whole part, over the dots; the selected autoroute
/// piece under them. Widths in CSS pixels.
pub const SELECTED: [f32; 3] = [0x22 as f32 / 255.0, 0x22 as f32 / 255.0, 0x22 as f32 / 255.0];
pub const SELECTED_OUTLINE_PX: f64 = 2.25;
pub const SELECTED_HIGHWAY_PX: f64 = 4.5;

/// A WebGL 2 context for the canvas: opaque, no multisampling (the lines and
/// the dots smooth their own edges), no depth buffer, a stencil buffer.
pub fn context(canvas: &HtmlCanvasElement) -> Result<Gl, String> {
    let attrs = web_sys::WebGlContextAttributes::new();
    attrs.set_alpha(false);
    attrs.set_antialias(false);
    attrs.set_depth(false);
    // one bit of stencil is used to paint the water (see basemap.rs)
    attrs.set_stencil(true);
    attrs.set_premultiplied_alpha(false);
    let ctx = canvas
        .get_context_with_context_options("webgl2", &attrs)
        .map_err(|_| "getContext failed".to_string())?
        .ok_or("no WebGL 2 context")?;
    ctx.dyn_into::<Gl>().map_err(|_| "the context is not WebGL 2".to_string())
}

fn shader(gl: &Gl, kind: u32, source: &str) -> Result<WebGlShader, String> {
    let sh = gl.create_shader(kind).ok_or("cannot create a shader")?;
    gl.shader_source(&sh, source);
    gl.compile_shader(&sh);
    if gl.get_shader_parameter(&sh, Gl::COMPILE_STATUS).as_bool().unwrap_or(false) {
        Ok(sh)
    } else {
        Err(gl.get_shader_info_log(&sh).unwrap_or_else(|| "shader does not compile".into()))
    }
}

/// Compile and link a program. The attribute locations are fixed in the
/// shaders with `layout(location = …)`.
pub fn program(gl: &Gl, vertex: &str, fragment: &str) -> Result<WebGlProgram, String> {
    let vs = shader(gl, Gl::VERTEX_SHADER, vertex)?;
    let fs = shader(gl, Gl::FRAGMENT_SHADER, fragment)?;
    let p = gl.create_program().ok_or("cannot create a program")?;
    gl.attach_shader(&p, &vs);
    gl.attach_shader(&p, &fs);
    gl.link_program(&p);
    gl.delete_shader(Some(&vs));
    gl.delete_shader(Some(&fs));
    if gl.get_program_parameter(&p, Gl::LINK_STATUS).as_bool().unwrap_or(false) {
        Ok(p)
    } else {
        Err(gl.get_program_info_log(&p).unwrap_or_else(|| "program does not link".into()))
    }
}

pub fn uniform(gl: &Gl, p: &WebGlProgram, name: &str) -> Option<WebGlUniformLocation> {
    gl.get_uniform_location(p, name)
}

/// A static buffer filled with the bytes given.
pub fn static_buffer(gl: &Gl, target: u32, bytes: &[u8]) -> Result<WebGlBuffer, String> {
    let buf = gl.create_buffer().ok_or("cannot create a buffer")?;
    gl.bind_buffer(target, Some(&buf));
    gl.buffer_data_with_u8_array(target, bytes, Gl::STATIC_DRAW);
    Ok(buf)
}

/// The bytes of a slice of plain numbers, as the graphics card wants them.
pub fn bytes_of<T: Copy>(data: &[T]) -> &[u8] {
    // SAFETY: only used with plain number types and `repr(C)` structs made
    // of them without padding bytes; any byte pattern of those is valid `u8`.
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}

/// The two uniforms every program shares: the world point at the centre of
/// the canvas, and the factor from metres to clip space.
pub fn view_uniforms(cam: &Camera, vp: &Viewport) -> ([f32; 2], [f32; 2]) {
    ([cam.cx as f32, cam.cy as f32], [(2.0 / (cam.scale * vp.w)) as f32, (2.0 / (cam.scale * vp.h)) as f32])
}

/// What one frame shows.
pub struct Frame {
    pub cam: Camera,
    pub vp: Viewport,
    /// Display time in years: the end of the year Y is Y + 1.
    pub t: f64,
    /// The first year of the record (the origin of the dots' time).
    pub year0: u32,
    /// The number of living dots at `t` (for the opacity rule).
    pub n_dots: f64,
    /// The scale of the video's wide frame, in metres a pixel.
    pub wide_scale: f64,
    /// The model after 2025: set while the leaving times govern the dots.
    pub model: Option<ModelDraw>,
    /// What marks the selection in this frame.
    pub marked: Marked,
    /// The satellite image is drawn under the map of dots in this frame
    /// (switched on by the reader); and where the water is drawn then.
    pub underlay: Option<Water>,
    /// With the satellite image: the opacity of the veil of the « outside »
    /// colour drawn over it outside the 82 (0: none).
    pub veil: f32,
}

/// With the satellite image under the map: what shows on the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Water {
    /// The app's own white water, over the image.
    #[default]
    Plain,
    /// The image's own water.
    Image,
}

/// What of the selection's lines a frame draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Marked {
    #[default]
    Nothing,
    /// The outline of the selected municipality.
    Municipality,
    /// The outline of a whole part (0 the island of Montréal, 1 Laval, 2 the ring).
    Part(usize),
    /// The selected autoroute piece.
    Piece,
}

/// The lines that mark the selection, on the graphics card. Index 0 is the
/// coarse level of the outlines, 1 the fine one.
#[derive(Default)]
pub struct Highlight {
    pub municipality: [Option<LineSet>; 2],
    /// The outline of each part at each level: built when first needed, kept.
    pub parts: [[Option<LineSet>; 3]; 2],
    pub piece: Option<LineSet>,
}

impl Highlight {
    pub fn line_set(gl: &Gl, segments: &[Segment]) -> Result<LineSet, String> {
        let mut b = LineBuilder::default();
        for &(p, q) in segments {
            b.segment(p, q, 0);
        }
        b.finish(gl)
    }

    /// Forget the lines of the selected municipality and piece (the parts'
    /// outlines are kept).
    pub fn clear_selection(&mut self, gl: &Gl) {
        for slot in self.municipality.iter_mut() {
            if let Some(set) = slot.take() {
                set.delete(gl);
            }
        }
        if let Some(set) = self.piece.take() {
            set.delete(gl);
        }
    }
}

/// What a frame drew, for the measuring overlay.
#[derive(Debug, Clone, Copy, Default)]
pub struct DrawStats {
    /// Dot vertices handed to the graphics card (it discards those that are
    /// not in the picture at the frame's time).
    pub dot_vertices: u32,
    pub dot_calls: u32,
    pub dot_radius_px: f32,
    pub dot_alpha: f32,
    /// What the satellite image drew (nothing while it is off).
    pub underlay: UnderlayStats,
}

pub struct Renderer {
    pub gl: Gl,
    lines: LineProgram,
    /// The lines' program in the form that takes a matrix: made when the
    /// density view is first drawn.
    lines_turned: Option<LineProgram>,
    pub basemap: Basemap,
    pub highways: HighwaysLayer,
    /// The main roads of the close zoom (empty until `roads.json` is loaded).
    pub roads: RoadsLayer,
    /// The density view (made when its tab is first shown).
    pub density: Option<DensityLayer>,
    pub dots: Option<DotsLayer>,
    /// The satellite image (made when the reader first switches it on).
    pub underlay: Option<UnderlayLayer>,
    /// The colours of the three fuel classes (the first is also the single
    /// colour of the years without classes).
    pub class_colours: [[f32; 3]; 3],
    pub highlight: Highlight,
}

impl Renderer {
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let gl = context(canvas)?;
        gl.disable(Gl::DEPTH_TEST);
        gl.disable(Gl::CULL_FACE);
        gl.blend_func_separate(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA, Gl::ONE, Gl::ONE_MINUS_SRC_ALPHA);
        let lines = LineProgram::new(&gl)?;
        let basemap = Basemap::new(&gl)?;
        let highways = HighwaysLayer::new();
        Ok(Renderer { gl, lines, lines_turned: None, basemap, highways, roads: RoadsLayer::default(), density: None, dots: None, underlay: None, class_colours: super::dots::CLASS_COLOURS, highlight: Highlight::default() })
    }

    /// The name of the graphics card as the browser gives it (for reports).
    pub fn renderer_name(&self) -> String {
        let gl = &self.gl;
        if gl.get_extension("WEBGL_debug_renderer_info").ok().flatten().is_some() {
            // UNMASKED_RENDERER_WEBGL
            if let Ok(v) = gl.get_parameter(0x9246) {
                if let Some(s) = v.as_string() {
                    return s;
                }
            }
        }
        gl.get_parameter(Gl::RENDERER).ok().and_then(|v| v.as_string()).unwrap_or_default()
    }

    /// Draw one frame. Nothing is uploaded here: only uniforms change.
    pub fn draw(&mut self, f: &Frame) -> DrawStats {
        let gl = &self.gl;
        let (w, h) = ((f.vp.w * f.vp.dpr).round() as i32, (f.vp.h * f.vp.dpr).round() as i32);
        gl.viewport(0, 0, w, h);
        gl.clear_color(OUTSIDE[0], OUTSIDE[1], OUTSIDE[2], 1.0);
        gl.clear_stencil(0);
        gl.stencil_mask(0xFF);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::STENCIL_BUFFER_BIT);
        let (centre, k) = view_uniforms(&f.cam, &f.vp);
        let half_px = [w as f32 / 2.0, h as f32 / 2.0];
        // 0 in the close view, 1 at the video's wide frame and beyond
        let wideness = super::dots::wideness(f.cam.scale, f.wide_scale);
        // wider than the video's wide frame (a small window) the lines thin with the scale, like the dots
        let thin = (f.wide_scale / f.cam.scale).clamp(MIN_LINE_FACTOR, 1.0);
        let mix = |pair: (f64, f64)| (pair.1 + (pair.0 - pair.1) * wideness) * thin * f.vp.dpr;

        gl.disable(Gl::BLEND);
        let mut under = UnderlayStats::default();
        match (f.underlay, &mut self.underlay) {
            // the satellite image: over the land's fill (and over the water's, or under it), under everything else
            (Some(water), Some(layer)) if layer.has_wide() && layer.fade.at(f.cam.scale) > 0.0 => {
                let view = f.cam.view(&f.vp);
                // the land's fill also marks the territory of the 82, for the veil outside it
                self.basemap.draw_land(gl, f.cam.scale, centre, k);
                if water == Water::Plain {
                    gl.enable(Gl::BLEND);
                    under = layer.draw(gl, centre, k, &view, f.cam.scale);
                    self.basemap.draw_veil(gl, OUTSIDE, f.veil);
                    gl.disable(Gl::BLEND);
                    self.basemap.draw_water(gl, f.cam.scale, centre, k);
                } else {
                    self.basemap.draw_water(gl, f.cam.scale, centre, k);
                    gl.enable(Gl::BLEND);
                    under = layer.draw(gl, centre, k, &view, f.cam.scale);
                    self.basemap.draw_veil(gl, OUTSIDE, f.veil);
                }
            }
            _ => self.basemap.draw_fills(gl, f.cam.scale, centre, k),
        }
        gl.enable(Gl::BLEND);
        self.lines.begin(gl, centre, k, half_px, f.t as f32);
        self.basemap.draw_lines(gl, &self.lines, f.cam.scale, mix(LAND_EDGE_PX) as f32, mix(OUTLINE_PX) as f32);
        self.roads.draw(gl, &self.lines, f.cam.scale, f.vp.dpr);
        self.highways.draw(gl, &self.lines, (HIGHWAY_PX * thin * f.vp.dpr) as f32);
        if let (Marked::Piece, Some(piece)) = (f.marked, &self.highlight.piece) {
            self.lines.draw(gl, piece, HIGHWAY, (SELECTED_HIGHWAY_PX * f.vp.dpr) as f32);
        }

        let mut stats = DrawStats { underlay: under, ..DrawStats::default() };
        if let Some(dots) = &self.dots {
            let style = dot_style(f.cam.scale, f.wide_scale, f.n_dots, f.vp.dpr);
            let margin = style.radius_px as f64 / f.vp.dpr * f.cam.scale + 1.0;
            let view = f.cam.view(&f.vp);
            let view = Bounds { x0: view.x0 - margin, y0: view.y0 - margin, x1: view.x1 + margin, y1: view.y1 + margin };
            let t_units = crate::data::grid::time_units(f.year0, f.t) as f32;
            let (n, calls) = dots.draw(gl, &view, centre, k, t_units, &style, &self.class_colours, f.model);
            stats = DrawStats { dot_vertices: n, dot_calls: calls, dot_radius_px: style.radius_px, dot_alpha: style.alpha, underlay: under };
        }
        // the outline of the selection, over the dots: at the level of detail the base map uses, if it is ready
        let levels = if f.cam.scale < FINE_BELOW_M_PER_PX { [1, 0] } else { [0, 1] };
        let outline = match f.marked {
            Marked::Municipality => levels.iter().find_map(|&l| self.highlight.municipality[l].as_ref()),
            Marked::Part(p) if p < 3 => levels.iter().find_map(|&l| self.highlight.parts[l][p].as_ref()),
            _ => None,
        };
        if let Some(set) = outline {
            self.lines.begin(gl, centre, k, half_px, f.t as f32);
            self.lines.draw(gl, set, SELECTED, (SELECTED_OUTLINE_PX * f.vp.dpr) as f32);
        }
        gl.bind_vertex_array(None);
        stats
    }

    /// Draw one frame of the density view: the ground (the base map and the
    /// autoroutes of the time shown, turned and shortened by the view), then
    /// the terraces. `top_level` is the highest level the surface on the
    /// graphics card reaches, in vehicles per km².
    pub fn draw_density(&mut self, f: &Frame, o: &ObliqueDraw, top_level: f64) {
        // the ground's programs in the form that takes a matrix: made once
        if self.lines_turned.is_none() {
            match LineProgram::new_turned(&self.gl) {
                Ok(p) => self.lines_turned = Some(p),
                Err(e) => web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&format!("the density view's ground: {e}"))),
            }
        }
        if let Err(e) = self.basemap.ensure_turned(&self.gl) {
            web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&format!("the density view's ground: {e}")));
        }
        let gl = &self.gl;
        let (w, h) = ((f.vp.w * f.vp.dpr).round() as i32, (f.vp.h * f.vp.dpr).round() as i32);
        gl.viewport(0, 0, w, h);
        gl.clear_color(OUTSIDE[0], OUTSIDE[1], OUTSIDE[2], 1.0);
        gl.clear_stencil(0);
        gl.stencil_mask(0xFF);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::STENCIL_BUFFER_BIT);
        let (centre, m) = o.ground_uniforms(&f.vp);
        let half_px = [w as f32 / 2.0, h as f32 / 2.0];
        let wideness = super::dots::wideness(o.scale, f.wide_scale);
        let thin = (f.wide_scale / o.scale).clamp(MIN_LINE_FACTOR, 1.0);
        let mix = |pair: (f64, f64)| (pair.1 + (pair.0 - pair.1) * wideness) * thin * f.vp.dpr;
        gl.disable(Gl::BLEND);
        self.basemap.draw_fills_turned(gl, o.scale, centre, m);
        gl.enable(Gl::BLEND);
        if let Some(lines) = &self.lines_turned {
            lines.begin_turned(gl, centre, m, half_px, f.t as f32);
            self.basemap.draw_lines(gl, lines, o.scale, mix(LAND_EDGE_PX) as f32, mix(OUTLINE_PX) as f32);
            self.highways.draw(gl, lines, (HIGHWAY_PX * thin * f.vp.dpr) as f32);
        }
        if let Some(density) = &self.density {
            density.draw(gl, o, &f.vp, top_level);
        }
        gl.bind_vertex_array(None);
    }
}
