//! Application-side state, IPC commands, tray and autostart.

pub mod autostart;
pub mod commands;
pub mod lang;
pub mod settings;
pub mod state;
pub mod store;
pub mod tray;

pub use lang::Lang;
pub use settings::{Quality, Settings, UiLanguage, IDLE_THRESHOLDS, KEYS, PLOW_INTERVALS};
pub use state::{OverlayAction, OverlayCommand, OverlayEvent, RuntimeSnapshot, Shared, Stats};
pub use store::{PersistedState, Store};
