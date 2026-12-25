mod interaction;
mod param_info;
mod scale;
mod scene;

pub use param_info::cached_param_info;
pub use scale::StepScale;

use interaction::handle_interaction;
use scene::{KnobLayout, SceneInput, build_scene, format_plain_with_decimals, paint_scene};
use truce::params::Params;
use truce::prelude::PluginContext;

/// Colors for the knob's tracks, active arcs, preview overlay, and value text.
pub struct KnobStyle {
    pub active_arc_color: egui::Color32,
    pub secondary_arc_color: egui::Color32,
    pub secondary_needle_color: egui::Color32,
    pub track_color: egui::Color32,
    pub text_color: egui::Color32,
    pub text_decimals: Option<usize>,
    /// Optional modulation preview position as a normalized host value in `0..=1`.
    pub secondary_position: Option<f32>,
}

/// A concentric display arc.
///
/// Angles are clockwise degrees with `0` pointing up. `origin` is the fraction
/// of the angle sweep (`0..=1`) where the active arc begins. `map_position`
/// receives the uniform step-index position (`0..=1`) and the current plain
/// parameter value, and returns a position in `0..=1` along the arc.
#[derive(Clone, Copy)]
pub struct KnobArc {
    pub angle_min: f32,
    pub angle_max: f32,
    pub origin: f32,
    pub map_position: fn(f32, f64) -> f32,
    pub radius_offset: f32,
    pub width_scale: f32,
}

impl KnobArc {
    pub const fn new(
        angle_min: f32,
        angle_max: f32,
        origin: f32,
        map_position: fn(f32, f64) -> f32,
    ) -> Self {
        Self {
            angle_min,
            angle_max,
            origin,
            map_position,
            radius_offset: 0.0,
            width_scale: 1.0,
        }
    }

    pub const fn with_geometry(mut self, radius_offset: f32, width_scale: f32) -> Self {
        self.radius_offset = radius_offset;
        self.width_scale = width_scale;
        self
    }

    pub fn validate_for_radius(self, base_radius: f32) -> Result<(), &'static str> {
        if !self.angle_min.is_finite()
            || !self.angle_max.is_finite()
            || !(self.angle_max - self.angle_min).is_finite()
            || self.angle_max <= self.angle_min
            || !self.origin.is_finite()
            || !(0.0..=1.0).contains(&self.origin)
            || !self.radius_offset.is_finite()
            || !self.width_scale.is_finite()
            || self.width_scale <= 0.0
        {
            return Err("knob arc angles, origin, and geometry must be valid");
        }
        let arc_radius = base_radius + self.radius_offset;
        if !arc_radius.is_finite() || arc_radius <= 0.0 {
            return Err("knob arc radius must be positive");
        }
        Ok(())
    }
}

pub const NORMAL_ARC_POSITION: fn(f32, f64) -> f32 = |position, _plain| position;
pub const FRACTIONAL_ARC_POSITION: fn(f32, f64) -> f32 =
    |_position, plain| ((plain + 0.5).rem_euclid(1.0) - 0.5 + 0.5) as f32;

/// Radius before scaling and stroke widths in egui points.
#[derive(Clone, Copy)]
pub struct KnobGeometry {
    pub radius: f32,
    pub arc_width: f32,
    pub needle_width: f32,
}

impl Default for KnobGeometry {
    fn default() -> Self {
        Self {
            radius: 14.0,
            arc_width: 2.0,
            needle_width: 3.0,
        }
    }
}

impl KnobGeometry {
    pub fn validate(self, scale: f32) -> Result<(), &'static str> {
        if scale.is_finite()
            && scale > 0.0
            && self.radius.is_finite()
            && self.radius > 0.0
            && self.arc_width.is_finite()
            && self.arc_width > 0.0
            && self.needle_width.is_finite()
            && self.needle_width > 0.0
        {
            Ok(())
        } else {
            Err("knob scale and geometry must be finite and positive")
        }
    }
}

/// `step_scale` defines the snap grid for user edits; host automation may
/// remain off-grid.
pub fn knob<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    step_scale: &StepScale,
    arcs: &[KnobArc],
    style: &KnobStyle,
) -> egui::Response {
    knob_scaled(ui, state, id, step_scale, arcs, style, 1.0)
}

