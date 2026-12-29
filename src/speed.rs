//! An owned, non-activating popup sits above mpv's video child and may extend
//! outside the viewer. The owner retains keyboard focus and mouse capture.
use super::*;
use std::sync::OnceLock;
use windows::{
    core::{w, Result},
    Win32::{
        Graphics::Gdi::{
            ClientToScreen, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint,
            SetWindowRgn, ValidateRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        },
        System::LibraryLoader::GetModuleHandleW,
    },
};

pub(super) const WIDTH: f32 = 92.;
pub(super) const PAD: f32 = 5.;
pub(super) const ROW: f32 = 32.;
pub(super) const HEIGHT: f32 = PAD * 2. + ROW * SPEEDS.len() as f32;

fn origin(center: i32, length: i32, lo: i32, hi: i32) -> i32 {
    (center - length / 2).clamp(lo, (hi - length).max(lo))
}

fn row_at(x: f32, y: f32) -> Option<usize> {
    if !(0. ..WIDTH).contains(&x) || !(PAD..HEIGHT - PAD).contains(&y) {
        return None;
    }
    Some(((y - PAD) / ROW) as usize)
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as _),
        WM_PAINT => {
            let _ = ValidateRect(hwnd, None);
            if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
                let _ = PostMessageW(owner, shell::POPUP_PAINT, WPARAM(hwnd.0 as _), LPARAM(0));
            }
            LRESULT(0)
        }
        // If the owner has no foreground capture, route client events sent
        // directly to this popup through the same hit testing as other events.
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_RBUTTONDOWN => {
            if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
                let (x, y) = shell::point(l);
                let mut pt = POINT { x, y };
                if ClientToScreen(hwnd, &mut pt).as_bool()
                    && ScreenToClient(owner, &mut pt).as_bool()
                {
                    let mapped = (pt.x as u16 as u32) | ((pt.y as u16 as u32) << 16);
                    let _ = PostMessageW(owner, msg, w, LPARAM(mapped as _));
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

pub(super) struct Menu {
    pub rows: Vec<context::Row>,
    pub hwnd: HWND,
    pub canvas: Canvas,
    pub hover: Option<usize>,
    pub selected: usize,
    pub pressed: Option<usize>,
    keyboard_focus: bool,
    top_left: (i32, i32),
    scale: f32,
}
impl Menu {
    pub(super) fn new(
        app: &mut App,
        anchor: Rect,
        d: f32,
        full: bool,
        selected: usize,
        keyboard: bool,
        rows: Vec<context::Row>,
    ) -> Result<Self> {
        unsafe {
            let owner = app.hwnd;
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let context = !rows.is_empty();
            let class = if context {
                w!("LumaView.Context")
            } else {
                w!("LumaView.Speed")
            };
            static REGISTER: OnceLock<u16> = OnceLock::new();
            static CONTEXT: OnceLock<u16> = OnceLock::new();
            (if context { &CONTEXT } else { &REGISTER }).get_or_init(|| {
                RegisterClassW(&WNDCLASSW {
                    style: CS_DROPSHADOW,
                    hInstance: instance,
                    lpfnWndProc: Some(popup_proc),
                    lpszClassName: class,
                    hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
                    ..Default::default()
                })
            });
            let px = |n: f32| (n * d).round() as i32;
            let mut owner_pos = POINT::default();
            ClientToScreen(owner, &mut owner_pos).ok()?;
            let center = POINT {
                x: owner_pos.x + px(anchor.cx()),
                y: owner_pos.y + px(anchor.cy()),
            };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as _,
                ..Default::default()
            };
            GetMonitorInfoW(
                MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST),
                &mut info,
            )
            .ok()?;
            let bounds = if full { info.rcMonitor } else { info.rcWork };
            let (width, height) = if let Some(last) = rows.last() {
                (px(context::WIDTH), px(last.top + ROW + PAD))
            } else {
                (px(WIDTH), px(HEIGHT))
            };
            let gap = px(6.);
            let center = if rows.first().is_some_and(context::Row::is_dock_item) {
                POINT {
                    x: center.x,
                    y: center.y - height / 2 - gap,
                }
            } else if context {
                POINT {
                    x: center.x + width / 2,
                    y: center.y + height / 2,
                }
            } else {
                center
            };
            let x = origin(center.x, width, bounds.left + gap, bounds.right - gap);
            let y = origin(center.y, height, bounds.top + gap, bounds.bottom - gap);
            // The file menu and extension pages share one hidden popup, with
            // its DirectWrite font cache intact. Speed/editor menus stay separate.
            if context && !rows[0].is_dock_item() {
                if let Some(mut m) = app.spare_menu.take() {
                    if m.scale == d && m.canvas.resize(width as _, height as _, d * 96.).is_ok() {
                        let hwnd = m.hwnd;
                        SetWindowPos(
                            hwnd,
                            None,
                            x,
                            y,
                            width,
                            height,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        )?;
                        let round =
                            CreateRoundRectRgn(0, 0, width + 1, height + 1, px(23.), px(23.));
                        if !round.is_invalid() && SetWindowRgn(hwnd, round, false) == 0 {
                            let _ = DeleteObject(round);
                        }
                        m.rows = rows;
                        m.top_left = (x - owner_pos.x, y - owner_pos.y);
                        m.selected = selected;
                        m.hover = keyboard.then_some(selected);
                        m.pressed = None;
                        m.keyboard_focus = keyboard;
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        SetCapture(owner);
                        return Ok(m);
                    }
                }
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                if context {
                    match rows[0].cmd {
                        context::Command::SaveAs(_) => w!("保存选项"),
                        context::Command::Encoding(_) => w!("选择编码"),
                        context::Command::Subtitle(_) => w!("字幕设置"),
                        _ => w!("文件菜单"),
                    }
                } else {
                    w!("播放速度")
                },
                WS_POPUP,
                x,
                y,
                width,
                height,
                owner,
                None,
                instance,
                None,
            )?;
            let round = CreateRoundRectRgn(0, 0, width + 1, height + 1, px(23.), px(23.));
            if !round.is_invalid() && SetWindowRgn(hwnd, round, false) == 0 {
                let _ = DeleteObject(round);
            }
            let canvas = match Canvas::new(hwnd, width as u32, height as u32, d * 96.) {
                Ok(c) => c,
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    return Err(e);
                }
            };
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetCapture(owner);
            Ok(Self {
                rows,
                hwnd,
                canvas,
                scale: d,
                top_left: (x - owner_pos.x, y - owner_pos.y),
                selected,
                hover: keyboard.then_some(selected),
                pressed: None,
                keyboard_focus: keyboard,
            })
        }
    }

    pub(super) fn subtitle_top(&self) -> Option<f32> {
        self.rows
            .first()
            .filter(|r| matches!(r.cmd, context::Command::Subtitle(_)))
            .map(|_| self.top_left.1 as f32 / self.scale)
    }

    fn hit(&self, l: LPARAM) -> Option<usize> {
        let (x, y) = shell::point(l);
        let x = (x - self.top_left.0) as f32 / self.scale;
        let y = (y - self.top_left.1) as f32 / self.scale;
        if self.rows.is_empty() {
            row_at(x, y)
        } else if (PAD..context::WIDTH - PAD).contains(&x) {
            self.rows
                .iter()
                .position(|r| (r.top..r.top + ROW).contains(&y))
        } else {
            None
        }
    }
    pub fn last(&self) -> usize {
        if self.rows.is_empty() {
            SPEEDS.len() - 1
        } else {
            self.rows.len() - 1
        }
    }
    fn step(&self, delta: isize) -> usize {
        self.hover
            .unwrap_or(self.selected)
            .saturating_add_signed(delta)
            .min(self.last())
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

impl App {
    pub(super) fn dock_popup(&mut self, action: Action, rows: Vec<context::Row>, selected: usize) {
        let (x, y) = self
            .hits
            .iter()
            .find(|h| h.action == action)
            .map(|h| (h.rect.cx(), h.rect.y))
            .unwrap_or((self.w * 0.5, self.h - 54.));
        self.tip = false;
        match Menu::new(
            self,
            Rect::new(x, y, 0., 0.),
            self.d,
            self.full(),
            selected,
            self.focus == action,
            rows,
        ) {
            Ok(menu) => {
                self.popup = Some(menu);
                self.paint_popup();
                self.redraw();
            }
            Err(_) => self.hint("无法打开菜单"),
        }
    }

    pub(super) fn subtitle_menu_open(&self) -> bool {
        self.popup.as_ref().and_then(Menu::subtitle_top).is_some()
    }

    pub(super) fn open_subtitles(&mut self) {
        use context::{Command::Subtitle, Row};
        let mut rows = Vec::new();
        Row::push(
            &mut rows,
            Subtitle(SubtitleSwitch::Visibility),
            ' ',
            "显示字幕",
            "S",
            false,
        );
        Row::push(
            &mut rows,
            Subtitle(SubtitleSwitch::External),
            ' ',
            "自动加载外挂字幕",
            "Shift+S",
            false,
        );
        self.dock_popup(Action::Subtitles, rows, 0);
    }

    pub(super) fn toggle_subtitle(&mut self, which: SubtitleSwitch) {
        if !self.active() || self.kind != Kind::Movie || self.error.is_some() {
            return;
        }
        let mut prefs = self.opt.subtitles;
        let message = match which {
            SubtitleSwitch::Visibility => {
                prefs.visible = !prefs.visible;
                if prefs.visible {
                    "已开启字幕"
                } else {
                    "已隐藏字幕"
                }
            }
            SubtitleSwitch::External => {
                prefs.external = !prefs.external;
                if prefs.external {
                    "已开启自动加载外挂字幕"
                } else {
                    "已关闭外挂字幕"
                }
            }
        };
        self.opt.subtitles = prefs;
        self.send(Cmd::Subtitles(prefs));
        if prefs.save().is_err() {
            self.hint("字幕设置已生效，但无法保存");
        } else if !self.subtitle_menu_open() {
            self.hint(message);
        }
        if self.subtitle_menu_open() {
            self.paint_popup();
        }
        self.redraw();
    }

    pub(super) fn open_rates(&mut self) {
        if !self.timed() || self.error.is_some() {
            return;
        }
        let Some(anchor) = self
            .hits
            .iter()
            .find(|h| h.action == Action::Speed)
            .map(|h| h.rect)
        else {
            return;
        };
        let selected = SPEEDS
            .iter()
            .position(|&s| s == self.opt.speed)
            .unwrap_or(NORMAL_SPEED);
        self.tip = false;
        match Menu::new(
            self,
            anchor,
            self.d,
            self.full(),
            selected,
            self.focus == Action::Speed,
            vec![],
        ) {
            Ok(menu) => {
                self.popup = Some(menu);
                self.paint_popup();
                trace("speed menu open");
                self.redraw();
            }
            Err(e) => {
                trace(&format!("speed menu unavailable {e}"));
                self.hint("无法打开倍速菜单");
            }
        }
    }

    pub(super) fn dismiss_popup(&mut self) {
        if let Some(menu) = self.popup.take() {
            unsafe {
                if GetCapture() == self.hwnd {
                    let _ = ReleaseCapture();
                }
            }
            let context = !menu.rows.is_empty();
            if context && !menu.rows[0].is_dock_item() {
                unsafe {
                    let _ = ShowWindow(menu.hwnd, SW_HIDE);
                }
                self.spare_menu = Some(menu);
            }
            self.tip = false;
            self.last_move = Instant::now();
            if self.window_tools() && self.tools.dock.is_some() {
                self.reveal_window_tools();
            }
            if self.edge_controls() {
                self.overlay.input(self.mouse, self.last_move);
            }
            self.timer();
            self.redraw();
            trace(if context {
                "context menu closed"
            } else {
                "speed menu closed"
            });
        }
    }

    fn choose_popup(&mut self, index: usize) {
        if let Some(row) = self.popup.as_ref().and_then(|m| m.rows.get(index)) {
            let cmd = row.cmd;
            // Keep both switches available and show the resulting track immediately.
            if !matches!(cmd, context::Command::Subtitle(_)) {
                self.dismiss_popup();
            } else if let Some(menu) = self.popup.as_mut() {
                menu.pressed = None;
                menu.selected = index;
            }
            self.run_context(cmd);
            return;
        }
        self.opt.speed = SPEEDS[index];
        self.send(Cmd::Speed(self.opt.speed));
        trace(&format!("speed selected {}", self.opt.speed));
        self.dismiss_popup();
    }

    // Return true for events consumed by the menu. Playback notifications and
    // paints continue while it is open. Dismissing never toggles pause.
    pub(super) fn popup_event(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> bool {
        let Some(menu) = self.popup.as_mut() else {
            return false;
        };
        match msg {
            shell::POPUP_PAINT => {
                if menu.hwnd.0 as usize == w.0 {
                    self.paint_popup();
                }
            }
            WM_MOUSEMOVE => {
                let row = menu.hit(l);
                // A captured move outside the popup (including synthetic
                // moves from Windows) must not reset the keyboard choice.
                if menu.keyboard_focus && row.is_none() {
                    return true;
                }
                menu.keyboard_focus = false;
                if menu.hover != row {
                    menu.hover = row;
                    self.paint_popup();
                    self.cursor();
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                menu.keyboard_focus = false;
                menu.pressed = menu.hit(l);
                if menu.pressed.is_none() {
                    self.dismiss_popup();
                } else {
                    menu.hover = menu.pressed;
                    self.paint_popup();
                }
            }
            WM_LBUTTONUP => {
                let hit = menu.hit(l);
                if let Some(index) = hit.filter(|_| menu.pressed == hit) {
                    self.choose_popup(index);
                } else {
                    menu.pressed = None;
                    self.paint_popup();
                }
            }
            WM_MOUSEWHEEL => {
                menu.hover = Some(menu.step(if (w.0 >> 16) as i16 > 0 { -1 } else { 1 }));
                self.paint_popup();
            }
            WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) {
                VK_ESCAPE => self.dismiss_popup(),
                VK_S if menu.subtitle_top().is_some() => {
                    if l.0 & (1 << 30) == 0 && unsafe { GetKeyState(VK_CONTROL.0 as _) } >= 0 {
                        self.choose_popup(usize::from(unsafe { GetKeyState(VK_SHIFT.0 as _) } < 0));
                    }
                }
                VK_RETURN | VK_SPACE => {
                    if l.0 & (1 << 30) == 0 {
                        let i = menu.hover.unwrap_or(menu.selected);
                        self.choose_popup(i);
                    }
                }
                VK_1 | VK_NUMPAD1 if menu.rows.is_empty() => self.choose_popup(NORMAL_SPEED),
                k @ (VK_UP | VK_DOWN | VK_HOME | VK_END) => {
                    menu.keyboard_focus = true;
                    menu.hover = Some(match k {
                        VK_HOME => 0,
                        VK_END => menu.last(),
                        VK_UP => menu.step(-1),
                        _ if menu.hover.is_none() && !menu.rows.is_empty() => 0,
                        _ => menu.step(1),
                    });
                    self.paint_popup();
                }
                _ if !menu.rows.is_empty() => {}
                _ => {
                    self.dismiss_popup();
                    return false;
                }
            },
            WM_RBUTTONDOWN => self.dismiss_popup(),
            WM_CAPTURECHANGED => {
                // The button's ReleaseCapture notification may already be in the
                // dispatch queue when the popup acquires capture on the owner.
                if unsafe { GetCapture() } != self.hwnd {
                    self.dismiss_popup();
                }
            }
            WM_CANCELMODE | WM_KILLFOCUS | WM_MOVE | WM_SIZE | WM_CLOSE | WM_DROPFILES => {
                self.dismiss_popup();
                return false;
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_around_normal() {
        assert_eq!(SPEEDS[NORMAL_SPEED], 1.);
        assert_eq!(SPEEDS, [2., 1.5, 1., 0.75, 0.5]);
        for (i, s) in SPEEDS.iter().enumerate() {
            assert_eq!(
                row_at(WIDTH / 2., HEIGHT / 2. + (i as f32 - 2.) * ROW),
                Some(i)
            );
            assert_eq!(
                SPEED_LABELS[i]
                    .trim_end_matches('×')
                    .parse::<f64>()
                    .unwrap(),
                *s
            );
        }
        assert_eq!(row_at(2., HEIGHT - PAD), None);
        assert_eq!(row_at(WIDTH, HEIGHT / 2.), None);
    }
    #[test]
    fn align_middle_and_keep_negative_monitors_in_bounds() {
        assert_eq!(origin(600, 170, 6, 1000), 515);
        assert_eq!(origin(985, 170, 6, 1000), 830);
        assert_eq!(origin(-1900, 92, -1914, -6), -1914);
        assert_eq!(origin(-18, 92, -1914, -6), -98);
    }
}
