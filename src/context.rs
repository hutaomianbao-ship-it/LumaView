use super::*;
use std::{mem::size_of, os::windows::ffi::OsStrExt, path::Path};
use windows::Win32::{
    System::{DataExchange::*, Memory::*},
    UI::Shell::DROPFILES,
};

const CF_HDROP: u32 = 15;
const CF_UNICODETEXT: u32 = 13;

fn payload(path: &Path, as_file: bool) -> windows::core::Result<HGLOBAL> {
    let mut data: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let header = if as_file {
        data.push(0); // End of the list of UTF-16 file names.
        size_of::<DROPFILES>()
    } else {
        0
    };
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, header + data.len() * 2)?;
        let ptr = GlobalLock(mem).cast::<u8>();
        if ptr.is_null() {
            let err = windows::core::Error::from_win32();
            let _ = GlobalFree(mem);
            return Err(err);
        }
        if as_file {
            ptr.cast::<DROPFILES>().write(DROPFILES {
                pFiles: header as u32,
                fWide: TRUE,
                ..Default::default()
            });
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.add(header).cast(), data.len());
        let _ = GlobalUnlock(mem);
        Ok(mem)
    }
}

fn copy(hwnd: HWND, path: &Path, as_file: bool) -> windows::core::Result<()> {
    let mem = payload(path, as_file)?;
    unsafe {
        let format = if as_file { CF_HDROP } else { CF_UNICODETEXT };
        let result = OpenClipboard(hwnd).and_then(|_| {
            let sent = EmptyClipboard().and_then(|_| SetClipboardData(format, HANDLE(mem.0)));
            let _ = CloseClipboard();
            sent
        });
        // Ownership transfers to Windows only on a successful SetClipboardData.
        if result.is_err() {
            let _ = GlobalFree(mem);
        }
        result.map(|_| ())
    }
}

fn add_file_actions(rows: &mut Vec<Row>, selection: bool, share: bool) {
    use Command::*;
    let mut add = |cmd, icon, label, key, group| Row::push(rows, cmd, icon, label, key, group);
    add(File, '\u{e8c8}', "复制当前文件", "", false);
    add(PathText, '\u{e71b}', "复制文件路径", "", false);
    if selection {
        add(Selection, '\u{e8c1}', "复制选中文字", "Ctrl+C", false);
    }
    if share {
        add(MiDrop, '\u{e8ea}', "使用小米互传发送到手机", "", true);
    }
}

#[test]
fn optional_share_action_and_separator() {
    use Command::*;
    let mut rows = Vec::new();
    add_file_actions(&mut rows, true, false);
    assert!(rows.iter().map(|r| r.cmd).eq([File, PathText, Selection]));
    assert!(rows.iter().all(|r| !r.group));
    rows.clear();
    add_file_actions(&mut rows, false, true);
    assert!(rows.iter().map(|r| r.cmd).eq([File, PathText, MiDrop]));
    assert!(rows[2].group);
}

impl App {
    fn share_error(&mut self, message: &str) {
        if self.editor.is_some() {
            self.warn_text(message)
        } else {
            self.hint(message)
        }
    }

    fn copy_current(&mut self, as_file: bool) {
        if self.editor.as_ref().is_some_and(|ed| ed.new_file) {
            self.hint("请先保存新文档，再复制文件或路径");
            return;
        }
        let Some(path) = self.files.get(self.index) else {
            return;
        };
        let Ok(path) = std::path::absolute(path) else {
            self.hint("无法获取文件路径");
            return;
        };
        if as_file && !path.is_file() {
            self.hint("原文件已移动或无法访问");
            return;
        }
        if copy(self.hwnd, &path, as_file).is_err() {
            self.hint("无法写入剪贴板，请重试");
        } else if !as_file {
            self.hint("已复制文件路径");
        } else if self.edited() {
            self.hint("已复制磁盘上的文件，不含未保存的修改");
        } else {
            self.hint("已复制当前文件");
        }
    }

    pub(super) fn context_menu(&mut self, l: LPARAM) {
        use Command::*;
        self.cancel();
        self.tip = false;
        let (x, y) = shell::point(l);
        let keyboard = (x, y) == (-1, -1);
        let mut pt = POINT { x, y };
        if keyboard {
            pt = POINT {
                x: (self.w * self.d / 2.) as _,
                y: (self.h * self.d / 2.) as _,
            };
        } else if !unsafe { ScreenToClient(self.hwnd, &mut pt) }.as_bool() {
            return;
        }
        let mut rows = Vec::new();
        if self.active() {
            let selection = self.editor.as_ref().is_some_and(|ed| ed.has_selection());
            let share =
                !self.editor.as_ref().is_some_and(|ed| ed.new_file) && crate::midrop::installed();
            add_file_actions(&mut rows, selection, share);
        }
        let mut add =
            |cmd, icon, label, key, group| Row::push(&mut rows, cmd, icon, label, key, group);
        let live = crate::wallpaper::running();
        if self.active()
            && !self.loading
            && self.error.is_none()
            && (self.photo() || self.kind == Kind::Movie)
        {
            let movie = self.kind == Kind::Movie;
            add(
                Wallpaper,
                '\u{e91b}',
                if movie {
                    "将当前帧设为壁纸"
                } else {
                    "设置为桌面壁纸"
                },
                "",
                true,
            );
            if movie {
                add(
                    Live,
                    '\u{e714}',
                    if live {
                        "替换当前动态壁纸"
                    } else {
                        "设为动态壁纸"
                    },
                    "",
                    false,
                );
            }
        }
        if live {
            add(StopLive, '\u{e71a}', "停止动态壁纸", "", false);
        }
        if self.active() {
            add(
                Full,
                if self.full() { '\u{e73f}' } else { '\u{e740}' },
                if self.full() {
                    "退出全屏"
                } else {
                    "全屏"
                },
                "F11",
                true,
            );
            if !self.full()
                && (self.photo() || self.kind == Kind::Movie)
                && (self.clean || self.error.is_none())
            {
                add(
                    Clean,
                    '\u{e7b3}',
                    if self.clean {
                        "退出纯净窗口"
                    } else {
                        "纯净窗口"
                    },
                    "H",
                    false,
                );
            }
        }
        add(Open, '\u{e8e5}', "打开文件…", "Ctrl+O", self.active());
        add(Folder, '\u{e8b7}', "打开文件夹…", "Ctrl+Shift+O", false);
        let anchor = Rect::new(pt.x as f32 / self.d, pt.y as f32 / self.d, 0., 0.);
        match speed::Menu::new(self.hwnd, anchor, self.d, self.full(), 0, keyboard, rows) {
            Ok(menu) => {
                self.popup = Some(menu);
                self.paint_popup();
                self.redraw();
                trace("context menu open");
            }
            Err(_) => self.hint("无法打开右键菜单"),
        }
    }

