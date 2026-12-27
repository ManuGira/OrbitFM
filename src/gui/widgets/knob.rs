mod interaction;
mod param_info;
mod scale;
mod scene;
mod widget;

pub use param_info::cached_param_info;
pub use scale::StepScale;
pub use widget::Knob;

/// How the knob's value text is formatted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueFormat {
    /// Use the host bridge's `format_param` output (plugin formatting and units).
    Host,
    /// Format the plain number with fixed decimals and its unit suffix.
    Decimals(usize),
}

/// Colors and value text formatting for a knob. Dynamic preview positions are
/// passed separately on [`Knob::preview_position`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnobStyle {
    pub active_arc_color: egui::Color32,
    pub preview_arc_color: egui::Color32,
    pub preview_needle_color: egui::Color32,
    pub track_color: egui::Color32,
    pub text_color: egui::Color32,
    pub value_format: ValueFormat,
}

impl KnobStyle {
    pub fn from_visuals(visuals: &egui::Visuals) -> Self {
        Self {
            active_arc_color: visuals.selection.bg_fill,
            preview_arc_color: egui::Color32::WHITE,
            preview_needle_color: egui::Color32::WHITE,
            track_color: visuals.widgets.noninteractive.fg_stroke.color,
            text_color: visuals.text_color(),
            value_format: ValueFormat::Host,
        }
    }
}

impl Default for KnobStyle {
    fn default() -> Self {
        Self::from_visuals(&egui::Visuals::dark())
    }
}

/// Maps a knob's uniform step-index position and current plain parameter value
/// onto a position in `0..=1` along one display arc's angle sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArcMapping {
    /// Map the uniform step-index position directly onto the sweep.
    Normalized,
    /// Map the fractional phase of the plain value onto the sweep: integers sit
    /// at `0.5` (the midpoint) and each unit interval `[n - 0.5, n + 0.5)` spans `[0, 1)`.
    FractionalPlain,
}

impl ArcMapping {
    pub fn map(self, normal_position: f32, plain: f64) -> f32 {
        match self {
            Self::Normalized => normal_position,
            Self::FractionalPlain => (plain + 0.5).rem_euclid(1.0) as f32,
        }
    }
}

/// A concentric display arc.
///
/// `angle_min` and `angle_max` are clockwise degrees with `0` pointing up, with
/// `angle_max > angle_min`. `origin` is the fraction (`0..=1`) of that angle sweep
/// where the active arc begins. `radius_offset` and `width_scale` are in unscaled
/// geometry units before knob scaling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnobArc {
    pub angle_min: f32,
    pub angle_max: f32,
    pub origin: f32,
    pub mapping: ArcMapping,
    pub radius_offset: f32,
    pub width_scale: f32,
}

impl KnobArc {
    pub const fn new(angle_min: f32, angle_max: f32, origin: f32, mapping: ArcMapping) -> Self {
        Self {
            angle_min,
            angle_max,
            origin,
            mapping,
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

/// Radius before scaling and base stroke widths in points.
#[derive(Debug, Clone, Copy, PartialEq)]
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

#[cfg(test)]
mod tests {
    use super::{ArcMapping, KnobArc, KnobGeometry};

    #[test]
    fn arc_mappings_cover_normal_and_fractional_turns() {
        assert_eq!(ArcMapping::Normalized.map(0.25, -63.75), 0.25);
        assert_eq!(ArcMapping::FractionalPlain.map(0.25, 0.25), 0.75);
        assert_eq!(ArcMapping::FractionalPlain.map(0.25, -0.25), 0.25);
        assert_eq!(ArcMapping::FractionalPlain.map(0.25, 0.0), 0.5);
        assert_eq!(ArcMapping::FractionalPlain.map(0.25, 0.75), 0.25);
        assert_eq!(ArcMapping::FractionalPlain.map(0.25, -0.75), 0.75);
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
            KnobArc::new(-135.0, 135.0, 0.5, ArcMapping::Normalized)
                .validate_for_radius(14.0)
                .is_ok()
        );
        assert!(
            KnobArc::new(90.0, 90.0, 0.5, ArcMapping::Normalized)
                .validate_for_radius(14.0)
                .is_err()
        );
        assert!(
            KnobArc::new(-f32::MAX, f32::MAX, 0.5, ArcMapping::Normalized)
                .validate_for_radius(14.0)
                .is_err()
        );
        assert!(
            KnobArc::new(-90.0, 90.0, 1.5, ArcMapping::Normalized)
                .validate_for_radius(14.0)
                .is_err()
        );
        assert!(
            KnobArc::new(-90.0, 90.0, 0.5, ArcMapping::Normalized)
                .with_geometry(-14.0, 1.0)
                .validate_for_radius(14.0)
                .is_err()
        );
    }
}
