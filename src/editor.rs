//! Native text surfaces, loaded on demand so image opens don't load RichEdit.
//! The source control lives across preview switches, preserving undo and caret.
use crate::{
    document::{Codec, Document, CHOICES, MAX},
    markdown,
    model::{extension, Rect},
};
use std::{mem::size_of, path::Path, sync::OnceLock};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::*,
        System::LibraryLoader::{GetModuleHandleW, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
        UI::{
            Controls::{
                RichEdit::*, EM_EMPTYUNDOBUFFER, EM_GETMODIFY, EM_SETMODIFY, EM_SETREADONLY,
                EM_SETRECT, EM_SETSEL,
            },
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

pub const SOURCE_ID: usize = 2041;
const PREVIEW_ID: usize = 2042;

pub fn markdown_file(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "md" | "markdown" | "mdown" | "mkd"
    )
}
pub fn shortcut(msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN {
        return false;
    }
    let id = unsafe { GetDlgCtrlID(msg.hwnd) } as usize;
    if id != SOURCE_ID && id != PREVIEW_ID {
        return false;
    }
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as _) < 0 };
    let key = VIRTUAL_KEY(msg.wParam.0 as u16);
    matches!(key, VK_ESCAPE | VK_F1 | VK_F11)
        || (ctrl
            && matches!(
                key,
                VK_N | VK_O
                    | VK_S
                    | VK_M
                    | VK_E
                    | VK_L
                    | VK_OEM_PLUS
                    | VK_OEM_MINUS
                    | VK_ADD
                    | VK_SUBTRACT
                    | VK_0
                    | VK_NUMPAD0
            ))
}

// Let Windows translate right-clicks into the viewer's common menu,
// including inside the source and Markdown RichEdit child windows.
unsafe extern "system" fn context_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match msg {
        WM_RBUTTONDOWN | WM_RBUTTONUP | WM_CONTEXTMENU => DefWindowProcW(hwnd, msg, w, l),
        _ => windows::Win32::UI::Shell::DefSubclassProc(hwnd, msg, w, l),
    }
}

