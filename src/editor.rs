//! Native text surfaces, loaded on demand so image opens don't load RichEdit.
//! The source control lives across preview switches, preserving undo and caret.
use crate::{
    code::{self, Language},
    document::{Document, MAX},
    markdown,
    model::{extension, Rect},
};
use std::{mem::size_of, path::Path, sync::OnceLock};
use windows::{
    core::{w, IUnknown, Interface},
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
    code: usize,
) -> LRESULT {
    match msg {
        // Handle the client cursor before RichEdit can delegate it to the
        // viewer. Native non-client areas (including scrollbars) keep theirs.
        WM_SETCURSOR if l.0 as u16 == HTCLIENT as u16 => {
            if let Ok(cursor) = LoadCursorW(None, IDC_IBEAM) {
                SetCursor(cursor);
                return LRESULT(1);
            }
            windows::Win32::UI::Shell::DefSubclassProc(hwnd, msg, w, l)
        }
        WM_MOUSEMOVE if w.0 & 1 != 0 => {
            let result = windows::Win32::UI::Shell::DefSubclassProc(hwnd, msg, w, l);
            // Windows skips WM_SETCURSOR while the editor captures a drag.
            if GetCapture() == hwnd {
                if let Ok(cursor) = LoadCursorW(None, IDC_IBEAM) {
                    SetCursor(cursor);
                }
            }
            result
        }
        WM_MOUSEMOVE => {
            // RichEdit owns mouse input over the body. Forward only position
            // for the dock; preserve native selection, editing and the I-beam.
            if let Ok(parent) = GetParent(hwnd) {
                let (x, y) = crate::shell::point(l);
                let mut pt = POINT { x, y };
                windows::Win32::Graphics::Gdi::MapWindowPoints(
                    hwnd,
                    parent,
                    std::slice::from_mut(&mut pt),
                );
                let mapped = (pt.x as u16 as u32) | ((pt.y as u16 as u32) << 16);
                let _ = PostMessageW(
                    parent,
                    crate::shell::DOC_MOTION,
                    WPARAM(0),
                    LPARAM(mapped as _),
                );
            }
            windows::Win32::UI::Shell::DefSubclassProc(hwnd, msg, w, l)
        }
        WM_PASTE if code != 0 => SendMessageW(hwnd, EM_PASTESPECIAL, WPARAM(13), LPARAM(0)),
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
    fn create(parent: HWND, raw: bool, code: bool) -> Result<Self, String> {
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
            windows::Win32::UI::Shell::SetWindowSubclass(wnd, Some(context_proc), 1, code as _)
                .ok()
                .map_err(|e| e.to_string())?;
        }
        if raw && !code {
            window.send(EM_SETTEXTMODE, TM_PLAINTEXT.0 as _, 0);
        }
        window.send(EM_SETUNDOLIMIT, if raw { 300 } else { 0 }, 0);
        window.send(EM_EXLIMITTEXT, 0, MAX as _);
        Ok(window)
    }
    fn send(&self, msg: u32, w: usize, l: isize) -> isize {
        unsafe { SendMessageW(self.0, msg, WPARAM(w), LPARAM(l)).0 }
    }
    fn scroll_position(&self) -> POINT {
        let mut pos = POINT::default();
        self.send(EM_GETSCROLLPOS, 0, &mut pos as *mut POINT as isize);
        pos
    }
    // RichEdit may bring an offscreen caret back into view when it gains
    // focus or when the native window region changes. Preserve the viewport
    // synchronously, before the next wheel, keyboard or selection message.
    fn keep_scroll<T>(&self, action: impl FnOnce() -> T) -> T {
        let before = self.scroll_position();
        let result = action();
        if self.scroll_position() != before {
            self.send(EM_SETSCROLLPOS, 0, &before as *const POINT as isize);
        }
        result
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
    fn document(&self) -> Option<ITextDocument> {
        let mut ptr: Option<IUnknown> = None;
        self.send(EM_GETOLEINTERFACE, 0, &mut ptr as *mut _ as _);
        ptr?.cast().ok()
    }
    fn theme(&self, light: bool, raw: bool, code: bool) {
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
        for (i, u) in (if code {
            "Consolas"
        } else {
            "Microsoft YaHei UI"
        })
        .encode_utf16()
        .enumerate()
        {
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
    placement: Option<(Rect, f32, bool, usize)>,
    preview: Option<Surface>,
    pub reading: bool,
    pub markdown: bool,
    pub new_file: bool,
    pub doc: Document,
    pub zoom: usize,
    parent: HWND,
    light: bool,
    language: Option<Language>,
}
impl Editor {
    pub fn new(
        parent: HWND,
        doc: Document,
        path: &Path,
        new_file: bool,
        light: bool,
    ) -> Result<Self, String> {
        let markdown = markdown_file(path);
        let language = code::language(path);
        let source = Surface::create(parent, true, language.is_some())?;
        source.load_plain(&doc.text)?;
        if doc.binary_plist {
            source.send(EM_SETREADONLY, 1, 0);
        }

        let mut it = Self {
            parent,
            source,
            placement: None,
            doc,
            light,
            markdown,
            new_file,
            reading: false,
            preview: None,
            zoom: 100,
            language,
        };
        it.style(true);
        it.source.send(EM_EMPTYUNDOBUFFER, 0, 0);
        it.source.send(EM_SETEVENTMASK, 0, ENM_CHANGE as _);
        if markdown && it.doc.text.len() <= 2 * 1024 * 1024 {
            it.toggle()?
        }
        Ok(it)
    }
    pub fn is_code(&self) -> bool {
        self.language.is_some()
    }
    pub fn highlight(&self) {
        if self.is_code() {
            self.style(false);
        }
    }
    fn style(&self, theme_changed: bool) {
        let Some(lang) = self.language else {
            self.source.theme(self.light, true, false);
            return;
        };
        let src = &self.source;
        let Some(tom) = src.document() else {
            if theme_changed {
                src.theme(self.light, true, true);
            }
            return;
        };
        let spans = if src.send(WM_GETTEXTLENGTH, 0, 0) as usize <= code::LIMIT {
            code::spans(&src.text(), lang)
        } else {
            vec![]
        };
        let dirty = src.send(EM_GETMODIFY, 0, 0);
        let mask = src.send(EM_GETEVENTMASK, 0, 0);
        // TOM ranges style text without selecting it. Suspend undo and EN_CHANGE
        // while coloring so typing, scrolling and the modified flag are preserved.
        unsafe {
            if tom.Undo(tomSuspend.0).is_err() {
                return;
            }
            src.send(EM_SETEVENTMASK, 0, 0);
            let frozen = tom.Freeze().is_ok();
            if theme_changed {
                src.theme(self.light, true, true);
            } else {
                let base = CHARFORMATW {
                    cbSize: size_of::<CHARFORMATW>() as _,
                    dwMask: CFM_COLOR,
                    crTextColor: COLORREF(if self.light { 0x35281c } else { 0xf2eae6 }),
                    ..Default::default()
                };
                src.send(EM_SETCHARFORMAT, SCF_ALL as _, &base as *const _ as _);
            }
            for (start, end, tone) in spans {
                let color = tone.rgb(self.light).swap_bytes() >> 8;
                let _ = tom
                    .Range(start, end)
                    .and_then(|r| r.GetFont())
                    .and_then(|f| f.SetForeColor(color as i32));
            }
            if frozen {
                let _ = tom.Unfreeze();
            }
            let _ = tom.Undo(tomResume.0);
            src.send(EM_SETMODIFY, dirty as _, 0);
            src.send(EM_SETEVENTMASK, 0, mask);
        }
    }
    pub fn saved_as(&mut self, path: &Path) -> Result<(), String> {
        let language = code::language(path);
        if self.language == language {
            return Ok(());
        }
        if self.language.is_some() != language.is_some() {
            let source = Surface::create(self.parent, true, language.is_some())?;
            source.load_plain(&self.doc.text)?;
            self.source = source;
            self.source.send(EM_SETEVENTMASK, 0, ENM_CHANGE as _);
        }
        self.language = language;
        self.style(true);
        Ok(())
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
        let surface = self.visible();
        surface.keep_scroll(|| unsafe {
            let _ = SetFocus(surface.0);
        });
    }
    // A disabled layered child does not block its RichEdit sibling. Exclude
    // the opaque interior from both native painting and pointer hit testing.
    // Keep the layout rectangle and scrollbar intact when the dock moves.
    pub fn locate(&mut self, r: Rect, d: f32, dock: Option<Rect>) -> bool {
        // EM_SETRECT and EM_SETZOOM can scroll or reflow a live selection.
        // A hover changes only the clipping region.
        let placement = (r, d, self.reading, self.zoom);
        if self.placement != Some(placement) {
            self.visible().position(r, d, self.reading, self.zoom);
            self.placement = Some(placement);
        }
        self.visible().keep_scroll(|| self.clip_dock(r, d, dock))
    }
    fn clip_dock(&self, r: Rect, d: f32, dock: Option<Rect>) -> bool {
        use windows::Win32::Graphics::Gdi::*;
        let hwnd = self.visible().0;
        unsafe {
            let Some(bar) = dock else {
                SetWindowRgn(hwnd, HRGN::default(), true);
                let _ = InvalidateRect(hwnd, None, true);
                return true;
            };
            let px = |n: f32| (n * d).round() as i32;
            let x = px(r.x);
            let y = px(r.y);
            let body = CreateRectRgn(0, 0, px(r.w), px(r.h));
            let diameter = px(2. * crate::model::DOCK_RADIUS) - 2;
            let hole = CreateRoundRectRgn(
                px(bar.x) - x + 1,
                px(bar.y) - y + 1,
                px(bar.x + bar.w) - x,
                px(bar.y + bar.h) - y,
                diameter,
                diameter,
            );
            let ok = !body.is_invalid()
                && !hole.is_invalid()
                && CombineRgn(body, body, hole, RGN_DIFF).0 != 0
                && SetWindowRgn(hwnd, body, true) != 0;
            if !hole.is_invalid() {
                let _ = DeleteObject(hole);
            }
            if !ok && !body.is_invalid() {
                let _ = DeleteObject(body);
            }
            ok
        }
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
            self.preview
                .insert(Surface::create(self.parent, false, false)?)
        };
        window.theme(self.light, false, false);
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
        self.style(true);
        if self.reading {
            self.draw_preview()?
        }
        Ok(())
    }
}

#[test]
fn syntax_color_and_undo() {
    use windows::Win32::{
        System::Com::*,
        UI::Controls::{EM_REPLACESEL, EM_UNDO},
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let host = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            640,
            360,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        for (ext, text) in [
            ("cpp", "// 中文😀\nint main() {\n    return 42;\n}\n"),
            ("cs", "public class App {\n    string name = \"示例\";\n}"),
            ("HTML", "<p id=\"first\">内容</p>"),
            ("css", ".icon { color: #123abc; }"),
            ("json", "{\"name\":\"示例\", \"count\": 12}"),
            ("ts", "const x: number = 12;"),
        ] {
            let path =
                std::env::temp_dir().join(format!("lumaview-{}-test.{ext}", std::process::id()));
            let bytes = text.replace('\n', "\r\n");
            std::fs::write(&path, &bytes).unwrap();
            assert_eq!(
                crate::model::open_kind(&path),
                Some(crate::model::Kind::Doc)
            );
            let mut ed = Editor::new(
                host,
                Document::load(&path, None).unwrap(),
                &path,
                false,
                false,
            )
            .unwrap();
            assert_eq!(ed.text(), text);
            let tom = ed.source.document().unwrap();
            for light in [false, true] {
                if light {
                    ed.theme(true).unwrap();
                }
                assert!(!ed.dirty());
                let spans = code::spans(text, ed.language.unwrap());
                assert!(!spans.is_empty());
                for (a, b, tone) in spans {
                    let color = tom
                        .Range(a, b)
                        .unwrap()
                        .GetFont()
                        .unwrap()
                        .GetForeColor()
                        .unwrap();
                    assert_eq!(
                        color as u32,
                        tone.rgb(light).swap_bytes() >> 8,
                        "{ext} {a}..{b}"
                    );
                }
            }
            ed.source.send(EM_SETSEL, 0, 0);
            ed.source.send(EM_REPLACESEL, 1, w!("test ").as_ptr() as _);
            ed.highlight();
            assert!(ed.dirty());
            assert_eq!(ed.text(), format!("test {text}"));
            assert_ne!(ed.source.send(EM_UNDO, 0, 0), 0);
            assert_eq!(ed.text(), text);
            let source = ed.text();
            ed.doc.save(&path, &source, true, false).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), bytes.as_bytes());
            std::fs::remove_file(path).unwrap();
        }
        DestroyWindow(host).unwrap();
        CoUninitialize();
    }
}

