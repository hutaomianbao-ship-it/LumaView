//! Text dialogs use the viewer palette and native modal focus/Tab handling.
use super::*;
use std::{cell::RefCell, path::Path};
use windows::{
    core::{w, Result},
    Win32::{
        Graphics::Gdi::*,
        System::{Com::CoTaskMemFree, LibraryLoader::GetModuleHandleW},
        UI::{
            Controls::{DRAWITEMSTRUCT, EM_SETSEL, ODS_FOCUS, ODS_SELECTED},
            Shell::{
                DefSubclassProc, FOLDERID_Documents, SHGetKnownFolderPath, SetWindowSubclass,
                KF_FLAG_DEFAULT,
            },
        },
    },
};

const INPUT: i32 = 101;
const BROWSE: i32 = 8;
const WIDTH: i32 = 438;
#[repr(C, align(4))]
struct Template(DLGTEMPLATE, [u16; 3]);

struct Dialog<'a> {
    palette: Palette,
    light: bool,
    scale: f32,
    title: &'a str,
    body: &'a str,
    buttons: &'a [(i32, &'a str)],
    file: RefCell<Option<String>>,
    font: HFONT,
    title_font: HFONT,
}
impl Drop for Dialog<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font);
            let _ = DeleteObject(self.title_font);
        }
    }
}
fn rgb(value: u32) -> COLORREF {
    COLORREF((value & 0xff00) | ((value & 255) << 16) | ((value >> 16) & 255))
}
unsafe fn fill(dc: HDC, r: &RECT, color: u32) {
    SetDCBrushColor(dc, rgb(color));
    FillRect(dc, r, HBRUSH(GetStockObject(DC_BRUSH).0));
}
unsafe fn rounded(dc: HDC, r: RECT, radius: i32, color: u32) {
    let old = SelectObject(dc, GetStockObject(DC_BRUSH));
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    SetDCBrushColor(dc, rgb(color));
    let _ = RoundRect(
        dc,
        r.left,
        r.top,
        r.right + 1,
        r.bottom + 1,
        radius * 2,
        radius * 2,
    );
    SelectObject(dc, pen);
    SelectObject(dc, old);
}
unsafe fn label(dc: HDC, txt: &str, mut r: RECT, font: HFONT, color: u32, flags: DRAW_TEXT_FORMAT) {
    let old = SelectObject(dc, font);
    SetTextColor(dc, rgb(color));
    SetBkMode(dc, TRANSPARENT);
    let mut wide: Vec<_> = txt.encode_utf16().collect();
    DrawTextW(dc, &mut wide, &mut r, flags | DT_NOPREFIX | DT_END_ELLIPSIS);
    SelectObject(dc, old);
}
unsafe extern "system" fn button_proc(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_MOUSEMOVE {
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as _,
            dwFlags: TME_LEAVE,
            hwndTrack: h,
            ..Default::default()
        };
        let _ = TrackMouseEvent(&mut track);
    }
    if matches!(msg, WM_MOUSEMOVE | shell::MOUSE_LEAVE) {
        let _ = InvalidateRect(h, None, false);
    }
    DefSubclassProc(h, msg, w, l)
}
impl Dialog<'_> {
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        }
    }
    fn height(&self) -> i32 {
        if self.file.borrow().is_some() {
            212
        } else {
            190
        }
    }
    unsafe fn init(&self, h: HWND) -> Result<()> {
        let owner = GetWindow(h, GW_OWNER)?;
        let mut r = RECT::default();
        GetWindowRect(owner, &mut r)?;
        let work = shell::screen(owner).rcWork;
        let (width, height) = (self.px(WIDTH), self.px(self.height()));
        let x =
            ((r.left + r.right - width) / 2).clamp(work.left, (work.right - width).max(work.left));
        let y =
            ((r.top + r.bottom - height) / 2).clamp(work.top, (work.bottom - height).max(work.top));
        SetWindowPos(h, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE)?;
        shell::theme(h, self.light);
        shell::window_corners(h, false, width as _, height as _, self.scale);
        SetWindowTextW(h, &HSTRING::from(self.title))?;
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let mut first = None;
        if let Some(name) = self.file.borrow().as_ref() {
            let edit = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("EDIT"),
                &HSTRING::from(name),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                self.px(33),
                self.px(97),
                self.px(WIDTH - 66),
                self.px(23),
                h,
                HMENU(INPUT as _),
                instance,
                None,
            )?;
            let _ = SendMessageW(edit, WM_SETFONT, WPARAM(self.font.0 as _), LPARAM(0));
            let stem = Path::new(name)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .encode_utf16()
                .count();
            let _ = SendMessageW(edit, EM_SETSEL, WPARAM(0), LPARAM(stem as _));
            first = Some(edit);
        }
        for (i, &(id, label)) in self.buttons.iter().enumerate() {
            let x = if id == BROWSE {
                22
            } else {
                WIDTH - 22 - 100 * (self.buttons.len() - i) as i32 + 8
            };
            let b = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                &HSTRING::from(label),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as _),
                self.px(x),
                self.px(self.height() - 55),
                self.px(92),
                self.px(34),
                h,
                HMENU(id as _),
                instance,
                None,
            )?;
            let _ = SetWindowSubclass(b, Some(button_proc), 1, 0);
            if id == IDOK.0 && first.is_none() {
                first = Some(b);
            }
        }
        if let Some(target) = first {
            let _ = SetFocus(target);
        }
        Ok(())
    }
    unsafe fn paint(&self, h: HWND) {
        let p = self.palette;
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        fill(dc, &self.rect(0, 0, WIDTH, self.height()), p.panel);
        rounded(dc, self.rect(22, 24, 4, 18), self.px(2), p.accent);
        label(
            dc,
            self.title,
            self.rect(36, 14, WIDTH - 58, 38),
            self.title_font,
            p.ink,
            DT_SINGLELINE | DT_VCENTER,
        );
        if self.file.borrow().is_some() {
            label(
                dc,
                self.body,
                self.rect(23, 52, WIDTH - 46, 28),
                self.font,
                p.muted,
                DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS,
            );
            rounded(dc, self.rect(22, 87, WIDTH - 44, 41), self.px(8), p.surface);
            fill(dc, &self.rect(29, 126, WIDTH - 58, 2), p.accent);
        } else {
            label(
                dc,
                self.body,
                self.rect(23, 60, WIDTH - 46, 66),
                self.font,
                p.muted,
                DT_WORDBREAK,
            );
        }
        let _ = EndPaint(h, &ps);
    }
    unsafe fn button(&self, b: &DRAWITEMSTRUCT) {
        let Some(&(_, text)) = self.buttons.iter().find(|(id, _)| *id == b.CtlID as _) else {
            return;
        };
        let p = self.palette;
        let dc = b.hDC;
        let mut r = b.rcItem;
        let primary = b.CtlID == IDOK.0 as u32;
        let over = shell::cursor_point(b.hwndItem, self.scale)
            .is_some_and(|(x, y)| (0. ..92.).contains(&x) && (0. ..34.).contains(&y));
        let pressed = b.itemState.0 & ODS_SELECTED.0 != 0;
        fill(dc, &r, p.panel);
        let bg = if primary {
            if over || pressed {
                p.over_accent
            } else {
                p.accent
            }
        } else if over || pressed {
            if self.light {
                0xe3eaef
            } else {
                0x353f49
            }
        } else {
            p.surface
        };
        if b.itemState.0 & ODS_FOCUS.0 != 0 {
            rounded(dc, r, self.px(8), if primary { p.ink } else { p.accent });
            let _ = InflateRect(&mut r, -self.px(1), -self.px(1));
        }
        rounded(dc, r, self.px(7), bg);
        label(
            dc,
            text,
            r,
            self.font,
            if primary { p.on_accent } else { p.ink },
            DT_SINGLELINE | DT_CENTER | DT_VCENTER,
        );
    }
}

