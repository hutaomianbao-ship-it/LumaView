use crate::{mpv::Api, photo::Pixels, Event, Inbox};
use std::{
    fs,
    io::Write,
    path::Path,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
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

const NAME: PCWSTR = w!("LumaView.Wallpaper.92E471");
fn control() -> Option<HWND> {
    unsafe { FindWindowW(w!("Static"), NAME).ok() }
}
pub fn running() -> bool {
    control().is_some()
}
pub fn stop() {
    if let Some(h) = control() {
        unsafe {
            let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn launch(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Ok(mut child) = Command::new(exe).arg("--live-wallpaper").arg(path).spawn() else {
        return false;
    };
    for _ in 0..200 {
        if let Some(h) = control() {
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(h, Some(&mut pid));
            }
            if pid == child.id() {
                return true;
            }
        }
        if let Ok(Some(_)) = child.try_wait() {
            return false;
        }
        sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    false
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
pub fn run(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("missing video".into());
    }
    unsafe { run_inner(path).map_err(|e| e.to_string()) }
}
// Serialize startup across viewer windows until the new controller is visible.
fn begin_switch() -> windows::core::Result<fs::File> {
    let dir =
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(E_FAIL)?).join("LumaView");
    fs::create_dir_all(&dir).map_err(|_| E_FAIL)?;
    let guard = fs::File::options()
        .create(true)
        .append(true)
        .read(true)
        .open(dir.join("wallpaper.lock"))
        .map_err(|_| E_FAIL)?;
    guard.lock().map_err(|_| E_FAIL)?;
    while let Some(h) = control() {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == 0 {
                continue;
            }
            let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid)?;
            let posted = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
            let exited = WaitForSingleObject(process, 3500) == WAIT_OBJECT_0;
            let _ = CloseHandle(process);
            if !exited {
                posted?;
                return Err(E_FAIL.into());
            }
            crate::trace("previous wallpaper exited");
        }
    }
    Ok(guard)
}
unsafe fn run_inner(path: &Path) -> windows::core::Result<()> {
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let mut switch = Some(begin_switch()?);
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
        ("aid", "no"),
        ("mute", "yes"),
        ("sid", "no"),
        ("loop-file", "inf"),
        ("panscan", "1"),
        ("stop-screensaver", "no"),
    ] {
        api.set(k, v);
    }
    if !api.cmd(&["loadfile", &path.to_string_lossy(), "replace"]) {
        return Err(E_FAIL.into());
    }
    let mut controller = None;
    let mut last = Instant::now();
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT {
                return Ok(());
            }
            DispatchMessageW(&m);
        }
        if !IsWindow(host).as_bool() || controller.is_some_and(|h: HWND| !IsWindow(h).as_bool()) {
            break;
        }
        let (ready, failed) = api.drain();
        if failed {
            return Err(E_FAIL.into());
        }
        if controller.is_none() && ready {
            SetWindowPos(
                host,
                after,
                0,
                0,
                r.right,
                r.bottom,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            controller = Some(CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("Static"),
                NAME,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )?);
            drop(switch.take());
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
