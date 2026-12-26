use truce::params::Params;
use truce::prelude::PluginContext;

use super::interaction::handle_interaction;
use super::scene::{KnobLayout, SceneInput, build_scene, format_plain_with_decimals, paint_scene};
use super::{KnobArc, KnobGeometry, KnobStyle, StepScale, ValueFormat, cached_param_info};

/// A rotary parameter knob implementing `egui::Widget` for `ui.add(...)`.
///
/// Drag vertically to adjust (hold Shift for 0.1x fine adjustment). Edits snap
/// to the `step_scale` grid, while host automation may remain off-grid and is
/// never overwritten by rendering. Double-click resets to the parameter default;
/// unmodified Up/Down arrows step the focused knob by one grid value and Left/Right
/// arrows jump ten grid values (equivalent to ten Up/Down presses). Focus moves
/// via clicking another control or Tab, not via arrow keys.
pub struct Knob<'a, P: Params + ?Sized> {
    state: &'a PluginContext<P>,
    id: u32,
    step_scale: &'a StepScale,
    arcs: &'a [KnobArc],
    style: KnobStyle,
    scale: f32,
    geometry: KnobGeometry,
    preview_position: Option<f64>,
}

impl<'a, P: Params + ?Sized> Knob<'a, P> {
    pub fn new(
        state: &'a PluginContext<P>,
        id: impl Into<u32>,
        step_scale: &'a StepScale,
        arcs: &'a [KnobArc],
    ) -> Self {
        Self {
            state,
            id: id.into(),
            step_scale,
            arcs,
            style: KnobStyle::default(),
            scale: 1.0,
            geometry: KnobGeometry::default(),
            preview_position: None,
        }
    }

    pub fn style(mut self, style: KnobStyle) -> Self {
        self.style = style;
        self
    }

    /// Draws the knob at `scale` times its default size, including stroke widths.
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    // Called by the standalone appearance playground and geometry tests.
    #[allow(dead_code)]
    pub fn geometry(mut self, geometry: KnobGeometry) -> Self {
        self.geometry = geometry;
        self
    }

    /// Optional preview position as an absolute normalized host value in `0..=1`,
    /// drawn as an arc and needle on the primary arc's angle span (for example the
    /// live modulated value of a base parameter).
    pub fn preview_position(mut self, position: Option<f64>) -> Self {
        self.preview_position = position;
        self
    }

    fn draw(self, ui: &mut egui::Ui) -> egui::Response {
        let Self {
            state,
            id,
            step_scale,
            arcs,
            style,
            scale,
            geometry,
            preview_position,
        } = self;

        geometry
            .validate(scale)
            .unwrap_or_else(|message| panic!("{message}"));
        assert!(!arcs.is_empty(), "knob needs at least one display arc");
        for &arc in arcs {
            arc.validate_for_radius(geometry.radius)
                .unwrap_or_else(|message| panic!("{message}"));
        }
        assert!(
            preview_position.is_none_or(f64::is_finite),
            "knob preview position must be finite"
        );

        let info = cached_param_info(ui.ctx(), state.params().as_ref(), id)
            .expect("knob parameter must exist");
        let layout = KnobLayout::new(geometry, arcs, scale);
        let (rect, response) = ui.allocate_exact_size(layout.size, egui::Sense::click_and_drag());
        let default_normalized = info.range.normalize(info.default_plain);
        let normalized =
            handle_interaction(ui, state, id, &response, step_scale, default_normalized);

        if ui.is_rect_visible(rect) {
            let plain = info.range.denormalize(normalized);
            let text = match style.value_format {
                ValueFormat::Host => state.format_param(id),
                ValueFormat::Decimals(decimals) => format_plain_with_decimals(
                    decimals,
                    state.bridge().get_param_plain(id),
                    info.unit,
                ),
            };
            let scene = build_scene(SceneInput {
                rect,
                layout: &layout,
                geometry,
                arcs,
                style: &style,
                preview_position,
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
}

impl<P: Params + ?Sized> egui::Widget for Knob<'_, P> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        self.draw(ui)
    }
}