struct Surface(HWND);
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
unsafe extern "system" fn stream(cookie: usize, dest: *mut u8, len: i32, count: *mut i32) -> u32 {
    if len < 0 {
        return 1;
    }
    let data = &mut *(cookie as *mut &[u8]);
    let n = data.len().min(len as usize);
    if n > 0 {
        std::ptr::copy_nonoverlapping(data.as_ptr(), dest, n);
    }
    *count = n as _;
    *data = &data[n..];
    0
}
impl Surface {
    fn create(parent: HWND, raw: bool) -> Result<Self, String> {
        static LIB: OnceLock<Result<(), String>> = OnceLock::new();
        LIB.get_or_init(|| unsafe {
            LoadLibraryExW(w!("msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
        .clone()?;
        let id = if raw { SOURCE_ID } else { PREVIEW_ID };
        let wnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                MSFTEDIT_CLASS,
                None,
                WS_CHILD
                    | WS_VSCROLL
                    | WS_CLIPSIBLINGS
                    | WINDOW_STYLE(
                        (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32
                            | ES_NOOLEDRAGDROP,
                    ),
                0,
                0,
                100,
                100,
                parent,
                HMENU(id as *mut _),
                HINSTANCE(GetModuleHandleW(None).map_err(|e| e.to_string())?.0),
                None,
            )
            .map_err(|e| e.to_string())?
        };
        let window = Self(wnd);
        unsafe {
            windows::Win32::UI::Shell::SetWindowSubclass(wnd, Some(context_proc), 1, 0)
                .ok()
                .map_err(|e| e.to_string())?;
        }
        if raw {
            window.send(EM_SETTEXTMODE, TM_PLAINTEXT.0 as _, 0);
        }
        window.send(EM_SETUNDOLIMIT, if raw { 300 } else { 0 }, 0);
        window.send(EM_EXLIMITTEXT, 0, MAX as _);
        Ok(window)
    }
    fn send(&self, msg: u32, w: usize, l: isize) -> isize {
        unsafe { SendMessageW(self.0, msg, WPARAM(w), LPARAM(l)).0 }
    }
    fn load(&self, mut bytes: &[u8], flags: u32) -> Result<(), String> {
        self.send(EM_SETREADONLY, 0, 0);
        let mut data = EDITSTREAM {
            dwCookie: (&mut bytes as *mut &[u8]) as usize,
            dwError: 0,
            pfnCallback: Some(stream),
        };
        self.send(EM_STREAMIN, flags as _, (&mut data as *mut EDITSTREAM) as _);
        if data.dwError != 0 || !bytes.is_empty() {
            return Err("无法完整读取文本。".into());
        }
        self.send(EM_SETSEL, 0, 0);
        self.send(EM_EMPTYUNDOBUFFER, 0, 0);
        self.send(EM_SETMODIFY, 0, 0);
        Ok(())
    }
    fn load_plain(&self, text: &str) -> Result<(), String> {
        let data: Vec<u16> = text.encode_utf16().collect();
        let bytes =
            unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2) };
        self.load(bytes, SF_TEXT | SF_UNICODE)?;
        if self.text() != text {
            return Err("文本包含无法原样载入的字符，已停止编辑以保护原文。".into());
        }
        Ok(())
    }
    fn text(&self) -> String {
        let len = self.send(WM_GETTEXTLENGTH, 0, 0).max(0) as usize;
        let mut data = vec![0u16; len * 2 + 2];
        let actual = self
            .send(WM_GETTEXT, data.len(), data.as_mut_ptr() as _)
            .max(0) as usize;
        let mut s = String::from_utf16_lossy(&data[..actual.min(data.len())]);
        if s.contains('\r') {
            s = s.replace("\r\n", "\n").replace('\r', "\n")
        }
        s
    }
    fn theme(&self, light: bool, raw: bool) {
        unsafe {
            let _ = windows::Win32::UI::Controls::SetWindowTheme(
                self.0,
                if light {
                    w!("Explorer")
                } else {
                    w!("DarkMode_Explorer")
                },
                None,
            );
        }
        self.send(EM_SETBKGNDCOLOR, 0, if light { 0xfafcfd } else { 0x1f1b18 });
        if !raw {
            return;
        }
        let dirty = self.send(EM_GETMODIFY, 0, 0);
        let mut face = [0u16; 32];
        for (i, u) in "Microsoft YaHei UI".encode_utf16().enumerate() {
            face[i] = u
        }
        let style = CHARFORMATW {
            cbSize: size_of::<CHARFORMATW>() as _,
            dwMask: CFM_COLOR | CFM_FACE | CFM_SIZE,
            yHeight: 240,
            crTextColor: COLORREF(if light { 0x35281c } else { 0xf2eae6 }),
            szFaceName: face,
            ..Default::default()
        };
        self.send(EM_SETCHARFORMAT, SCF_ALL as _, &style as *const _ as _);
        self.send(EM_SETMODIFY, dirty as _, 0);
    }
    fn position(&self, r: Rect, d: f32, preview: bool, zoom: usize) {
        let w = (r.w * d).round() as i32;
        let h = (r.h * d).round() as i32;
        let mx = if preview {
            ((r.w - 836.) * 0.5).max(30.)
        } else {
            25.
        };
        let x = (mx * d).round() as i32;
        let y = (17. * d).round() as i32;
        unsafe {
            let _ = SetWindowPos(
                self.0,
                None,
                (r.x * d).round() as i32,
                (r.y * d).round() as i32,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let mut bounds = RECT::default();
            let _ = GetClientRect(self.0, &mut bounds);
            bounds.left = x;
            bounds.top = y;
            bounds.right = (bounds.right - x).max(x + 10);
            bounds.bottom = (bounds.bottom - y).max(y + 10);
            self.send(EM_SETRECT, 0, &bounds as *const _ as _);
        }
        self.send(EM_SETZOOM, zoom, 100);
    }
    fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.0, SW_HIDE);
        }
    }
}

