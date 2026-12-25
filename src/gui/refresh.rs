use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use truce::core::editor::RawWindowHandle;
use truce::prelude::*;
use truce_egui::EguiEditor;

use crate::plugin::OrbitFmParams;
use crate::visualization::{OPERATOR_COUNT, PitchSnapshot, PitchSnapshotFrame};

const POLL_INTERVAL: Duration = Duration::from_millis(5);
const REFRESH_INTERVAL: Duration = Duration::from_millis(33);

#[derive(Clone, Copy, PartialEq, Eq)]
struct DisplayedFrame {
    voice: Option<usize>,
    active: bool,
    pitches: [u32; OPERATOR_COUNT],
    octave_ups: [u32; OPERATOR_COUNT],
    base_pitches: [u32; OPERATOR_COUNT],
    base_octave_ups: [u32; OPERATOR_COUNT],
    first_coordinate_modulations: [u32; OPERATOR_COUNT],
    second_coordinate_modulations: [u32; OPERATOR_COUNT],
    modulator_modulations: [u32; OPERATOR_COUNT],
    note_generation: u64,
}

impl From<&PitchSnapshotFrame> for DisplayedFrame {
    fn from(frame: &PitchSnapshotFrame) -> Self {
        let voice = frame.displayed_voice;
        Self {
            voice,
            active: voice.is_some_and(|index| frame.active_voices[index]),
            pitches: voice.map_or([0; OPERATOR_COUNT], |index| {
                frame.result_pitches[index].map(f32::to_bits)
            }),
            octave_ups: voice.map_or([0; OPERATOR_COUNT], |_| frame.octave_ups.map(f32::to_bits)),
            base_pitches: voice.map_or([0; OPERATOR_COUNT], |_| {
                frame.base_pitches.map(f32::to_bits)
            }),
            base_octave_ups: voice.map_or([0; OPERATOR_COUNT], |_| {
                frame.base_octave_ups.map(f32::to_bits)
            }),
            first_coordinate_modulations: voice.map_or([0; OPERATOR_COUNT], |_| {
                frame.first_coordinate_modulations.map(f32::to_bits)
            }),
            second_coordinate_modulations: voice.map_or([0; OPERATOR_COUNT], |_| {
                frame.second_coordinate_modulations.map(f32::to_bits)
            }),
            modulator_modulations: voice.map_or([0; OPERATOR_COUNT], |_| {
                frame.modulator_modulations.map(f32::to_bits)
            }),
            note_generation: frame.note_generation,
        }
    }
}

struct RenderedFrame {
    context: egui::Context,
    frame: DisplayedFrame,
    time: Instant,
}

#[derive(Default)]
pub(super) struct RefreshState {
    rendered: Mutex<Option<RenderedFrame>>,
}

impl RefreshState {
    pub(super) fn rendered(&self, context: &egui::Context, frame: &PitchSnapshotFrame) {
        *self.rendered.lock().expect("refresh state poisoned") = Some(RenderedFrame {
            context: context.clone(),
            frame: frame.into(),
            time: Instant::now(),
        });
    }

    pub(super) fn hidden(&self) {
        *self.rendered.lock().expect("refresh state poisoned") = None;
    }
}

fn request_due(
    rendered: &RenderedFrame,
    latest: &PitchSnapshotFrame,
    last_request: Option<Instant>,
    now: Instant,
) -> bool {
    rendered.frame != latest.into()
        && now.saturating_duration_since(rendered.time) >= REFRESH_INTERVAL
        && last_request.is_none_or(|time| now.saturating_duration_since(time) >= REFRESH_INTERVAL)
}

struct Worker {
    stop: Arc<std::sync::atomic::AtomicBool>,
    thread: JoinHandle<()>,
}

impl Worker {
    fn start(state: Arc<RefreshState>, snapshot: Arc<PitchSnapshot>) -> Self {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_worker = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("orbitfm-pitch-refresh".into())
            .spawn(move || {
                let mut last_request = None;
                while !stop_worker.load(std::sync::atomic::Ordering::Relaxed) {
                    if let Some(latest) = snapshot.read_latest() {
                        let now = Instant::now();
                        let context = {
                            let rendered = state.rendered.lock().expect("refresh state poisoned");
                            rendered.as_ref().and_then(|rendered| {
                                request_due(rendered, &latest, last_request, now)
                                    .then(|| rendered.context.clone())
                            })
                        };
                        if let Some(context) = context {
                            context.request_repaint();
                            last_request = Some(now);
                        }
                    }
                    thread::park_timeout(POLL_INTERVAL);
                }
            })
            .expect("failed to start pitch refresh worker");
        Self { stop, thread }
    }

    fn stop(self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        self.thread.thread().unpark();
        self.thread.join().expect("pitch refresh worker panicked");
    }
}

pub(super) struct RefreshEditor {
    inner: EguiEditor<OrbitFmParams>,
    state: Arc<RefreshState>,
    snapshot: Arc<PitchSnapshot>,
    worker: Option<Worker>,
}

impl RefreshEditor {
    pub(super) fn new(
        inner: EguiEditor<OrbitFmParams>,
        state: Arc<RefreshState>,
        snapshot: Arc<PitchSnapshot>,
    ) -> Self {
        Self {
            inner,
            state,
            snapshot,
            worker: None,
        }
    }

