use std::sync::{Arc, Mutex};

use truce::core::editor::EditorBridge;
use truce::params::Params;
use truce::prelude::*;

use super::Ctx;
use crate::plugin::OrbitFmParams;

#[derive(Debug, PartialEq)]
pub(super) enum EditCall {
    Begin(u32),
    Set(u32, f64),
    End(u32),
}

pub(super) struct TestBridge<T: Params> {
    pub(super) params: Arc<T>,
    pub(super) calls: Mutex<Vec<EditCall>>,
    pub(super) formatted_values: Mutex<Vec<(u32, String)>>,
}

impl<T: Params> EditorBridge for TestBridge<T> {
    fn begin_edit(&self, id: u32) {
        self.calls.lock().unwrap().push(EditCall::Begin(id));
    }

    fn set_param(&self, id: u32, normalized: f64) {
        self.params.set_normalized(id, normalized);
        self.calls
            .lock()
            .unwrap()
            .push(EditCall::Set(id, normalized));
    }

    fn end_edit(&self, id: u32) {
        self.calls.lock().unwrap().push(EditCall::End(id));
    }

    fn request_resize(&self, _w: u32, _h: u32) -> bool {
        false
    }

    fn get_param(&self, id: u32) -> f64 {
        self.params.get_normalized(id).unwrap_or_default()
    }

    fn get_param_plain(&self, id: u32) -> f64 {
        self.params.get_plain(id).unwrap_or_default()
    }

    fn format_param(&self, id: u32) -> String {
        let value = self.get_param_plain(id);
        let formatted = self.params.format_value(id, value).unwrap_or_default();
        self.formatted_values
            .lock()
            .unwrap()
            .push((id, formatted.clone()));
        formatted
    }

    fn get_meter(&self, _id: u32) -> f32 {
        0.0
    }

    fn get_state(&self) -> Vec<u8> {
        Vec::new()
    }

    fn set_state(&self, _data: Vec<u8>) {}

    fn transport(&self) -> Option<truce::prelude::TransportInfo> {
        None
    }
}

pub(super) fn test_context() -> (Arc<OrbitFmParams>, Ctx, Arc<TestBridge<OrbitFmParams>>) {
    let params = Arc::new(OrbitFmParams::default());
    let bridge = Arc::new(TestBridge {
        params: Arc::clone(&params),
        calls: Mutex::default(),
        formatted_values: Mutex::default(),
    });
    let state = PluginContext::new(bridge.clone(), Arc::clone(&params));
    (params, state, bridge)
}

pub(super) fn layout_test_context() -> Ctx {
    test_context().1
}
