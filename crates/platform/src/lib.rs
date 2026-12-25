#[derive(Debug, Clone)]
pub struct ForegroundWindow {
    pub handle: isize,
    pub process: String,
    pub path: String,
    pub title: String,
    pub fullscreen: bool,
}

#[cfg(windows)]
mod os_windows;
#[cfg(windows)]
pub use os_windows::{browser_favicon, browser_url, exe_icon, find_exe, youtube_channel, foreground, idle_ms, total_ram, watch};
