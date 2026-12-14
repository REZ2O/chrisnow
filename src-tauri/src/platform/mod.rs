//! Platform probes: everything the simulation needs to know about the desktop.
//!
//! Only Windows is implemented; the other platforms return an empty snapshot so
//! the crate still builds (the overlay simply has nothing to draw on).

use serde::Serialize;

/// Rectangle in physical (virtual desktop) pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PhysRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl PhysRect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x as f32
            && x < self.right() as f32
            && y >= self.y as f32
            && y < self.bottom() as f32
    }
    pub fn intersect(&self, other: &PhysRect) -> Option<PhysRect> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 <= x0 || y1 <= y0 {
            None
        } else {
            Some(PhysRect {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            })
        }
    }
}

/// Rectangle in this monitor's local logical (DIP) space.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct DipRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl DipRect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// One on-screen top-level window, front-most first.
#[derive(Clone, Copy, Debug)]
pub struct WinEntry {
    pub hwnd: isize,
    /// Physical rect (DWM extended frame bounds).
    pub rect: PhysRect,
    /// 0 = front-most.
    pub z: u32,
}

#[derive(Clone, Debug)]
pub struct MonitorInfo {
    pub id: u64,
    pub name: String,
    /// Physical rect of the whole monitor.
    pub rect: PhysRect,
    /// Physical rect of the work area.
    pub work: PhysRect,
    /// DPI scale factor (1.0 = 96 dpi).
    pub scale: f32,
    pub primary: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TaskbarInfo {
    pub rect: PhysRect,
    pub topmost: bool,
}

/// Everything sampled once per frame.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub windows: Vec<WinEntry>,
    pub monitors: Vec<MonitorInfo>,
    pub taskbars: Vec<TaskbarInfo>,
    /// Physical cursor position.
    pub cursor: (i32, i32),
    pub idle_seconds: f32,
    /// Set once per frame by the caller (not by the probe).
    pub frame: u64,
}

impl Snapshot {
    /// True when a fullscreen app seems to cover the taskbars (Explorer drops them below).
    pub fn fullscreen(&self) -> bool {
        !self.taskbars.is_empty() && self.taskbars.iter().all(|t| !t.topmost)
    }

    /// Physical rects of the taskbars that are actually top-most (i.e. visible).
    pub fn visible_taskbars(&self) -> impl Iterator<Item = PhysRect> + '_ {
        self.taskbars
            .iter()
            .filter(|t| t.topmost)
            .map(|t| t.rect)
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// Top-level windows that intersect `monitor`, still in front-to-back order.
    pub fn windows_on(&self, monitor: &PhysRect) -> Vec<WinEntry> {
        self.windows
            .iter()
            .copied()
            .filter(|w| w.rect.intersect(monitor).is_some())
            .collect()
    }
}

/// Make the process per-monitor DPI aware before any HWND exists.
pub fn init_process_dpi() {
    #[cfg(windows)]
    windows::init_process_dpi();
}

pub fn snapshot() -> Snapshot {
    #[cfg(windows)]
    {
        windows::snapshot()
    }
    #[cfg(not(windows))]
    {
        Snapshot::default()
    }
}

#[cfg(windows)]
pub mod windows;
#[cfg(not(windows))]
pub mod windows {
    use super::*;
    pub fn init_process_dpi() {}
    pub fn snapshot() -> Snapshot {
        Snapshot::default()
    }
    pub fn hwnd_of(_window: &winit::window::Window) -> isize {
        0
    }
    pub fn tune_overlay_window(_hwnd: isize, _transparent: bool) {}
}
