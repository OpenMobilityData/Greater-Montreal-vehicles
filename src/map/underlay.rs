//! The optional satellite image under the map of dots (`static/data/underlay/`,
//! `prep/FORMAT.md` section 6): on by default since December 14, 2026 (a switch
//! on the map, the choice kept in the address and in the browser); nothing of it
//! is fetched before the first picture of dots, nor while it is switched off.
//!
//! One image at 40 m a pixel covers the 82 and 5 km around them; from
//! `TILES_BELOW` metres a pixel and closer the tiles of 512 pixels at 20 m
//! that the view shows are fetched, when the camera rests, and drawn over it;
//! from `FINE_BELOW` metres a pixel and closer, the tiles at 10 m (the
//! satellite's own pixel) in the same way, over the 20 m tiles: a 10 m tile
//! is drawn once it and the 20 m tile that holds it are on the graphics card,
//! and until then the 20 m tile shows.
//! The files hold the image already lightened toward white: the shader only
//! places it and feathers it at the edge of its rectangle. It is drawn at
//! every scale, from the widest view to the closest: closer than 20 m a
//! pixel the tiles are enlarged with linear filtering (a soft ground, never
//! blocks), and within `SEAM_M` metres of a tile's edge the tile gives way
//! to the 40 m image, which is one piece: enlarged tiles would otherwise show
//! a step where two of them meet (each is filtered on its own); a 10 m tile
//! gives way in the same manner, within `SEAM_FINE_M`, to the 20 m level as
//! that level is drawn there. It is drawn
//! over the ground's fills and under the
//! lines, the roads, the autoroutes and the dots; where there is no image the
//! ground keeps its own colours.
//!
//! The first part of this file has no web dependency (what the file says,
//! which tiles a view shows, the rule of the scales): it is tested natively.

use serde::Deserialize;
use web_sys::{HtmlImageElement, WebGlProgram, WebGlTexture, WebGlUniformLocation, WebGlVertexArrayObject};

use super::camera::{from_world, to_world, Bounds};
use super::gl::{self, Gl};

/// The folder of the underlay's files, from the page.
pub const DIR: &str = "data/underlay/";
/// Its description: fetched first, when the underlay is switched on.
pub const META: &str = "data/underlay/underlay.json";

/// The 20 m tiles are fetched and drawn from this many metres a CSS pixel and closer.
pub const TILES_BELOW: f64 = 30.0;
/// The image fades into the ground's own colours over this many metres
/// inside the edge of its rectangle.
pub const FEATHER_M: f64 = 2500.0;
/// A tile gives way to the 40 m image over this many metres inside its own
/// edge (from half a pixel of the tile, where its own filtering stops), so
/// that two enlarged tiles meet without a step.
pub const SEAM_M: f64 = 60.0;
/// With the image on, what lies outside the 82 is veiled with the ground's
/// own « outside » colour at this opacity, so that the territory stays
/// distinct (the address can give another for comparing: `?satveil=0–1`).
pub const VEIL: f64 = 0.5;
/// The 10 m tiles are fetched and drawn from this many metres a CSS pixel and closer.
pub const FINE_BELOW: f64 = 15.0;
/// A 10 m tile gives way to the 20 m level over this many metres inside its own edge.
pub const SEAM_FINE_M: f64 = 30.0;
/// At least this many tiles of each level are kept on the graphics card (more when a view shows more).
pub const TILE_CACHE: usize = 48;

/// A tile: its level (the metres of one of its pixels: `L20` or `L10`), its column and its row.
pub type Key = (u32, u32, u32);
pub const L20: u32 = 20;
pub const L10: u32 = 10;

/// The opacity of the underlay at a scale (metres a CSS pixel): 1 at every
/// scale. (Until December 14, 2026 it faded out between 5 and 3.5 m a pixel.)
pub fn opacity(_scale: f64) -> f64 {
    1.0
}

/// Whether the 20 m tiles are wanted at a scale: from `TILES_BELOW` metres a
/// pixel to the closest view.
pub fn tiles_wanted(scale: f64) -> bool {
    scale <= TILES_BELOW
}

/// Whether the 10 m tiles are wanted at a scale: from `FINE_BELOW` metres a
/// pixel to the closest view.
pub fn fine_wanted(scale: f64) -> bool {
    scale <= FINE_BELOW
}

