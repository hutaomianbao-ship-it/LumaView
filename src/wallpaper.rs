use crate::{mpv::Api, photo::Pixels, Event, Inbox};
use std::{
    fs,
    io::Write,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING},
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

pub fn bitmap(path: &Path, p: &Pixels) -> bool {
    let mut h = [0u8; 54];
    h[..2].copy_from_slice(b"BM");
    for (i, n) in [
        (2, p.data.len() as u32 + 54),
        (10, 54),
        (14, 40),
        (18, p.width),
        (22, p.height),
        (26, 1 | (32 << 16)),
    ] {
        h[i..i + 4].copy_from_slice(&n.to_le_bytes());
    }
    let Ok(mut file) = fs::File::create(path) else {
        return false;
    };
    file.write_all(&h).is_ok()
        && p.data
            .chunks_exact(p.width as usize * 4)
            .rev()
            .all(|row| file.write_all(row).is_ok())
}

pub fn save(tx: Inbox, ext: &str, write: impl FnOnce(&Path) -> bool) {
    let apply = || {
        let dir =
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("LumaView/Wallpaper");
        fs::create_dir_all(&dir).ok()?;
        let mut old = [0u16; 32768];
        unsafe {
            SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                old.len() as _,
                Some(old.as_mut_ptr().cast()),
                Default::default(),
            )
            .ok()?;
        }
        let old = String::from_utf16_lossy(&old[..old.iter().position(|&c| c == 0)?]);
        let slot = if old.contains("wall-a.") { "b" } else { "a" };
        let path = dir.join(format!("wall-{slot}.{ext}"));
        if !write(&path) || fs::metadata(&path).ok()?.len() == 0 {
            return None;
        }
        let name = HSTRING::from(path.as_os_str());
        unsafe {
            SystemParametersInfoW(
                SPI_SETDESKWALLPAPER,
                0,
                Some(name.as_ptr().cast_mut().cast()),
                SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
            )
            .ok()?;
        }
        stop();
        Some(())
    };
    tx.send(Event::Wallpaper(if apply().is_some() {
        "已设置桌面壁纸"
    } else {
        "设置壁纸失败，请检查文件或系统设置"
    }));
}

