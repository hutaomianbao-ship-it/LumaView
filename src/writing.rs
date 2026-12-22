//! Document commands run on the UI thread. Decode and directory enumeration
//! run separately and carry IDs, so late results cannot replace a newer edit.
use super::*;
use crate::{
    document::Document,
    editor::{markdown_file, Editor},
};
use windows::{core::w, Win32::Graphics::Gdi::ClientToScreen};

impl App {
    pub(super) fn edited(&self) -> bool {
        self.editor.as_ref().is_some_and(Editor::dirty)
    }
    pub(super) fn refocus(&self) {
        if let Some(ed) = &self.editor {
            ed.focus()
        }
    }
    fn warn_text(&self, text: &str) {
        unsafe {
            MessageBoxW(
                self.hwnd,
                &HSTRING::from(text),
                w!("映格 · 文本编辑"),
                MB_OK | MB_ICONWARNING,
            );
        }
    }
    pub(super) fn confirm_edits(&mut self) -> bool {
        if !self.edited() {
            return true;
        }
        if self.editor.as_ref().is_some_and(|e| e.text() == e.doc.text) {
            return true;
        }
        let caption = format!(
            "要保存对“{}”的修改吗？\n\n选择“否”会放弃本次编辑。",
            name(&self.files[self.index])
        );
        let choice = unsafe {
            MessageBoxW(
                self.hwnd,
                &HSTRING::from(caption),
                w!("映格 · 尚未保存"),
                MB_YESNOCANCEL | MB_ICONQUESTION,
            )
        };
        match choice {
            IDYES => self.save_text(false, false),
            IDNO => true,
            _ => {
                self.refocus();
                false
            }
        }
    }
    pub(super) fn load_text(&mut self, path: PathBuf) {
        let tx = self.tx.clone();
        let id = self.id;
        thread::spawn(move || tx.send(Event::Document(id, Document::load(&path, None))));
    }
    pub(super) fn show_text(&mut self, document: Result<Document, String>, new_file: bool) {
        self.loading = false;
        let md = markdown_file(&self.files[self.index]);
        match document.and_then(|doc| Editor::new(self.hwnd, doc, md, new_file, self.light)) {
            Ok(ed) => {
                trace(&format!(
                    "text {} {} bom={} preview={} lossy={}",
                    ed.doc.codec.label(),
                    ed.doc.ending(),
                    ed.doc.bom,
                    ed.reading,
                    ed.doc.lossy
                ));
                self.editor = Some(ed);
                self.error = None;
            }
            Err(e) => {
                trace(&format!("error text {e}"));
                self.error = Some(e)
            }
        }
        self.layout();
        self.refocus();
        self.title()
    }
    pub(super) fn new_text(&mut self) {
        if !self.confirm_edits() {
            return;
        }
        self.reset();
        self.group += 1;
        self.gallery.clear();
        self.files = vec![PathBuf::from("未命名.txt")];
        self.index = 0;
        self.kind = Kind::Doc;
        self.clean = false;
        self.panel = None;
        let _ = self.photos.send(Job::Clear);
        self.show_text(Ok(Document::blank()), true)
    }
    pub(super) fn toggle_reading(&mut self) {
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        if let Err(e) = ed.toggle() {
            self.warn_text(&e)
        } else {
            trace(&format!("preview mode {}", ed.reading));
            self.layout();
            self.refocus();
        }
    }
    pub(super) fn change_encoding(&mut self) {
        let Some(ed) = self.editor.as_ref() else {
            return;
        };
        if ed.new_file || ed.doc.binary_plist {
            return;
        }
        let point = self.menu_location(Action::Encoding);
        let Some(manual) = ed.encoding_menu(point) else {
            return;
        };
        if !self.confirm_edits() {
            return;
        }
        let Some(old) = self.editor.as_ref() else {
            return;
        };
        match old
            .doc
            .reload(manual)
            .and_then(|doc| Editor::new(self.hwnd, doc, old.markdown, false, self.light))
        {
            Ok(ed) => {
                self.editor = Some(ed);
                self.layout();
                self.refocus();
                self.title()
            }
            Err(e) => self.warn_text(&e),
        }
    }
    fn menu_location(&self, action: Action) -> POINT {
        let (x, y) = self
            .hits
            .iter()
            .find(|h| h.action == action)
            .map(|h| (h.rect.cx(), h.rect.y - 4.))
            .unwrap_or((self.w * 0.5, self.h - 60.));
        let mut pt = POINT {
            x: (x * self.d) as _,
            y: (y * self.d) as _,
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        pt
    }
    pub(super) fn save_options(&mut self) {
        let point = self.menu_location(Action::SaveMore);
        let choice = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let _ = AppendMenuW(menu, MF_STRING, 1, w!("另存为…\tCtrl+Shift+S"));
            let _ = AppendMenuW(menu, MF_STRING, 2, w!("另存为 UTF-8…"));
            let action = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_RIGHTALIGN,
                point.x,
                point.y,
                0,
                self.hwnd,
                None,
            )
            .0;
            let _ = DestroyMenu(menu);
            action
        };
        if choice > 0 {
            self.save_text(true, choice == 2);
        }
    }
    pub(super) fn save_text(&mut self, save_as: bool, utf8: bool) -> bool {
        let Some(ed) = self.editor.as_ref() else {
            return false;
        };
        if ed.doc.binary_plist {
            self.hint("二进制 PLIST 仅支持只读预览");
            return false;
        }
        let current = &self.files[self.index];
        let path = if save_as || ed.new_file {
            match shell::save_dialog(self.hwnd, current, ed.new_file) {
                Ok(Some(dest)) => dest,
                Ok(None) => return false,
                Err(e) => {
                    self.warn_text(&format!("无法打开保存窗口。{e}"));
                    return false;
                }
            }
        } else {
            current.clone()
        };
        let same = !ed.new_file
            && (path.as_os_str().eq_ignore_ascii_case(current.as_os_str())
                || std::fs::canonicalize(&path)
                    .is_ok_and(|p| std::fs::canonicalize(current).is_ok_and(|q| q == p)));
        let source = ed.text();
        if same && !utf8 && source == ed.doc.text {
            ed.clean();
            self.title();
            self.hint("没有待保存的更改");
            return true;
        }
        let ed = self.editor.as_mut().unwrap();
        if let Err(e) = ed.doc.save(&path, &source, same, utf8) {
            self.warn_text(&format!("无法保存文件。\n\n{e}"));
            return false;
        }
        ed.clean();
        ed.new_file = false;
        let markdown = markdown_file(&path);
        if !markdown && ed.reading {
            let _ = ed.toggle();
        }
        ed.markdown = markdown;
        if !same {
            self.group += 1;
            self.files = vec![path.clone()];
            self.index = 0;
            self.offset = 0;
            self.gallery.clear();
            if let Some(parent) = path.parent() {
                self.files_async(vec![parent.to_owned()], true)
            }
        }
        trace("text saved");
        self.layout();
        self.title();
        self.hint("已保存");
        self.refocus();
        true
    }
    pub(super) fn text_zoom(&mut self, action: Action) {
        if let Some(ed) = self.editor.as_mut() {
            ed.zoom = match action {
                Action::Plus => (ed.zoom + 10).min(400),
                Action::Minus => ed.zoom.saturating_sub(10).max(50),
                _ => 100,
            };
            self.layout();
            self.refocus()
        }
    }
}
