//! Small ABI boundary. libmpv is loaded lazily from the application directory only.
//! A single worker owns the handle, so no mpv call blocks the Win32 message pump.
use crate::{model::Kind, Event, Inbox};
use libloading::Library;
#[path = "preview.rs"]
pub(crate) mod preview;
#[path = "subtitles.rs"]
mod subtitles;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    path::{Path, PathBuf},
    ptr::null,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};
pub(crate) use subtitles::{SubtitleSource, Subtitles};

type Handle = *mut c_void;
type Str = *const c_char;
#[repr(C)]
struct MpvEvent {
    kind: i32,
    error: i32,
    userdata: u64,
    data: Handle,
}
#[repr(C)]
struct EndFile {
    reason: i32,
    error: i32,
    id: i64,
}
type Set = unsafe extern "C" fn(Handle, Str, Str) -> i32;
pub(crate) struct Api {
    handle: Handle,
    get: unsafe extern "C" fn(Handle, Str, i32, Handle) -> i32,
    set: Set,
    command: unsafe extern "C" fn(Handle, *const Str) -> i32,
    wait: unsafe extern "C" fn(Handle, f64) -> *const MpvEvent,
    destroy: unsafe extern "C" fn(Handle),
    text: unsafe extern "C" fn(Handle, Str) -> *mut c_char,
    free: unsafe extern "C" fn(Handle),
    _dll: Library,
}
impl Drop for Api {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.handle) }
    }
}
fn c(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}
impl Api {
    pub(crate) fn new(host: isize) -> Result<Self, String> {
        let dir = std::env::current_exe().map_err(|e| e.to_string())?;
        let path = dir.with_file_name("libmpv-2.dll");
        #[cfg(debug_assertions)]
        let path = if path.exists() {
            path
        } else {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime/libmpv-2.dll")
        };
        unsafe {
            let dll = Library::new(&path)
                .map_err(|_| "无法加载 libmpv-2.dll，请完整解压便携包。".to_string())?;
            macro_rules! sym {
                ($name:literal,$ty:ty) => {
                    *dll.get::<$ty>(concat!("mpv_", $name, "\0").as_bytes())
                        .map_err(|e| e.to_string())?
                };
            }
            let create = sym!("create", unsafe extern "C" fn() -> Handle);
            let init = sym!("initialize", unsafe extern "C" fn(Handle) -> i32);
            let opt = sym!("set_option_string", Set);
            let get = sym!(
                "get_property",
                unsafe extern "C" fn(Handle, Str, i32, Handle) -> i32
            );
            let set = sym!("set_property_string", Set);
            let command = sym!("command", unsafe extern "C" fn(Handle, *const Str) -> i32);
            let wait = sym!(
                "wait_event",
                unsafe extern "C" fn(Handle, f64) -> *const MpvEvent
            );
            let destroy = sym!("terminate_destroy", unsafe extern "C" fn(Handle));
            let handle = create();
            if handle.is_null() {
                return Err("播放器初始化失败".into());
            }
            let api = Self {
                handle,
                get,
                set,
                command,
                wait,
                destroy,
                text: sym!(
                    "get_property_string",
                    unsafe extern "C" fn(Handle, Str) -> *mut c_char
                ),
                free: sym!("free", unsafe extern "C" fn(Handle)),
                _dll: dll,
            };
            let wid = (host as u32).to_string();
            for (k, v) in [
                ("wid", if host == 0 { "-1" } else { wid.as_str() }),
                ("config", "no"),
                ("load-scripts", "no"),
                ("ytdl", "no"),
                ("osc", "no"),
                ("terminal", "no"),
                ("input-default-bindings", "no"),
                ("input-vo-keyboard", "no"),
                ("input-cursor", "no"),
                ("input-builtin-bindings", "no"),
                ("vo", "gpu,gpu-next,direct3d"),
                ("gpu-api", "d3d11"),
                ("hwdec", "auto-safe"),
                ("osd-level", "0"),
                ("osd-font", "Microsoft YaHei UI"),
                ("osd-font-size", "26"),
                ("osd-align-x", "center"),
                ("osd-align-y", "top"),
                ("osd-margin-y", "32"),
                ("keep-open", "yes"),
                ("idle", "yes"),
                ("force-window", "no"),
                ("image-display-duration", "inf"),
                // Only the main movie player opts in. Never scan for subtitles
                // in a preview, a wallpaper or an audio/image decoder.
                ("sub-auto", "no"),
                ("audio-file-auto", "no"),
                ("save-position-on-quit", "no"),
                ("resume-playback", "no"),
                ("cache", "auto"),
                ("demuxer-readahead-secs", "1"),
                ("demuxer-max-bytes", "64MiB"),
                ("demuxer-max-back-bytes", "32MiB"),
                ("hr-seek", "yes"),
                ("osd-bar", "no"),
                ("access-references", "no"),
                ("load-unsafe-playlists", "no"),
            ] {
                let rc = opt(handle, c(k).as_ptr(), c(v).as_ptr());
                if rc < 0 && k == "wid" {
                    return Err("无法创建视频窗口".into());
                }
                #[cfg(debug_assertions)]
                if rc < 0 {
                    crate::trace(&format!("mpv: unsupported option {k}={v}"))
                }
            }
            if host == 0 {
                for (k, v) in [
                    ("vo", "null"),
                    ("audio", "no"),
                    ("sub", "no"),
                    ("hwdec", "no"),
                    ("force-window", "no"),
                    ("vd-lavc-threads", "2"),
                    ("pause", "yes"),
                    ("keep-open", "always"),
                ] {
                    if opt(handle, c(k).as_ptr(), c(v).as_ptr()) < 0 {
                        return Err("无法读取预览".into());
                    }
                }
            }
            if init(handle) < 0 {
                return Err("无法启动视频解码器".into());
            }
            Ok(api)
        }
    }
    pub(crate) fn set(&self, key: &str, value: impl ToString) {
        unsafe {
            (self.set)(self.handle, c(key).as_ptr(), c(&value.to_string()).as_ptr());
        }
    }
    fn flag(&self, key: &CStr) -> bool {
        let mut v = 0i32;
        unsafe {
            (self.get)(self.handle, key.as_ptr(), 3, (&mut v as *mut i32).cast());
        }
        v != 0
    }
    fn music_level(&self) -> f32 {
        unsafe {
            let raw = (self.text)(
                self.handle,
                c"af-metadata/meter/lavfi.astats.Overall.RMS_level".as_ptr(),
            );
            if raw.is_null() {
                return 0.;
            }
            let db = CStr::from_ptr(raw)
                .to_str()
                .ok()
                .and_then(|v| v.parse::<f32>().ok());
            (self.free)(raw.cast());
            ((db.filter(|v| v.is_finite()).unwrap_or(-60.) + 55.) / 48.).clamp(0., 1.)
        }
    }
    fn number(&self, key: &CStr) -> Option<f64> {
        let mut v = 0f64;
        let ok = unsafe { (self.get)(self.handle, key.as_ptr(), 5, (&mut v as *mut f64).cast()) };
        (ok >= 0 && v.is_finite()).then_some(v)
    }
    pub(crate) fn cmd(&self, words: &[&str]) -> bool {
        let args: Vec<_> = words.iter().map(|s| c(s)).collect();
        let mut p: Vec<_> = args.iter().map(|s| s.as_ptr()).collect();
        p.push(null());
        unsafe { (self.command)(self.handle, p.as_ptr()) >= 0 }
    }
    fn seek(&self, t: f64) {
        self.cmd(&["seek", &format!("{:.5}", t.max(0.)), "absolute+exact"]);
    }
    fn paused(&self, p: bool) {
        self.set("pause", if p { "yes" } else { "no" })
    }
    fn osd(&self, s: &str, ms: u32) {
        self.cmd(&["show-text", s, &ms.to_string()]);
    }
    pub(crate) fn drain(&self) -> (bool, bool) {
        let (mut ready, mut failed) = (false, false);
        loop {
            unsafe {
                let e = &*(self.wait)(self.handle, 0.);
                match e.kind {
                    0 => break,
                    6 => {
                        ready = false;
                        failed = false
                    }
                    7 if !e.data.is_null() => {
                        if (*(e.data as *const EndFile)).reason == 4 {
                            failed = true
                        }
                    }
                    21 => {
                        crate::trace("mpv playback restart");
                        ready = true
                    }
                    8 => {}
                    _ => {}
                }
            }
        }
        (ready, failed)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub volume: u32,
    pub speed: f64,
    pub repeat: bool,
    pub fill: bool,
    pub subtitles: Subtitles,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            volume: 70,
            speed: 1.,
            repeat: false,
            fill: false,
            subtitles: Subtitles::default(),
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Status {
    pub subtitle: SubtitleSource,
    pub level: f32,
    pub time: f64,
    pub length: f64,
    pub paused: bool,
    pub ended: bool,
    pub w: u32,
    pub h: u32,
}
#[derive(Debug)]
pub enum Command {
    Wallpaper(u64),
    Open(u64, PathBuf, Kind, Options),
    Stop,
    Pause,
    Toggle,
    Jump(f64),
    Seek(f64),
    Volume(u32),
    Speed(f64),
    Loop(bool),
    Fill(bool),
    Subtitles(Subtitles),
    SubtitlePosition(u8),
    Boost(i8),
    Restore,
    View(f32, f32, f32, u32),
    Osd(String),
    Quit,
}
struct Boost {
    dir: i8,
    start: Instant,
    origin: f64,
    was_paused: bool,
    last_seek: Instant,
}
impl Boost {
    fn target(&self) -> f64 {
        (self.origin - self.start.elapsed().as_secs_f64() * 3.).max(0.)
    }
}
struct Player {
    api: Api,
    out: Inbox,
    id: u64,
    loaded: bool,
    status: Status,
    opt: Options,
    pending_subtitles: Option<Subtitles>,
    boost: Option<Boost>,
    kind: Kind,
}
impl Player {
    fn open(&mut self, id: u64, path: &Path, k: Kind, opt: Options) {
        self.stop();
        self.id = id;
        self.opt = opt;
        self.kind = k;
        let a = &self.api;
        a.prepare_subtitles(k, opt.subtitles);
        a.set("volume", opt.volume);
        // Read frame energy from mpv's audio pipeline, never from the microphone.
        a.set("af", if k==Kind::Music {"@meter:lavfi=[astats=metadata=1:reset=1:measure_perchannel=none:measure_overall=RMS_level]"}else{""});
        a.set("vid", if k == Kind::Music { "no" } else { "auto" });
        a.set("speed", if k.timed() { opt.speed } else { 1. });
        a.set(
            "loop-file",
            if k == Kind::Animation || opt.repeat {
                "inf"
            } else {
                "no"
            },
        );
        // mpv applies panscan after display aspect ratio and rotation, and
        // recomputes the crop automatically when the output surface resizes.
        a.set("panscan", u8::from(k == Kind::Movie && opt.fill));
        a.set("video-rotate", 0);
        a.set("video-zoom", 0);
        a.set("video-pan-x", 0);
        a.set("video-pan-y", 0);
        a.paused(false);
        if !a.cmd(&["loadfile", &path.to_string_lossy(), "replace"]) {
            self.error()
        }
    }
    fn stop(&mut self) {
        if self.id != 0 {
            self.boost = None;
            self.api.cmd(&["stop"]);
            self.api.drain();
            self.api.osd("", 0);
        }
        self.id = 0;
        self.pending_subtitles = None;
        self.loaded = false;
        self.status = Status::default()
    }
    fn error(&mut self) {
        self.out.send(Event::Error(
            self.id,
            "无法解码此文件，可能已损坏或缺少对应的解码器。".into(),
        ));
        self.stop()
    }
    fn restore(&mut self) {
        if let Some(b) = self.boost.take() {
            if b.dir < 0 {
                self.api.seek(b.target());
            }
            self.api.set("speed", self.opt.speed);
            self.api.paused(b.was_paused);
            self.api.osd("", 0);
        }
    }
    fn apply(&mut self, cmd: Command) {
        use Command::*;
        match cmd {
            Open(id, path, k, opt) => self.open(id, &path, k, opt),
            Wallpaper(id) => {
                if id == self.id {
                    crate::wallpaper::save(self.out.clone(), "png", |p| {
                        self.api
                            .cmd(&["screenshot-to-file", &p.to_string_lossy(), "video"])
                    });
                }
            }
            Stop => self.stop(),
            Restore => self.restore(),
            Volume(v) => {
                self.opt.volume = v;
                self.api.set("volume", v)
            }
            Loop(yes) => {
                self.opt.repeat = yes;
                self.api.set("loop-file", if yes { "inf" } else { "no" })
            }
            Fill(fill) => {
                self.opt.fill = fill;
                if self.kind == Kind::Movie {
                    self.api.set("panscan", u8::from(fill));
                }
            }
            Subtitles(settings) => {
                // A command received during load must wait for the new track list.
                if self.kind == Kind::Movie {
                    self.pending_subtitles = Some(settings);
                }
            }
            SubtitlePosition(position) => self.api.set("sub-pos", position),
            Speed(s) => {
                self.opt.speed = s;
                if self.boost.is_none() {
                    self.api.set("speed", s)
                }
            }
            _ if !self.loaded => {}
            Pause => {
                self.restore();
                self.api.paused(true)
            }
            Toggle => {
                self.restore();
                if self.api.flag(c"eof-reached") {
                    self.api.seek(0.);
                    self.api.paused(false)
                } else {
                    self.api.paused(!self.api.flag(c"pause"))
                }
            }
            Jump(delta) => {
                let now = self.api.number(c"time-pos").unwrap_or(self.status.time);
                self.api
                    .seek((now + delta).clamp(0., (self.status.length - 0.01).max(0.)));
                self.api.osd(
                    &format!(
                        "{}  {} 秒",
                        if delta > 0. { "快进" } else { "快退" },
                        delta.abs()
                    ),
                    600,
                )
            }
            Seek(t) => self.api.seek(t),
            Boost(dir) => {
                self.restore();
                let origin = self.api.number(c"time-pos").unwrap_or(self.status.time);
                let was_paused = self.api.flag(c"pause");
                let t = Instant::now();
                self.boost = Some(crate::mpv::Boost {
                    dir,
                    start: t,
                    origin,
                    was_paused,
                    last_seek: t,
                });
                if dir > 0 {
                    self.api.set("speed", 3.);
                    self.api.paused(false);
                    self.api.osd("▶▶   3×", 3600000);
                } else {
                    // Time-based exact seeks avoid decoding a whole reversed GOP into RAM.
                    self.api.paused(true);
                    self.api.osd("◀◀   3×", 3600000);
                }
            }
            View(zoom, x, y, rot) => {
                self.api.set("video-rotate", rot * 90);
                self.api.set("video-zoom", zoom);
                self.api.set("video-pan-x", x);
                self.api.set("video-pan-y", y)
            }
            Osd(text) => self.api.osd(&text, 900),
            Quit => {}
        }
    }
    fn tick(&mut self) {
        if self.id == 0 {
            return;
        }
        let (restart, failed) = self.api.drain();
        let new = restart && !self.loaded;
        if failed {
            self.error();
            return;
        }
        let a = &self.api;
        if new {
            self.loaded = true;
            self.status.w = a.number(c"width").unwrap_or_default() as u32;
            self.status.h = a.number(c"height").unwrap_or_default() as u32;
            self.status.length = a.number(c"duration").unwrap_or(0.);
            let missing = if self.kind == Kind::Music {
                a.number(c"audio-params/samplerate").is_none() && a.number(c"aid").is_none()
            } else {
                self.status.w == 0 || self.status.h == 0
            };
            if missing {
                self.error();
                return;
            }
        }
        if !self.loaded {
            return;
        }

        let old = self.status;
        let changes = self.pending_subtitles.take();
        if self.kind == Kind::Movie && (new || changes.is_some()) {
            if let Some(settings) = changes {
                a.update_subtitles(self.opt.subtitles, settings);
                self.opt.subtitles = settings;
            }
            self.status.subtitle = a.subtitle_source();
            if std::env::var_os("LUMAVIEW_TRACE").is_some() {
                crate::trace(&format!(
                    "subtitles visible={} external={} source={:?}",
                    a.flag(c"sub-visibility"),
                    self.opt.subtitles.external,
                    self.status.subtitle,
                ));
            }
        }
        if let Some(b) = &mut self.boost {
            if b.dir < 0 && b.last_seek.elapsed() >= Duration::from_millis(47) {
                let target = b.target();
                if !a.flag(c"seeking") || b.last_seek.elapsed() >= Duration::from_millis(230) {
                    if target > 0. || self.status.time > 0. {
                        a.seek(target)
                    }
                    b.last_seek = Instant::now();
                }
            }
        }
        self.status.time = a.number(c"time-pos").unwrap_or(old.time).max(0.);
        self.status.paused = a.flag(c"pause");
        self.status.ended = a.flag(c"eof-reached");
        if self.kind == Kind::Music && !self.status.paused {
            let target = a.music_level();
            self.status.level =
                old.level + (target - old.level) * if target > old.level { 0.68 } else { 0.22 };
        }
        if new
            || old.subtitle != self.status.subtitle
            || old.time != self.status.time
            || old.paused != self.status.paused
            || old.ended != self.status.ended
        {
            self.out.send(Event::Playback(self.id, self.status))
        }
    }
}
pub fn worker(host: isize, out: Inbox) -> mpsc::Sender<Command> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        struct Exit(Inbox);
        impl Drop for Exit {
            fn drop(&mut self) {
                self.0.send(Event::Shutdown)
            }
        }
        let _notify = Exit(out.clone());
        let api = match Api::new(host) {
            Ok(a) => a,
            Err(e) => {
                for cmd in rx {
                    match cmd {
                        Command::Open(id, ..) => out.send(Event::Error(id, e.clone())),
                        Command::Quit => break,
                        _ => {}
                    }
                }
                return;
            }
        };
        let mut p = Player {
            api,
            out,
            id: 0,
            loaded: false,
            status: Status::default(),
            opt: Options::default(),
            pending_subtitles: None,
            boost: None,
            kind: Kind::Movie,
        };
        loop {
            let delay = if p.id == 0 {
                60000
            } else if p.boost.is_some() {
                16
            } else if p.loaded && p.status.paused {
                350
            } else {
                32
            };
            match rx.recv_timeout(Duration::from_millis(delay)) {
                Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(c) => p.apply(c),
                Err(RecvTimeoutError::Timeout) => {}
            }
            p.tick()
        }
    });
    tx
}
