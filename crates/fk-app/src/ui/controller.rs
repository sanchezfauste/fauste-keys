//! What the interface talks to: the running session, or a fake in tests.

use std::sync::Arc;

use crossbeam_channel::Sender;
use fk_engine::Telemetry;
use fk_engine::conductor::{Command, ConductorHandle};
use fk_engine::snapshot::AppSnapshot;
use fk_library::{LibraryHandle, LibraryRequest, LibraryView};
use fk_midi::MidiMessage;

use crate::session::{Request, ServiceRequest};

pub trait Controller: Send + Sync {
    /// The conductor's latest snapshot.
    fn snapshot(&self) -> Arc<AppSnapshot>;
    /// The render's live counters and state.
    fn telemetry(&self) -> &Telemetry;
    /// A command for the conductor; false when it was refused.
    fn send(&self, cmd: Command) -> bool;
    /// A request for the services thread (dialogs); false when refused.
    fn request(&self, r: ServiceRequest) -> bool;
    /// What the style library last published.
    fn library_view(&self) -> Arc<LibraryView>;
    /// A request for the library thread; false when refused.
    fn library(&self, r: LibraryRequest) -> bool;
    /// The favourite style paths.
    fn favourites(&self) -> Arc<Vec<String>>;
    /// A note or controller from the app's own keyboards (on-screen and
    /// computer keyboard), played as live input.
    fn play(&self, msg: MidiMessage);
    /// Lets go of every note the app's own keyboards hold.
    fn release_local(&self);
}

/// The session's side of the interface.
pub struct SessionController {
    pub(crate) handle: ConductorHandle,
    pub(crate) requests: Sender<Request>,
    pub(crate) library: LibraryHandle,
    pub(crate) favourites: Arc<arc_swap::ArcSwap<Vec<String>>>,
    pub(crate) hub: Arc<fk_control::InputHub>,
    /// Arrival times of local notes count from here.
    pub(crate) started: std::time::Instant,
}

impl Controller for SessionController {
    fn snapshot(&self) -> Arc<AppSnapshot> {
        self.handle.snapshot.load_full()
    }
    fn telemetry(&self) -> &Telemetry {
        &self.handle.telemetry
    }
    fn send(&self, cmd: Command) -> bool {
        self.handle.send(cmd)
    }
    fn request(&self, r: ServiceRequest) -> bool {
        self.requests.send(Request::Service(r)).is_ok()
    }
    fn library_view(&self) -> Arc<LibraryView> {
        self.library.view.load_full()
    }
    fn library(&self, r: LibraryRequest) -> bool {
        self.library.requests.send(r).is_ok()
    }
    fn favourites(&self) -> Arc<Vec<String>> {
        self.favourites.load_full()
    }
    fn play(&self, msg: MidiMessage) {
        let us = u64::try_from(self.started.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.hub.play(msg, us);
    }
    fn release_local(&self) {
        self.hub.release_local();
    }
}