unsafe extern "system" fn procedure(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l.0);
    }
    // DialogBoxIndirectParamW is synchronous. Only shared borrows cross calls
    // that can synchronously send another window message.
    let Some(d) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const Dialog).as_ref() else {
        return 0;
    };
    match msg {
        WM_INITDIALOG => {
            if d.init(h).is_err() {
                let _ = EndDialog(h, -1);
            }
            return 0;
        }
        WM_ERASEBKGND => {}
        WM_PAINT => d.paint(h),
        WM_DRAWITEM => d.button(&*(l.0 as *const DRAWITEMSTRUCT)),
        WM_CTLCOLOREDIT => {
            let dc = HDC(w.0 as _);
            SetTextColor(dc, rgb(d.palette.ink));
            SetBkColor(dc, rgb(d.palette.surface));
            SetDCBrushColor(dc, rgb(d.palette.surface));
            return GetStockObject(DC_BRUSH).0 as isize;
        }
        WM_CLOSE => {
            let _ = EndDialog(h, IDCANCEL.0 as _);
        }
        WM_COMMAND => {
            let id = (w.0 & 65535) as i32;
            if id != IDCANCEL.0 && !d.buttons.iter().any(|(i, _)| *i == id) {
                return 0;
            }
            if d.file.borrow().is_some() && id != IDCANCEL.0 {
                let mut buf = vec![0; 32768];
                let len = GetDlgItemTextW(h, INPUT, &mut buf) as usize;
                d.file.replace(Some(String::from_utf16_lossy(&buf[..len])));
            }
            let _ = EndDialog(h, id as _);
        }
        _ => return 0,
    }
    1
}

