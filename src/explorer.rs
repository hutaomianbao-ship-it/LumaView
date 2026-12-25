//! Enumerate Explorer verbs in a short-lived STA process. Never retain command
//! IDs between queries: Explorer may assign different IDs on each invocation.
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{Interface, Result, HSTRING, PCSTR},
    Win32::{
        Foundation::*,
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub const WE: &str = "使用微信输入法隔空传送";
pub const MI: &str = "使用小米互传发送";
pub fn wetype() -> Option<PathBuf> {
    let cmd = crate::midrop::registry_string(r"*\shell\WeTypeFileTransfer\command", "")?;
    let (exe, args) = cmd.strip_prefix('"')?.split_once('"')?;
    let p = PathBuf::from(exe);
    (args.trim() == r#"-filetransfer "%1""#
        && p.is_absolute()
        && !exe.starts_with(r"\\")
        && p.file_name()?.eq_ignore_ascii_case("wetype_update.exe")
        && p.is_file())
    .then_some(p)
}
/// Invoke the registered verb on the UI STA, exactly as Explorer does.
/// Direct CreateProcess on the updater fails with ERROR_ELEVATION_REQUIRED.
pub fn we_send(owner: HWND, path: &Path) -> Result<()> {
    let file = HSTRING::from(path.as_os_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: owner,
        lpVerb: windows::core::w!("WeTypeFileTransfer"),
        lpFile: windows::core::PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
}
fn settings() -> PathBuf {
    crate::tray::dir().join("hidden-actions.txt")
}

pub const FOLDERS: &str = "所在文件夹 · 更多应用";
pub const CONFIG: &str = "右键菜单设置";
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    More,
    Outer,
    Hidden,
}
impl Place {
    pub fn label(self) -> &'static str {
        match self {
            Self::More => "更多",
            Self::Outer => "外层",
            Self::Hidden => "隐藏",
        }
    }
}
#[derive(Default)]
pub struct List {
    pub folder: bool,
    pub settings: bool,
    pub items: Vec<String>,
    pub page: usize,
    pub anchor: crate::model::Rect,
    hidden: BTreeSet<String>,
    pub pending: [bool; 2],
    generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    worker: Option<std::sync::mpsc::Sender<Job>>,
    pub shortcuts: Vec<(bool, String)>,
    pub cache: [Option<(PathBuf, std::time::Instant, Vec<String>)>; 2],
    pub root_page: usize,
}
impl List {
    pub fn load() -> Self {
        Self {
            hidden: fs::read_to_string(settings())
                .unwrap_or_default()
                .lines()
                .filter(|s| !matches!(*s, "+0 当前文件 · 更多应用" | "0 当前文件 · 更多应用"))
                .map(str::to_owned)
                .collect(),
            ..Default::default()
        }
    }
    pub fn place(&self, folder: bool, name: &str) -> Place {
        let key = format!("{} {name}", u8::from(folder));
        if self.hidden.contains(&format!("+{key}")) {
            Place::Outer
        } else if self.hidden.contains(&key) {
            Place::Hidden
        } else {
            Place::More
        }
    }
    pub fn pinned(&self) -> impl Iterator<Item = (bool, String)> + '_ {
        self.hidden.iter().filter_map(|s| {
            let (scope, name) = s.strip_prefix('+')?.split_once(' ')?;
            Some((scope == "1", name.to_owned()))
        })
    }
    pub fn change(&mut self, index: usize, place: Place) -> bool {
        let key = format!("{} {}", u8::from(self.folder), self.items[index]);
        let mut prefs = self.hidden.clone();
        prefs.remove(&key);
        prefs.remove(&format!("+{key}"));
        match place {
            Place::More => {}
            Place::Outer => {
                prefs.insert(format!("+{key}"));
            }
            Place::Hidden => {
                prefs.insert(key);
            }
        }
        if fs::write(
            settings(),
            prefs.iter().cloned().collect::<Vec<_>>().join("\n"),
        )
        .is_err()
        {
            return false;
        }
        self.hidden = prefs;
        true
    }
    pub fn cancel(&mut self) {
        self.pending = [false; 2];
        self.generation.fetch_add(1, Ordering::Relaxed);
    }
    pub fn start(&mut self, id: u64, folder: bool, path: PathBuf, out: crate::Inbox) {
        if self.pending[folder as usize] {
            return;
        }
        let generation = self.generation.clone();
        let epoch = generation.load(Ordering::Relaxed);
        let sender = self.worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            std::thread::spawn(move || {
                let mut host = None;
                loop {
                    let job = match rx.recv_timeout(Duration::from_secs(12)) {
                        Ok(j) => j,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            host = None;
                            continue;
                        }
                        Err(_) => break,
                    };
                    if job.epoch != generation.load(Ordering::Relaxed) {
                        continue;
                    }
                    if host.is_none() {
                        host = Host::new();
                    }
                    let items = host.as_mut().and_then(|h| h.list(&job.path));
                    if items.is_none() || host.as_ref().is_some_and(|h| h.uses >= 32) {
                        host = None;
                    }
                    if job.epoch == generation.load(Ordering::Relaxed) {
                        out.send(crate::Event::Explorer(job.id, job.folder, job.path, items));
                    }
                }
            });
            tx
        });
        crate::trace("actions query");
        self.pending[folder as usize] = sender
            .send(Job {
                id,
                folder,
                path,
                epoch,
            })
            .is_ok();
    }
    pub fn cached(&self, folder: bool, path: &Path) -> Option<&[String]> {
        let (target, time, items) = self.cache[folder as usize].as_ref()?;
        (path == target && time.elapsed().as_secs() < 45).then_some(items.as_slice())
    }
}
fn label(s: &str) -> String {
    let mut text = s.split('\t').next().unwrap_or("").trim().to_owned();
    if let Some(i) = text.rfind("(&") {
        if text[i..].chars().nth(3) == Some(')') {
            text.replace_range(i..i + 4, "");
        }
    }
    text.replace('&', "").trim().to_owned()
}
fn allowed(s: &str) -> bool {
    !s.is_empty()
        && !s.contains(['\n', '\r', '\t'])
        && !matches!(
            s.trim_end_matches(['.', '…']),
            "打开"
                | "剪切"
                | "复制"
                | "删除"
                | "重命名"
                | "属性"
                | "创建快捷方式"
                | "添加到收藏夹"
                | "固定到快速访问"
                | "固定到“开始”"
                | "还原以前的版本"
                | "复制文件地址"
                | "复制到文件夹"
                | "移动到文件夹"
                | "共享"
                | "Open"
                | "Delete"
                | "Copy"
                | "Cut"
                | "Rename"
                | "Properties"
                | "Create shortcut"
                | "Share"
                | "Pin to Quick access"
                | "Restore previous versions"
        )
}
struct Native(HMENU);
impl Drop for Native {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}
thread_local! {
 static HANDLER:std::cell::RefCell<Option<IContextMenu2>>=const{std::cell::RefCell::new(None)};
}
unsafe extern "system" fn popup(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if matches!(
        msg,
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR
    ) {
        if let Some(ext) = HANDLER.with_borrow(Clone::clone) {
            if let Ok(v3) = ext.cast::<IContextMenu3>() {
                let mut result = LRESULT(0);
                if v3.HandleMenuMsg2(msg, w, l, Some(&mut result)).is_ok() {
                    return result;
                }
            } else if ext.HandleMenuMsg(msg, w, l).is_ok() {
                return LRESULT(0);
            }
        }
    }
    DefWindowProcW(h, msg, w, l)
}
unsafe fn query(path: &Path, action: Option<&str>, owner: HWND) -> Result<()> {
    let mut pidl = std::ptr::null_mut();
    SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut pidl, 0, None)?;
    let mut child = std::ptr::null_mut();
    let menu = (|| -> Result<IContextMenu> {
        let parent: IShellFolder = SHBindToParent(pidl, Some(&mut child))?;
        parent.GetUIObjectOf(owner, &[child], None)
    })();
    CoTaskMemFree(Some(pidl.cast()));
    let menu = menu?;
    let root = Native(CreatePopupMenu()?);
    menu.QueryContextMenu(root.0, 0, 1, 0x7fff, CMF_NORMAL)?;
    let mut found = None;
    let mut seen = BTreeSet::new();
    for i in 0..GetMenuItemCount(root.0) {
        let mut buf = [0u16; 1024];
        let len = GetMenuStringW(root.0, i as _, Some(&mut buf), MF_BYPOSITION);
        let name = label(&String::from_utf16_lossy(&buf[..len as usize]));
        let state = GetMenuState(root.0, i as _, MF_BYPOSITION);
        if state & (MF_DISABLED | MF_GRAYED | MF_SEPARATOR).0 != 0 || !allowed(&name) {
            continue;
        }
        let sub = GetSubMenu(root.0, i);
        let id = GetMenuItemID(root.0, i);
        if sub.is_invalid() && !(1..=0x7fff).contains(&id) {
            continue;
        }
        if !seen.insert(name.clone()) {
            if action == Some(name.as_str()) {
                return Err(E_FAIL.into());
            }
            continue;
        }
        if action.is_none() {
            println!("{name}");
        }
        if action == Some(name.as_str()) {
            found = Some((i, sub, id));
        }
    }
    if action.is_none() {
        return Ok(());
    }
    let (_, sub, mut id) = found.ok_or(E_FAIL)?;
    if !sub.is_invalid() {
        let inst: HINSTANCE = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?.into();
        let class = windows::core::w!("LumaView.ExtensionHost");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(popup),
            hInstance: inst,
            lpszClassName: class,
            ..Default::default()
        });
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            inst,
            None,
        )?;
        HANDLER.with_borrow_mut(|v| *v = menu.cast().ok());
        let _ = SetForegroundWindow(window);
        let mut pt = POINT::default();
        GetCursorPos(&mut pt)?;
        id = TrackPopupMenu(
            sub,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            window,
            None,
        )
        .0 as u32;
        HANDLER.with_borrow_mut(|v| *v = None);
        let _ = DestroyWindow(window);
        if id == 0 {
            return Ok(());
        }
    }
    if !(1..=0x7fff).contains(&id) {
        return Err(E_FAIL.into());
    }
    menu.InvokeCommand(&CMINVOKECOMMANDINFO {
        cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as _,
        hwnd: owner,
        lpVerb: PCSTR((id - 1) as usize as _),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    })
}
pub fn helper() -> bool {
    let mut args = std::env::args_os().skip(1);
    let Some(mode) = args.next() else {
        return false;
    };
    if mode == "--explorer-worker" {
        unsafe {
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() {
                serve();
                CoUninitialize();
            }
        }
        return true;
    }
    if mode != "--explorer-actions" {
        return false;
    }
    let Some(p) = args.next() else { return true };
    let h = args
        .next()
        .and_then(|x| x.to_string_lossy().parse::<isize>().ok())
        .unwrap_or(0);
    let action = args.next();
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            std::process::exit(2)
        }
        let res = query(
            Path::new(&p),
            action.as_ref().and_then(|v| v.to_str()),
            HWND(h as _),
        );
        CoUninitialize();
        if res.is_err() {
            std::process::exit(2)
        }
    }
    true
}
pub fn invoke(path: &Path, hwnd: isize, action: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    Command::new(exe)
        .arg("--explorer-actions")
        .arg(path)
        .arg(hwnd.to_string())
        .arg(action)
        .status()
        .is_ok_and(|s| s.success())
}

