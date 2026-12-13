//! The autoroutes, from `highways.json`: thin lines under the dots, each
//! piece drawn during and after its year (display time T > year: the still
//! picture of the end of the year before does not show it).
//! The time is a uniform of the line program: moving the year uploads nothing.

use super::basemap::{LineBuilder, LineProgram, LineSet};
use super::camera::to_world;
use super::gl::{Gl, HIGHWAY};
use crate::data::types::{decode_points, Highways};

#[derive(Default)]
pub struct HighwaysLayer {
    lines: Option<LineSet>,
    pub pieces: usize,
    pub segments: usize,
}

impl HighwaysLayer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, gl: &Gl, highways: &Highways) -> Result<(), String> {
        let mut builder = LineBuilder::default();
        for piece in &highways.pieces {
            let year = piece.year.clamp(0, u16::MAX as i32) as u16;
            for line in &piece.lines {
                let points: Vec<(f32, f32)> = decode_points(line)
                    .into_iter()
                    .map(|(x, y)| {
                        let (wx, wy) = to_world(x, y);
                        (wx as f32, wy as f32)
                    })
                    .collect();
                builder.polyline(&points, false, year);
            }
        }
        self.pieces = highways.pieces.len();
        self.segments = builder.segments();
        self.lines = Some(builder.finish(gl)?);
        Ok(())
    }

    /// `LineProgram::begin` must have been called for the frame (it sets the
    /// display time the pieces' years are compared with).
    pub fn draw(&self, gl: &Gl, program: &LineProgram, width_px: f32) {
        if let Some(lines) = &self.lines {
            program.draw(gl, lines, HIGHWAY, width_px);
        }
    }
}
