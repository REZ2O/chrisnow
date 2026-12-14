//! JSON persistence for settings and runtime state.
//!
//! Writes are debounced (250 ms) and atomic (`<name>.json.tmp` → rename).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::settings::Settings;

const DEBOUNCE: Duration = Duration::from_millis(250);

/// Runtime bits that survive a restart (原版 `state.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PersistedState {
    /// Unix seconds; `None` = not snoozed.
    pub snoozed_until: Option<i64>,
    /// Unix seconds of the next scheduled visit.
    pub next_plow_at: Option<i64>,
    pub first_run: bool,
}

impl Default for PersistedState {
    fn default() -> Self {
        // A missing (or unreadable) state file means this is a fresh install,
        // which is exactly when the panel should introduce itself.
        Self {
            snoozed_until: None,
            next_plow_at: None,
            first_run: true,
        }
    }
}

pub struct Store {
    dir: PathBuf,
    settings_dirty: Option<Instant>,
    state_dirty: Option<Instant>,
    pending_settings: Option<Settings>,
    pending_state: Option<PersistedState>,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        Self {
            dir,
            settings_dirty: None,
            state_dirty: None,
            pending_settings: None,
            pending_state: None,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn load_settings(&self) -> Settings {
        let path = self.path("settings.json");
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(s) => s,
                Err(err) => {
                    log::error!("settings.json is invalid ({err}); backing up and using defaults");
                    let _ = fs::rename(&path, self.path("settings.json.bad"));
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        }
    }

    pub fn load_state(&self) -> PersistedState {
        let path = self.path("state.json");
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<PersistedState>(&text).unwrap_or_default(),
            Err(_) => PersistedState::default(),
        }
    }

    /// Queue a settings write; flushed by [`Store::maybe_flush`].
    pub fn mark_settings(&mut self, settings: &Settings) {
        self.pending_settings = Some(settings.clone());
        self.settings_dirty = Some(Instant::now());
    }

    pub fn mark_state(&mut self, state: &PersistedState) {
        self.pending_state = Some(state.clone());
        self.state_dirty = Some(Instant::now());
    }

    /// Flush anything that has been dirty for longer than the debounce window.
    pub fn maybe_flush(&mut self, force: bool) {
        let now = Instant::now();
        if let Some(at) = self.settings_dirty {
            if force || now.duration_since(at) >= DEBOUNCE {
                if let Some(settings) = self.pending_settings.take() {
                    write_json(&self.path("settings.json"), &settings);
                }
                self.settings_dirty = None;
            }
        }
        if let Some(at) = self.state_dirty {
            if force || now.duration_since(at) >= DEBOUNCE {
                if let Some(state) = self.pending_state.take() {
                    write_json(&self.path("state.json"), &state);
                }
                self.state_dirty = None;
            }
        }
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) {
    let tmp = path.with_extension("json.tmp");
    let text = match serde_json::to_string_pretty(value) {
        Ok(t) => t,
        Err(err) => {
            log::error!("failed to serialize {}: {err}", path.display());
            return;
        }
    };
    if let Err(err) = fs::write(&tmp, text) {
        log::error!("failed to write {}: {err}", tmp.display());
        return;
    }
    if let Err(err) = fs::rename(&tmp, path) {
        log::error!("failed to replace {}: {err}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_settings() {
        let dir = std::env::temp_dir().join(format!("chrisnow-test-{}", std::process::id()));
        let mut store = Store::new(dir.clone());
        let mut s = Settings::default();
        s.snowfall = 0.77;
        store.mark_settings(&s);
        store.maybe_flush(true);
        let loaded = store.load_settings();
        assert!((loaded.snowfall - 0.77).abs() < 1e-6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_settings_fall_back() {
        let dir = std::env::temp_dir().join(format!("chrisnow-bad-{}", std::process::id()));
        let mut store = Store::new(dir.clone());
        fs::write(dir.join("settings.json"), "{not json").unwrap();
        let loaded = store.load_settings();
        assert!((loaded.snowfall - 0.42).abs() < 1e-6);
        assert!(dir.join("settings.json.bad").exists());
        let _ = fs::remove_dir_all(&dir);
        let _ = &mut store;
    }

    #[test]
    fn missing_state_opens_the_panel_once() {
        let dir = std::env::temp_dir().join(format!("chrisnow-fresh-{}", std::process::id()));
        let store = Store::new(dir.clone());
        let state = store.load_state();
        assert!(state.first_run, "a fresh install must greet with the panel");
        let _ = fs::remove_dir_all(&dir);
    }
}
