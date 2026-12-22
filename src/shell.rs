use crate::{
    app::App,
    model::{self, Rect},
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ffi::OsString,
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{
            HiDpi::*,
            Shell::{Common::COMDLG_FILTERSPEC, *},
            WindowsAndMessaging::*,
        },
    },
};

pub const MOUSE_LEAVE: u32 = 0x02a3;
pub const DOC_MOTION: u32 = WM_APP + 3;
pub const PICK: u32 = WM_APP + 1;
pub const POPUP_PAINT: u32 = WM_APP + 2;
thread_local! {
 static APP:RefCell<Option<App>>=const{RefCell::new(None)};
 static QUEUE:RefCell<VecDeque<(u32,WPARAM,LPARAM)>>=const{RefCell::new(VecDeque::new())};
 static REFRAMING:Cell<bool>=const{Cell::new(false)};
 static HEADER:Cell<(bool,bool,bool)>=const{Cell::new((true,false,false))};
}
pub fn header(shown: bool, opened: bool, full: bool) {
    HEADER.set((shown, opened, full));
}
fn dispatch(msg: u32, w: WPARAM, l: LPARAM) {
    QUEUE.with_borrow_mut(|q| q.push_back((msg, w, l)));
    APP.with(|state| {
        let Ok(mut slot) = state.try_borrow_mut() else {
            return;
        };
        if let Some(app) = slot.as_mut() {
            while let Some((msg, w, l)) = QUEUE.with_borrow_mut(|q| q.pop_front()) {
                app.event(msg, w, l)
            }
        }
    });
}
pub fn point(p: LPARAM) -> (i32, i32) {
    (p.0 as i16 as i32, (p.0 >> 16) as i16 as i32)
}
pub fn screen(hwnd: HWND) -> MONITORINFO {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
    }
    info
}
pub fn dims(hwnd: HWND) -> (u32, u32, f32) {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
        (
            rc.right.max(1) as u32,
            rc.bottom.max(1) as u32,
            GetDpiForWindow(hwnd).max(96) as f32 / 96.,
        )
    }
}
// Let DWM round the whole frame (including embedded video), preserving
// antialiasing and native shadows. Older systems need a DPI-scaled region.
pub fn window_corners(hwnd: HWND, full: bool, width: u32, height: u32, scale: f32) {
    unsafe {
        let rounded = !full && !IsZoomed(hwnd).as_bool();
        let preference = if rounded {
            DWMWCP_ROUND
        } else {
            DWMWCP_DONOTROUND
        };
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&preference as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as _,
        )
        .is_ok()
        {
            return;
        }
        if !rounded {
            SetWindowRgn(hwnd, HRGN::default(), true);
            return;
        }
        let diameter = (16. * scale).round() as i32;
        let region = CreateRoundRectRgn(
            0,
            0,
            width as i32 + 1,
            height as i32 + 1,
            diameter,
            diameter,
        );
        if !region.is_invalid() && SetWindowRgn(hwnd, region, true) == 0 {
            let _ = DeleteObject(region);
        }
    }
}
unsafe fn hit(hwnd: HWND, p: LPARAM) -> u32 {
    let (x, y) = point(p);
    let mut pt = POINT { x, y };
    let _ = ScreenToClient(hwnd, &mut pt);
    let (width, height, d) = dims(hwnd);
    let (x, y, w, h) = (
        pt.x as f32 / d,
        pt.y as f32 / d,
        width as f32 / d,
        height as f32 / d,
    );
    let (shown, open, full) = HEADER.get();
    if !full && !IsZoomed(hwnd).as_bool() {
        if x < 6. {
            return if y < 8. {
                HTTOPLEFT
            } else if y > h - 8. {
                HTBOTTOMLEFT
            } else {
                HTLEFT
            };
        }
        if x > w - 6. {
            return if y < 8. {
                HTTOPRIGHT
            } else if y > h - 8. {
                HTBOTTOMRIGHT
            } else {
                HTRIGHT
            };
        }
        if y < 5. {
            return HTTOP;
        }
        if y > h - 6. {
            return HTBOTTOM;
        }
    }
    if shown
        && !full
        && y < model::TITLE_H
        && (if open {
            x > model::TITLE_LEADING
        } else {
            !(model::HOME_SETTINGS..=model::HOME_SETTINGS + 32.).contains(&x)
        })
        && x < w - model::TITLE_ACTIONS
    {
        HTCAPTION
    } else {
        HTCLIENT
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(r) = crate::tray::handle(hwnd, msg, w, l) {
        return r;
    }
    match msg {
        // The title is part of our Direct2D scene. During a style change
        // DefWindowProc can otherwise paint a temporary system caption.
        WM_NCPAINT if REFRAMING.get() || HEADER.get().2 => return LRESULT(0),
        WM_NCACTIVATE if REFRAMING.get() || HEADER.get().2 => {
            return DefWindowProcW(hwnd, msg, w, LPARAM(-1));
        }
        WM_WINDOWPOSCHANGING if REFRAMING.get() => {
            // This also covers the implicit resize made by SetWindowPlacement.
            // Present the final frame explicitly once layout is complete.
            (*(l.0 as *mut WINDOWPOS)).flags |= SWP_NOREDRAW | SWP_NOCOPYBITS;
            return DefWindowProcW(hwnd, msg, w, l);
        }
        WM_NCCALCSIZE => {
            if w.0 != 0 && IsZoomed(hwnd).as_bool() && !HEADER.get().2 {
                (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0] = screen(hwnd).rcWork;
            }
            return LRESULT(0);
        }
        WM_NCHITTEST => return LRESULT(hit(hwnd, l) as isize),
        WM_APPCOMMAND => {
            let cmd = ((l.0 >> 16) & 0xfff) as u32;
            if APP.with(|a| {
                a.try_borrow_mut()
                    .ok()
                    .is_some_and(|mut s| s.as_mut().is_some_and(|app| app.media_key(cmd)))
            }) {
                return LRESULT(1);
            }
            return DefWindowProcW(hwnd, msg, w, l);
        }
        WM_GETMINMAXINFO => {
            let d = GetDpiForWindow(hwnd).max(96) as i32;
            (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: model::MIN_W * d / 96,
                y: model::MIN_H * d / 96,
            };
            return LRESULT(0);
        }
        WM_DPICHANGED => {
            let r = if HEADER.get().2 {
                screen(hwnd).rcMonitor
            } else {
                *(l.0 as *const RECT)
            };
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            dispatch(WM_SIZE, w, LPARAM(0));
            return LRESULT(0);
        }
        WM_DISPLAYCHANGE if HEADER.get().2 => {
            let _ = fill_monitor(hwnd, screen(hwnd).rcMonitor, false);
            dispatch(WM_SIZE, w, LPARAM(0));
            return LRESULT(0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let _ = ValidateRect(hwnd, None);
        }
        WM_SETCURSOR if l.0 as u16 == HTCLIENT as u16 => {
            dispatch(msg, w, l);
            return LRESULT(1);
        }
        WM_CANCELMODE => {
            dispatch(msg, w, l);
            // Let the system end native menu tracking and release capture.
            return DefWindowProcW(hwnd, msg, w, l);
        }
        WM_MOVE
        | WM_RBUTTONDOWN
        | WM_CONTEXTMENU
        | WM_SIZE
        | WM_KEYDOWN
        | WM_KEYUP
        | WM_COMMAND
        | WM_SETFOCUS
        | WM_KILLFOCUS
        | WM_LBUTTONDOWN
        | WM_LBUTTONUP
        | WM_LBUTTONDBLCLK
        | WM_MOUSEMOVE
        | WM_MOUSEWHEEL
        | WM_CAPTURECHANGED
        | MOUSE_LEAVE
        | WM_TIMER
        | WM_DROPFILES
        | WM_CLOSE
        | WM_APP
        | PICK
        | DOC_MOTION
        | POPUP_PAINT
        | crate::tray::OPEN
        | crate::tray::QUIT => {}
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    dispatch(msg, w, l);
    LRESULT(0)
}
pub fn file_dialog(hwnd: HWND, folders: bool) -> Result<Vec<PathBuf>> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut flags = dlg.GetOptions()?
            | FOS_FORCEFILESYSTEM
            | FOS_ALLOWMULTISELECT
            | FOS_DONTADDTORECENT
            | FOS_NOCHANGEDIR;
        if folders {
            flags |= FOS_PICKFOLDERS;
            dlg.SetTitle(w!("打开文件夹"))?
        } else {
            let mask = |s: &str| {
                HSTRING::from(
                    s.split_whitespace()
                        .map(|e| format!("*.{e}"))
                        .collect::<Vec<_>>()
                        .join(";"),
                )
            };
            let images = mask(&format!("{} {}", model::PICTURES, model::MOTION));
            let videos = mask(model::CLIPS);
            let music = mask(model::MUSIC);
            let text = mask(&format!("{} {}", model::TEXT, model::CODE));
            let code = mask(model::CODE);
            let all = HSTRING::from(format!("{images};{videos};{music};{text}"));
            dlg.SetFileTypes(&[
                COMDLG_FILTERSPEC {
                    pszName: w!("所有支持的文件"),
                    pszSpec: PCWSTR(all.as_ptr()),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("图片"),
                    pszSpec: PCWSTR(images.as_ptr()),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("视频"),
                    pszSpec: PCWSTR(videos.as_ptr()),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("音乐"),
                    pszSpec: PCWSTR(music.as_ptr()),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("文本和代码"),
                    pszSpec: PCWSTR(text.as_ptr()),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("代码文件"),
                    pszSpec: PCWSTR(code.as_ptr()),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("所有文件"),
                    pszSpec: w!("*.*"),
                },
            ])?;
            flags |= FOS_FILEMUSTEXIST;
            dlg.SetTitle(w!("打开文件"))?
        }
        dlg.SetOptions(flags)?;
        if dlg.Show(hwnd).is_err() {
            return Ok(Vec::new());
        }
        let items = dlg.GetResults()?;
        let mut paths = Vec::new();
        for i in 0..items.GetCount()? {
            let name = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            paths.push(PathBuf::from(OsString::from_wide(name.as_wide())));
            CoTaskMemFree(Some(name.0.cast()));
        }
        Ok(paths)
    }
}
pub fn dropped(w: WPARAM) -> Vec<PathBuf> {
    unsafe {
        let h = HDROP(w.0 as _);
        let mut paths = Vec::new();
        for i in 0..DragQueryFileW(h, u32::MAX, None) {
            let n = DragQueryFileW(h, i, None) as usize;
            let mut buf = vec![0u16; n + 1];
            DragQueryFileW(h, i, Some(&mut buf));
            paths.push(PathBuf::from(OsString::from_wide(&buf[..n])))
        }
        DragFinish(h);
        paths
    }
}
pub fn open_defaults(hwnd: HWND) -> bool {
    unsafe {
        let uri = w!("ms-settings:defaultapps?registeredAppUser=LumaView");
        (ShellExecuteW(hwnd, w!("open"), uri, None, None, SW_SHOWNORMAL).0 as isize) > 32
    }
}
pub fn cursor_point(hwnd: HWND, scale: f32) -> Option<(f32, f32)> {
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool() {
            return Some((pt.x as f32 / scale, pt.y as f32 / scale));
        }
    }
    None
}

