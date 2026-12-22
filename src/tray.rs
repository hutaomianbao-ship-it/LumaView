use std::{
    cell::RefCell,
    collections::VecDeque,
    ffi::OsString,
    fs,
    mem::size_of,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    time::Duration,
};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        System::{DataExchange::COPYDATASTRUCT, Registry::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
pub const OPEN: u32 = WM_APP + 20;
pub const QUIT: u32 = WM_APP + 21;
const TRAY: u32 = WM_APP + 22;
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("LumaView");
thread_local! {
 static FILES:RefCell<VecDeque<Vec<PathBuf>>>=const{RefCell::new(VecDeque::new())};
}
pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| std::env::temp_dir().into()))
        .join("LumaView")
}
pub fn next() -> Option<Vec<PathBuf>> {
    FILES.with_borrow_mut(|q| q.pop_front())
}

pub fn instance(args: &[PathBuf], background: bool) -> Result<Option<fs::File>> {
    fs::create_dir_all(dir()).map_err(|_| E_FAIL)?;
    let f = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir().join("viewer.lock"))
        .map_err(|_| E_FAIL)?;
    for _ in 0..150 {
        if f.try_lock().is_ok() {
            return Ok(Some(f));
        }
        if background {
            return Ok(None);
        }
        unsafe {
            if let Ok(hwnd) = FindWindowW(w!("LumaView.Main"), None) {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let mut data: Vec<u16> = args
                    .iter()
                    .flat_map(|p| p.as_os_str().encode_wide().chain([0]))
                    .chain([0])
                    .collect();
                let packet = COPYDATASTRUCT {
                    dwData: 0x4c564657,
                    cbData: (data.len() * 2) as _,
                    lpData: data.as_mut_ptr().cast(),
                };
                let mut answer = 0;
                let _ = SendMessageTimeoutW(
                    hwnd,
                    WM_COPYDATA,
                    WPARAM(0),
                    LPARAM(&packet as *const _ as _),
                    SMTO_ABORTIFHUNG,
                    5000,
                    Some(&mut answer),
                );
                if answer == 1 {
                    return Ok(None);
                }
                return Err(E_FAIL.into());
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Err(E_FAIL.into())
}
pub fn show(h: HWND) {
    unsafe {
        let _ = ShowWindow(
            h,
            if IsIconic(h).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        let _ = SetForegroundWindow(h);
    }
}
fn startup() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
        .is_ok()
    }
}
fn toggle() -> Result<()> {
    unsafe {
        if startup() {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME).ok();
        }
        let exe = std::env::current_exe().map_err(|_| E_FAIL)?;
        let s = HSTRING::from(format!("\"{}\" --tray", exe.display()));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            REG_SZ.0,
            Some(s.as_ptr().cast()),
            ((s.len() + 1) * 2) as _,
        )
        .ok()
    }
}
fn icon(h: HWND, action: NOTIFY_ICON_MESSAGE) -> bool {
    unsafe {
        let mut n = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: h,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: HICON(SendMessageW(h, WM_GETICON, WPARAM(ICON_SMALL as _), LPARAM(0)).0 as _),
            ..Default::default()
        };
        for (a, b) in n.szTip.iter_mut().zip("映格 LumaView".encode_utf16()) {
            *a = b
        }
        Shell_NotifyIconW(action, &n).as_bool()
    }
}
pub fn install(h: HWND) {
    unsafe {
        if !icon(h, NIM_ADD) && !icon(h, NIM_MODIFY) {
            SetTimer(h, 76, 2000, None);
        } else {
            let _ = KillTimer(h, 76);
        }
    }
}
unsafe fn menu(h: HWND) -> Result<()> {
    let m = CreatePopupMenu()?;
    AppendMenuW(m, MF_STRING, 1, w!("打开 LumaView"))?;
    AppendMenuW(
        m,
        if startup() { MF_CHECKED } else { MF_STRING },
        2,
        w!("开机自启"),
    )?;
    let current = crate::wallpaper::volume();
    let levels = CreatePopupMenu()?;
    let label = if current == 0 {
        "壁纸音量　静音".to_owned()
    } else {
        format!("壁纸音量　{current}%")
    };
    AppendMenuW(m, MF_POPUP, levels.0 as usize, &HSTRING::from(label))?;
    for v in [0u8, 5, 10, 15, 20, 25, 30, 40, 50, 60, 70, 80, 90, 100] {
        let text = if v == 0 {
            "静音".to_owned()
        } else {
            format!("{v}%")
        };
        AppendMenuW(
            levels,
            if current == v { MF_CHECKED } else { MF_STRING },
            100 + v as usize,
            &HSTRING::from(text),
        )?;
    }
    if crate::wallpaper::running() {
        AppendMenuW(m, MF_STRING, 3, w!("停止动态壁纸"))?;
    }
    AppendMenuW(m, MF_SEPARATOR, 0, None)?;
    AppendMenuW(m, MF_STRING, 4, w!("退出 LumaView"))?;
    let mut p = POINT::default();
    GetCursorPos(&mut p)?;
    let _ = SetForegroundWindow(h);
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, None).0;
    DestroyMenu(m)?;
    let _ = PostMessageW(h, WM_NULL, WPARAM(0), LPARAM(0));
    match cmd {
        1 => show(h),
        2 => {
            if toggle().is_err() {
                MessageBoxW(h, w!("无法更改开机自启设置"), NAME, MB_ICONERROR);
            }
        }
        100..=200 => {
            if crate::wallpaper::set_volume((cmd - 100) as u8).is_err() {
                MessageBoxW(
                    h,
                    w!("壁纸音量已更改，但未能保存到下次启动。"),
                    NAME,
                    MB_ICONWARNING,
                );
            }
        }
        3 => crate::wallpaper::stop(),
        4 => {
            PostMessageW(h, QUIT, WPARAM(0), LPARAM(0))?;
        }
        _ => {}
    }
    Ok(())
}
pub unsafe fn handle(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    match msg {
        WM_COPYDATA if l.0 != 0 => {
            let p = &*(l.0 as *const COPYDATASTRUCT);
            if p.dwData != 0x4c564657
                || p.lpData.is_null()
                || p.cbData > 1024 * 1024
                || !p.cbData.is_multiple_of(2)
            {
                return Some(LRESULT(0));
            }
            let data = std::slice::from_raw_parts(p.lpData.cast::<u16>(), p.cbData as usize / 2);
            let paths = data
                .split(|v| *v == 0)
                .filter(|v| !v.is_empty())
                .map(|v| PathBuf::from(OsString::from_wide(v)))
                .collect();
            FILES.with_borrow_mut(|q| q.push_back(paths));
            let _ = PostMessageW(h, OPEN, WPARAM(0), LPARAM(0));
            return Some(LRESULT(1));
        }
        TRAY => match l.0 as u32 {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => show(h),
            WM_RBUTTONUP => {
                let _ = menu(h);
            }
            _ => {}
        },
        WM_DESTROY => {
            icon(h, NIM_DELETE);
            return None;
        }
        WM_TIMER if w.0 == 76 => install(h),
        n if n >= 0xc000
            && n == *TASKBAR.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated"))) =>
        {
            install(h)
        }
        _ => return None,
    }
    Some(LRESULT(0))
}