/// `underlay.json`, as far as the app reads it.
#[derive(Debug, Clone, Deserialize)]
pub struct Meta {
    pub format: String,
    /// The line that must be shown with the image.
    pub credit: String,
    /// The name of the terms the image is used under.
    pub terms: String,
    /// The day of the image, `YYYY-MM-DD`.
    pub date: String,
    pub scenes: Vec<String>,
    /// West, south, east, north, in metres of EPSG:32188.
    pub rectangle: [f64; 4],
    pub lightening: f64,
    pub u40: Wide,
    pub t20: Tiles,
    pub t10: Tiles,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Wide {
    pub file: String,
    pub metres_per_pixel: f64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Tiles {
    /// The tiles' names, with `{col}` and `{row}`.
    pub name: String,
    pub metres_per_pixel: f64,
    pub tile_pixels: u32,
    pub columns: u32,
    pub rows: u32,
    /// The tiles that exist: column, row, width and height in pixels.
    pub tiles: Vec<[u32; 4]>,
}

impl Meta {
    /// The size of the rectangle, in metres.
    pub fn size(&self) -> (f64, f64) {
        (self.rectangle[2] - self.rectangle[0], self.rectangle[3] - self.rectangle[1])
    }

    /// A level's description.
    pub fn level(&self, level: u32) -> &Tiles {
        if level == L10 {
            &self.t10
        } else {
            &self.t20
        }
    }

    /// The side of a full tile of a level, in metres.
    fn tile_m(&self, level: u32) -> f64 {
        let t = self.level(level);
        t.tile_pixels as f64 * t.metres_per_pixel
    }

    /// The address of a tile, from the page.
    pub fn tile_path(&self, (level, col, row): Key) -> String {
        format!("{DIR}{}", self.level(level).name.replace("{col}", &col.to_string()).replace("{row}", &row.to_string()))
    }

    /// The 20 m tile that holds a 10 m tile (the two grids start at the same
    /// corner and a 20 m tile is four 10 m tiles).
    pub fn parent(&self, (_, col, row): Key) -> Key {
        let n = (self.tile_m(L20) / self.tile_m(L10)).round() as u32;
        (L20, col / n, row / n)
    }

    pub fn wide_path(&self) -> String {
        format!("{DIR}{}", self.u40.file)
    }

    /// A tile's place in map coordinates: its north-west corner, and its
    /// width and height in metres. `None` if the file lists no such tile.
    pub fn tile_place(&self, (level, col, row): Key) -> Option<Place> {
        let l = self.level(level);
        let t = l.tiles.iter().find(|t| t[0] == col && t[1] == row)?;
        let (m, side) = (l.metres_per_pixel, self.tile_m(level));
        Some(Place { west: self.rectangle[0] + col as f64 * side, north: self.rectangle[3] - row as f64 * side, width: t[2] as f64 * m, height: t[3] as f64 * m })
    }

    /// The whole rectangle as a place.
    pub fn whole(&self) -> Place {
        let (w, h) = self.size();
        Place { west: self.rectangle[0], north: self.rectangle[3], width: w, height: h }
    }

    /// The tiles a view wants at a scale: the 20 m tiles it shows from
    /// `TILES_BELOW` and closer, then the 10 m tiles it shows from
    /// `FINE_BELOW` and closer; none at a wider scale.
    pub fn wanted(&self, view: &Bounds, scale: f64) -> Vec<Key> {
        let mut keys = Vec::new();
        if tiles_wanted(scale) {
            keys.extend(self.visible_tiles(L20, view));
        }
        if fine_wanted(scale) {
            keys.extend(self.visible_tiles(L10, view));
        }
        keys
    }

    /// The tiles of a level that a view shows (the view: a rectangle in world
    /// coordinates, that is, of the turned map), in the file's order.
    /// A tile is in the list when its rectangle and the view's overlap.
    pub fn visible_tiles(&self, level: u32, view: &Bounds) -> Vec<Key> {
        let tiles = self.level(level);
        // the view's corners on the map (north up): the range of columns and rows they span
        let corners = [from_world(view.x0, view.y0), from_world(view.x1, view.y0), from_world(view.x1, view.y1), from_world(view.x0, view.y1)];
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (x, y) in corners {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        let side = self.tile_m(level);
        let col = |x: f64| ((x - self.rectangle[0]) / side).floor();
        let row = |y: f64| ((self.rectangle[3] - y) / side).floor();
        let (c0, c1) = (col(x0).max(0.0), col(x1).min(tiles.columns as f64 - 1.0));
        let (r0, r1) = (row(y1).max(0.0), row(y0).min(tiles.rows as f64 - 1.0));
        if c1 < c0 || r1 < r0 {
            return Vec::new();
        }
        let (c0, c1, r0, r1) = (c0 as u32, c1 as u32, r0 as u32, r1 as u32);
        tiles
            .tiles
            .iter()
            .filter(|t| t[0] >= c0 && t[0] <= c1 && t[1] >= r0 && t[1] <= r1)
            .filter(|t| {
                // on the turned map the tile is a turned rectangle: it overlaps the view only if its own
                // box there does (with the columns and rows above, the two rectangles' four axes are tried)
                let Some(place) = self.tile_place((level, t[0], t[1])) else {
                    return false;
                };
                let mut b = Bounds::EMPTY;
                for (x, y) in place.corners() {
                    let (wx, wy) = to_world(x, y);
                    b.add(wx, wy);
                }
                b.x1 > view.x0 && b.x0 < view.x1 && b.y1 > view.y0 && b.y0 < view.y1
            })
            .map(|t| (level, t[0], t[1]))
            .collect()
    }
}

/// A rectangle of the map, north up: its north-west corner and its size, in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub west: f64,
    pub north: f64,
    pub width: f64,
    pub height: f64,
}

impl Place {
    /// The four corners in map coordinates.
    pub fn corners(&self) -> [(f64, f64); 4] {
        [(self.west, self.north), (self.west + self.width, self.north), (self.west + self.width, self.north - self.height), (self.west, self.north - self.height)]
    }
}

// ---------------------------------------------------------------- on the graphics card

const VERTEX: &str = r#"#version 300 es
layout(location = 0) in vec2 a_pos;
uniform vec2 u_centre;
uniform vec2 u_k;
// the image's north-west corner in world coordinates, and its two sides (to the east, to the south)
uniform vec2 u_origin;
uniform vec2 u_east;
uniform vec2 u_south;
// where the image lies in the whole rectangle: metres from its west and north edges, and its size
uniform vec4 u_within;
out vec2 v_uv;
out vec2 v_m;
void main() {
    vec2 p = u_origin + a_pos.x * u_east + a_pos.y * u_south;
    v_uv = a_pos;
    v_m = u_within.xy + a_pos * u_within.zw;
    gl_Position = vec4((p - u_centre) * u_k, 0.0, 1.0);
}
"#;

const FRAGMENT: &str = r#"#version 300 es
precision highp float;
uniform sampler2D u_image;
// the 40 m image of the whole rectangle, and for a tile: its size in metres,
// half a pixel of it and the width of its seam in metres (0: the quad is the 40 m image itself)
uniform sampler2D u_wide;
uniform vec4 u_tile;
// for a 10 m tile: the 20 m tile that holds it, where that tile lies in the whole rectangle (metres from
// the west and north edges, and its size; a size of 0: the quad is not a 10 m tile), and half a pixel of
// it and the width of its own seam
uniform sampler2D u_parent;
uniform vec4 u_parent_at;
uniform vec2 u_parent_seam;
// the size of the whole rectangle in metres, the width of the feather, the opacity
uniform vec2 u_whole;
uniform float u_feather;
uniform float u_alpha;
in vec2 v_uv;
in vec2 v_m;
out vec4 o_colour;
void main() {
    // metres to the nearest edge of the whole rectangle
    float d = min(min(v_m.x, u_whole.x - v_m.x), min(v_m.y, u_whole.y - v_m.y));
    float f = clamp(d / u_feather, 0.0, 1.0);
    vec3 c = texture(u_image, v_uv).rgb;
    if (u_tile.w > 0.0) {
        // metres to the nearest edge of the tile: near it the 40 m image, which has no seam
        vec2 e = min(v_uv, 1.0 - v_uv) * u_tile.xy;
        float t = smoothstep(u_tile.z, u_tile.w, min(e.x, e.y));
        if (t < 1.0) {
            vec3 under;
            if (u_parent_at.z > 0.0) {
                // the 20 m level as it is drawn there: the tile, and near its own edge the 40 m image
                vec2 q = (v_m - u_parent_at.xy) / u_parent_at.zw;
                under = texture(u_parent, q).rgb;
                vec2 pe = min(q, 1.0 - q) * u_parent_at.zw;
                float pt = smoothstep(u_parent_seam.x, u_parent_seam.y, min(pe.x, pe.y));
                if (pt < 1.0) {
                    under = mix(texture(u_wide, v_m / u_whole).rgb, under, pt);
                }
            } else {
                under = texture(u_wide, v_m / u_whole).rgb;
            }
            c = mix(under, c, t);
        }
    }
    o_colour = vec4(c, u_alpha * f * f * (3.0 - 2.0 * f));
}
"#;

struct Tile {
    key: Key,
    texture: WebGlTexture,
    /// The last frame of the underlay that drew it.
    used: u64,
}

/// What a frame of the underlay drew, for the measuring overlay and the test drivers.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UnderlayStats {
    /// The 40 m image was drawn.
    pub wide: bool,
    /// The tiles drawn, of both levels.
    pub tiles: u32,
    /// The tiles the view wants, of both levels, that are not on the graphics card yet.
    pub missing: u32,
    /// Of those, the 10 m tiles.
    pub fine: u32,
    pub fine_missing: u32,
    pub alpha: f32,
}

pub struct UnderlayLayer {
    pub meta: Meta,
    program: WebGlProgram,
    vao: WebGlVertexArrayObject,
    u_centre: Option<WebGlUniformLocation>,
    u_k: Option<WebGlUniformLocation>,
    u_origin: Option<WebGlUniformLocation>,
    u_east: Option<WebGlUniformLocation>,
    u_south: Option<WebGlUniformLocation>,
    u_within: Option<WebGlUniformLocation>,
    u_whole: Option<WebGlUniformLocation>,
    u_feather: Option<WebGlUniformLocation>,
    u_alpha: Option<WebGlUniformLocation>,
    u_image: Option<WebGlUniformLocation>,
    u_wide: Option<WebGlUniformLocation>,
    u_tile: Option<WebGlUniformLocation>,
    u_parent: Option<WebGlUniformLocation>,
    u_parent_at: Option<WebGlUniformLocation>,
    u_parent_seam: Option<WebGlUniformLocation>,
    wide: Option<WebGlTexture>,
    /// The tiles on the graphics card: a few dozen at most, looked up in order.
    tiles: Vec<Tile>,
    frame: u64,
}

impl UnderlayLayer {
    pub fn new(gl: &Gl, meta: Meta) -> Result<Self, String> {
        let program = gl::program(gl, VERTEX, FRAGMENT)?;
        let vao = gl.create_vertex_array().ok_or("cannot create a vertex array")?;
        gl.bind_vertex_array(Some(&vao));
        let corners: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0];
        gl::static_buffer(gl, Gl::ARRAY_BUFFER, gl::bytes_of(&corners))?;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, Gl::FLOAT, false, 8, 0);
        gl.bind_vertex_array(None);
        let u = |name: &str| gl::uniform(gl, &program, name);
        Ok(UnderlayLayer {
            u_centre: u("u_centre"),
            u_k: u("u_k"),
            u_origin: u("u_origin"),
            u_east: u("u_east"),
            u_south: u("u_south"),
            u_within: u("u_within"),
            u_whole: u("u_whole"),
            u_feather: u("u_feather"),
            u_alpha: u("u_alpha"),
            u_image: u("u_image"),
            u_wide: u("u_wide"),
            u_tile: u("u_tile"),
            u_parent: u("u_parent"),
            u_parent_at: u("u_parent_at"),
            u_parent_seam: u("u_parent_seam"),
            program,
            vao,
            meta,
            wide: None,
            tiles: Vec::new(),
            frame: 0,
        })
    }

    /// A decoded image as a texture. `mipmaps`: for the 40 m image, which
    /// the wide views show smaller than it is.
    fn texture(gl: &Gl, image: &HtmlImageElement, mipmaps: bool) -> Result<WebGlTexture, String> {
        let texture = gl.create_texture().ok_or("cannot create a texture")?;
        gl.active_texture(Gl::TEXTURE0);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&texture));
        gl.pixel_storei(Gl::UNPACK_FLIP_Y_WEBGL, 0);
        gl.tex_image_2d_with_u32_and_u32_and_html_image_element(Gl::TEXTURE_2D, 0, Gl::RGB8 as i32, Gl::RGB, Gl::UNSIGNED_BYTE, image)
            .map_err(|_| "the image could not be handed to the graphics card".to_string())?;
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MAG_FILTER, Gl::LINEAR as i32);
        if mipmaps {
            gl.generate_mipmap(Gl::TEXTURE_2D);
            gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, Gl::LINEAR_MIPMAP_LINEAR as i32);
        } else {
            gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, Gl::LINEAR as i32);
        }
        gl.bind_texture(Gl::TEXTURE_2D, None);
        Ok(texture)
    }

    pub fn set_wide(&mut self, gl: &Gl, image: &HtmlImageElement) -> Result<(), String> {
        let texture = Self::texture(gl, image, true)?;
        if let Some(old) = self.wide.replace(texture) {
            gl.delete_texture(Some(&old));
        }
        Ok(())
    }

    pub fn has_wide(&self) -> bool {
        self.wide.is_some()
    }

    pub fn has_tile(&self, key: Key) -> bool {
        self.tiles.iter().any(|t| t.key == key)
    }

    pub fn tiles_loaded(&self) -> usize {
        self.tiles.len()
    }

    /// The 10 m tiles on the graphics card.
    pub fn fine_loaded(&self) -> usize {
        self.tiles.iter().filter(|t| t.key.0 == L10).count()
    }

    /// Put a tile on the graphics card; the tiles of its level drawn longest
    /// ago go when more than the cache holds of that level are there (never
    /// one of `keep`, the tiles the view wants as it is).
    pub fn set_tile(&mut self, gl: &Gl, key: Key, image: &HtmlImageElement, keep: &[Key]) -> Result<(), String> {
        let texture = Self::texture(gl, image, false)?;
        if let Some(i) = self.tiles.iter().position(|t| t.key == key) {
            gl.delete_texture(Some(&self.tiles.swap_remove(i).texture));
        }
        self.tiles.push(Tile { key, texture, used: self.frame });
        let room = cache_room(keep.iter().filter(|k| k.0 == key.0).count());
        while self.tiles.iter().filter(|t| t.key.0 == key.0).count() > room {
            let oldest = self.tiles.iter().enumerate().filter(|(_, t)| t.key.0 == key.0 && t.key != key && !keep.contains(&t.key)).min_by_key(|(_, t)| t.used).map(|(i, _)| i);
            let Some(i) = oldest else {
                break;
            };
            gl.delete_texture(Some(&self.tiles.swap_remove(i).texture));
        }
        Ok(())
    }

    /// `seam`: for a tile, half a pixel of it and the width of its seam, in metres.
    /// `parent`: for a 10 m tile, the place of the 20 m tile that holds it
    /// (its texture is bound on the third unit).
    fn quad(&self, gl: &Gl, place: &Place, texture: &WebGlTexture, seam: Option<(f64, f64)>, parent: Option<&Place>) {
        let (ox, oy) = to_world(place.west, place.north);
        let (ex, ey) = to_world(place.west + place.width, place.north);
        let (sx, sy) = to_world(place.west, place.north - place.height);
        gl.uniform2f(self.u_origin.as_ref(), ox as f32, oy as f32);
        gl.uniform2f(self.u_east.as_ref(), (ex - ox) as f32, (ey - oy) as f32);
        gl.uniform2f(self.u_south.as_ref(), (sx - ox) as f32, (sy - oy) as f32);
        gl.uniform4f(self.u_within.as_ref(), (place.west - self.meta.rectangle[0]) as f32, (self.meta.rectangle[3] - place.north) as f32, place.width as f32, place.height as f32);
        let (half, width) = seam.unwrap_or((0.0, 0.0));
        gl.uniform4f(self.u_tile.as_ref(), place.width as f32, place.height as f32, half as f32, width as f32);
        match parent {
            Some(p) => gl.uniform4f(self.u_parent_at.as_ref(), (p.west - self.meta.rectangle[0]) as f32, (self.meta.rectangle[3] - p.north) as f32, p.width as f32, p.height as f32),
            None => gl.uniform4f(self.u_parent_at.as_ref(), 0.0, 0.0, 0.0, 0.0),
        }
        gl.bind_texture(Gl::TEXTURE_2D, Some(texture));
        gl.draw_arrays(Gl::TRIANGLES, 0, 6);
    }

    /// Draw the underlay for a view (a rectangle in world coordinates) at a
    /// scale: the 40 m image where a 20 m tile of the view is not on the
    /// graphics card yet, the 20 m tiles that are, and over them, from
    /// `FINE_BELOW` and closer, the 10 m tiles that are there with the 20 m
    /// tile that holds them. Blending must be on.
    pub fn draw(&mut self, gl: &Gl, centre: [f32; 2], k: [f32; 2], view: &Bounds, scale: f64) -> UnderlayStats {
        let alpha = opacity(scale) as f32;
        let mut stats = UnderlayStats { alpha, ..UnderlayStats::default() };
        let Some(wide) = &self.wide else {
            return stats;
        };
        if alpha <= 0.0 {
            return stats;
        }
        self.frame += 1;
        let visible = if tiles_wanted(scale) { self.meta.visible_tiles(L20, view) } else { Vec::new() };
        let fine = if fine_wanted(scale) { self.meta.visible_tiles(L10, view) } else { Vec::new() };
        let missing20 = visible.iter().filter(|k| !self.has_tile(**k)).count() as u32;
        stats.fine_missing = fine.iter().filter(|k| !self.has_tile(**k)).count() as u32;
        stats.missing = missing20 + stats.fine_missing;
        // the 10 m tiles to draw: there, with the 20 m tile that holds them
        let drawn_fine: Vec<Key> = fine.iter().copied().filter(|k| self.has_tile(*k) && self.has_tile(self.meta.parent(*k))).collect();
        gl.use_program(Some(&self.program));
        gl.bind_vertex_array(Some(&self.vao));
        gl.active_texture(Gl::TEXTURE0);
        gl.uniform1i(self.u_image.as_ref(), 0);
        // the 40 m image stays on the second unit, for the tiles' seams; the third is for a 10 m tile's 20 m tile
        gl.uniform1i(self.u_wide.as_ref(), 1);
        gl.uniform1i(self.u_parent.as_ref(), 2);
        gl.active_texture(Gl::TEXTURE1);
        gl.bind_texture(Gl::TEXTURE_2D, Some(wide));
        gl.active_texture(Gl::TEXTURE0);
        gl.uniform2f(self.u_centre.as_ref(), centre[0], centre[1]);
        gl.uniform2f(self.u_k.as_ref(), k[0], k[1]);
        let (w, h) = self.meta.size();
        gl.uniform2f(self.u_whole.as_ref(), w as f32, h as f32);
        gl.uniform1f(self.u_feather.as_ref(), FEATHER_M as f32);
        gl.uniform1f(self.u_alpha.as_ref(), alpha);
        let seam = (self.meta.t20.metres_per_pixel / 2.0, SEAM_M);
        gl.uniform2f(self.u_parent_seam.as_ref(), seam.0 as f32, seam.1 as f32);
        // the 40 m image, unless the tiles of the view hide all of it
        if visible.is_empty() || missing20 > 0 {
            self.quad(gl, &self.meta.whole(), wide, None, None);
            stats.wide = true;
        }
        let frame = self.frame;
        // the 20 m tiles (one whose 10 m tiles of the view are all drawn is hidden by them: it is kept, not drawn)
        for i in 0..self.tiles.len() {
            let key = self.tiles[i].key;
            if key.0 != L20 || !visible.contains(&key) {
                continue;
            }
            self.tiles[i].used = frame;
            let mut children = fine.iter().filter(|k| self.meta.parent(**k) == key).peekable();
            if children.peek().is_some() && children.all(|k| drawn_fine.contains(k)) {
                continue;
            }
            if let Some(place) = self.meta.tile_place(key) {
                self.quad(gl, &place, &self.tiles[i].texture, Some(seam), None);
                stats.tiles += 1;
            }
        }
        // the 10 m tiles, each with its 20 m tile on the third unit
        let seam_fine = Some((self.meta.t10.metres_per_pixel / 2.0, SEAM_FINE_M));
        for i in 0..self.tiles.len() {
            let key = self.tiles[i].key;
            if !drawn_fine.contains(&key) {
                continue;
            }
            self.tiles[i].used = frame;
            let parent = self.meta.parent(key);
            let (Some(place), Some(parent_place), Some(j)) = (self.meta.tile_place(key), self.meta.tile_place(parent), self.tiles.iter().position(|t| t.key == parent)) else {
                continue;
            };
            gl.active_texture(Gl::TEXTURE2);
            gl.bind_texture(Gl::TEXTURE_2D, Some(&self.tiles[j].texture));
            gl.active_texture(Gl::TEXTURE0);
            self.quad(gl, &place, &self.tiles[i].texture, seam_fine, Some(&parent_place));
            stats.tiles += 1;
            stats.fine += 1;
        }
        gl.bind_texture(Gl::TEXTURE_2D, None);
        gl.active_texture(Gl::TEXTURE2);
        gl.bind_texture(Gl::TEXTURE_2D, None);
        gl.active_texture(Gl::TEXTURE1);
        gl.bind_texture(Gl::TEXTURE_2D, None);
        gl.active_texture(Gl::TEXTURE0);
        stats
    }
}