#[test]
fn text_cursor_for_source_and_preview() {
    use windows::Win32::System::Com::*;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let host = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            640,
            360,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap();
        let beam = LoadCursorW(None, IDC_IBEAM).unwrap();
        let previous = GetCursor();
        for (raw, code) in [(true, false), (true, true), (false, false)] {
            let body = Surface::create(host, raw, code).unwrap();
            SetCursor(arrow);
            assert_eq!(
                body.send(WM_SETCURSOR, body.0 .0 as usize, HTCLIENT as isize),
                1
            );
            assert_eq!(GetCursor(), beam);
            SetCapture(body.0);
            SetCursor(arrow);
            body.send(WM_MOUSEMOVE, 1, 0x000a000a);
            assert_eq!(GetCursor(), beam);
            let _ = ReleaseCapture();
        }
        SetCursor(previous);
        DestroyWindow(host).unwrap();
        CoUninitialize();
    }
}

#[test]
fn preserve_scroll_with_offscreen_caret() {
    use windows::Win32::{System::Com::*, UI::Controls::EM_LINESCROLL};
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let host = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            None,
            WS_POPUP,
            0,
            0,
            640,
            360,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        {
            let body = Surface::create(host, true, false).unwrap();
            body.load_plain(&"long document\n".repeat(500)).unwrap();
            body.position(Rect::new(0., 0., 640., 360.), 1., false, 100);
            body.send(EM_SETSEL, 0, 0);
            body.send(EM_LINESCROLL, 0, 40);
            let pos = body.scroll_position();
            assert!(pos.y > 0);
            body.keep_scroll(|| {
                body.send(EM_LINESCROLL, 0, -40);
                assert!(body.scroll_position().y < pos.y);
            });
            assert_eq!(body.scroll_position(), pos);
            body.send(EM_LINESCROLL, 0, 1);
            assert!(body.scroll_position().y > pos.y);
        }
        DestroyWindow(host).unwrap();
        CoUninitialize();
    }
}
