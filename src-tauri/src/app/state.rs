//! Cross-thread state shared between the Tauri (UI) thread and the overlay thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use crossbeam_channel::{Receiver, Sender, TryRecvError};
use serde::Serialize;
use winit::event_loop::EventLoopProxy;

use super::settings::Settings;
use super::store::PersistedState;

/// Commands sent from the UI thread to the overlay thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayAction {
    Bury,
    Clear,
    Plow,
    Snooze,
    Wake,
    /// Pause/resume the simulation (the overlay melts first, like the original).
    SetEnabled(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayCommand {
    Action(OverlayAction),
    /// Settings changed; re-read the shared snapshot.
    Settings,
    /// Re-create windows (monitor topology changed / DPI changed).
    Rebuild,
    Shutdown,
}

/// Winit user events used to wake the overlay thread out of its sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayEvent {
    Wake,
    Shutdown,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub fps: f32,
    pub flakes: u32,
    pub max_depth: f32,
    pub plows: u32,
    pub windows: u32,
    pub cpu_ms: f32,
    pub gpu_ms: f32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshot {
    pub snoozed_until: Option<i64>,
    pub next_plow_at: Option<i64>,
    pub first_run: bool,
    pub overlay: String,
    /// True when the panel got a system backdrop (acrylic/mica).
    pub material: bool,
}

#[derive(Default)]
pub struct Runtime {
    pub snoozed_until: Option<i64>,
    pub next_plow_at: Option<i64>,
    pub first_run: bool,
    pub overlay_status: String,
    pub material: bool,
}

impl Runtime {
    pub fn apply(&mut self, state: &PersistedState, now: i64) {
        self.snoozed_until = state.snoozed_until;
        self.next_plow_at = state.next_plow_at.or(Some(now + 60));
        self.first_run = state.first_run;
    }

    pub fn to_persisted(&self) -> PersistedState {
        PersistedState {
            snoozed_until: self.snoozed_until,
            next_plow_at: self.next_plow_at,
            first_run: self.first_run,
        }
    }
}

pub struct Shared {
    settings: RwLock<Settings>,
    stats: Mutex<Stats>,
    runtime: Mutex<Runtime>,
    tx: Sender<OverlayCommand>,
    rx: Mutex<Option<Receiver<OverlayCommand>>>,
    proxy: Mutex<Option<EventLoopProxy<OverlayEvent>>>,
    /// Set once the Tauri app exists, so background threads can push state to
    /// the panel (the overlay reports its status from its own thread).
    app: Mutex<Option<tauri::AppHandle>>,
    shutdown: AtomicBool,
}

impl Shared {
    pub fn new(settings: Settings) -> Arc<Self> {
        let (tx, rx) = crossbeam_channel::unbounded();
        Arc::new(Self {
            settings: RwLock::new(settings),
            stats: Mutex::new(Stats::default()),
            runtime: Mutex::new(Runtime {
                overlay_status: "starting".into(),
                ..Default::default()
            }),
            tx,
            rx: Mutex::new(Some(rx)),
            proxy: Mutex::new(None),
            app: Mutex::new(None),
            shutdown: AtomicBool::new(false),
        })
    }

    /// Take the receiving end (overlay thread only, exactly once).
    pub fn take_receiver(&self) -> Option<Receiver<OverlayCommand>> {
        self.rx.lock().unwrap().take()
    }

    pub fn set_proxy(&self, proxy: EventLoopProxy<OverlayEvent>) {
        *self.proxy.lock().unwrap() = Some(proxy);
    }

    pub fn set_app_handle(&self, app: tauri::AppHandle) {
        *self.app.lock().unwrap() = Some(app);
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    pub fn with_settings<R>(&self, f: impl FnOnce(&mut Settings) -> R) -> R {
        let mut guard = self.settings.write().unwrap();
        f(&mut guard)
    }

    pub fn send(&self, cmd: OverlayCommand) {
        let _ = self.tx.send(cmd);
        self.wake();
    }

    pub fn wake(&self) {
        if let Some(proxy) = self.proxy.lock().unwrap().as_ref() {
            let _ = proxy.send_event(OverlayEvent::Wake);
        }
    }

    pub fn request_rebuild(&self) {
        let _ = self.tx.send(OverlayCommand::Rebuild);
        if let Some(proxy) = self.proxy.lock().unwrap().as_ref() {
            let _ = proxy.send_event(OverlayEvent::Wake);
        }
    }

    pub fn try_recv(&self, rx: &Receiver<OverlayCommand>) -> Option<OverlayCommand> {
        match rx.try_recv() {
            Ok(cmd) => Some(cmd),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(OverlayCommand::Shutdown),
        }
    }

    pub fn stats(&self) -> Stats {
        *self.stats.lock().unwrap()
    }

    pub fn set_stats(&self, stats: Stats) {
        *self.stats.lock().unwrap() = stats;
    }

    pub fn runtime(&self) -> RuntimeSnapshot {
        let rt = self.runtime.lock().unwrap();
        RuntimeSnapshot {
            snoozed_until: rt.snoozed_until,
            next_plow_at: rt.next_plow_at,
            first_run: rt.first_run,
            overlay: rt.overlay_status.clone(),
            material: rt.material,
        }
    }

    pub fn with_runtime<R>(&self, f: impl FnOnce(&mut Runtime) -> R) -> R {
        let mut guard = self.runtime.lock().unwrap();
        f(&mut guard)
    }

    pub fn set_overlay_status(&self, status: impl Into<String>) {
        let status = status.into();
        if status.starts_with("failed") {
            log::error!("{status}");
        } else {
            log::info!("{status}");
        }
        self.with_runtime(|rt| rt.overlay_status = status);
        // The panel may already be open and watching: push the new status so it
        // stops showing "starting" the moment the overlay is live.
        let app = self.app.lock().ok().and_then(|slot| slot.clone());
        if let Some(app) = app {
            crate::app::commands::emit_state(&app, self);
        }
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed)
    }

    pub fn begin_shutdown(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }
}