pub struct Editor {
    source: Surface,
    preview: Option<Surface>,
    pub reading: bool,
    pub markdown: bool,
    pub new_file: bool,
    pub doc: Document,
    pub zoom: usize,
    parent: HWND,
    light: bool,
}
impl Editor {
    pub fn new(
        parent: HWND,
        doc: Document,
        markdown: bool,
        new_file: bool,
        light: bool,
    ) -> Result<Self, String> {
        let source = Surface::create(parent, true)?;
        source.load_plain(&doc.text)?;
        if doc.binary_plist {
            source.send(EM_SETREADONLY, 1, 0);
        }
        source.theme(light, true);
        source.send(EM_SETEVENTMASK, 0, ENM_CHANGE as _);
        let mut it = Self {
            parent,
            source,
            doc,
            light,
            markdown,
            new_file,
            reading: false,
            preview: None,
            zoom: 100,
        };
        if markdown && it.doc.text.len() <= 2 * 1024 * 1024 {
            it.toggle()?
        }
        Ok(it)
    }
    fn visible(&self) -> &Surface {
        if self.reading {
            self.preview.as_ref().unwrap_or(&self.source)
        } else {
            &self.source
        }
    }
    pub fn has_selection(&self) -> bool {
        let mut range = CHARRANGE::default();
        self.visible()
            .send(EM_EXGETSEL, 0, &mut range as *mut _ as _);
        range.cpMin != range.cpMax
    }
    pub fn copy_selection(&self) {
        self.visible().send(WM_COPY, 0, 0);
    }
    pub fn text(&self) -> String {
        self.source.text()
    }
    pub fn dirty(&self) -> bool {
        self.source.send(EM_GETMODIFY, 0, 0) != 0
    }
    pub fn clean(&self) {
        self.source.send(EM_SETMODIFY, 0, 0);
    }
    pub fn focus(&self) {
        unsafe {
            let _ = SetFocus(self.visible().0);
        }
    }
    pub fn locate(&self, r: Rect, d: f32) {
        self.visible().position(r, d, self.reading, self.zoom)
    }
    fn draw_preview(&mut self) -> Result<(), String> {
        let text = self.text();
        if text.len() > 2 * 1024 * 1024 {
            return Err("大型文档请使用源码模式。".into());
        }
        let body = markdown::render(&text, self.light);
        let window = if let Some(window) = &self.preview {
            window
        } else {
            self.preview.insert(Surface::create(self.parent, false)?)
        };
        window.theme(self.light, false);
        window.load(body.as_bytes(), SF_RTF)?;
        window.send(EM_SETREADONLY, 1, 0);
        Ok(())
    }
    pub fn toggle(&mut self) -> Result<(), String> {
        if !self.markdown {
            return Ok(());
        }
        if !self.reading {
            self.draw_preview()?
        }
        self.visible().hide();
        self.reading = !self.reading;
        Ok(())
    }
    pub fn theme(&mut self, light: bool) -> Result<(), String> {
        self.light = light;
        self.source.theme(light, true);
        if self.reading {
            self.draw_preview()?
        }
        Ok(())
    }
    pub fn encoding_menu(&self, point: POINT) -> Option<Option<Codec>> {
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            let _ = AppendMenuW(menu, MF_STRING, 1, w!("自动检测编码"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            for (idx, c) in CHOICES.iter().enumerate() {
                let flags = if self.doc.codec == *c {
                    MF_CHECKED
                } else {
                    MF_STRING
                };
                let label = if idx == 1 {
                    "GB18030  /  GBK  /  GB2312"
                } else {
                    c.label()
                };
                let _ = AppendMenuW(menu, flags, idx + 2, &HSTRING::from(label));
            }
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_CENTERALIGN,
                point.x,
                point.y,
                0,
                self.parent,
                None,
            )
            .0;
            let _ = DestroyMenu(menu);
            match cmd {
                1 => Some(None),
                n if n >= 2 => CHOICES.get(n as usize - 2).copied().map(Some),
                _ => None,
            }
        }
    }
}