    fn stop_worker(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.stop();
        }
        self.state.hidden();
    }
}

impl Drop for RefreshEditor {
    fn drop(&mut self) {
        self.stop_worker();
    }
}

impl Editor for RefreshEditor {
    fn size(&self) -> (u32, u32) {
        self.inner.size()
    }

    fn open(&mut self, parent: RawWindowHandle, context: PluginContext) {
        self.stop_worker();
        self.inner.open(parent, context);
        self.worker = Some(Worker::start(
            Arc::clone(&self.state),
            Arc::clone(&self.snapshot),
        ));
    }

    fn close(&mut self) {
        self.stop_worker();
        self.inner.close();
    }

    fn idle(&mut self) {
        self.inner.idle();
    }

    fn set_size(&mut self, width: u32, height: u32) -> bool {
        self.inner.set_size(width, height)
    }

    fn can_resize(&self) -> bool {
        self.inner.can_resize()
    }

    fn can_maximize(&self) -> bool {
        self.inner.can_maximize()
    }

    fn min_size(&self) -> (u32, u32) {
        Editor::min_size(&self.inner)
    }

    fn max_size(&self) -> (u32, u32) {
        Editor::max_size(&self.inner)
    }

    fn size_increment(&self) -> Option<(u32, u32)> {
        self.inner.size_increment()
    }

    fn aspect_ratio(&self) -> Option<(u32, u32)> {
        Editor::aspect_ratio(&self.inner)
    }

    fn prefers_pow2(&self) -> bool {
        Editor::prefers_pow2(&self.inner)
    }

    fn set_scale_factor(&mut self, factor: f64) {
        self.inner.set_scale_factor(factor);
    }

    fn set_uses_system_scale(&mut self, yes: bool) {
        self.inner.set_uses_system_scale(yes);
    }

    fn state_changed(&mut self) {
        self.inner.state_changed();
    }

    fn screenshot(
        &mut self,
        params: Arc<dyn truce::params::Params>,
    ) -> Option<(Vec<u8>, u32, u32)> {
        self.inner.screenshot(params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refreshes_only_changed_visible_data_after_the_interval() {
        let now = Instant::now();
        let mut frame = PitchSnapshotFrame::default();
        let rendered = RenderedFrame {
            context: egui::Context::default(),
            frame: (&frame).into(),
            time: now,
        };
        assert!(!request_due(
            &rendered,
            &frame,
            None,
            now + REFRESH_INTERVAL
        ));
        frame.result_pitches[1][0] = 60.0;
        assert!(!request_due(
            &rendered,
            &frame,
            None,
            now + REFRESH_INTERVAL
        ));
        frame.displayed_voice = Some(1);
        assert!(!request_due(
            &rendered,
            &frame,
            None,
            now + Duration::from_millis(32)
        ));
        assert!(request_due(&rendered, &frame, None, now + REFRESH_INTERVAL));
        assert!(!request_due(
            &rendered,
            &frame,
            Some(now + REFRESH_INTERVAL),
            now + Duration::from_millis(65)
        ));
        assert!(request_due(
            &rendered,
            &frame,
            Some(now + REFRESH_INTERVAL),
            now + Duration::from_millis(66)
        ));
    }

    #[test]
    fn retrigger_and_modulation_are_visible_changes() {
        let now = Instant::now();
        let mut frame = PitchSnapshotFrame {
            displayed_voice: Some(0),
            ..PitchSnapshotFrame::default()
        };
        frame.active_voices[0] = true;
        let rendered = RenderedFrame {
            context: egui::Context::default(),
            frame: (&frame).into(),
            time: now,
        };
        frame.note_generation += 1;
        assert!(request_due(&rendered, &frame, None, now + REFRESH_INTERVAL));
        frame.note_generation -= 1;
        frame.result_pitches[0][0] = 60.5;
        assert!(request_due(&rendered, &frame, None, now + REFRESH_INTERVAL));
        frame.result_pitches[0][0] = 0.0;
        frame.base_pitches[0] = 60.0;
        assert!(request_due(&rendered, &frame, None, now + REFRESH_INTERVAL));
        frame.result_pitches[0][0] = 0.0;
        frame.modulator_modulations[0] = 0.25;
        assert!(request_due(&rendered, &frame, None, now + REFRESH_INTERVAL));
    }

    #[test]
    fn worker_requests_repaint_for_a_new_snapshot() {
        let context = egui::Context::default();
        for _ in 0..4 {
            let _ = context.run_ui(egui::RawInput::default(), |_| {});
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        context.set_request_repaint_callback(move |_| {
            sender.send(()).expect("repaint receiver dropped");
        });
        let state = Arc::new(RefreshState::default());
        *state.rendered.lock().unwrap() = Some(RenderedFrame {
            context,
            frame: (&PitchSnapshotFrame::default()).into(),
            time: Instant::now() - REFRESH_INTERVAL,
        });
        let snapshot = Arc::new(PitchSnapshot::default());
        let worker = Worker::start(Arc::clone(&state), Arc::clone(&snapshot));
        snapshot.publish(&PitchSnapshotFrame {
            displayed_voice: Some(0),
            note_generation: 1,
            ..PitchSnapshotFrame::default()
        });
        receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("worker did not request a repaint");
        worker.stop();
    }
}
