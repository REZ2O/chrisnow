//! Time axis: welcome flurry, blizzard, melt-out, intensity smoothing, wind and frost.

use crate::app::settings::Settings;

pub const INTRO_SECS: f32 = 7.0;
pub const BURY_SECS: f32 = 22.0;
pub const CLEAR_SECS: f32 = 1.8;
pub const PLOW_AFTER_BURY: f32 = 6.0;

#[derive(Debug)]
pub struct Clock {
    /// Monotonic simulation time (used by living-particle sway and shimmer).
    pub t: f32,
    pub intro: f32,
    pub bury: f32,
    pub clear: f32,
    pub plow_delay: f32,
    pub intensity: f32,
    pub wind: f32,
    pub idle: f32,
    pub bury_level: f32,
    pub frost: f32,
    pub frozen: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            t: 0.0,
            intro: INTRO_SECS,
            bury: 0.0,
            clear: 0.0,
            plow_delay: 0.0,
            intensity: 0.0,
            wind: 0.0,
            idle: 0.0,
            bury_level: 0.0,
            frost: 0.0,
            frozen: std::env::var_os("CHRISNOW_FREEZE").is_some(),
        }
    }
}

impl Clock {
    pub fn start(&mut self) {
        self.intro = INTRO_SECS;
    }

    /// Welcome flurry after a system wake.
    pub fn wake(&mut self) {
        self.intro = 4.0;
    }

    pub fn trigger_bury(&mut self) {
        self.bury = BURY_SECS;
        self.plow_delay = BURY_SECS + PLOW_AFTER_BURY;
    }

    pub fn trigger_clear(&mut self) {
        self.clear = CLEAR_SECS;
    }

    pub fn clearing(&self) -> bool {
        self.clear > 0.0
    }

    pub fn burying(&self) -> bool {
        self.bury > 0.0
    }

    pub fn stepping_intro(&self) -> bool {
        self.intro > 0.0
    }

    pub fn step(&mut self, dt: f32, settings: &Settings, idle_seconds: f32, active: bool) {
        if !self.frozen {
            self.t += dt;
        }
        self.intro = (self.intro - dt).max(0.0);
        self.clear = (self.clear - dt).max(0.0);
        if self.plow_delay > 0.0 {
            self.plow_delay = (self.plow_delay - dt).max(0.0);
        }
        self.bury = (self.bury - dt).max(0.0);

        // Idle factor: ramps up 240 s after the threshold.
        let th = settings.idle_threshold_min as f32 * 60.0;
        self.idle = smoothstep(th, th + 240.0, idle_seconds);

        // Blizzard level ramps in over ~8 s and decays smoothly afterwards.
        let target_level = if self.bury > 0.0 {
            ((BURY_SECS - self.bury) / 8.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let kl = 1.0 - (-dt / 0.8).exp();
        self.bury_level += (target_level - self.bury_level) * kl;

        // Intensity.
        let target = self.target_intensity(settings, active);
        let tau = if target > self.intensity { 2.2 } else { 1.2 };
        self.intensity += (target - self.intensity) * (1.0 - (-dt / tau).exp());

        // Wind.
        self.wind = self.wind_at(self.t, settings.wind, self.bury);
    }

    pub fn target_intensity(&self, settings: &Settings, active: bool) -> f32 {
        if !active {
            return 0.0;
        }
        let idle_boost = if settings.idle_boost { 1.0 + 1.4 * self.idle } else { 1.0 };
        let idle_only = if settings.idle_only { self.idle } else { 1.0 };
        let mut v = settings.snowfall * settings.quality.mul() * idle_boost * idle_only;
        if self.intro > 0.0 {
            v = v.max(1.1);
        }
        if self.bury > 0.0 {
            v = v.max(3.4);
        }
        v
    }

    pub fn wind_at(&self, t: f32, wind: f32, bury: f32) -> f32 {
        let g = 0.5 * (0.21 * t).sin() + 0.35 * (0.067 * t + 1.3).sin() + 0.15 * (0.53 * t + 0.4).sin();
        let base = 26.0 * wind + 62.0 * wind * g;
        let blizzard = (95.0 + 80.0 * g) * (bury / 2.0).min(1.0);
        base + if bury > 0.0 { blizzard } else { 0.0 }
    }

    /// Multiplier applied to deposit mass.
    pub fn deposit_mul(&self, settings: &Settings) -> f32 {
        let a = 0.6 + 3.4 * settings.accumulation;
        let b = 1.0 + 1.2 * self.idle;
        let c = if self.bury > 0.0 { 3.2 } else { 1.0 };
        let d = if self.intro > 0.0 { 2.5 } else { 1.0 };
        a * b * c * d
    }

    pub fn step_frost(&mut self, dt: f32, settings: &Settings) {
        let target = if settings.frost {
            (self.idle * 0.85).max(if self.bury > 0.0 {
                0.55
            } else {
                self.bury_level * 0.3
            })
        } else {
            0.0
        };
        let tau = if target > self.frost {
            if self.bury > 0.0 { 5.0 } else { 28.0 }
        } else {
            1.4
        };
        self.frost += (target - self.frost) * (1.0 - (-dt / tau).exp());
    }

    /// 0..1 : how much of the "clear snow" melt-out has finished.
    pub fn clear_progress(&self) -> f32 {
        if self.clear <= 0.0 {
            0.0
        } else {
            1.0 - self.clear / CLEAR_SECS
        }
    }
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intensity_reaches_target() {
        let settings = Settings::default();
        let mut clock = Clock::default();
        clock.intro = 0.0;
        clock.intensity = 0.0;
        for _ in 0..600 {
            clock.step(1.0 / 60.0, &settings, 0.0, true);
        }
        let target = settings.snowfall * settings.quality.mul();
        assert!((clock.intensity - target).abs() < 0.02, "{} vs {target}", clock.intensity);
    }

    #[test]
    fn disabled_means_zero() {
        let settings = Settings::default();
        let mut clock = Clock::default();
        for _ in 0..600 {
            clock.step(1.0 / 60.0, &settings, 0.0, false);
        }
        assert!(clock.intensity < 0.01);
    }

    #[test]
    fn smoothstep_matches_edges() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
        assert!((smoothstep(0.0, 1.0, 0.5) - 0.5).abs() < 1e-6);
    }
}