use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc, Mutex,
};
fn volume_file() -> std::path::PathBuf {
    crate::tray::dir().join("wallpaper-volume.txt")
}
fn parse_volume(s: &str) -> u8 {
    s.trim()
        .parse::<u8>()
        .ok()
        .filter(|v| *v <= 100)
        .unwrap_or(0)
}
fn level() -> &'static std::sync::atomic::AtomicU8 {
    static VALUE: std::sync::OnceLock<std::sync::atomic::AtomicU8> = std::sync::OnceLock::new();
    VALUE.get_or_init(|| {
        std::sync::atomic::AtomicU8::new(parse_volume(
            &fs::read_to_string(volume_file()).unwrap_or_default(),
        ))
    })
}
pub fn volume() -> u8 {
    level().load(Ordering::Relaxed)
}
pub fn preview_volume(v: u8) {
    level().store(v.min(100), Ordering::Relaxed);
}
pub fn save_volume() -> std::io::Result<()> {
    fs::write(volume_file(), volume().to_string())
}
pub(crate) fn apply_volume(api: &Api, v: u8) {
    api.set("volume", v);
    api.set("mute", if v == 0 { "yes" } else { "no" });
}
#[test]
fn wallpaper_level_defaults_to_silence() {
    for s in ["", "-1", "101", "NaN"] {
        assert_eq!(parse_volume(s), 0)
    }
    for v in 0..=100 {
        assert_eq!(parse_volume(&v.to_string()), v)
    }
}
static SERIAL: Mutex<()> = Mutex::new(());
static GENERATION: AtomicU64 = AtomicU64::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);
fn saved() -> std::path::PathBuf {
    crate::tray::dir().join("live-video.txt")
}
pub fn running() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}
pub fn shutdown() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    for _ in 0..80 {
        if SERIAL.try_lock().is_ok() {
            break;
        }
        sleep(Duration::from_millis(25));
    }
}
static SETTINGS: Mutex<()> = Mutex::new(());
pub fn stop() {
    let _settings = SETTINGS.lock().unwrap();
    GENERATION.fetch_add(1, Ordering::SeqCst);
    ACTIVE.store(false, Ordering::SeqCst);
    let _ = fs::remove_file(saved());
}
pub fn restore() {
    if let Ok(file) = fs::read_to_string(saved()) {
        let path = std::path::PathBuf::from(file);
        let id = GENERATION.load(Ordering::SeqCst);
        std::thread::spawn(move || {
            for _ in 0..15 {
                if GENERATION.load(Ordering::SeqCst) != id {
                    return;
                }
                if path.is_file() && play(&path, id, None) {
                    return;
                }
                sleep(Duration::from_secs(2));
            }
        });
    }
}
pub fn launch(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let id = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let path = path.to_owned();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        play(&path, id, Some(tx));
    });
    rx.recv().is_ok()
}
fn play(path: &Path, id: u64, tx: Option<mpsc::Sender<()>>) -> bool {
    let _lock = SERIAL.lock().unwrap();
    if GENERATION.load(Ordering::SeqCst) != id {
        return false;
    }
    let result = unsafe { run_inner(path, id, tx) };
    ACTIVE.store(false, Ordering::SeqCst);
    if let Err(e) = result {
        crate::trace(&format!("wallpaper {e}"));
        return false;
    }
    true
}
// Windows 11 raised desktop puts the icon view and wallpaper under Progman.
// Earlier Explorer builds provide a separate WorkerW behind the icon host.
unsafe fn desktop() -> windows::core::Result<(HWND, HWND)> {
    let prog = FindWindowW(w!("Progman"), None)?;
    let _ = SendMessageTimeoutW(
        prog,
        0x052c,
        WPARAM(13),
        LPARAM(1),
        SMTO_ABORTIFHUNG,
        1000,
        None,
    );
    if GetWindowLongW(prog, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0 {
        return Ok((
            prog,
            FindWindowExW(prog, None, w!("SHELLDLL_DefView"), None)?,
        ));
    }
    let mut h = prog;
    loop {
        if FindWindowExW(h, None, w!("SHELLDLL_DefView"), None).is_ok() {
            return Ok((FindWindowExW(None, h, w!("WorkerW"), None)?, HWND_TOP));
        }
        h = FindWindowExW(
            None,
            if h == prog { HWND::default() } else { h },
            w!("WorkerW"),
            None,
        )?;
    }
}
unsafe fn run_inner(
    path: &Path,
    id: u64,
    mut tx: Option<mpsc::Sender<()>>,
) -> windows::core::Result<()> {
    let (parent, after) = desktop()?;
    let mut r = RECT::default();
    GetClientRect(parent, &mut r)?;
    let host = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        w!("Static"),
        None,
        WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
        0,
        0,
        r.right,
        r.bottom,
        parent,
        None,
        None,
        None,
    )?;
    let api = Api::new(host.0 as _).map_err(|_| E_FAIL)?;
    for (k, v) in [
        ("aid", "auto"),
        ("mute", "yes"),
        ("sid", "no"),
        ("loop-file", "inf"),
        ("panscan", "1"),
        ("stop-screensaver", "no"),
    ] {
        api.set(k, v);
    }
    let mut applied = volume();
    apply_volume(&api, applied);
    if !api.cmd(&["loadfile", &path.to_string_lossy(), "replace"]) {
        return Err(E_FAIL.into());
    }
    let mut visible = false;
    let start = Instant::now();
    let mut last = Instant::now();
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT {
                return Ok(());
            }
            DispatchMessageW(&m);
        }
        if GENERATION.load(Ordering::SeqCst) != id {
            break;
        }
        if !IsWindow(host).as_bool() || (!visible && start.elapsed() > Duration::from_secs(10)) {
            return Err(E_FAIL.into());
        }
        let requested = volume();
        if requested != applied {
            apply_volume(&api, requested);
            applied = requested;
        }
        let (ready, failed) = api.drain();
        if failed {
            return Err(E_FAIL.into());
        }
        if !visible && ready {
            SetWindowPos(
                host,
                after,
                0,
                0,
                r.right,
                r.bottom,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            visible = true;
            let _settings = SETTINGS.lock().unwrap();
            if GENERATION.load(Ordering::SeqCst) != id {
                break;
            }
            ACTIVE.store(true, Ordering::SeqCst);
            if let Some(sender) = tx.take() {
                let _ = fs::write(saved(), path.to_string_lossy().as_bytes());
                let _ = sender.send(());
            }
            crate::trace("wallpaper ready");
        }
        if last.elapsed() > Duration::from_secs(1) {
            let mut size = RECT::default();
            GetClientRect(parent, &mut size)?;
            if size != r {
                r = size;
                SetWindowPos(host, after, 0, 0, r.right, r.bottom, SWP_NOACTIVATE)?;
            }
            last = Instant::now();
        }
        sleep(Duration::from_millis(25));
    }
    Ok(())
}