    pub(super) fn run_context(&mut self, cmd: Command) {
        match cmd {
            Command::SaveAs(utf8) => {
                self.save_text(true, utf8);
            }
            Command::Encoding(manual) => self.apply_encoding(manual),
            Command::File => self.copy_current(true),
            Command::PathText => self.copy_current(false),
            Command::Selection => {
                if let Some(ed) = &self.editor {
                    ed.copy_selection();
                }
            }
            Command::Wallpaper if self.using_mpv => self.send(Cmd::Wallpaper(self.id)),
            Command::Wallpaper => {
                if let Some(img) = self.picture.clone() {
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        crate::wallpaper::save(tx, "bmp", |p| crate::wallpaper::bitmap(p, &img))
                    });
                }
            }
            Command::Live => {
                if let Some(path) = self.files.get(self.index).cloned() {
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        tx.send(Event::Wallpaper(if crate::wallpaper::launch(&path) {
                            "已启用动态壁纸"
                        } else {
                            "无法启动动态壁纸，请检查视频或桌面环境"
                        }))
                    });
                }
            }
            Command::StopLive => {
                crate::wallpaper::stop();
                self.hint("已停止动态壁纸");
            }
            Command::Full => self.toggle_full(),
            Command::Clean => self.toggle_clean(),
            Command::Open => self.act(Action::Open),
            Command::Folder => self.act(Action::Folder),
            Command::MiDrop => {
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|ed| ed.new_file || ed.dirty())
                {
                    self.share_error("请先保存文档，再使用小米互传");
                    return;
                }
                let Some(path) = self.files.get(self.index) else {
                    return;
                };
                if !path.is_file() {
                    self.share_error("原文件已移动或无法访问");
                    return;
                }
                match crate::midrop::send(path) {
                    Ok(true) => {}
                    Ok(false) => self.share_error("小米互传暂不可用，请检查小米互联服务"),
                    Err(e) => {
                        trace(&format!("MiDrop {e}"));
                        self.share_error("无法启动小米互传，请检查小米互联服务");
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Command {
    SaveAs(bool),
    Encoding(Option<crate::document::Codec>),
    File,
    PathText,
    Selection,
    MiDrop,
    Wallpaper,
    Live,
    StopLive,
    Full,
    Clean,
    Open,
    Folder,
}
pub(super) struct Row {
    pub cmd: Command,
    pub icon: char,
    pub label: &'static str,
    pub key: &'static str,
    pub top: f32,
    pub group: bool,
}
impl Row {
    pub fn push(
        rows: &mut Vec<Self>,
        cmd: Command,
        icon: char,
        label: &'static str,
        key: &'static str,
        group: bool,
    ) {
        let top =
            rows.last().map_or(speed::PAD, |r| r.top + speed::ROW) + if group { 9. } else { 0. };
        rows.push(Self {
            cmd,
            icon,
            label,
            key,
            group,
            top,
        });
    }
    pub fn is_dock_item(&self) -> bool {
        matches!(self.cmd, Command::SaveAs(_) | Command::Encoding(_))
    }
}
pub(super) const WIDTH: f32 = 222.;
#[test]
fn shell_reads_exactly_one_original_file() {
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    for ext in ["jpg", "mp4", "md", "flac"] {
        let path = format!(r"C:\文件夹\样例 01 🎬.{ext}");
        unsafe {
            let mem = payload(Path::new(&path), true).unwrap();
            let drop = HDROP(mem.0);
            let count = DragQueryFileW(drop, u32::MAX, None);
            let mut buf = [0; 256];
            let n = DragQueryFileW(drop, 0, Some(&mut buf));
            let _ = GlobalFree(mem);
            assert_eq!(count, 1);
            assert_eq!(String::from_utf16(&buf[..n as usize]).unwrap(), path);
            let text = payload(Path::new(&path), false).unwrap();
            let decoded = windows::core::PCWSTR(GlobalLock(text).cast()).to_string();
            let _ = GlobalUnlock(text);
            let _ = GlobalFree(text);
            assert_eq!(decoded.unwrap(), path);
        }
    }
}
