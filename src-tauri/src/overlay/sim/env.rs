//! Per-monitor environment: work area, taskbar-derived clip rect, ground line and the
//! snow depth limits.

use crate::platform::{DipRect, MonitorInfo, PhysRect, Snapshot};

#[derive(Clone, Debug)]
pub struct ScreenEnv {
    pub monitor: PhysRect,
    pub scale: f32,
    pub width: f32,
    pub height: f32,
    /// Work area top / bottom in local DIP.
    pub work_top: f32,
    pub work_bottom: f32,
    /// Drawing rectangle (work area). `None` means "the whole screen" (fullscreen app).
    pub clip: Option<DipRect>,
    pub fullscreen: bool,
    pub ground_y: f32,
    pub max_window_snow: f32,
    pub max_ground_snow: f32,
}

impl ScreenEnv {
    pub fn from_snapshot(monitor: &MonitorInfo, snapshot: &Snapshot, bury_level: f32) -> Self {
        let scale = if monitor.scale > 0.0 { monitor.scale } else { 1.0 };
        let width = monitor.rect.w as f32 / scale;
        let height = monitor.rect.h as f32 / scale;
        let fullscreen = snapshot.fullscreen();

        let ox = monitor.rect.x as f32;
        let oy = monitor.rect.y as f32;
        let work_left = (monitor.work.x as f32 - ox) / scale;
        let work_top = (monitor.work.y as f32 - oy) / scale;
        let work_right = (monitor.work.right() as f32 - ox) / scale;
        let work_bottom = (monitor.work.bottom() as f32 - oy) / scale;

        let clip = if fullscreen {
            None
        } else {
            Some(DipRect {
                x: work_left,
                y: work_top,
                w: (work_right - work_left).max(0.0),
                h: (work_bottom - work_top).max(0.0),
            })
        };

        let ground_y = if fullscreen { height } else { work_bottom };
        let gh = (ground_y - work_top).max(1.0);
        let base = (gh * 0.08).min(64.0);
        let max_ground_snow = base + (gh * 0.36 - base) * bury_level.clamp(0.0, 1.0);
        let max_window_snow = 24.0 + 22.0 * bury_level.clamp(0.0, 1.0);

        Self {
            monitor: monitor.rect,
            scale,
            width,
            height,
            work_top,
            work_bottom,
            clip,
            fullscreen,
            ground_y,
            max_window_snow,
            max_ground_snow,
        }
    }

    pub fn to_dip(&self, x: f32, y: f32) -> (f32, f32) {
        (
            (x - self.monitor.x as f32) / self.scale,
            (y - self.monitor.y as f32) / self.scale,
        )
    }

    pub fn rect_to_dip(&self, rect: &PhysRect) -> DipRect {
        let x = (rect.x as f32 - self.monitor.x as f32) / self.scale;
        let y = (rect.y as f32 - self.monitor.y as f32) / self.scale;
        DipRect {
            x,
            y,
            w: rect.w as f32 / self.scale,
            h: rect.h as f32 / self.scale,
        }
    }

    /// Physical scissor rect for the work area (inclusive origin, exclusive end).
    pub fn scissor_phys(&self) -> Option<(u32, u32, u32, u32)> {
        let clip = self.clip?;
        let x = (clip.x * self.scale).round().max(0.0) as u32;
        let y = (clip.y * self.scale).round().max(0.0) as u32;
        let w = (clip.w * self.scale).round().max(0.0) as u32;
        let h = (clip.h * self.scale).round().max(0.0) as u32;
        Some((x, y, w, h))
    }
}