pub fn mark_fullscreen(hwnd: HWND, full: bool) {
    // Let Explorer manage taskbar stacking. No global taskbar setting or
    // permanent topmost window, so Alt+Tab and other screens work normally.
    unsafe {
        if let Ok(taskbar) =
            CoCreateInstance::<_, ITaskbarList2>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        {
            if taskbar.HrInit().is_ok() {
                let _ = taskbar.MarkFullscreenWindow(hwnd, full);
            }
        }
    }
}
unsafe fn fill_monitor(hwnd: HWND, r: RECT, activate: bool) -> Result<()> {
    let mut flags = SWP_FRAMECHANGED | SWP_NOOWNERZORDER | SWP_NOCOPYBITS;
    if !activate {
        flags |= SWP_NOZORDER | SWP_NOACTIVATE;
    }
    SetWindowPos(
        hwnd,
        HWND_TOP,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        flags,
    )
}

// Scope the native zoom animation override to this one window, and keep it
// active until both the frame and the mpv child have their final geometry.
pub struct FrameChange(HWND);
impl FrameChange {
    pub fn begin(hwnd: HWND) -> Self {
        REFRAMING.set(true);
        unsafe {
            let off = 1u32;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&off as *const u32).cast(),
                size_of::<u32>() as _,
            );
        }
        Self(hwnd)
    }
}
impl Drop for FrameChange {
    fn drop(&mut self) {
        REFRAMING.set(false);
        unsafe {
            let off = 0u32;
            let _ = DwmSetWindowAttribute(
                self.0,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&off as *const u32).cast(),
                size_of::<u32>() as _,
            );
        }
    }
}

