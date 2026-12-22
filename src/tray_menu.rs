use super::{sq, NIGHT};
use crate::{
    model::Rect as R,
    paint::{Layer, LATIN, LEFT, RIGHT},
    tray, wallpaper,
};
use std::cell::{Cell, RefCell};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const W: f32 = 232.;
const START: f32 = 22.;
const END: f32 = W - START;
const SLIDE: usize = 3;
const MUTE: usize = 2;
const STOP: usize = 4;
const EXIT: usize = 5;
thread_local! {
 static MENU:RefCell<Option<Menu>>=const{RefCell::new(None)};
 static LAST:Cell<u8>=const{Cell::new(20)};
}
const HIDE_TIMER: usize = 51;
struct Menu {
    origin: POINT,
    entered: bool,
    hiding: bool,
    owner: HWND,
    hwnd: HWND,
    layer: Layer,
    d: f32,
    live: bool,
    startup: bool,
    startup_error: bool,
    hot: Option<usize>,
    pressed: Option<usize>,
    dirty: bool,
    failed: bool,
}
fn height(live: bool) -> f32 {
    if live {
        217.
    } else {
        184.
    }
}
fn slider(x: f32) -> u8 {
    (((x - START) / (END - START)).clamp(0., 1.) * 100.).round() as u8
}
fn hit(x: f32, y: f32, live: bool) -> Option<usize> {
    if !(5. ..W - 5.).contains(&x) {
        return None;
    }
    match y {
        5. ..37. => Some(0),
        37. ..69. => Some(1),
        77. ..109. => Some(MUTE),
        109. ..137. => Some(SLIDE),
        137. ..170. if live => Some(STOP),
        _ if (height(live) - 37. ..height(live) - 5.).contains(&y) => Some(EXIT),
        _ => None,
    }
}
impl Menu {
    unsafe fn paint(&self) -> Result<()> {
        let p = NIGHT;
        let h = height(self.live);
        let v = wallpaper::volume();
        self.layer.present(self.hwnd, |c| {
            c.round(R::new(0., 0., W, h), 11., p.panel);
            c.border(R::new(0.5, 0.5, W - 1., h - 1.), 11., p.rule);
            for y in [73., h - 41.] {
                c.block(R::new(13., y, W - 26., 1.), p.rule)
            }
            for (id, y, glyph, label) in [
                (0, 5., '\u{e8e5}', "打开 LumaView"),
                (
                    1,
                    37.,
                    '\u{e7e8}',
                    if self.startup_error {
                        "自启设置失败"
                    } else {
                        "开机自启"
                    },
                ),
                (
                    MUTE,
                    77.,
                    if v == 0 { '\u{e74f}' } else { '\u{e767}' },
                    if self.failed {
                        "音量未保存"
                    } else {
                        "壁纸音量"
                    },
                ),
                (STOP, 137., '\u{e71a}', "停止动态壁纸"),
                (EXIT, h - 37., '\u{e8bb}', "退出 LumaView"),
            ] {
                if id == STOP && !self.live {
                    continue;
                }
                let over = self.hot == Some(id);
                if over {
                    c.round(
                        R::new(5., y + 1., W - 10., 30.),
                        7.,
                        if self.pressed == Some(id) {
                            p.down
                        } else {
                            p.selected
                        },
                    );
                }
                c.icon(
                    glyph,
                    sq(23., y + 16., 22.),
                    15.,
                    if over || id == MUTE {
                        p.accent
                    } else {
                        p.muted
                    },
                );
                c.text(
                    label,
                    R::new(43., y, W - 58., 32.),
                    13.,
                    LEFT,
                    if over { p.accent } else { p.ink },
                );
                if id == 1 && self.startup {
                    c.icon('\u{e73e}', sq(W - 24., y + 16., 20.), 13., p.accent);
                }
                if id == MUTE {
                    c.text(
                        &format!("{v}%"),
                        R::new(W - 72., y, 54., 32.),
                        13.,
                        RIGHT | LATIN,
                        p.accent,
                    );
                }
            }
            let x = START + (END - START) * v as f32 / 100.;
            let over = self.hot == Some(SLIDE) || self.pressed == Some(SLIDE);
            c.round(R::new(START, 120., END - START, 4.), 2., p.track);
            if v > 0 {
                c.round(R::new(START, 120., x - START, 4.), 2., p.accent)
            }
            if over {
                c.dot(x, 122., 10., p.selected)
            }
            c.dot(x, 122., if over { 6. } else { 5. }, p.accent);
        })
    }
    fn adjust(&mut self, v: u8) {
        if v != wallpaper::volume() {
            if v == 0 {
                LAST.set(wallpaper::volume())
            }
            wallpaper::preview_volume(v);
            self.dirty = true;
        }
    }
    fn save(&mut self) {
        if self.dirty {
            self.failed = wallpaper::save_volume().is_err();
            self.dirty = self.failed;
        }
    }
    unsafe fn activate(&mut self, id: usize) {
        match id {
            1 => {
                if tray::toggle().is_ok() {
                    self.startup_error = false;
                    self.startup = tray::startup()
                } else {
                    self.startup_error = true;
                }
            }
            MUTE => {
                self.adjust(if wallpaper::volume() == 0 {
                    LAST.get()
                } else {
                    0
                });
                self.save()
            }
            SLIDE => {}
            _ => {
                let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(id + 1), LPARAM(0));
            }
        }
    }
    unsafe fn input(&mut self, msg: u32, w: WPARAM, l: LPARAM) {
        let (x, y) = crate::shell::point(l);
        let (x, y) = (x as f32 / self.d, y as f32 / self.d);
        let target = hit(x, y, self.live);
        let inside = (0. ..W).contains(&x) && (0. ..height(self.live)).contains(&y);
        let dragging = self.pressed.is_some() && msg != WM_LBUTTONUP;
        self.entered |= inside && msg != WM_KEYDOWN && msg != WM_MOUSEWHEEL;
        let near_icon = !self.entered
            && (x - self.origin.x as f32 / self.d).abs() < 15.
            && (y - self.origin.y as f32 / self.d).abs() < 15.;
        if inside || dragging || near_icon || matches!(msg, WM_KEYDOWN | WM_MOUSEWHEEL) {
            if self.hiding {
                let _ = KillTimer(self.hwnd, HIDE_TIMER);
                self.hiding = false;
            }
        } else if !self.hiding {
            self.hiding = SetTimer(
                self.hwnd,
                HIDE_TIMER,
                if self.entered { 500 } else { 950 },
                None,
            ) != 0;
        }
        match msg {
            WM_LBUTTONDOWN => {
                if !inside {
                    let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    return;
                }
                self.pressed = target;
                self.hot = target;
                if target == Some(SLIDE) {
                    self.adjust(slider(x))
                }
            }
            WM_MOUSEMOVE => {
                if self.pressed == Some(SLIDE) {
                    self.adjust(slider(x))
                } else if target == self.hot {
                    return;
                } else {
                    self.hot = target
                }
            }
            WM_LBUTTONUP => {
                let pressed = self.pressed.take();
                if pressed == Some(SLIDE) {
                    self.adjust(slider(x));
                    self.save()
                } else if let Some(id) = target.filter(|_| pressed == target) {
                    self.activate(id)
                }
                self.hot = target;
            }
            WM_KEYDOWN | WM_MOUSEWHEEL => {
                let key = VIRTUAL_KEY(w.0 as u16);
                if msg == WM_MOUSEWHEEL || matches!(key, VK_LEFT | VK_RIGHT) {
                    let plus = if msg == WM_MOUSEWHEEL {
                        (w.0 >> 16) as i16 > 0
                    } else {
                        key == VK_RIGHT
                    };
                    let v = wallpaper::volume();
                    self.adjust(if plus {
                        v.saturating_add(1).min(100)
                    } else {
                        v.saturating_sub(1)
                    });
                    self.save();
                    self.hot = Some(SLIDE);
                } else if matches!(key, VK_UP | VK_DOWN) {
                    let mut i = self.hot.unwrap_or(if key == VK_DOWN { EXIT } else { 0 });
                    loop {
                        i = (i + if key == VK_DOWN { 1 } else { 5 }) % 6;
                        if i != STOP || self.live {
                            break;
                        }
                    }
                    self.hot = Some(i);
                } else if matches!(key, VK_RETURN | VK_SPACE) {
                    if let Some(id) = self.hot {
                        self.activate(id)
                    }
                } else if key == VK_ESCAPE {
                    let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            _ => return,
        }
        let _ = self.paint();
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_KEYDOWN | WM_MOUSEWHEEL => MENU
            .with_borrow_mut(|m| {
                if let Some(menu) = m.as_mut() {
                    menu.input(msg, w, l)
                }
            }),
        WM_TIMER if w.0 == HIDE_TIMER => {
            let _ = KillTimer(h, HIDE_TIMER);
            if MENU.with_borrow(|m| {
                m.as_ref()
                    .is_some_and(|menu| menu.hiding && menu.pressed.is_none())
            }) {
                let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        WM_CLOSE => {
            let old = MENU.with_borrow_mut(|m| m.take());
            if let Some(mut menu) = old {
                menu.save();
                if GetCapture() == h {
                    let _ = ReleaseCapture();
                }
                let _ = DestroyWindow(h);
                match w.0 {
                    1 => tray::show(menu.owner),
                    5 => wallpaper::stop(),
                    6 => {
                        let _ = PostMessageW(menu.owner, tray::QUIT, WPARAM(0), LPARAM(0));
                    }
                    _ => {}
                }
            }
        }
        WM_RBUTTONDOWN | WM_CANCELMODE | WM_CAPTURECHANGED => {
            let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        WM_ACTIVATE if w.0 & 65535 == 0 => {
            let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    LRESULT(0)
}
pub(crate) unsafe fn open(owner: HWND) -> Result<()> {
    if let Some(h) = MENU.with_borrow(|m| m.as_ref().map(|v| v.hwnd)) {
        let _ = SendMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
        return Ok(());
    }
    let class = w!("LumaView.TrayMenu");
    let instance: HINSTANCE = GetModuleHandleW(None)?.into();
    static REGISTER: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    REGISTER.get_or_init(|| {
        RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(proc),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
            ..Default::default()
        })
    });
    let mut pt = POINT::default();
    GetCursorPos(&mut pt)?;
    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(mon, &mut info).ok()?;
    let b = info.rcWork;
    let (mut dx, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let d = dx as f32 / 96.;
    let live = wallpaper::running();
    let (width, height) = ((W * d).ceil() as i32, (height(live) * d).ceil() as i32);
    let gap = (6. * d) as i32;
    let x = (pt.x - width / 2)
        .max(b.left + gap)
        .min(b.right - width - gap);
    let y = if pt.y - height - gap < b.top {
        pt.y + gap
    } else {
        pt.y - height - gap
    }
    .min(b.bottom - height - gap)
    .max(b.top + gap);
    let layer = Layer::popup(owner, width, height, d)?;
    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
        class,
        w!("LumaView"),
        WS_POPUP,
        x,
        y,
        width,
        height,
        None,
        None,
        instance,
        None,
    )?;
    let menu = Menu {
        origin: POINT {
            x: pt.x - x,
            y: pt.y - y,
        },
        entered: false,
        hiding: false,
        owner,
        hwnd,
        layer,
        d,
        live,
        startup: tray::startup(),
        startup_error: false,
        pressed: None,
        hot: None,
        dirty: false,
        failed: false,
    };
    if let Err(e) = menu.paint() {
        let _ = DestroyWindow(hwnd);
        return Err(e);
    }
    MENU.with_borrow_mut(|m| *m = Some(menu));
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    SetCapture(hwnd);
    Ok(())
}
#[test]
fn tray_targets() {
    assert_eq!(slider(-20.), 0);
    assert_eq!(slider(W / 2.), 50);
    assert_eq!(slider(400.), 100);
    for live in [false, true] {
        assert_eq!(hit(25., 122., live), Some(SLIDE));
        assert_eq!(hit(20., height(live) - 20., live), Some(EXIT));
    }
    assert_eq!(hit(25., 150., true), Some(STOP));
}