impl App {
    pub(in crate::app) fn prompt(
        &self,
        title: &str,
        body: &str,
        buttons: &[(i32, &str)],
        name: Option<String>,
    ) -> (i32, Option<String>) {
        unsafe {
            let font = |size: f32, weight| {
                CreateFontW(
                    -(size * self.d).round() as i32,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    w!("Microsoft YaHei UI"),
                )
            };
            let d = Dialog {
                palette: self.palette(),
                light: self.light,
                scale: self.d,
                title,
                body,
                buttons,
                file: RefCell::new(name),
                font: font(13., 400),
                title_font: font(17., 600),
            };
            let template = Template(
                DLGTEMPLATE {
                    style: (WS_POPUP | WS_CLIPCHILDREN).0,
                    cx: 200,
                    cy: 90,
                    ..Default::default()
                },
                [0; 3],
            );
            let answer = DialogBoxIndirectParamW(
                HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0),
                &template.0,
                self.hwnd,
                Some(procedure),
                LPARAM(&d as *const _ as _),
            );
            (answer as _, d.file.take())
        }
    }
    pub(in crate::app) fn warn_text(&self, text: &str) {
        self.prompt("文档提示", text, &[(1, "知道了")], None);
    }
    pub(in crate::app) fn ask_save(&self, file: &str) -> i32 {
        self.prompt(
            "要保存更改吗？",
            &format!("“{file}”有未保存的修改。"),
            &[(7, "不保存"), (2, "取消"), (1, "保存")],
            None,
        )
        .0
    }
    pub(in crate::app) fn save_target(
        &self,
        current: &Path,
        new_file: bool,
        utf8: bool,
    ) -> Result<Option<PathBuf>> {
        let folder = if new_file {
            unsafe {
                let dir = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None)?;
                let path = dir.to_string().map(PathBuf::from);
                CoTaskMemFree(Some(dir.0.cast()));
                path?
            }
        } else {
            current.parent().unwrap_or(Path::new(".")).to_owned()
        };
        let mut name = current
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        loop {
            let title = if utf8 {
                "另存为 UTF-8"
            } else if new_file {
                "保存文档"
            } else {
                "另存为"
            };
            let (answer, edited) = self.prompt(
                title,
                &folder.to_string_lossy(),
                &[(BROWSE, "浏览…"), (2, "取消"), (1, "保存")],
                Some(name),
            );
            if !matches!(answer, 1 | BROWSE) {
                return Ok(None);
            }
            name = edited.unwrap_or_default();
            if name.trim().is_empty()
                || name.ends_with(['.', ' '])
                || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
                || name.chars().any(char::is_control)
                || reserved_name(&name)
            {
                self.warn_text("请输入有效的文件名。要选择其他文件夹，请使用“浏览”。");
                continue;
            }
            let mut dest = folder.join(&name);
            if dest.extension().is_none() {
                dest.set_extension(
                    current
                        .extension()
                        .unwrap_or_else(|| std::ffi::OsStr::new("txt")),
                );
            }
            if answer == BROWSE {
                if let Some(chosen) = shell::save_dialog(self.hwnd, &dest)? {
                    return Ok(Some(chosen));
                }
                continue;
            }
            if dest.is_dir() {
                self.warn_text("已有同名文件夹，请修改文件名。");
                continue;
            }
            if dest.try_exists()?
                && self
                    .prompt(
                        "替换已有文件吗？",
                        &dest.to_string_lossy(),
                        &[(2, "取消"), (1, "替换")],
                        None,
                    )
                    .0
                    != 1
            {
                continue;
            }
            return Ok(Some(dest));
        }
    }
}

fn reserved_name(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}
#[test]
fn rejects_device_names() {
    for n in ["con.txt", "aux .md", "Lpt1", "COM².txt", "NUL"] {
        assert!(reserved_name(n));
    }
    for n in ["console.txt", "通信.md", "COM12.txt"] {
        assert!(!reserved_name(n));
    }
}
