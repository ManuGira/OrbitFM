use std::sync::Arc;

use truce::prelude::{Editor, IntoEditor};
use truce_egui::EguiEditor;
use truce_egui::widgets::param_knob;

use crate::plugin::{OrbitFmParams, OrbitFmParamsParamId as P};

pub fn editor(params: Arc<OrbitFmParams>) -> Box<dyn Editor> {
    EguiEditor::new(params, (360, 220), |ui: &mut egui::Ui, state| {
        ui.vertical_centered(|ui| {
            ui.heading("OrbitFM");
            ui.add_space(16.0);
            param_knob(ui, state, P::MasterVolume, "Master Volume");
        });
    })
    .with_visuals(truce_egui::theme::dark())
    .into_editor()
}