pub fn fullscreen(hwnd: HWND, old: &mut Option<WINDOWPLACEMENT>) -> Result<()> {
    unsafe {
        if let Some(saved) = old.as_ref() {
            // Restore the maximize bit before the placement. Otherwise Windows
            // visits rcNormalPosition on the way back to a maximized window.
            let mut style = WS_VISIBLE | WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
            if saved.showCmd == SW_SHOWMAXIMIZED.0 as u32 {
                style |= WS_MAXIMIZE;
            }
            let previous = SetWindowLongW(hwnd, GWL_STYLE, style.0 as i32);
            if let Err(e) = SetWindowPlacement(hwnd, saved) {
                SetWindowLongW(hwnd, GWL_STYLE, previous);
                return Err(e);
            }
            *old = None;
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOCOPYBITS,
            )
        } else {
            let mut state = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            GetWindowPlacement(hwnd, &mut state)?;
            let r = screen(hwnd).rcMonitor;
            // Change the style and go straight to the monitor. SW_RESTORE
            // would momentarily shrink a maximized window to its normal size.
            let style = SetWindowLongW(
                hwnd,
                GWL_STYLE,
                (WS_VISIBLE | WS_POPUP | WS_CLIPCHILDREN).0 as i32,
            );
            if let Err(err) = fill_monitor(hwnd, r, true) {
                SetWindowLongW(hwnd, GWL_STYLE, style);
                let _ = SetWindowPlacement(hwnd, &state);
                return Err(err);
            }
            *old = Some(state);
            Ok(())
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct VideoBounds {
    pub media: Rect,
    pub visible: Rect,
    pub scale: f32,
    pub dock: Option<Rect>,
    pub arrow: Option<Rect>,
}

// mpv embeds its own child in the surface. Clip the surface with a second
// window so transient controls never resize, rescale or recenter the video.
pub struct VideoHost {
    clip: HWND,
    pub surface: HWND,
}
impl VideoHost {
    unsafe fn create(main: HWND, instance: HINSTANCE, w: i32, h: i32, dpi: i32) -> Result<Self> {
        let top = model::TITLE_H as i32 * dpi / 96;
        let height = (h - top).max(1);
        let style = WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WINDOW_STYLE(4);
        let clip = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!(""),
            style,
            0,
            top,
            w,
            height,
            main,
            None,
            instance,
            None,
        )?;
        let surface = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!(""),
            style | WS_VISIBLE,
            0,
            0,
            w,
            height,
            clip,
            None,
            instance,
            None,
        )?;
        Ok(Self { clip, surface })
    }

    pub fn locate(&self, bounds: Option<VideoBounds>, previous: Option<VideoBounds>) {
        unsafe {
            let Some(VideoBounds {
                media,
                visible,
                scale,
                dock,
                arrow,
            }) = bounds
            else {
                let _ = ShowWindow(self.clip, SW_HIDE);
                return;
            };
            let px = |x: f32| (x * scale).round() as i32;
            let x = px(visible.x);
            let y = px(visible.y);
            let width = px(visible.x + visible.w) - x;
            let height = px(visible.y + visible.h) - y;
            // Native video covers the main canvas except for the exact
            // outlines of visible controls. Never resize it for a hover.
            if dock.is_some() || arrow.is_some() {
                let region = CreateRectRgn(0, 0, width, height);
                let mut ok = !region.is_invalid();
                for (r, radius) in dock
                    .map(|r| (r, model::DOCK_RADIUS))
                    .into_iter()
                    .chain(arrow.map(|r| (r, r.h / 2.)))
                {
                    let diameter = px(2. * radius);
                    let hole = CreateRoundRectRgn(
                        px(r.x) - x,
                        px(r.y) - y,
                        px(r.x + r.w) - x + 1,
                        px(r.y + r.h) - y + 1,
                        diameter,
                        diameter,
                    );
                    ok = ok
                        && !hole.is_invalid()
                        && CombineRgn(region, region, hole, RGN_DIFF).0 != 0;
                    if !hole.is_invalid() {
                        let _ = DeleteObject(hole);
                    }
                }
                // Windows takes ownership only on success.
                if !ok || SetWindowRgn(self.clip, region, true) == 0 {
                    if !region.is_invalid() {
                        let _ = DeleteObject(region);
                    }
                    let fallback = CreateRectRgn(0, 0, width, dock.map_or(height, |r| px(r.y) - y));
                    if !fallback.is_invalid() && SetWindowRgn(self.clip, fallback, true) == 0 {
                        let _ = DeleteObject(fallback);
                    }
                }
            } else if previous.is_none_or(|old| old.dock.is_some() || old.arrow.is_some()) {
                SetWindowRgn(self.clip, HRGN::default(), true);
            }
            if previous.is_some_and(|old| {
                old.media == media && old.visible == visible && old.scale == scale
            }) {
                return;
            }
            let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOCOPYBITS;
            let _ = SetWindowPos(
                self.surface,
                None,
                px(media.x) - x,
                px(media.y) - y,
                px(media.w),
                px(media.h),
                flags,
            );
            let _ = SetWindowPos(self.clip, None, x, y, width, height, flags | SWP_SHOWWINDOW);
        }
    }
}
pub fn theme(hwnd: HWND, light: bool) {
    let dark = u32::from(!light);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const u32).cast(),
            4,
        );
    }
}
pub fn grab(held: bool, dpi: f32) -> Option<HCURSOR> {
    unsafe {
        let size = (32. * dpi).round() as i32;
        let module: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        LoadImageW(
            module,
            PCWSTR(if held { 103 } else { 102 } as _),
            IMAGE_CURSOR,
            size,
            size,
            LR_SHARED,
        )
        .map(|h| HCURSOR(h.0))
        .or_else(|_| LoadCursorW(None, if held { IDC_SIZEALL } else { IDC_HAND }))
        .ok()
    }
}
pub fn run() -> Result<()> {
    let background = std::env::args_os().nth(1).is_some_and(|s| s == "--tray");
    let args: Vec<_> = std::env::args_os()
        .skip(if background { 2 } else { 1 })
        .filter_map(|s| std::path::absolute(s).ok())
        .collect();
    let Some(_instance) = crate::tray::instance(&args, background)? else {
        return Ok(());
    };
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let icon = |size| {
            LoadImageW(
                instance,
                PCWSTR(101 as _),
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            )
            .map(|h| HICON(h.0))
            .unwrap_or_default()
        };
        let class = w!("LumaView.Main");
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            hInstance: instance,
            lpfnWndProc: Some(proc),
            lpszClassName: class,
            hIcon: icon(48),
            // Match the fullscreen canvas when the compositor allocates a
            // larger backing surface before the next Direct2D presentation.
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let work = screen(HWND::default()).rcWork;
        let (w, h) = (work.right - work.left, work.bottom - work.top);
        let dpi = GetDpiForSystem() as i32;
        let width = (model::START_W * dpi / 96).min(w * 4 / 5);
        let height = (model::START_H * dpi / 96).min(h * 4 / 5);
        let main = CreateWindowExW(
            WS_EX_ACCEPTFILES,
            class,
            w!("映格 LumaView"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            work.left + (w - width) / 2,
            work.top + (h - height) / 2,
            width,
            height,
            None,
            None,
            instance,
            None,
        )?;
        let host = VideoHost::create(main, instance, width, height, dpi)?;
        let dark = 1u32;
        let _ = DwmSetWindowAttribute(
            main,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const u32).cast(),
            4,
        );
        let _ = SendMessageW(
            main,
            WM_SETICON,
            WPARAM(ICON_SMALL as usize),
            LPARAM(icon(24).0 as _),
        );
        let _ = SetWindowPos(
            main,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        DragAcceptFiles(main, true);
        let mut app = App::new(main, host);
        if !args.is_empty() {
            app.open(args)
        }
        APP.with_borrow_mut(|a| *a = Some(app));
        crate::tray::install(main);
        crate::wallpaper::restore();
        if !background {
            let _ = ShowWindow(main, SW_SHOWNORMAL);
            let _ = UpdateWindow(main);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if (matches!(msg.message, WM_KEYDOWN | WM_KEYUP)
                && APP.with_borrow(|app| app.as_ref().is_some_and(App::popup_open)))
                || crate::editor::shortcut(&msg)
            {
                dispatch(msg.message, msg.wParam, msg.lParam);
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        crate::wallpaper::shutdown();
        APP.with_borrow_mut(|s| *s = None);
        CoUninitialize();
        Ok(())
    }
}

pub fn save_dialog(hwnd: HWND, path: &std::path::Path) -> Result<Option<PathBuf>> {
    unsafe {
        let dlg: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dlg.SetOptions(
            dlg.GetOptions()?
                | FOS_FORCEFILESYSTEM
                | FOS_OVERWRITEPROMPT
                | FOS_NOCHANGEDIR
                | FOS_PATHMUSTEXIST
                | FOS_DONTADDTORECENT,
        )?;
        dlg.SetTitle(w!("另存文本文档"))?;
        dlg.SetFileTypes(&[
            COMDLG_FILTERSPEC {
                pszName: w!("所有文件"),
                pszSpec: w!("*.*"),
            },
            COMDLG_FILTERSPEC {
                pszName: w!("文本文档"),
                pszSpec: w!("*.txt"),
            },
            COMDLG_FILTERSPEC {
                pszName: w!("Markdown"),
                pszSpec: w!("*.md"),
            },
        ])?;
        if let Some(parent) = path.parent() {
            if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(parent.as_os_str()),
                None,
            ) {
                let _ = dlg.SetFolder(&folder);
            }
        }
        dlg.SetDefaultExtension(&HSTRING::from(
            path.extension()
                .unwrap_or_else(|| std::ffi::OsStr::new("txt")),
        ))?;
        dlg.SetFileName(&HSTRING::from(path.file_name().unwrap_or_default()))?;
        if dlg.Show(hwnd).is_err() {
            return Ok(None);
        }
        let name = dlg.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(OsString::from_wide(name.as_wide()));
        CoTaskMemFree(Some(name.0.cast()));
        Ok(Some(path))
    }
}
