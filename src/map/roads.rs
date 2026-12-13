//! The main roads of `roads.json`, for the close zoom: thin light lines
//! under the autoroutes and the dots. Trunk and primary roads from about
//! 25 m a pixel, secondary roads from about 12, tertiary roads from about 6
//! (`labels.rs` holds the scales). Their names are set by `labels.rs` on a
//! canvas of their own, over the map.

use super::basemap::{LineBuilder, LineProgram, LineSet};
use super::gl::Gl;
use super::labels::{LabelData, ROADS_BELOW, SECONDARY_BELOW, TERTIARY_BELOW};

/// The roads: white on the light grey of the land, as in the videos' close
/// view, with a thin grey line under them from the scale at which the
/// secondary roads appear (it keeps a road visible over the white of the water).
pub const ROAD: [f32; 3] = [1.0, 1.0, 1.0];
pub const ROAD_CASING: [f32; 3] = [0xCF as f32 / 255.0, 0xCF as f32 / 255.0, 0xCF as f32 / 255.0];

/// The width of a group's lines in CSS pixels at a scale: from `thin` where
/// the group appears to `wide` at 2.5 m a pixel and closer.
fn width_px(scale: f64, appears: f64, thin: f64, wide: f64) -> f64 {
    let t = ((appears / scale).ln() / (appears / 2.5).ln()).clamp(0.0, 1.0);
    thin + (wide - thin) * t
}

#[derive(Default)]
pub struct RoadsLayer {
    /// Trunk and primary; secondary; tertiary.
    sets: [Option<LineSet>; 3],
    pub segments: usize,
}

impl RoadsLayer {
    pub fn set(&mut self, gl: &Gl, data: &LabelData) -> Result<(), String> {
        let mut builders = [LineBuilder::default(), LineBuilder::default(), LineBuilder::default()];
        for road in &data.roads {
            let group = (road.class as usize).saturating_sub(1).min(2);
            for line in &road.lines {
                builders[group].polyline(line, false, 0);
            }
        }
        self.segments = builders.iter().map(LineBuilder::segments).sum();
        for (slot, builder) in self.sets.iter_mut().zip(builders) {
            if let Some(old) = slot.take() {
                old.delete(gl);
            }
            *slot = Some(builder.finish(gl)?);
        }
        Ok(())
    }

    pub fn is_set(&self) -> bool {
        self.sets[0].is_some()
    }

    /// Whether anything is drawn at this scale.
    pub fn shown_at(scale: f64) -> bool {
        scale < ROADS_BELOW
    }

    /// `LineProgram::begin` must have been called for the frame.
    pub fn draw(&self, gl: &Gl, program: &LineProgram, scale: f64, dpr: f64) {
        if !Self::shown_at(scale) {
            return;
        }
        let groups = [(ROADS_BELOW, 0.7, 3.0), (SECONDARY_BELOW, 0.6, 2.2), (TERTIARY_BELOW, 0.5, 1.5)];
        let casing = scale < SECONDARY_BELOW;
        // the smallest roads first: a larger road is drawn over the ends of the smaller ones
        for pass in 0..2 {
            if pass == 0 && !casing {
                continue;
            }
            for (set, (appears, thin, wide)) in self.sets.iter().zip(groups).rev() {
                let Some(set) = set else {
                    continue;
                };
                if scale >= appears {
                    continue;
                }
                let w = width_px(scale, appears, thin, wide);
                if pass == 0 {
                    program.draw(gl, set, ROAD_CASING, ((w + 1.4) * dpr) as f32);
                } else {
                    program.draw(gl, set, ROAD, (w * dpr) as f32);
                }
            }
        }
    }
}