/// How many tiles of a level the graphics card keeps, when a view wants `in_view` of them.
pub fn cache_room(in_view: usize) -> usize {
    TILE_CACHE.max(in_view + 8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::camera::{Camera, Viewport};
    use std::path::PathBuf;

    fn meta() -> Meta {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", "underlay", "underlay.json"].iter().collect();
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap()
    }

    #[test]
    fn the_image_shows_at_every_scale() {
        // whole from the widest view to the closest: no fade
        for s in [290.0, 110.0, 30.0, 12.0, 7.0, 5.0, 4.25, 3.5, 3.0, 1.77, 1.0, 0.1] {
            assert_eq!(opacity(s), 1.0, "{s}");
        }
        let mut s = 400.0;
        while s > 0.5 {
            assert_eq!(opacity(s), 1.0, "{s}");
            s *= 0.97;
        }
    }

    #[test]
    fn the_tiles_are_wanted_at_every_scale_closer_than_their_start() {
        assert_eq!(TILES_BELOW, 30.0);
        assert!(!tiles_wanted(30.01) && !tiles_wanted(110.0) && !tiles_wanted(290.0));
        for s in [30.0, 20.0, 10.0, 5.0, 4.25, 3.51, 3.5, 3.0, 1.77, 1.0, 0.1] {
            assert!(tiles_wanted(s), "{s}");
        }
        let mut s = 30.0;
        while s > 0.5 {
            assert!(tiles_wanted(s), "{s}");
            s *= 0.97;
        }
        // the closest view of a phone and of a desktop window shows a tile, or the few that meet there
        let m = meta();
        let (cx, cy) = to_world(297_822.0, 5_041_878.0);
        for (w, h) in [(1568.0, 756.0), (390.0, 844.0)] {
            let n = m.visible_tiles(L20, &Camera { cx, cy, scale: 1.77 }.view(&Viewport::new(w, h, 1.0))).len();
            assert!((1..=4).contains(&n), "{n}");
        }
    }

    #[test]
    fn the_file_of_the_underlay() {
        let m = meta();
        assert_eq!(m.format, "greater-montreal-vehicles/underlay/1");
        assert_eq!(m.credit, "Contains modified Copernicus Sentinel data 2026");
        assert_eq!(m.terms, "Legal Notice on the use of Copernicus Sentinel Data and Service Information");
        assert_eq!(m.lightening, 0.7);
        let (w, h) = m.size();
        // the 40 m image and the grid of 20 m tiles cover the rectangle exactly
        assert_eq!((m.u40.width as f64 * m.u40.metres_per_pixel, m.u40.height as f64 * m.u40.metres_per_pixel), (w, h));
        assert_eq!(m.t20.tiles.len() as u32, m.t20.columns * m.t20.rows);
        let across: u32 = m.t20.tiles.iter().filter(|t| t[1] == 0).map(|t| t[2]).sum();
        let down: u32 = m.t20.tiles.iter().filter(|t| t[0] == 0).map(|t| t[3]).sum();
        assert_eq!((across as f64 * m.t20.metres_per_pixel, down as f64 * m.t20.metres_per_pixel), (w, h));
        // one image fits the textures of every device that draws the app (WebGL 2: 2,048 at the least; 4,096 in practice)
        assert!(m.u40.width <= 4096 && m.u40.height <= 4096);
        // the rectangle holds the 82 and at least 5 km around them
        let o: crate::data::types::Outlines = {
            let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "static", "data", "outlines.json"].iter().collect();
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap()
        };
        for polygon in &o.territory {
            for ring in polygon {
                for (x, y) in crate::data::types::decode_points(ring) {
                    assert!(x - m.rectangle[0] >= 4900.0 && m.rectangle[2] - x >= 4900.0 && y - m.rectangle[1] >= 4900.0 && m.rectangle[3] - y >= 4900.0);
                }
            }
        }
        // a tile's seam is wider than half a pixel of the tile and of the 40 m image, and a small part of a tile
        assert!(SEAM_M > m.t20.metres_per_pixel / 2.0 && SEAM_M > m.u40.metres_per_pixel && SEAM_M < 0.01 * m.t20.tile_pixels as f64 * m.t20.metres_per_pixel);
        // the feather stays outside the 82
        assert!(FEATHER_M <= 4900.0);
        assert_eq!(m.tile_path((L20, 3, 7)), format!("data/underlay/{}", m.t20.name.replace("{col}", "3").replace("{row}", "7")));
        assert_eq!(m.tile_path((L10, 3, 7)), "data/underlay/t10/3_7.webp");
        println!("underlay: {} x {} km, {} tiles of {} px at {} m, the image of {}", w / 1e3, h / 1e3, m.t20.tiles.len(), m.t20.tile_pixels, m.t20.metres_per_pixel, m.date);
    }

    /// The tiles of a view, against a count made another way: a tile is in
    /// the view when one of a fine lattice of points of the view lies in it.
    #[test]
    fn the_tiles_of_a_view() {
        let m = meta();
        let side = m.t20.tile_pixels as f64 * m.t20.metres_per_pixel;
        let lattice = |view: &Bounds| -> Vec<Key> {
            let mut found = std::collections::BTreeSet::new();
            let n = 400;
            for i in 0..=n {
                for j in 0..=n {
                    let (wx, wy) = (view.x0 + view.width() * i as f64 / n as f64, view.y0 + view.height() * j as f64 / n as f64);
                    let (x, y) = from_world(wx, wy);
                    let (c, r) = (((x - m.rectangle[0]) / side).floor(), ((m.rectangle[3] - y) / side).floor());
                    if c >= 0.0 && r >= 0.0 && m.tile_place((L20, c as u32, r as u32)).is_some_and(|p| x < p.west + p.width && y > p.north - p.height) {
                        found.insert((L20, c as u32, r as u32));
                    }
                }
            }
            found.into_iter().collect()
        };
        // avenue du Parc at avenue du Mont-Royal, at four scales and three windows
        let (cx, cy) = to_world(297_822.0, 5_041_878.0);
        let mut counts = Vec::new();
        for (w, h) in [(1568.0, 756.0), (390.0, 844.0), (1024.0, 1366.0)] {
            for scale in [30.0, 20.0, 10.0, 4.0] {
                let vp = Viewport::new(w, h, 1.0);
                let view = Camera { cx, cy, scale }.view(&vp);
                let mut got = m.visible_tiles(L20, &view);
                got.sort();
                let want = lattice(&view);
                // the lattice can miss a tile whose corner alone enters the view; it never finds one that is not there
                assert!(want.iter().all(|t| got.contains(t)), "{w} x {h} at {scale}: {want:?} not all in {got:?}");
                assert!(got.len() <= want.len() + 2, "{w} x {h} at {scale}: {} tiles against {} found by the lattice", got.len(), want.len());
                counts.push(got.len());
            }
        }
        println!("tiles of the views (three windows, at 30, 20, 10 and 4 m a pixel): {counts:?}");
        // a close view shows one tile, or the few that meet there
        let vp = Viewport::new(390.0, 844.0, 1.0);
        let close = m.visible_tiles(L20, &Camera { cx, cy, scale: 4.0 }.view(&vp));
        assert!((1..=4).contains(&close.len()));
        // the tile under the point is among them
        let (c, r) = (((297_822.0 - m.rectangle[0]) / side).floor() as u32, ((m.rectangle[3] - 5_041_878.0) / side).floor() as u32);
        assert!(close.contains(&(L20, c, r)));
        // a view outside the rectangle shows none; a view of everything shows all
        let far = Bounds { x0: 500_000.0, y0: 500_000.0, x1: 510_000.0, y1: 510_000.0 };
        assert!(m.visible_tiles(L20, &far).is_empty() && m.visible_tiles(L10, &far).is_empty() && m.wanted(&far, 2.0).is_empty());
        let all = Bounds { x0: -200_000.0, y0: -200_000.0, x1: 200_000.0, y1: 200_000.0 };
        assert_eq!(m.visible_tiles(L20, &all).len(), m.t20.tiles.len());
        assert_eq!(m.visible_tiles(L10, &all).len(), m.t10.tiles.len());
        // every tile's place lies inside the rectangle, and the places tile it without overlap
        let area: f64 = m.t20.tiles.iter().map(|t| m.tile_place((L20, t[0], t[1])).unwrap()).map(|p| p.width * p.height).sum();
        let (w, h) = m.size();
        assert!((area - w * h).abs() < 1.0);
    }

    /// The 10 m level: its file, its scale, and which tiles a view wants at each level.
    #[test]
    fn the_tiles_a_view_wants_at_each_level() {
        let m = meta();
        // the file: the same rectangle at twice the pixels, a 20 m tile is four 10 m tiles
        let (w, h) = m.size();
        assert_eq!((m.t10.metres_per_pixel, m.t10.tile_pixels, m.t20.metres_per_pixel, m.t20.tile_pixels), (10.0, 512, 20.0, 512));
        assert_eq!(m.t10.tiles.len() as u32, m.t10.columns * m.t10.rows);
        let across: u32 = m.t10.tiles.iter().filter(|t| t[1] == 0).map(|t| t[2]).sum();
        let down: u32 = m.t10.tiles.iter().filter(|t| t[0] == 0).map(|t| t[3]).sum();
        assert_eq!((across as f64 * 10.0, down as f64 * 10.0), (w, h));
        let area: f64 = m.t10.tiles.iter().map(|t| m.tile_place((L10, t[0], t[1])).unwrap()).map(|p| p.width * p.height).sum();
        assert!((area - w * h).abs() < 1.0);
        for t in &m.t10.tiles {
            let key = (L10, t[0], t[1]);
            let (p, parent) = (m.tile_place(key).unwrap(), m.parent(key));
            assert_eq!(parent, (L20, t[0] / 2, t[1] / 2));
            let q = m.tile_place(parent).expect("every 10 m tile lies in a 20 m tile that exists");
            assert!(p.west >= q.west && p.west + p.width <= q.west + q.width && p.north <= q.north && p.north - p.height >= q.north - q.height, "{key:?}");
        }
        // the scale: 10 m tiles from 15 m a pixel and closer, inside the 20 m tiles' range
        assert_eq!(FINE_BELOW, 15.0);
        assert!(FINE_BELOW < TILES_BELOW && !fine_wanted(15.01) && !fine_wanted(20.0) && !fine_wanted(30.0) && !fine_wanted(290.0));
        for s in [15.0, 10.0, 5.0, 2.0, 1.77, 0.1] {
            assert!(fine_wanted(s) && tiles_wanted(s), "{s}");
        }
        // a 10 m tile's seam: wider than half its pixel and than a 20 m pixel, a small part of the tile
        assert!(SEAM_FINE_M > m.t10.metres_per_pixel / 2.0 && SEAM_FINE_M > m.t20.metres_per_pixel && SEAM_FINE_M < 0.01 * 5120.0);
        // what a view wants, at boulevard Décarie and chemin Queen-Mary, in a desktop window and a phone's
        let (cx, cy) = to_world(294_380.0, 5_038_300.0);
        let mut counts = Vec::new();
        for (ww, hh) in [(1568.0, 756.0), (390.0, 844.0)] {
            let view = |scale: f64| Camera { cx, cy, scale }.view(&Viewport::new(ww, hh, 1.0));
            // wider than 30 m a pixel: nothing; from 30 to above 15: the 20 m tiles only
            assert!(m.wanted(&view(110.0), 110.0).is_empty() && m.wanted(&view(30.01), 30.01).is_empty());
            for scale in [30.0, 20.0, 15.01] {
                let keys = m.wanted(&view(scale), scale);
                assert!(!keys.is_empty() && keys.iter().all(|k| k.0 == L20), "{scale}");
                assert_eq!(keys, m.visible_tiles(L20, &view(scale)));
            }
            // from 15 m and closer: the 20 m tiles first, then the 10 m tiles, each inside a 20 m tile of the list
            for scale in [15.0, 10.0, 5.0, 2.0, 1.77] {
                let v = view(scale);
                let keys = m.wanted(&v, scale);
                let (n20, n10) = (keys.iter().filter(|k| k.0 == L20).count(), keys.iter().filter(|k| k.0 == L10).count());
                assert!(n20 >= 1 && n10 >= 1 && keys[..n20].iter().all(|k| k.0 == L20), "{scale}");
                assert_eq!(keys[n20..].to_vec(), m.visible_tiles(L10, &v));
                for k in &keys[n20..] {
                    assert!(keys[..n20].contains(&m.parent(*k)), "{k:?} at {scale}");
                }
                // counted another way: a lattice of points of the view never finds a 10 m tile the list lacks
                let n = 300;
                for i in 0..=n {
                    for j in 0..=n {
                        let (x, y) = from_world(v.x0 + v.width() * i as f64 / n as f64, v.y0 + v.height() * j as f64 / n as f64);
                        let key = (L10, ((x - m.rectangle[0]) / 5120.0).floor() as u32, ((m.rectangle[3] - y) / 5120.0).floor() as u32);
                        assert!(keys.contains(&key), "{key:?} at {scale}");
                    }
                }
                // the view's tiles of each level fit that level's cache with room to spare
                assert!(n10 <= TILE_CACHE && n20 <= TILE_CACHE && cache_room(n10) == TILE_CACHE);
                counts.push((scale, n20, n10));
            }
            // a close view shows one 10 m tile, or the few that meet there
            let close = m.visible_tiles(L10, &view(1.77));
            assert!((1..=4).contains(&close.len()));
            assert!(close.contains(&(L10, ((294_380.0 - m.rectangle[0]) / 5120.0).floor() as u32, ((m.rectangle[3] - 5_038_300.0) / 5120.0).floor() as u32)));
        }
        // a view that wants more than the cache holds is given room for all of them and eight more
        assert_eq!(cache_room(60), 68);
        println!("tiles wanted (scale, 20 m, 10 m), desktop then phone: {counts:?}");
    }
}
