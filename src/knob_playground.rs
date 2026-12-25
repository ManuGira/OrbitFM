use std::sync::{Arc, LazyLock};

use truce::params::ParamRange;
use truce::prelude::*;
use truce_egui::EguiEditor;

use crate::gui::widgets::{
    KnobArc, KnobGeometry, KnobStyle, NORMAL_ARC_POSITION, StepScale, knob_with_geometry,
};

#[derive(Params)]
pub struct PlaygroundParams {
    #[param(name = "Value", range = "linear(0, 1)", default = 0.5)]
    value: FloatParam,
}

pub struct Playground;

impl PluginLogic for Playground {
    type Params = PlaygroundParams;
    type DspState = ();

    fn process(
        _state: &mut (),
        _params: &PlaygroundParams,
        buffer: &mut AudioBuffer,
        _events: &EventList,
        _context: &mut ProcessContext,
    ) -> ProcessStatus {
        for channel in 0..buffer.num_output_channels() {
            buffer.output(channel).fill(0.0);
        }
        ProcessStatus::Normal
    }

    fn bus_layouts() -> Vec<BusLayout> {
        BusLayout::stereo_and_mono_output()
    }

    fn editor(params: Arc<Self::Params>) -> Box<dyn Editor> {
        let mut appearance = None;
        EguiEditor::new(params, (650, 540), move |ui: &mut egui::Ui, state| {
            let appearance = appearance.get_or_insert_with(|| Appearance::new(ui.visuals()));
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Knob playground");
                ui.label("Drag the knob to change its value. Changes below are preview-only.");
                ui.separator();
                ui.columns(2, |columns| {
                    columns[0].heading("Preview");
                    knob_with_geometry(
                        &mut columns[0],
                        state,
                        PlaygroundParamsParamId::Value,
                        &STEP_SCALE,
                        &appearance.arcs,
                        &appearance.style,
                        appearance.scale,
                        appearance.geometry,
                    );
                    columns[0].label("Drag, use arrow keys, or double-click to reset the value.");

                    let ui = &mut columns[1];
                    ui.heading("Appearance");
                    ui.add(egui::Slider::new(&mut appearance.scale, 0.5..=3.0).text("Scale"));
                    radius_control(ui, &mut appearance.geometry.radius);
                    ui.add(
                        egui::Slider::new(&mut appearance.geometry.arc_width, 0.5..=8.0)
                            .text("Arc width"),
                    );
                    ui.add(
                        egui::Slider::new(&mut appearance.geometry.needle_width, 0.5..=8.0)
                            .text("Needle width"),
                    );
                    ui.add(
                        egui::Slider::new(
                            &mut appearance.arcs[0].angle_min,
                            -720.0..=appearance.arcs[0].angle_max - 1.0,
                        )
                        .text("Start angle"),
                    );
                    ui.add(
                        egui::Slider::new(
                            &mut appearance.arcs[0].angle_max,
                            appearance.arcs[0].angle_min + 1.0..=720.0,
                        )
                        .text("End angle"),
                    );
                    ui.add(
                        egui::Slider::new(&mut appearance.arcs[0].origin, 0.0..=1.0)
                            .text("Arc origin"),
                    );
                    color_control(ui, "Active arc", &mut appearance.style.active_arc_color);
                    color_control(
                        ui,
                        "Secondary arc",
                        &mut appearance.style.secondary_arc_color,
                    );
                    color_control(
                        ui,
                        "Secondary needle",
                        &mut appearance.style.secondary_needle_color,
                    );
                    color_control(ui, "Track", &mut appearance.style.track_color);
                    color_control(ui, "Text", &mut appearance.style.text_color);
                    if ui.button("Reset appearance").clicked() {
                        *appearance = Appearance::new(ui.visuals());
                    }
                });
            });
        })
        .resizable(true)
        .min_size((450, 320))
        .with_visuals(truce_egui::theme::dark())
        .into_editor()
    }
}

const VALUES: [f64; 101] = {
    let mut values = [0.0; 101];
    let mut index = 0;
    while index < values.len() {
        values[index] = index as f64 / 100.0;
        index += 1;
    }
    values
};

static STEP_SCALE: LazyLock<StepScale> = LazyLock::new(|| {
    StepScale::new(&VALUES, ParamRange::Linear { min: 0.0, max: 1.0 })
        .expect("playground values span the unit range")
});

struct Appearance {
    style: KnobStyle,
    arcs: [KnobArc; 1],
    geometry: KnobGeometry,
    scale: f32,
}

impl Appearance {
    fn new(visuals: &egui::Visuals) -> Self {
        Self {
            style: KnobStyle {
                active_arc_color: visuals.selection.bg_fill,
                secondary_arc_color: egui::Color32::WHITE,
                secondary_needle_color: egui::Color32::WHITE,
                track_color: visuals.widgets.noninteractive.fg_stroke.color,
                text_color: visuals.text_color(),
                text_decimals: None,
                secondary_position: Some(0.75),
            },
            arcs: [KnobArc::new(-135.0, 135.0, 0.0, NORMAL_ARC_POSITION)],
            geometry: KnobGeometry::default(),
            scale: 1.0,
        }
    }
}

fn radius_control(ui: &mut egui::Ui, radius: &mut f32) -> egui::Response {
    ui.add(egui::Slider::new(radius, 6.0..=45.0).text("Radius"))
}

fn color_control(ui: &mut egui::Ui, label: &str, color: &mut egui::Color32) {
    ui.horizontal(|ui| {
        ui.color_edit_button_srgba(color);
        ui.label(label);
    });
}

truce::__reexport::export_static! {
    params: PlaygroundParams,
    info: plugin_info!(),
    logic: Playground,
}

pub type PlaygroundPlugin = __HotShellWrapper;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radius_control_updates_the_preview_geometry() {
        let context = egui::Context::default();
        let mut radius = KnobGeometry::default().radius;
        let frame = |radius: &mut f32, events| {
            let mut slider_rect = egui::Rect::NOTHING;
            let mut slider_width = 0.0;
            let _ = context.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    slider_width = ui.spacing().slider_width;
                    slider_rect = radius_control(ui, radius).rect;
                },
            );
            (slider_rect, slider_width)
        };
        let (slider_rect, slider_width) = frame(&mut radius, vec![]);
        let position = egui::pos2(
            slider_rect.left() + slider_width * 0.9,
            slider_rect.center().y,
        );
        frame(
            &mut radius,
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
            ],
        );
        frame(
            &mut radius,
            vec![egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
        assert!(
            radius > 30.0,
            "clicking the slider should change the radius"
        );
    }
}