use std::{
    io::{BufRead, Read, Write},
    os::windows::ffi::{OsStrExt, OsStringExt},
    sync::{atomic::Ordering, mpsc},
    time::Duration,
};
struct Job {
    id: u64,
    epoch: u64,
    folder: bool,
    path: PathBuf,
}

// One short-lived query-only process. Its STA keeps extension DLLs warm while
// browsing. Commands always resolve fresh IDs in a separate invocation.
struct Host {
    child: std::process::Child,
    results: mpsc::Receiver<Option<Vec<String>>>,
    uses: usize,
}
impl Host {
    fn new() -> Option<Self> {
        let mut child = Command::new(std::env::current_exe().ok()?)
            .arg("--explorer-worker")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let pipe = child.stdout.take()?;
        let (tx, results) = mpsc::channel();
        std::thread::spawn(move || {
            let mut items = Vec::new();
            for line in std::io::BufReader::new(pipe)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if line == "\0ok" || line == "\0error" {
                    let batch = std::mem::take(&mut items);
                    if tx.send((line == "\0ok").then_some(batch)).is_err() {
                        break;
                    }
                } else if allowed(&line) {
                    items.push(line)
                }
            }
        });
        Some(Self {
            child,
            results,
            uses: 0,
        })
    }
    fn list(&mut self, path: &Path) -> Option<Vec<String>> {
        let bytes: Vec<u8> = path
            .as_os_str()
            .encode_wide()
            .flat_map(u16::to_le_bytes)
            .collect();
        if bytes.is_empty() || bytes.len() > 65536 {
            return None;
        }
        let pipe = self.child.stdin.as_mut()?;
        pipe.write_all(&(bytes.len() as u32).to_le_bytes()).ok()?;
        pipe.write_all(&bytes).ok()?;
        self.uses += 1;
        self.results.recv_timeout(Duration::from_secs(10)).ok()?
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        self.child.stdin.take();
        for _ in 0..10 {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
unsafe fn serve() {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut len = [0u8; 4];
        while input.read_exact(&mut len).is_ok() {
            let n = u32::from_le_bytes(len) as usize;
            if !(2..=65536).contains(&n) || !n.is_multiple_of(2) {
                break;
            }
            let mut bytes = vec![0u8; n];
            if input.read_exact(&mut bytes).is_err() {
                break;
            }
            let units: Vec<_> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect();
            let path = PathBuf::from(std::ffi::OsString::from_wide(&units));
            if tx.send(path).is_err() {
                break;
            }
        }
    });
    loop {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(path) => {
                let ok = query(&path, None, HWND::default()).is_ok();
                println!("\0{}", if ok { "ok" } else { "error" });
                if std::io::stdout().flush().is_err() {
                    return;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => break,
        }
    }
}

#[test]
fn action_labels_and_scopes() {
    assert_eq!(label("使用微信输入法隔空传送(&W)"), WE);
    assert_eq!(label("Wi&zTree"), "WizTree");
    assert!(!allowed("删除"));
    let mut list = List::default();
    list.hidden.insert(format!("0 {WE}"));
    assert_eq!(list.place(false, WE), Place::Hidden);
    assert_eq!(list.place(true, WE), Place::More);
    assert_eq!(list.place(false, MI), Place::More);
    list.hidden.insert(format!("+1 {WE}"));
    assert_eq!(list.place(true, WE), Place::Outer);
    assert_eq!(
        list.pinned().collect::<Vec<_>>(),
        vec![(true, WE.to_string())]
    );
}

#[test]
fn menu_cache_is_scoped_and_expires() {
    let file = Path::new("one.jpg");
    let mut list = List::default();
    list.cache[0] = Some((file.to_owned(), std::time::Instant::now(), vec![MI.into()]));
    assert_eq!(list.cached(list.folder, file).unwrap(), &[MI]);
    assert!(list.cached(false, Path::new("two.jpg")).is_none());
    list.folder = true;
    assert!(list.cached(list.folder, file).is_none());
    list.folder = false;
    list.cache[0].as_mut().unwrap().1 -= std::time::Duration::from_secs(46);
    assert!(list.cached(list.folder, file).is_none());
}
