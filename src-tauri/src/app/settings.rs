//! User settings: the 15 keys, their defaults, validation and the whitelist.

use serde::{Deserialize, Serialize};

/// Rendering quality preset (原版三档).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quality {
    #[serde(rename = "high")]
    High,
    #[serde(rename = "balanced")]
    Balanced,
    #[serde(rename = "battery")]
    Battery,
}

impl Quality {
    /// Visual intensity multiplier applied to `snowfall`.
    pub fn mul(self) -> f32 {
        match self {
            Quality::High => 1.0,
            Quality::Balanced => 0.8,
            Quality::Battery => 0.5,
        }
    }

    /// Upper bound for the device pixel ratio (None = native).
    pub fn dpr_cap(self) -> Option<f32> {
        match self {
            Quality::High => None,
            Quality::Balanced => Some(2.0),
            Quality::Battery => Some(1.25),
        }
    }

    /// Frame rate cap in Hz (None = follow the display).
    pub fn frame_cap(self) -> Option<u32> {
        match self {
            Quality::High => None,
            Quality::Balanced => Some(60),
            Quality::Battery => Some(30),
        }
    }

    /// Whether the far (behind-windows) snow layer is drawn.
    pub fn far_layer(self) -> bool {
        !matches!(self, Quality::Battery)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiLanguage {
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "en-US")]
    EnUs,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "zh-TW")]
    ZhTw,
}

/// The complete settings payload. `serde(default)` keeps old files loadable.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub enabled: bool,
    pub snowfall: f32,
    pub accumulation: f32,
    pub wind: f32,
    pub plow_interval_min: u32,
    pub idle_boost: bool,
    pub idle_only: bool,
    pub idle_threshold_min: u32,
    pub background_snow: bool,
    pub frost: bool,
    pub cursor_interaction: bool,
    pub shake_to_shed: bool,
    pub quality: Quality,
    pub launch_at_login: bool,
    pub ui_language: UiLanguage,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            snowfall: 0.42,
            accumulation: 0.5,
            wind: 0.3,
            plow_interval_min: 60,
            idle_boost: true,
            idle_only: false,
            idle_threshold_min: 2,
            background_snow: true,
            frost: true,
            cursor_interaction: true,
            shake_to_shed: true,
            quality: Quality::Balanced,
            launch_at_login: false,
            ui_language: UiLanguage::Auto,
        }
    }
}

/// Keys the panel is allowed to touch (对齐原版 `if (!(key in DEFAULTS)) return`).
pub const KEYS: &[&str] = &[
    "enabled",
    "snowfall",
    "accumulation",
    "wind",
    "plowIntervalMin",
    "idleBoost",
    "idleOnly",
    "idleThresholdMin",
    "backgroundSnow",
    "frost",
    "cursorInteraction",
    "shakeToShed",
    "quality",
    "launchAtLogin",
    "uiLanguage",
];

pub const PLOW_INTERVALS: [u32; 7] = [15, 30, 45, 60, 90, 120, 180];
pub const IDLE_THRESHOLDS: [u32; 4] = [1, 2, 5, 10];

impl Settings {
    fn clamp01(v: f64) -> f32 {
        v.clamp(0.0, 1.0) as f32
    }

    /// Validate and apply a single key. Returns the canonical JSON value.
    pub fn set(&mut self, key: &str, value: serde_json::Value) -> Result<(), String> {
        if !KEYS.contains(&key) {
            return Err(format!("unknown setting: {key}"));
        }
        match key {
            "enabled" => self.enabled = as_bool(&value)?,
            "snowfall" => self.snowfall = Self::clamp01(as_num(&value)?),
            "accumulation" => self.accumulation = Self::clamp01(as_num(&value)?),
            "wind" => self.wind = Self::clamp01(as_num(&value)?),
            "plowIntervalMin" => {
                let v = as_num(&value)? as u32;
                if !PLOW_INTERVALS.contains(&v) {
                    return Err(format!("plowIntervalMin must be one of {PLOW_INTERVALS:?}"));
                }
                self.plow_interval_min = v;
            }
            "idleBoost" => self.idle_boost = as_bool(&value)?,
            "idleOnly" => self.idle_only = as_bool(&value)?,
            "idleThresholdMin" => {
                let v = as_num(&value)? as u32;
                if !IDLE_THRESHOLDS.contains(&v) {
                    return Err(format!("idleThresholdMin must be one of {IDLE_THRESHOLDS:?}"));
                }
                self.idle_threshold_min = v;
            }
            "backgroundSnow" => self.background_snow = as_bool(&value)?,
            "frost" => self.frost = as_bool(&value)?,
            "cursorInteraction" => self.cursor_interaction = as_bool(&value)?,
            "shakeToShed" => self.shake_to_shed = as_bool(&value)?,
            "quality" => {
                let s = value.as_str().ok_or("quality must be a string")?;
                self.quality = match s {
                    "high" => Quality::High,
                    "balanced" => Quality::Balanced,
                    "battery" => Quality::Battery,
                    _ => return Err(format!("invalid quality: {s}")),
                };
            }
            "launchAtLogin" => self.launch_at_login = as_bool(&value)?,
            "uiLanguage" => {
                let s = value.as_str().ok_or("uiLanguage must be a string")?;
                self.ui_language = match s {
                    "auto" => UiLanguage::Auto,
                    "en-US" => UiLanguage::EnUs,
                    "zh-CN" => UiLanguage::ZhCn,
                    "zh-TW" => UiLanguage::ZhTw,
                    _ => return Err(format!("invalid uiLanguage: {s}")),
                };
            }
            _ => return Err(format!("unknown setting: {key}")),
        }
        Ok(())
    }

    /// Index of the current plow interval inside `PLOW_INTERVALS`.
    pub fn plow_interval_index(&self) -> usize {
        PLOW_INTERVALS
            .iter()
            .position(|v| *v == self.plow_interval_min)
            .unwrap_or(3)
    }

    pub fn set_plow_interval_index(&mut self, index: usize) {
        self.plow_interval_min = PLOW_INTERVALS[index.min(PLOW_INTERVALS.len() - 1)];
    }
}

fn as_bool(v: &serde_json::Value) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| format!("expected bool, got {v}"))
}

fn as_num(v: &serde_json::Value) -> Result<f64, String> {
    v.as_f64()
        .ok_or_else(|| format!("expected number, got {v}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let s = Settings::default();
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.snowfall, s.snowfall);
        assert_eq!(back.quality, s.quality);
        assert_eq!(back.ui_language, s.ui_language);
    }

    #[test]
    fn unknown_key_rejected() {
        let mut s = Settings::default();
        assert!(s.set("nope", serde_json::json!(1)).is_err());
    }

    #[test]
    fn out_of_range_clamped() {
        let mut s = Settings::default();
        s.set("snowfall", serde_json::json!(9.5)).unwrap();
        assert!((s.snowfall - 1.0).abs() < 1e-6);
        s.set("wind", serde_json::json!(-3)).unwrap();
        assert!((s.wind).abs() < 1e-6);
    }

    #[test]
    fn enum_values_validated() {
        let mut s = Settings::default();
        assert!(s.set("quality", serde_json::json!("ultra")).is_err());
        s.set("quality", serde_json::json!("battery")).unwrap();
        assert_eq!(s.quality, Quality::Battery);
    }

    #[test]
    fn partial_json_keeps_defaults() {
        let s: Settings = serde_json::from_str(r#"{"snowfall":0.9}"#).unwrap();
        assert!((s.snowfall - 0.9).abs() < 1e-6);
        assert!(s.enabled);
        assert_eq!(s.plow_interval_min, 60);
    }
}