/// Same as [`knob`], drawn at `scale` times the default size.
pub fn knob_scaled<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    step_scale: &StepScale,
    arcs: &[KnobArc],
    style: &KnobStyle,
    scale: f32,
) -> egui::Response {
    knob_with_geometry(
        ui,
        state,
        id,
        step_scale,
        arcs,
        style,
        scale,
        KnobGeometry::default(),
    )
}

/// Draw the same knob with adjustable geometry.
pub fn knob_with_geometry<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    step_scale: &StepScale,
    arcs: &[KnobArc],
    style: &KnobStyle,
    scale: f32,
    geometry: KnobGeometry,
) -> egui::Response {
    let id: u32 = id.into();
    geometry
        .validate(scale)
        .unwrap_or_else(|message| panic!("{message}"));
    assert!(!arcs.is_empty(), "knob needs at least one display arc");
    for &arc in arcs {
        arc.validate_for_radius(geometry.radius)
            .unwrap_or_else(|message| panic!("{message}"));
    }
    assert!(
        style
            .secondary_position
            .is_none_or(|position| position.is_finite()),
        "secondary knob position must be finite"
    );

    let info = cached_param_info(ui.ctx(), state.params().as_ref(), id)
        .expect("knob parameter must exist");
    let layout = KnobLayout::new(geometry, arcs, scale);
    let (rect, response) = ui.allocate_exact_size(layout.size, egui::Sense::click_and_drag());
    let default_normalized = info.range.normalize(info.default_plain);
    let normalized = handle_interaction(ui, state, id, &response, step_scale, default_normalized);

    if ui.is_rect_visible(rect) {
        let plain = info.range.denormalize(normalized);
        let text = style.text_decimals.map_or_else(
            || state.format_param(id),
            |decimals| {
                format_plain_with_decimals(decimals, state.bridge().get_param_plain(id), info.unit)
            },
        );
        let scene = build_scene(SceneInput {
            rect,
            layout: &layout,
            geometry,
            arcs,
            style,
            step_scale,
            normalized,
            plain,
            text,
        })
        .unwrap_or_else(|message| panic!("{message}"));
        paint_scene(&ui.painter_at(rect), &scene);
    }

    response
}

#[cfg(test)]
mod tests {
    use super::{FRACTIONAL_ARC_POSITION, KnobArc, KnobGeometry, NORMAL_ARC_POSITION};

    #[test]
    fn arc_position_mappers_support_normal_and_fractional_turns() {
        assert_eq!(NORMAL_ARC_POSITION(0.25, -63.75), 0.25);
        assert_eq!(FRACTIONAL_ARC_POSITION(0.25, 0.25), 0.75);
        assert_eq!(FRACTIONAL_ARC_POSITION(0.25, -0.25), 0.25);
        assert_eq!(FRACTIONAL_ARC_POSITION(0.25, 0.0), 0.5);
    }

    #[test]
    fn geometry_validation_rejects_non_finite_or_non_positive_values() {
        assert!(KnobGeometry::default().validate(1.0).is_ok());
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(KnobGeometry::default().validate(scale).is_err());
        }
        for geometry in [
            KnobGeometry {
                radius: 0.0,
                ..KnobGeometry::default()
            },
            KnobGeometry {
                radius: f32::NAN,
                ..KnobGeometry::default()
            },
            KnobGeometry {
                arc_width: 0.0,
                ..KnobGeometry::default()
            },
            KnobGeometry {
                needle_width: f32::INFINITY,
                ..KnobGeometry::default()
            },
        ] {
            assert!(geometry.validate(1.0).is_err());
        }
    }

    #[test]
    fn arc_validation_is_independent_of_viewport_and_checks_radii() {
        assert!(
            KnobArc::new(-135.0, 135.0, 0.5, NORMAL_ARC_POSITION)
                .validate_for_radius(14.0)
                .is_ok()
        );
        assert!(
            KnobArc::new(90.0, 90.0, 0.5, NORMAL_ARC_POSITION)
                .validate_for_radius(14.0)
                .is_err()
        );
        assert!(
            KnobArc::new(-f32::MAX, f32::MAX, 0.5, NORMAL_ARC_POSITION)
                .validate_for_radius(14.0)
                .is_err()
        );
        assert!(
            KnobArc::new(-90.0, 90.0, 1.5, NORMAL_ARC_POSITION)
                .validate_for_radius(14.0)
                .is_err()
        );
        assert!(
            KnobArc::new(-90.0, 90.0, 0.5, NORMAL_ARC_POSITION)
                .with_geometry(-14.0, 1.0)
                .validate_for_radius(14.0)
                .is_err()
        );
    }
}
