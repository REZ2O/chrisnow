//! Creating the click-through overlay windows.

use std::sync::Arc;

use winit::dpi::PhysicalPosition;
use winit::event_loop::ActiveEventLoop;
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{Window, WindowLevel};

use crate::platform::MonitorInfo;

/// One transparent, always-on-top, click-through window per monitor.
pub fn create(event_loop: &ActiveEventLoop, monitor: &MonitorInfo, title: &str) -> Option<Arc<Window>> {
    let attrs = Window::default_attributes()
        .with_title(title)
        .with_decorations(false)
        .with_transparent(true)
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_resizable(false)
        .with_active(false)
        .with_visible(false)
        .with_undecorated_shadow(false)
        .with_skip_taskbar(true)
        .with_no_redirection_bitmap(true)
        .with_position(PhysicalPosition::new(monitor.rect.x, monitor.rect.y))
        .with_inner_size(winit::dpi::PhysicalSize::new(
            monitor.rect.w.max(1) as u32,
            monitor.rect.h.max(1) as u32,
        ));

    let window = match event_loop.create_window(attrs) {
        Ok(w) => Arc::new(w),
        Err(err) => {
            log::error!("failed to create overlay window: {err}");
            return None;
        }
    };

    // Clicks must fall through to the desktop.
    let _ = window.set_cursor_hittest(false);

    let hwnd = crate::platform::windows::hwnd_of(&window);
    crate::platform::windows::tune_overlay_window(hwnd, false);
    window.set_visible(true);
    Some(window)
}
