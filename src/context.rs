use super::*;
pub(super) const PREFETCH: usize = 94;
use crate::explorer::{self, MI, WE};
use crate::explorer::{Place, CONFIG, FOLDERS};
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

fn add_file_actions(rows: &mut Vec<Row>, selection: bool) {
    use Command::*;
    let mut add = |cmd, icon, label, key, group| Row::push(rows, cmd, icon, label, key, group);
    add(File, '\u{e8c8}', "复制当前文件", "", false);
    add(PathText, '\u{e71b}', "复制文件路径", "", false);
    if selection {
        add(Selection, '\u{e8c1}', "复制选中文字", "Ctrl+C", false);
    }
    Row::push(rows, Command::Hub, '\u{e712}', "更多应用", "›", true);
}
#[test]
fn default_menu_has_one_extension_entry() {
    use Command::*;
    let mut rows = Vec::new();
    add_file_actions(&mut rows, true);
    assert!(rows
        .iter()
        .map(|r| r.cmd)
        .eq([File, PathText, Selection, Hub]));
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
        self.cancel();
        if std::mem::take(&mut self.tip) {
            self.redraw()
        }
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
        self.extensions.anchor = Rect::new(pt.x as f32 / self.d, pt.y as f32 / self.d, 0., 0.);
        self.root_actions(keyboard, 0);
        self.warm_actions();
    }
    fn root_actions(&mut self, keyboard: bool, page: usize) {
        use Command::*;
        let mut rows = Vec::new();
        if self.active() {
            let selection = self.editor.as_ref().is_some_and(|ed| ed.has_selection());
            let saved = !self.editor.as_ref().is_some_and(|ed| ed.new_file);
            add_file_actions(&mut rows, selection);
            if !saved {
                rows.pop();
            } else {
                let hub = rows.pop().unwrap();
                self.extensions.shortcuts = self
                    .extensions
                    .pinned()
                    .filter(|(_, name)| match name.as_str() {
                        WE => explorer::wetype().is_some(),
                        MI => crate::midrop::installed(),
                        _ => true,
                    })
                    .collect();
                let pins = &self.extensions.shortcuts;
                let pages = pins.len().div_ceil(4).max(1);
                let page = page.min(pages - 1);
                self.extensions.root_page = page;
                for (i, (folder, name)) in pins.iter().enumerate().skip(page * 4).take(4) {
                    let (cmd, icon) = action_kind(*folder, name, Shortcut(i));
                    Row::push(
                        &mut rows,
                        cmd,
                        icon,
                        "",
                        if *folder { "文件夹" } else { "" },
                        i == page * 4,
                    );
                    rows.last_mut().unwrap().label = name.clone();
                }
                if pages > 1 {
                    Row::push(
                        &mut rows,
                        RootPage((page + 1) % pages),
                        '\u{e72a}',
                        "",
                        "",
                        false,
                    );
                    rows.last_mut().unwrap().label = format!("更多置顶项　{}/{}", page + 1, pages);
                }
                Row::push(&mut rows, Hub, hub.icon, "更多应用", "›", pins.is_empty());
            }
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
        self.show_actions(rows, 0, keyboard);
    }
    fn show_actions(&mut self, rows: Vec<Row>, selected: usize, keyboard: bool) {
        match speed::Menu::new(
            self,
            self.extensions.anchor,
            self.d,
            self.full(),
            selected,
            keyboard,
            rows,
        ) {
            Ok(menu) => {
                self.popup = Some(menu);
                self.paint_popup();
                trace("context menu open");
            }
            Err(_) => self.hint("无法打开右键菜单"),
        }
    }

    pub(super) fn run_context(&mut self, cmd: Command) {
        match cmd {
            Command::Subtitle(which) => self.toggle_subtitle(which),
            Command::SaveAs(utf8) => {
                self.save_text(true, utf8);
            }
            Command::Encoding(manual) => self.apply_encoding(manual),
            Command::Actions(folder, settings) => self.query_actions(folder, settings),
            Command::Loading => {}
            Command::Back => self.root_actions(true, self.extensions.root_page),
            Command::Hub => self.query_actions(false, false),
            Command::RootPage(page) => self.root_actions(true, page),
            Command::Shortcut(i) => {
                let (folder, name) = self.extensions.shortcuts[i].clone();
                self.invoke_action(name, folder)
            }
            Command::SettingsBack => self.actions_page(None),
            Command::Edit(i) => self.edit_place(i),
            Command::Set(i, place) => {
                if !self.extensions.change(i, place) {
                    self.share_error("无法保存菜单设置");
                }
                self.actions_page(Some(i));
            }
            Command::Page(page) => {
                self.extensions.page = page;
                self.actions_page(None)
            }
            Command::Item(i) => {
                self.invoke_action(self.extensions.items[i].clone(), self.extensions.folder)
            }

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
                        tx.send(Event::Notice(if crate::wallpaper::launch(&path) {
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
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Command {
    Subtitle(SubtitleSwitch),
    SaveAs(bool),
    Encoding(Option<crate::document::Codec>),
    File,
    PathText,
    Selection,

    Hub,
    RootPage(usize),
    Shortcut(usize),
    Set(usize, Place),
    Edit(usize),
    SettingsBack,
    Actions(bool, bool),
    Loading,
    Page(usize),
    Item(usize),
    Back,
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
    pub label: String,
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
            label: label.into(),
            key,
            group,
            top,
        });
    }
    pub fn is_dock_item(&self) -> bool {
        matches!(
            self.cmd,
            Command::SaveAs(_) | Command::Encoding(_) | Command::Subtitle(_)
        )
    }
}
pub(super) const WIDTH: f32 = 248.;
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

impl App {
    fn action_path(&self, folder: bool) -> Option<PathBuf> {
        let mut path = std::path::absolute(self.files.get(self.index)?).ok()?;
        if !path.is_file() {
            return None;
        }
        if folder && !path.pop() {
            return None;
        }
        Some(path)
    }
    fn menu_target(&self, folder: bool) -> Option<PathBuf> {
        if self.editor.as_ref().is_some_and(|ed| ed.new_file) {
            return None;
        }
        let mut path = std::path::absolute(self.files.get(self.index)?).ok()?;
        if folder && !path.pop() {
            return None;
        }
        Some(path)
    }
    pub(super) fn warm_actions(&mut self) {
        let Some(path) = self.menu_target(false) else {
            return;
        };
        if self.loading
            || self.error.is_some()
            || path.as_os_str().to_string_lossy().starts_with(r"\\")
        {
            return;
        }
        if self.extensions.cached(false, &path).is_none() {
            self.extensions.start(self.id, false, path, self.tx.clone());
        }
    }
    fn query_actions(&mut self, folder: bool, settings: bool) {
        let Some(path) = self.menu_target(folder) else {
            return;
        };
        let e = &mut self.extensions;
        e.folder = folder;
        e.settings = settings;
        e.page = 0;
        if let Some(items) = e.cached(folder, &path) {
            trace("actions cached");
            let items = items.to_vec();
            self.populate_actions(items);
            return;
        }
        e.start(self.id, folder, path, self.tx.clone());
        let mut rows = vec![];
        Row::push(
            &mut rows,
            Command::Loading,
            '\u{e895}',
            "正在读取系统菜单…",
            "",
            false,
        );
        self.show_actions(rows, 0, false);
    }
    pub(super) fn loaded_actions(
        &mut self,
        folder: bool,
        path: PathBuf,
        items: Option<Vec<String>>,
    ) {
        let e = &mut self.extensions;
        e.pending[folder as usize] = false;
        if let Some(ref list) = items {
            e.cache[folder as usize] = Some((path.clone(), Instant::now(), list.clone()));
            trace("actions cached result");
        }
        if e.folder != folder
            || !self
                .popup
                .as_ref()
                .is_some_and(|m| m.rows.first().is_some_and(|r| r.cmd == Command::Loading))
        {
            return;
        }
        self.dismiss_popup();
        if self.menu_target(folder).as_ref() != Some(&path) {
            self.query_actions(folder, self.extensions.settings);
            return;
        }
        if items.is_none() {
            self.share_error("系统应用列表读取失败，请重新打开菜单重试");
        }
        self.populate_actions(items.unwrap_or_default());
    }
    fn populate_actions(&mut self, mut items: Vec<String>) {
        let e = &mut self.extensions;
        if !e.settings {
            items.retain(|name| e.place(e.folder, name) != Place::Hidden);
        } else {
            if !e.folder {
                items.extend([FOLDERS.to_owned(), CONFIG.to_owned()]);
            }
            for (folder, name) in e.pinned() {
                if folder == e.folder && !items.contains(&name) {
                    items.push(name);
                }
            }
        }
        e.items = items;
        self.actions_page(None)
    }
    fn edit_place(&mut self, i: usize) {
        use Command::*;
        let e = &self.extensions;
        let name = &e.items[i];
        let mut rows = vec![];
        Row::push(&mut rows, SettingsBack, '\u{e72b}', "", "", false);
        rows[0].label = name.clone();
        for (place, text) in [
            (Place::Outer, "显示在最外层"),
            (Place::More, "只在更多应用中显示"),
            (Place::Hidden, "隐藏此项"),
        ] {
            if name == CONFIG && place == Place::Hidden {
                continue;
            }
            let glyph = if place == e.place(e.folder, name) {
                '\u{e73e}'
            } else {
                '\u{e739}'
            };
            Row::push(
                &mut rows,
                Set(i, place),
                glyph,
                text,
                "",
                place == Place::Outer,
            );
        }
        self.show_actions(rows, 0, true)
    }
    fn actions_page(&mut self, focus: Option<usize>) {
        use Command::*;
        let e = &self.extensions;
        let mut rows = Vec::new();
        let title = match (e.settings, e.folder) {
            (true, false) => "右键菜单设置 · 文件",
            (true, true) => "右键菜单设置 · 文件夹",
            (false, true) => "操作所在文件夹",
            _ => "更多应用",
        };
        Row::push(
            &mut rows,
            if e.folder || e.settings { Hub } else { Back },
            '\u{e72b}',
            title,
            "返回",
            false,
        );
        if e.settings {
            Row::push(
                &mut rows,
                Actions(!e.folder, true),
                '\u{e8ab}',
                if e.folder {
                    "切换到文件设置"
                } else {
                    "切换到文件夹设置"
                },
                "",
                false,
            );
        }
        const SIZE: usize = 8;
        let start = e.page * SIZE;
        let mut selected = 0;
        for (i, name) in e.items.iter().enumerate().skip(start).take(SIZE) {
            if focus == Some(i) {
                selected = rows.len()
            }
            let place = e.place(e.folder, name);
            let (cmd, icon, key) = if e.settings {
                (
                    Edit(i),
                    match place {
                        Place::Outer => '\u{e718}',
                        Place::More => '\u{e8a5}',
                        Place::Hidden => '\u{ed1a}',
                    },
                    place.label(),
                )
            } else {
                (Item(i), '\u{e8a5}', "")
            };
            Row::push(&mut rows, cmd, icon, "", key, i == start);
            rows.last_mut().unwrap().label = name.clone();
        }
        if e.items.len() > SIZE {
            let pages = e.items.len().div_ceil(SIZE);
            Row::push(
                &mut rows,
                Page((e.page + 1) % pages),
                '\u{e72a}',
                "",
                "",
                true,
            );
            rows.last_mut().unwrap().label = format!("下一页　{}/{}", e.page + 1, pages);
            if e.page > 0 {
                Row::push(&mut rows, Page(e.page - 1), '\u{e72b}', "上一页", "", false);
            }
        }
        if !e.settings {
            if !e.folder && e.place(false, FOLDERS) != Place::Hidden {
                Row::push(
                    &mut rows,
                    Actions(true, false),
                    '\u{e8b7}',
                    FOLDERS,
                    "›",
                    true,
                );
            }
            Row::push(
                &mut rows,
                Actions(e.folder, true),
                '\u{e713}',
                "右键菜单设置",
                "",
                true,
            );
        }
        self.show_actions(rows, selected, true)
    }
    fn invoke_action(&mut self, name: String, folder: bool) {
        if !folder && self.edited() {
            self.share_error("请先保存文档，再使用第三方应用");
            return;
        }
        let Some(path) = self.action_path(folder) else {
            self.share_error("原文件已移动或无法访问");
            return;
        };
        let tx = self.tx.clone();
        if (folder || name.contains("删除") || name.to_lowercase().contains("delete"))
            && self
                .prompt(
                    if folder {
                        "要对整个文件夹执行操作吗？"
                    } else {
                        "要执行这项文件操作吗？"
                    },
                    &format!("{}\n{}", name, path.display()),
                    &[(2, "取消"), (1, "继续")],
                    None,
                )
                .0
                != 1
        {
            return;
        }
        if name == MI && !folder {
            match crate::midrop::send(&path) {
                Ok(true) => {}
                Ok(false) => self.share_error("小米互传暂不可用，请检查小米互联服务"),
                Err(_) => self.share_error("无法启动小米互传，请检查小米互联服务"),
            }
            return;
        }
        if name == WE {
            if explorer::wetype().is_none() {
                self.share_error("微信输入法隔空传送不可用，请检查安装状态");
            } else if let Err(error) = explorer::we_send(self.hwnd, &path) {
                self.share_error(&format!("微信隔空传送未启动：{}", error.message()));
            }
            return;
        }
        let hwnd = self.hwnd.0 as isize;
        thread::spawn(move || {
            if !explorer::invoke(&path, hwnd, &name) {
                tx.send(Event::Notice("操作未完成，请检查对应软件是否可用"))
            }
        });
    }
}

fn action_kind(folder: bool, name: &str, fallback: Command) -> (Command, char) {
    use Command::*;
    match (folder, name) {
        (false, FOLDERS) => (Actions(true, false), '\u{e8b7}'),
        (false, CONFIG) => (Actions(false, true), '\u{e713}'),
        _ => (fallback, if folder { '\u{e8b7}' } else { '\u{e8a5}' }),
    }
}
