//! Document commands run on the UI thread. Decode and directory enumeration
//! run separately and carry IDs, so late results cannot replace a newer edit.
use super::*;
use crate::{
    document::{Codec, Document, CHOICES},
    editor::{markdown_file, Editor},
};
use context::{Command, Row};

impl App {
    pub(super) fn edited(&self) -> bool {
        self.editor.as_ref().is_some_and(Editor::dirty)
    }
    pub(super) fn refocus(&self) {
        if let Some(ed) = &self.editor {
            ed.focus()
        }
    }
    pub(super) fn confirm_edits(&mut self) -> bool {
        if !self.edited() {
            return true;
        }
        if self.editor.as_ref().is_some_and(|e| e.text() == e.doc.text) {
            return true;
        }
        let choice = self.ask_save(&name(&self.files[self.index]));
        match choice {
            1 => self.save_text(false, false),
            7 => true,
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
        let path = &self.files[self.index];
        match document.and_then(|doc| Editor::new(self.hwnd, doc, path, new_file, self.light)) {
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
        let mut rows = vec![];
        Row::push(
            &mut rows,
            Command::Encoding(None),
            '\u{e721}',
            "自动检测编码",
            "",
            false,
        );
        let mut selected = 0;
        for &codec in CHOICES {
            let checked = ed.doc.codec == codec;
            if checked {
                selected = rows.len();
            }
            let label = if codec.label() == "GB18030" {
                "GB18030 / GBK / GB2312"
            } else {
                codec.label()
            };
            Row::push(
                &mut rows,
                Command::Encoding(Some(codec)),
                if checked { '\u{e73e}' } else { ' ' },
                label,
                "",
                codec == Codec::Utf8,
            );
        }
        self.text_popup(Action::Encoding, rows, selected);
    }
    pub(super) fn apply_encoding(&mut self, manual: Option<Codec>) {
        if !self.confirm_edits() {
            return;
        }
        let Some(old) = self.editor.as_ref() else {
            return;
        };
        match old
            .doc
            .reload(manual)
            .and_then(|doc| Editor::new(self.hwnd, doc, &self.files[self.index], false, self.light))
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
    fn text_popup(&mut self, action: Action, rows: Vec<Row>, selected: usize) {
        let (x, y) = self
            .hits
            .iter()
            .find(|h| h.action == action)
            .map(|h| (h.rect.cx(), h.rect.y))
            .unwrap_or((self.w * 0.5, self.h - 54.));
        self.tip = false;
        match speed::Menu::new(
            self.hwnd,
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
            Err(_) => self.hint("无法打开文档菜单"),
        }
    }
    pub(super) fn save_options(&mut self) {
        let mut rows = vec![];
        Row::push(
            &mut rows,
            Command::SaveAs(false),
            '\u{e792}',
            "另存为…",
            "Ctrl+Shift+S",
            false,
        );
        Row::push(
            &mut rows,
            Command::SaveAs(true),
            '\u{e8a1}',
            "另存为 UTF-8…",
            "",
            false,
        );
        self.text_popup(Action::SaveMore, rows, 0);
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
            match self.save_target(current, ed.new_file, utf8) {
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
            self.warn_text(&format!("无法保存文件。\n{e}"));
            return false;
        }
        ed.clean();
        ed.new_file = false;
        let markdown = markdown_file(&path);
        if !markdown && ed.reading {
            let _ = ed.toggle();
        }
        ed.markdown = markdown;
        let restyled = ed.saved_as(&path);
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
        self.hint(if restyled.is_ok() {
            "已保存"
        } else {
            "已保存，重新打开后应用代码配色"
        });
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
