#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! A controller the interface tests drive: it records what the interface
//! sends and serves a snapshot and telemetry the test sets.

use std::sync::{Arc, Mutex};

use arc_swap::ArcSwap;
use egui_kittest::Harness;
use fk_app::i18n::I18n;
use fk_app::session::ServiceRequest;
use fk_app::ui::app::AppUi;
use fk_app::ui::controller::Controller;
use fk_engine::Telemetry;
use fk_engine::conductor::Command;
use fk_engine::snapshot::AppSnapshot;
use fk_library::{LibraryRequest, LibraryView};

#[derive(Default)]
pub struct FakeController {
    pub snapshot: ArcSwap<AppSnapshot>,
    pub telemetry: Telemetry,
    pub commands: Mutex<Vec<Command>>,
    pub requests: Mutex<Vec<ServiceRequest>>,
    pub library_view: ArcSwap<LibraryView>,
    pub library_requests: Mutex<Vec<LibraryRequest>>,
    pub favourites: ArcSwap<Vec<String>>,
    pub played: Mutex<Vec<fk_midi::MidiMessage>>,
    pub local_released: Mutex<u32>,
}

impl FakeController {
    pub fn set(&self, edit: impl FnOnce(&mut AppSnapshot)) {
        let mut snap = (*self.snapshot.load_full()).clone();
        edit(&mut snap);
        self.snapshot.store(Arc::new(snap));
    }

    pub fn commands(&self) -> Vec<Command> {
        self.commands.lock().unwrap().clone()
    }

    pub fn requests(&self) -> Vec<ServiceRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl Controller for FakeController {
    fn snapshot(&self) -> Arc<AppSnapshot> {
        self.snapshot.load_full()
    }
    fn telemetry(&self) -> &Telemetry {
        &self.telemetry
    }
    fn send(&self, cmd: Command) -> bool {
        self.commands.lock().unwrap().push(cmd);
        true
    }
    fn request(&self, r: ServiceRequest) -> bool {
        self.requests.lock().unwrap().push(r);
        true
    }
    fn library_view(&self) -> Arc<LibraryView> {
        self.library_view.load_full()
    }
    fn library(&self, r: LibraryRequest) -> bool {
        self.library_requests.lock().unwrap().push(r);
        true
    }
    fn favourites(&self) -> Arc<Vec<String>> {
        self.favourites.load_full()
    }
    fn play(&self, msg: fk_midi::MidiMessage) {
        self.played.lock().unwrap().push(msg);
    }
    fn release_local(&self) {
        *self.local_released.lock().unwrap() += 1;
    }
}

/// The interface on a fake controller, in English, 1280 × 800.
pub fn harness() -> (Harness<'static, AppUi>, Arc<FakeController>) {
    harness_in("en-US")
}

pub fn harness_in(lang: &str) -> (Harness<'static, AppUi>, Arc<FakeController>) {
    harness_sized(lang, egui::vec2(1280.0, 800.0))
}

/// A harness with a window of `size` (the style editor needs a tall one).
pub fn harness_sized(
    lang: &str,
    size: egui::Vec2,
) -> (Harness<'static, AppUi>, Arc<FakeController>) {
    let fake = Arc::new(FakeController::default());
    let app = AppUi::new(fake.clone(), I18n::new(Some(lang)));
    let mut h = Harness::builder()
        .with_size(size)
        .with_step_dt(0.02)
        .build_ui_state(|ui, app: &mut AppUi| app.ui(ui), app);
    h.run_steps(2);
    (h, fake)
}

/// Runs frames as a real window of `window` points (at zoom 1) does: the
/// interface sees fewer points the more it is zoomed. Returns the size it
/// sees in the end.
pub fn settle(h: &mut Harness<'static, AppUi>, window: egui::Vec2) -> egui::Vec2 {
    for _ in 0..6 {
        let zoom = h.ctx.zoom_factor();
        h.set_size(window / zoom);
        h.run_steps(1);
    }
    window / h.ctx.zoom_factor()
}
