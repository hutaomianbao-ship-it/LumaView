#![windows_subsystem = "windows"]
mod code;
mod document;
mod editor;
mod markdown;
mod midrop;
mod model;
mod mpv;
mod music;
mod navigator;
mod overlay;
mod paint;
mod photo;
mod svg;
mod thumbs;
mod wallpaper;
use std::{path::PathBuf, sync::mpsc};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};
enum Event {
    Wallpaper(&'static str),
    Preview(u64, photo::Image),
    Photo(u64, photo::Picture),
    Playback(u64, mpv::Status),
    Track(u64, music::Track),
    Document(u64, Result<document::Document, String>),
    Error(u64, String),
    Files(u64, Vec<PathBuf>, bool),
    Thumb(u64, PathBuf, Option<photo::Image>),
    Shutdown,
}
#[derive(Clone)]
struct Inbox {
    window: isize,
    tx: mpsc::Sender<Event>,
}
impl Inbox {
    fn send(&self, event: Event) {
        if self.tx.send(event).is_ok() {
            unsafe {
                let _ = PostMessageW(HWND(self.window as _), WM_APP, WPARAM(0), LPARAM(0));
            }
        }
    }
}
fn trace(s: &str) {
    use std::io::Write;
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let t = START.get_or_init(std::time::Instant::now);
    if let Some(p) = std::env::var_os("LUMAVIEW_TRACE") {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
        {
            let _ = f.write_all(format!("{} {s}\n", t.elapsed().as_millis()).as_bytes());
        }
    }
}
mod app;
mod shell;
fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--live-wallpaper")) {
        if let Some(path) = args.next() {
            if let Err(e) = wallpaper::run(&PathBuf::from(path)) {
                trace(&format!("wallpaper: {e}"));
            }
        }
        return;
    }
    trace("startup");
    if let Err(err) = shell::run() {
        use windows::{
            core::{w, HSTRING},
            Win32::UI::WindowsAndMessaging::*,
        };
        unsafe {
            let _ = MessageBoxW(
                None,
                &HSTRING::from(err.to_string()),
                w!("映格 LumaView"),
                MB_ICONERROR,
            );
        }
    }
}
