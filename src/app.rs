use crate::{
    model::*,
    mpv::{self, Command as Cmd, Options, Status},
    navigator::Navigator,
    overlay::{Bars, Overlay, WindowTools},
    paint::Canvas,
    photo::{self, Image, Job},
    shell, trace, Event, Inbox,
};
use std::{
    cell::Cell,
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::*,
        Graphics::Gdi::{InvalidateRect, ScreenToClient},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
#[path = "context.rs"]
mod context;
#[path = "speed.rs"]
mod speed;
#[path = "ui.rs"]
pub(crate) mod ui;
#[path = "writing.rs"]
mod writing;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    #[default]
    None,
    Home,
    Open,
    Folder,
    Keys,
    Theme,
    Min,
    Max,
    Close,
    Full,
    ExitFull,
    Clean,
    Prev,
    Next,
    Play,
    Back5,
    Ahead5,
    Mute,
    Volume,
    Subtitles,
    Speed,
    Fill,
    Repeat,
    Seek,
    Minus,
    Plus,
    Fit,
    Actual,
    Rotate,
    Center,
    List,
    Counter,
    Scrollbar,
    Navigator,
    Item(usize),
    Area,
    PanelClose,
    Retry,
    Defaults,
    NewText,
    Save,
    SaveAs,
    SaveMore,
    Read,
    Encoding,
}
#[derive(Clone, Copy, PartialEq)]
enum SubtitleSwitch {
    Visibility,
    External,
}
#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Keys,
    Files,
}
struct Hit {
    action: Action,
    rect: Rect,
    tip: &'static str,
}
struct Drag {
    action: Action,
    rect: Rect,
    start: (f32, f32),
    last: (f32, f32),
    moved: bool,
    double: bool,
    side: Option<SideNav>,
    scroll_grip: f32,
    map_grip: (f32, f32),
}
pub struct App {
    hwnd: HWND,
    host: shell::VideoHost,
    canvas: Option<Canvas>,
    dock_layer: Option<crate::paint::Layer>,
    arrow_layer: Option<crate::paint::Layer>,
    layer_failed: bool,
    box_px: (u32, u32),
    d: f32,
    w: f32,
    h: f32,
    host_rect: Option<shell::VideoBounds>,
    tx: Inbox,
    rx: mpsc::Receiver<Event>,
    photos: mpsc::Sender<Job>,
    engine: Option<mpsc::Sender<Cmd>>,
    files: Vec<PathBuf>,
    index: usize,
    group: u64,
    id: u64,
    kind: Kind,
    picture: Option<Image>,
    track: crate::music::Track,
    editor: Option<crate::editor::Editor>,
    using_mpv: bool,
    status: Status,
    opt: Options,
    subtitle_position: u8,
    volume: u32,
    camera: Camera,
    arrows: Arrows,
    waiting_for_paint: bool,
    pending_jump: f64,
    timer_set: Cell<bool>,
    loading: bool,
    error: Option<String>,
    drawn: bool,
    first: bool,
    saved: Option<WINDOWPLACEMENT>,
    clean: bool,
    overlay: Overlay,
    tools: WindowTools,
    extensions: crate::explorer::List,
    spare_menu: Option<speed::Menu>,
    popup: Option<speed::Menu>,
    panel: Option<Panel>,
    offset: usize,
    mouse: (f32, f32),
    last_move: Instant,
    hits: Vec<Hit>,
    hot: Action,
    focus: Action,
    drag: Option<Drag>,
    hint: Option<(String, Instant)>,
    tip: bool,
    light: bool,
    gallery: crate::thumbs::Browser,
    closing: bool,
    click: Option<(Instant, Action)>,
}
impl App {
    pub fn new(hwnd: HWND, host: shell::VideoHost) -> Self {
        let (tx, rx) = mpsc::channel();
        let tx = Inbox {
            window: hwnd.0 as _,
            tx,
        };
        let (w, h, d) = shell::dims(hwnd);
        shell::window_corners(hwnd, false, w, h, d);
        Self {
            hwnd,
            host,
            canvas: None,
            dock_layer: None,
            arrow_layer: None,
            layer_failed: false,
            box_px: (w, h),
            d,
            w: w as f32 / d,
            h: h as f32 / d,
            host_rect: None,
            photos: photo::worker(tx.clone()),
            tx,
            rx,
            engine: None,
            files: Vec::new(),
            index: 0,
            group: 0,
            id: 0,
            kind: Kind::Photo,
            picture: None,
            track: Default::default(),
            editor: None,
            using_mpv: false,
            status: Status::default(),
            opt: Options {
                subtitles: mpv::Subtitles::load(),
                ..Options::default()
            },
            subtitle_position: 100,
            volume: 70,
            camera: Camera::default(),
            arrows: Arrows::default(),
            waiting_for_paint: false,
            pending_jump: 0.,
            timer_set: Cell::new(false),
            loading: false,
            error: None,
            drawn: false,
            first: true,
            saved: None,
            clean: false,
            overlay: Overlay::default(),
            tools: WindowTools::default(),
            extensions: crate::explorer::List::load(),
            spare_menu: None,
            popup: None,
            panel: None,
            offset: 0,
            mouse: (-1., -1.),
            last_move: Instant::now(),
            hits: vec![],
            hot: Action::None,
            focus: Action::None,
            drag: None,
            hint: None,
            tip: false,
            light: false,
            gallery: Default::default(),
            closing: false,
            click: None,
        }
    }
    fn active(&self) -> bool {
        !self.files.is_empty()
    }
    fn full(&self) -> bool {
        self.saved.is_some()
    }
    fn timed(&self) -> bool {
        self.kind.timed()
    }
    fn music(&self) -> bool {
        self.kind == Kind::Music
    }
    fn photo(&self) -> bool {
        matches!(self.kind, Kind::Photo | Kind::Animation)
    }
    fn front(&self) -> bool {
        self.using_mpv && !self.music() && self.error.is_none() && !self.loading
    }
    // Drawing, native video clipping and hit testing share the exact same bounds.
    fn dock_rect(&self) -> Rect {
        let (width, height) = if self.error.is_some() {
            (188., 40.)
        } else {
            match self.kind {
                Kind::Movie => (644., 62.),
                Kind::Music => (606., 62.),
                Kind::Doc => (
                    if self.editor.as_ref().is_some_and(|e| e.markdown) {
                        614.
                    } else {
                        522.
                    },
                    44.,
                ),
                Kind::Animation => (444., 40.),
                Kind::Photo => (412., 40.),
            }
        };
        let width = (self.w - 32.).clamp(1., width);
        Rect::new(
            (self.w - width) * 0.5,
            self.h - DOCK_GAP - height,
            width,
            height,
        )
    }
    fn edge_controls(&self) -> bool {
        (self.full() || self.clean) && self.kind != Kind::Doc
    }
    fn window_tools(&self) -> bool {
        !self.edge_controls() && self.active() && self.error.is_none()
    }
    fn navigator(&self) -> Option<Navigator> {
        if !self.window_tools() || self.panel.is_some() || self.loading || self.picture.is_none() {
            return None;
        }
        Navigator::new(
            &self.camera,
            self.media_view(),
            self.status.w as f32 / self.d,
            self.status.h as f32 / self.d,
        )
    }
    fn show_map(&mut self) {
        self.tools.map = self.navigator().map(|_| Instant::now());
        if self.tools.map.is_some() {
            self.timer();
        }
    }
    fn over_dock(&self) -> bool {
        crate::overlay::near_dock(self.dock_rect(), self.mouse, self.h)
    }
    fn window_pending(&self) -> bool {
        self.window_tools()
            && self.popup.is_none()
            && self.drag.is_none()
            && self.focus == Action::None
            && self
                .tools
                .pending(self.over_dock(), self.hot == Action::Navigator)
    }
    fn reveal_window_tools(&mut self) {
        self.tools.reveal(Instant::now());
        self.timer();
    }
    fn bars(&self) -> Bars {
        if !self.active() || self.error.is_some() {
            return Bars::Both;
        }
        if self.edge_controls() {
            if self.panel.is_none() {
                return self.overlay.bars;
            }
            if self.overlay.bars.dock() {
                Bars::Both
            } else {
                Bars::Title
            }
        } else if self.tools.dock.is_some() {
            Bars::Both
        } else {
            Bars::Title
        }
    }
    fn auto_hide(&self) -> bool {
        self.edge_controls()
            && self.popup.is_none()
            && self.error.is_none()
            && self.focus == Action::None
            && self.drag.is_none()
    }
    fn over_arrow(&self) -> bool {
        self.side_target().is_some_and(|n| n.direct)
    }
    fn overlay_pending(&self) -> bool {
        self.auto_hide()
            && self.overlay.pending(self.over_dock())
            && !(self.overlay.bars == Bars::Hidden && self.over_arrow())
    }
    fn view(&self) -> Rect {
        let side = if self.panel.is_some() {
            self.panel_w()
        } else {
            0.
        };
        let top = if self.bars().title() { TITLE_H } else { 0. };
        let bottom = if self.active()
            && ((self.layer_failed && self.kind == Kind::Doc && self.bars().dock()) || self.music())
        {
            self.dock_rect().h + DOCK_GAP + 4.
        } else {
            0.
        };
        Rect::new(
            if self.panel == Some(Panel::Files) {
                side
            } else {
                0.
            },
            top,
            (self.w - side).max(10.),
            (self.h - top - bottom).max(10.),
        )
    }
    // Clip the mpv child when the transport is visible. Keep its render surface
    // and the photo transform fixed so the image never shifts as controls hide.
    fn media_view(&self) -> Rect {
        if self.edge_controls() && self.panel.is_none() && self.error.is_none() {
            Rect::new(0., 0., self.w, self.h)
        } else if self.window_tools()
            && self.panel.is_none()
            && (self.photo() || self.kind == Kind::Movie)
        {
            Rect::new(0., TITLE_H, self.w, (self.h - TITLE_H).max(1.))
        } else {
            self.view()
        }
    }
    fn panel_w(&self) -> f32 {
        (self.w * 0.31).clamp(268., 328.)
    }
    // Use the same panel bounds for drawing, hit testing and the scrollbar.
    fn panel_rect(&self, panel: Panel) -> Rect {
        let v = self.view();
        let x = if panel == Panel::Files { 0. } else { v.x + v.w };
        let bottom = if self.active() {
            self.dock_rect().y - 4.
        } else {
            self.h
        };
        Rect::new(x, v.y, self.panel_w(), (bottom - v.y).max(1.))
    }
    fn update_window(&mut self) {
        let (w, h, d) = shell::dims(self.hwnd);
        shell::window_corners(self.hwnd, self.full(), w, h, d);
        self.box_px = (w, h);
        self.d = d;
        self.w = w as f32 / d;
        self.h = h as f32 / d;
        self.layout()
    }
    fn layout(&mut self) {
        let v = self.view();
        if self.overlay_pending() || self.window_pending() {
            self.timer()
        }
        let dock = (self.editor.is_some() && !self.layer_failed && self.bars().dock())
            .then(|| self.dock_rect());
        if let Some(ed) = &mut self.editor {
            if dock.is_none() {
                self.dock_layer = None;
            }
            if !ed.locate(v, self.d, dock) {
                self.layer_failed = true;
                return self.layout();
            }
        }
        self.sync_video(self.visible_side());
        shell::header(self.bars().title(), self.active(), self.full());
        self.camera.limit(
            self.status.w as f32 / self.d,
            self.status.h as f32 / self.d,
            self.media_view(),
        );
        if self.front() && self.photo() {
            self.update_transform()
        }
        self.redraw()
    }
    fn sync_video(&mut self, side: Option<SideNav>) {
        if self.front() && self.kind == Kind::Movie {
            // Leave the video surface fixed. Lift ordinary bottom subtitles clear
            // of the transport and the subtitle popup only while they are visible.
            let position =
                if self.bars().dock() && self.status.subtitle != mpv::SubtitleSource::None {
                    let media = self.media_view();
                    let top = self
                        .popup
                        .as_ref()
                        .and_then(speed::Menu::subtitle_top)
                        .unwrap_or_else(|| self.dock_rect().y);
                    ((top - media.y) * 100. / media.h).floor().clamp(50., 100.) as u8
                } else {
                    100
                };
            if position != self.subtitle_position {
                self.subtitle_position = position;
                self.send(Cmd::SubtitlePosition(position));
            }
        }
        let show = if self.front() {
            Some(shell::VideoBounds {
                media: self.media_view(),
                visible: self.view(),
                scale: self.d,
                arrow: side.filter(|_| self.layer_failed).map(|n| n.button),
                dock: (self.layer_failed && self.bars().dock()).then(|| self.dock_rect()),
            })
        } else {
            None
        };
        if show != self.host_rect {
            self.host.locate(show, self.host_rect);
            self.host_rect = show;
        }
    }
    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }
    fn timer(&self) {
        if !self.timer_set.replace(true) {
            unsafe {
                SetTimer(self.hwnd, 1, 16, None);
            }
        }
    }
    fn send(&self, cmd: Cmd) {
        if let Some(tx) = &self.engine {
            let _ = tx.send(cmd);
        }
    }
    fn open_player(&mut self, kind: Kind) {
        self.kind = kind;
        self.using_mpv = true;
        if kind == Kind::Music {
            let path = &self.files[self.index];
            self.track = crate::music::Track::basic(path);
            let _ = self.photos.send(Job::Track(self.id, path.clone()));
        } else if kind != Kind::Photo {
            let _ = self
                .photos
                .send(Job::Preview(self.id, self.files[self.index].clone()));
        }
        // Do not let driver initialization take the loader lock during the first UI paint.
        if self.first {
            self.waiting_for_paint = true
        } else {
            self.start_player()
        }
    }
    fn start_player(&mut self) {
        self.waiting_for_paint = false;
        if self.engine.is_none() {
            self.engine = Some(mpv::worker(self.host.surface.0 as _, self.tx.clone()));
        }
        self.send(Cmd::Open(
            self.id,
            self.files[self.index].clone(),
            self.kind,
            self.opt,
        ))
    }
    fn files_async(&self, paths: Vec<PathBuf>, siblings: bool) {
        let g = self.group;
        let tx = self.tx.clone();
        let group = self.kind.group();
        thread::spawn(move || {
            let files = collect(paths, siblings.then_some(group));
            tx.send(Event::Files(g, files, siblings));
        });
    }
    pub fn open(&mut self, paths: Vec<PathBuf>) {
        let single = paths.len() == 1 && !paths[0].is_dir();
        if paths.is_empty() || (single && !self.confirm_edits()) {
            return;
        }
        self.cancel();
        self.gallery.clear();
        self.group += 1;
        self.panel = None;
        if single {
            let path = paths[0].clone();
            let parent = path.parent().map(|p| p.to_owned());
            self.files = paths;
            self.select(0);
            if let Some(dir) = parent {
                self.files_async(vec![dir], true)
            }
        } else {
            self.files_async(paths, false);
            if !self.front() {
                self.hint("正在读取文件列表…")
            }
        }
    }
    fn title(&self) {
        let title = if self.active() {
            format!(
                "{}{}  —  映格 LumaView",
                if self.edited() { "* " } else { "" },
                name(&self.files[self.index])
            )
        } else {
            "映格 LumaView".to_owned()
        };
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(title));
        }
    }
    fn reset(&mut self) {
        self.cancel();
        unsafe {
            let _ = KillTimer(self.hwnd, context::PREFETCH);
        }
        self.extensions.cancel();
        self.id += 1;
        if self.using_mpv {
            self.send(Cmd::Stop)
        }
        self.using_mpv = false;
        self.track = Default::default();
        self.editor = None;
        self.status = Status::default();
        self.picture = None;
        self.camera = Camera::default();
        self.tools.file_changed(Instant::now());
        self.waiting_for_paint = false;
        self.pending_jump = 0.;
        self.error = None;
        self.hint = None;
        self.tip = false;
        self.focus = Action::None;
        if self.edge_controls() {
            let direct = self.over_arrow();
            self.overlay.file_changed(self.mouse, Instant::now());
            if direct {
                self.overlay.input(self.mouse, Instant::now());
            }
        }
        self.drawn = false;
        self.click = None;
        if let Some(c) = &mut self.canvas {
            c.clear_photo()
        }
    }
    fn select(&mut self, i: usize) {
        if i >= self.files.len() {
            return;
        }
        let previous_edge = self.edge_controls();
        let visible = if previous_edge {
            self.overlay.bars.dock()
        } else {
            self.tools.dock.is_some()
        };
        self.reset();
        self.index = i;
        self.loading = true;
        let path = self.files[i].clone();
        self.kind = open_kind(&path).unwrap_or(Kind::Photo);
        if !self.photo() && self.kind != Kind::Movie {
            self.clean = false;
        }
        // Mixed lists can switch between a fullscreen media surface and
        // a native text editor. Carry the actual dock state across that boundary.
        if previous_edge != self.edge_controls() {
            if self.edge_controls() {
                self.overlay.hide(self.mouse);
                if visible {
                    self.overlay.bars = Bars::Dock;
                    self.overlay.input(self.mouse, Instant::now());
                }
            } else {
                self.tools.dock = visible.then(Instant::now);
            }
        }
        trace(&format!("open {} {:?}", self.id, self.kind));
        if self.kind == Kind::Doc {
            let _ = self.photos.send(Job::Clear);
            self.load_text(path);
        } else if self.kind == Kind::Photo {
            let _ = self.photos.send(Job::View(self.id, path));
        } else {
            let _ = self.photos.send(Job::Clear);
            self.open_player(self.kind)
        }
        self.title();
        self.reveal_active();
        self.layout()
    }
    fn reveal_active(&mut self) {
        let rows = self.rows();
        if self.index < self.offset || self.index >= self.offset + rows {
            self.offset = self.index.saturating_sub(rows / 2);
        }
        self.offset = self.offset.min(self.files.len().saturating_sub(rows));
    }
    fn rows(&self) -> usize {
        ((self.panel_rect(Panel::Files).h - 64.) / 64.)
            .floor()
            .max(1.) as usize
    }
    fn scroll(&self) -> Option<Scroll> {
        if self.panel != Some(Panel::Files) {
            return None;
        }
        let v = self.panel_rect(Panel::Files);
        Scroll::new(
            Rect::new(v.x + v.w - 14., v.y + 60., 14., v.h - 65.),
            self.files.len(),
            self.rows(),
            self.offset,
        )
    }
    fn preload(&self) {
        if !self.active() || self.kind != Kind::Photo {
            return;
        }
        let mut paths = Vec::new();
        for i in [self.index + 1, self.index.wrapping_sub(1)] {
            if let Some(p) = self.files.get(i) {
                if kind(p) == Some(Kind::Photo) {
                    paths.push(p.clone())
                }
            }
        }
        let _ = self.photos.send(Job::Preload(paths));
    }
    fn navigate(&mut self, dir: i32) {
        if self.files.len() > 1 {
            let i = (self.index as i32 + dir).rem_euclid(self.files.len() as i32);
            if self.confirm_edits() {
                self.select(i as usize)
            }
        }
    }
    fn home(&mut self) {
        if !self.confirm_edits() {
            return;
        }
        if self.full() {
            self.toggle_full()
        }
        self.reset();
        self.gallery.clear();
        self.group += 1;
        self.files.clear();
        self.index = 0;
        self.panel = None;
        self.loading = false;
        self.kind = Kind::Photo;
        self.clean = false;
        self.overlay = Overlay::default();
        self.tools = WindowTools::default();
        let _ = self.photos.send(Job::Clear);
        self.title();
        self.layout()
    }
    fn incoming(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Event::Notice(msg) => self.hint(msg),
                Event::Shutdown => {
                    self.engine = None;
                    if self.closing {
                        unsafe {
                            let _ = DestroyWindow(self.hwnd);
                        }
                    }
                }
                _ if self.closing => {}
                Event::Explorer(id, folder, path, items) if id == self.id => {
                    self.loaded_actions(folder, path, items)
                }
                Event::Thumb(group, path, img) if group == self.group => {
                    self.gallery.cache.insert(path, img);
                    if self.panel == Some(Panel::Files) {
                        self.redraw()
                    }
                }
                Event::Photo(id, res) if id == self.id => {
                    match res {
                        Ok(p) => {
                            self.status.w = p.source.0;
                            self.status.h = p.source.1;
                            self.picture = Some(p);
                            self.loading = false;
                            if extension(&self.files[self.index]) == "svg" {
                                self.camera.zoom = Some(
                                    self.camera
                                        .fit(
                                            self.status.w as f32 / self.d,
                                            self.status.h as f32 / self.d,
                                            self.media_view(),
                                        )
                                        .min(8.),
                                );
                            }
                            self.preload()
                        }
                        Err(_) if extension(&self.files[self.index]) == "svg" => {
                            self.loading = false;
                            self.error = Some("无法读取此 SVG 文件。".into())
                        }
                        Err(k) => self.open_player(k),
                    }
                    self.layout()
                }
                Event::Preview(id, p) if id == self.id && self.loading => {
                    self.picture = Some(p);
                    self.redraw()
                }
                Event::Document(id, doc) if id == self.id => self.show_text(doc, false),
                Event::Track(id, track) if id == self.id => {
                    trace(&format!(
                        "music tags cover={} {}",
                        track.cover.is_some(),
                        track.details
                    ));
                    self.track = track;
                    self.redraw()
                }
                Event::Playback(id, status) if id == self.id => {
                    if self.music() && !self.opt.repeat && status.ended && !self.status.ended {
                        if let Some(i) = ((self.index + 1)..self.files.len())
                            .find(|&i| kind(&self.files[i]) == Some(Kind::Music))
                        {
                            trace("music next");
                            self.select(i);
                            continue;
                        }
                    }
                    if self.loading {
                        self.drawn = false;
                        self.picture = None;
                        if let Some(c) = &mut self.canvas {
                            c.clear_photo()
                        }
                        if self.status.paused != status.paused && !status.ended {
                            self.send(Cmd::Toggle)
                        }
                        if self.pending_jump != 0. {
                            self.send(Cmd::Jump(self.pending_jump));
                            self.pending_jump = 0.
                        }
                        if self.arrows.active() != 0 {
                            self.send(Cmd::Boost(self.arrows.active()))
                        }
                    }
                    let subtitle_changed = self.loading || self.status.subtitle != status.subtitle;
                    self.status = status;
                    if self.loading {
                        self.loading = false;
                        trace(&format!(
                            "loaded {} {}x{} {:.3}",
                            id, status.w, status.h, status.length
                        ));
                        self.layout()
                    } else if unsafe {
                        IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool()
                    } {
                        if self.music() {
                            self.redraw()
                        } else if self.kind == Kind::Movie && self.bars().dock() {
                            self.refresh_transport()
                        }
                    }
                    if subtitle_changed && self.kind == Kind::Movie {
                        self.redraw();
                        if self.subtitle_menu_open() {
                            self.paint_popup();
                        }
                    }
                    if std::env::var_os("LUMAVIEW_TRACE").is_some() {
                        trace(&format!(
                            "pos {:.3} paused={} end={}",
                            status.time, status.paused, status.ended
                        ))
                    }
                }
                Event::Error(id, msg) if id == self.id => {
                    trace(&format!("error {msg}"));
                    self.cancel();
                    self.loading = false;
                    self.error = Some(msg);
                    self.overlay.hide(self.mouse);
                    self.layout()
                }
                Event::Files(g, files, siblings) if self.group == g => {
                    if siblings {
                        if let Some(current) = self.files.get(self.index) {
                            if let Some(i) = files.iter().position(|f| {
                                f == current
                                    || f.as_os_str().eq_ignore_ascii_case(current.as_os_str())
                            }) {
                                self.files = files;
                                self.index = i;
                                self.reveal_active();
                                self.preload();
                                self.redraw()
                            }
                        }
                    } else if files.is_empty() {
                        self.hint("没有找到支持的文件")
                    } else if self.confirm_edits() {
                        self.files = files;
                        self.select(0)
                    }
                }
                _ => {}
            }
        }
    }
    fn hint(&mut self, msg: &str) {
        if self.front() && self.active() {
            self.send(Cmd::Osd(msg.into()))
        } else {
            self.hint = Some((msg.to_owned(), Instant::now()));
            self.timer();
            self.redraw()
        }
    }
    fn toggle_clean(&mut self) {
        if self.full()
            || !self.active()
            || !(self.photo() || self.kind == Kind::Movie)
            || (self.error.is_some() && !self.clean)
        {
            return;
        }
        self.cancel();
        self.clean = !self.clean;
        self.focus = Action::None;
        self.panel = None;
        self.tools = WindowTools::default();
        self.hint = None;
        self.tip = false;
        self.hits.clear();
        self.overlay.hide(self.mouse);
        trace(&format!("clean window {}", self.clean));
        self.layout();
        self.cursor();
    }
    fn toggle_full(&mut self) {
        if !self.active() {
            return;
        }
        self.cancel();
        self.panel = None;
        self.hint = None;
        self.tip = false;
        self.focus = Action::None;
        self.hits.clear();
        self.last_move = Instant::now();
        let entering = !self.full();
        let transition = shell::FrameChange::begin(self.hwnd);
        shell::header(!entering, self.active(), entering);
        let result = shell::fullscreen(self.hwnd, &mut self.saved);
        self.mouse = shell::cursor_point(self.hwnd, shell::dims(self.hwnd).2).unwrap_or((-1., -1.));
        self.overlay.hide(self.mouse);
        self.hot = if self.edge_controls() {
            Action::Area
        } else {
            Action::None
        };
        self.tools = WindowTools::default();
        self.update_window();
        // Nested WM_SIZE and WM_PAINT are queued while the app is borrowed.
        // Present before restoring DWM transitions or calling the taskbar.
        self.paint();
        drop(transition);
        shell::mark_fullscreen(self.hwnd, self.full());
        trace(&format!(
            "fullscreen {} {}x{}",
            self.full(),
            self.box_px.0,
            self.box_px.1
        ));
        if let Err(err) = result {
            trace(&format!("fullscreen error {err}"));
            self.hint("无法切换全屏，请重试");
        }
        self.cursor()
    }
    fn volume(&mut self, value: u32) {
        let value = value.min(100);
        if value != 0 {
            self.volume = value
        }
        self.opt.volume = value;
        self.send(Cmd::Volume(value));
        self.redraw()
    }
    fn scale(&self) -> f32 {
        if self.status.w == 0 {
            return 1.;
        }
        self.camera.scale(
            self.status.w as f32 / self.d,
            self.status.h as f32 / self.d,
            self.media_view(),
        )
    }
    fn zoom(&mut self, z: f32, pt: (f32, f32)) {
        if !self.active() || self.timed() || self.status.w == 0 {
            return;
        }
        self.camera.zoom_at(
            self.status.w as f32 / self.d,
            self.status.h as f32 / self.d,
            self.media_view(),
            pt,
            z,
        );
        self.show_map();
        self.update_transform()
    }
    fn update_transform(&self) {
        if self.front() && self.photo() && self.status.w > 0 {
            let (w, h) = (self.status.w as f32 / self.d, self.status.h as f32 / self.d);
            let z = self.scale();
            let base = self.camera.fit(w, h, self.media_view());
            let (w, h) = if self.camera.turn % 2 == 1 {
                (h, w)
            } else {
                (w, h)
            };
            self.send(Cmd::View(
                (z / base).log2(),
                self.camera.x / (w * z),
                self.camera.y / (h * z),
                self.camera.turn,
            ));
        }
        self.redraw()
    }
    fn gesture(&mut self, g: Option<Gesture>) {
        if let Some(g) = g {
            trace(&format!("gesture {g:?}"));
            if self.loading {
                if let Gesture::Tap(dir) = g {
                    self.pending_jump = (self.pending_jump + dir as f64 * 5.).max(0.)
                }
                self.redraw();
                return;
            }
            self.send(match g {
                Gesture::Begin(dir) => Cmd::Boost(dir),
                Gesture::Tap(dir) => Cmd::Jump(dir as f64 * 5.),
                Gesture::End => Cmd::Restore,
            });
            self.redraw()
        }
    }
    fn cancel(&mut self) {
        self.dismiss_popup();
        let g = self.arrows.cancel();
        self.gesture(g);
        self.click = None;
        if self.drag.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }
    fn act(&mut self, action: Action) {
        use Action::*;
        if !matches!(action, Area | Volume | Mute) {
            self.cancel();
        }
        match action {
            Home => self.home(),
            Theme => {
                self.light = !self.light;
                shell::theme(self.hwnd, self.light);
                if let Some(ed) = &mut self.editor {
                    if let Err(e) = ed.theme(self.light) {
                        self.hint(&e)
                    }
                }
                self.redraw()
            }
            Open | Folder => unsafe {
                let _ = PostMessageW(
                    self.hwnd,
                    shell::PICK,
                    WPARAM((action == Folder) as _),
                    LPARAM(0),
                );
            },
            Min => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            Max => unsafe {
                if self.full() {
                    self.toggle_full()
                } else {
                    let cmd = if IsZoomed(self.hwnd).as_bool() {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    };
                    let _ = ShowWindow(self.hwnd, cmd);
                }
            },
            Close => unsafe {
                let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            Keys | List | Counter => {
                let panel = if action == Keys {
                    Panel::Keys
                } else {
                    Panel::Files
                };
                self.panel = (self.panel != Some(panel)).then_some(panel);
                self.reveal_active();
                self.layout()
            }
            PanelClose => {
                self.panel = Option::None;
                self.layout()
            }
            Item(i) if self.confirm_edits() => self.select(i),
            Defaults => {
                if !shell::open_defaults(self.hwnd) {
                    self.hint("无法打开 Windows 默认应用设置")
                }
            }
            NewText => self.new_text(),
            Save => {
                self.save_text(false, false);
            }
            SaveAs => {
                self.save_text(true, false);
            }
            SaveMore => self.save_options(),
            Encoding => self.change_encoding(),
            Read => self.toggle_reading(),
            Plus | Minus | Fit if self.editor.is_some() => self.text_zoom(action),
            Prev => self.navigate(-1),
            Next => self.navigate(1),
            Full | ExitFull => self.toggle_full(),
            Clean => self.toggle_clean(),
            Play if self.loading && self.kind != Kind::Photo => {
                self.status.paused = !self.status.paused;
                self.redraw()
            }
            Play if self.using_mpv && self.error.is_none() && self.kind != Kind::Photo => {
                self.send(Cmd::Toggle)
            }
            Back5 => self.gesture(Some(Gesture::Tap(-1))),
            Ahead5 => self.gesture(Some(Gesture::Tap(1))),
            Mute => self.volume(if self.opt.volume > 0 { 0 } else { self.volume }),
            Speed => self.open_rates(),
            Subtitles if self.kind == Kind::Movie => self.open_subtitles(),
            Fill if self.active() && self.kind == Kind::Movie && self.error.is_none() => {
                self.opt.fill = !self.opt.fill;
                self.send(Cmd::Fill(self.opt.fill));
                self.layout()
            }
            Repeat => {
                self.opt.repeat = !self.opt.repeat;
                self.send(Cmd::Loop(self.opt.repeat));
                self.redraw()
            }
            Plus | Minus | Actual => {
                let r = self.media_view();
                let z = match action {
                    Actual => 1.,
                    Minus => self.scale() / 1.25,
                    _ => self.scale() * 1.25,
                };
                self.zoom(z, (r.cx(), r.cy()))
            }
            Center => {
                self.camera.center();
                self.update_transform()
            }
            Fit => {
                self.camera.reset();
                self.update_transform()
            }
            Rotate if self.active() && self.photo() => {
                self.camera.turn = (self.camera.turn + 1) % 4;
                self.camera.reset();
                self.update_transform()
            }
            Retry => self.select(self.index),
            _ => {}
        }
    }
    fn tab(&mut self, backwards: bool) {
        self.cancel();
        self.tip = false;
        if self.bars() != Bars::Both {
            if self.window_tools() {
                self.reveal_window_tools();
            }
            self.overlay.input(self.mouse, Instant::now());
            self.overlay.bars = Bars::Both;
            self.focus = if self.clean && !self.full() {
                Action::Clean
            } else {
                Action::Home
            };
            self.layout();
            return;
        }
        let items: Vec<_> = self
            .hits
            .iter()
            .filter_map(|h| {
                use Action::*;
                match h.action {
                    None | Area | Scrollbar | Navigator | Min | Max | Close | Seek | Volume => {
                        Option::None
                    }
                    action => Some(action),
                }
            })
            .collect();
        if items.is_empty() {
            return;
        }
        let i = items.iter().position(|&a| a == self.focus);
        let next = if backwards {
            (i.unwrap_or(0) + items.len() - 1) % items.len()
        } else {
            i.map_or(0, |i| (i + 1) % items.len())
        };
        self.focus = items[next];
        self.redraw();
    }
    fn key(&mut self, key: VIRTUAL_KEY, down: bool, repeated: bool) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as _) < 0 };
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as _) < 0 };
        if down && key == VK_TAB && !ctrl {
            self.tab(shift);
            return;
        }
        if down && self.focus != Action::None {
            let target = self.focus;
            if matches!(key, VK_SPACE | VK_RETURN)
                && !repeated
                && self.hits.iter().any(|h| h.action == target)
            {
                self.act(target);
                return;
            }
            self.focus = Action::None;
            if self.edge_controls() {
                self.overlay.input(self.mouse, Instant::now());
                self.timer();
            } else if self.window_tools() {
                self.reveal_window_tools();
            }
            self.redraw();
        }
        if matches!(key, VK_LEFT | VK_RIGHT) {
            let dir = if key == VK_RIGHT { 1 } else { -1 };
            if !down {
                let g = self.arrows.release(dir);
                self.gesture(g);
                return;
            }
            if self.timed() && (self.loading || self.front() || self.music()) && !ctrl {
                if !repeated {
                    let g = self.arrows.press(dir, Instant::now());
                    self.gesture(g);
                    self.timer()
                }
            } else {
                self.navigate(dir as i32)
            }
            return;
        }
        if !down {
            return;
        }
        if repeated
            && !matches!(
                key,
                VK_UP
                    | VK_DOWN
                    | VK_ADD
                    | VK_SUBTRACT
                    | VK_OEM_PLUS
                    | VK_OEM_MINUS
                    | VK_PRIOR
                    | VK_NEXT
            )
        {
            return;
        }
        use Action::*;
        let action = match key {
            VK_ESCAPE if self.panel.is_some() => PanelClose,
            VK_ESCAPE if self.full() => Full,
            VK_ESCAPE if self.clean => Clean,
            VK_H if !ctrl && !self.full() => Clean,
            VK_ESCAPE if self.active() => Home,
            VK_ESCAPE => Close,
            VK_F1 => Keys,
            VK_N if ctrl => NewText,
            VK_S if ctrl && shift => SaveAs,
            VK_S if ctrl => Save,
            VK_S if self.kind == Kind::Movie => {
                self.toggle_subtitle(if shift {
                    SubtitleSwitch::External
                } else {
                    SubtitleSwitch::Visibility
                });
                return;
            }
            VK_M if ctrl && self.editor.is_some() => Read,
            VK_E if ctrl && self.editor.is_some() => Encoding,
            VK_O if ctrl && shift => Folder,
            VK_O if ctrl => Open,
            VK_RETURN if !self.active() => Open,
            VK_F11 | VK_RETURN | VK_F => Full,
            VK_SPACE if !self.active() => Open,
            VK_SPACE if self.kind == Kind::Photo => Next,
            VK_SPACE => Play,
            VK_M if self.timed() => Mute,
            VK_V if self.kind == Kind::Movie && !ctrl => Fill,
            VK_T if !ctrl => Theme,
            VK_R => Rotate,
            VK_C if self.active() && self.photo() && !ctrl => Center,
            VK_L if self.active() => List,
            VK_PRIOR => Prev,
            VK_NEXT => Next,
            VK_OEM_PLUS | VK_ADD => Plus,
            VK_OEM_MINUS | VK_SUBTRACT => Minus,
            VK_0 | VK_NUMPAD0 => Fit,
            VK_1 | VK_NUMPAD1 => Actual,
            VK_HOME if self.timed() => {
                self.send(Cmd::Seek(0.));
                return;
            }
            VK_END if self.timed() => {
                self.send(Cmd::Seek((self.status.length - 0.05).max(0.)));
                return;
            }
            VK_HOME => Item(0),
            VK_END => Item(self.files.len().saturating_sub(1)),
            VK_UP | VK_DOWN if self.timed() => {
                self.volume(if key == VK_UP {
                    self.opt.volume + 5
                } else {
                    self.opt.volume.saturating_sub(5)
                });
                if !self.bars().dock() {
                    self.hint(&format!("音量  {}%", self.opt.volume))
                }
                return;
            }
            VK_UP => Plus,
            VK_DOWN => Minus,
            _ => return,
        };
        self.act(action)
    }
    fn pick(&self) -> (Action, Rect) {
        self.hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(self.mouse.0, self.mouse.1))
            .map(|h| (h.action, h.rect))
            .unwrap_or_default()
    }
    fn side_target(&self) -> Option<SideNav> {
        if self.files.len() < 2
            || self.kind == Kind::Doc
            || self.error.is_some()
            || self.popup.is_some()
            || self.pick().0 != Action::Area
        {
            return None;
        }
        SideNav::at(self.view(), self.mouse)
    }
    fn visible_side(&self) -> Option<SideNav> {
        if self.focus != Action::None
            || self
                .drag
                .as_ref()
                .is_some_and(|d| d.moved || d.action != Action::Area)
            || (self.edge_controls() && self.overlay.cursor_hidden())
        {
            return None;
        }
        self.side_target()
    }
    fn panning(&self) -> bool {
        self.photo()
            && self
                .drag
                .as_ref()
                .is_some_and(|d| matches!(d.action, Action::Area | Action::Navigator))
    }
    fn cursor(&self) {
        let cursor = if let Some(menu) = &self.popup {
            unsafe {
                LoadCursorW(
                    None,
                    if menu.hover.is_some() {
                        IDC_HAND
                    } else {
                        IDC_ARROW
                    },
                )
                .ok()
            }
        } else if self.panning() {
            shell::grab(true, self.d)
        } else if self.full() && self.auto_hide() && self.overlay.cursor_hidden() {
            None
        } else if self.visible_side().is_some() {
            unsafe { LoadCursorW(None, IDC_HAND).ok() }
        } else if matches!(self.hot, Action::Area | Action::Navigator) && self.photo() {
            shell::grab(false, self.d)
        } else {
            let shape = match self.hot {
                Action::None => IDC_ARROW,
                Action::Area => IDC_ARROW,
                _ => IDC_HAND,
            };
            unsafe { LoadCursorW(None, shape).ok() }
        };
        unsafe {
            SetCursor(cursor.unwrap_or_default());
        }
    }
    fn update_drag(&mut self) {
        let view = self.media_view();
        let scroll = self.scroll();
        let map = self.navigator();
        let Some(drag) = &mut self.drag else { return };
        let delta = (self.mouse.0 - drag.last.0, self.mouse.1 - drag.last.1);
        drag.last = self.mouse;
        if !drag.moved && (self.mouse.0 - drag.start.0).hypot(self.mouse.1 - drag.start.1) >= 3. {
            drag.moved = true;
        }
        let fraction = drag.rect.part(self.mouse.0);
        match drag.action {
            Action::Navigator => {
                if let Some(nav) = map {
                    nav.locate(&mut self.camera, self.mouse, drag.map_grip);
                    self.show_map();
                    self.update_transform();
                }
            }
            Action::Scrollbar => {
                if let Some(s) = scroll {
                    let offset = s.offset(self.mouse.1, drag.scroll_grip);
                    if offset != self.offset {
                        self.offset = offset;
                        self.redraw();
                    }
                }
            }
            Action::Volume => self.volume((fraction * 100.).round() as u32),
            Action::Seek if self.status.length > 0. => {
                let t = fraction * (self.status.length - 0.01).max(0.);
                self.status.time = t;
                self.send(Cmd::Seek(t));
                self.redraw()
            }
            Action::Area if matches!(self.kind, Kind::Photo | Kind::Animation) => {
                if delta == (0., 0.) {
                    return;
                }
                self.camera.pan(
                    self.status.w as f32 / self.d,
                    self.status.h as f32 / self.d,
                    view,
                    delta.0,
                    delta.1,
                );
                self.show_map();
                self.update_transform()
            }
            _ => {}
        }
    }
    fn mouse_event(&mut self, msg: u32, l: LPARAM) {
        let (x, y) = shell::point(l);
        let m = (x as f32 / self.d, y as f32 / self.d);
        let old_side = self.visible_side();
        let moved = self.mouse != m;
        let was_near = self.over_dock();
        self.mouse = m;
        if moved || msg != WM_MOUSEMOVE {
            self.last_move = Instant::now();
            if self.focus != Action::None {
                self.focus = Action::None;
                self.redraw();
            }
            if std::mem::take(&mut self.tip) {
                self.redraw();
            }
            if self.edge_controls() {
                if msg == WM_MOUSEMOVE && self.auto_hide() {
                    self.overlay.motion(m, self.over_dock(), self.last_move);
                } else {
                    self.overlay.input(m, self.last_move);
                }
            } else if self.window_tools() && self.drag.is_none() && msg == WM_MOUSEMOVE {
                if self
                    .tools
                    .motion(was_near, self.over_dock(), self.last_move)
                {
                    self.layout();
                }
                if self
                    .navigator()
                    .is_some_and(|nav| nav.panel.contains(m.0, m.1))
                {
                    if self.tools.map.is_none() {
                        self.redraw();
                    }
                    self.tools.map = Some(self.last_move);
                }
            }
            self.timer()
        }
        let (action, rect) = self.pick();
        if action != self.hot || action == Action::Seek || old_side != self.visible_side() {
            self.hot = action;
            self.redraw()
        }
        match msg {
            WM_MOUSEMOVE => {
                unsafe {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as _,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        ..Default::default()
                    };
                    let _ = TrackMouseEvent(&mut t);
                }
                self.update_drag();
                if old_side.is_some() && self.drag.as_ref().is_some_and(|d| d.moved) {
                    self.redraw();
                }
            }
            WM_LBUTTONDBLCLK if action == Action::Area && self.timed() && !self.over_arrow() => {
                self.click = None;
                self.toggle_full()
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if action == Action::None {
                    return;
                }
                self.cancel();
                unsafe {
                    // A normal click already activates the top-level window.
                    // Never grab focus back if activation changed in the queue.
                    if self.editor.is_none() && GetForegroundWindow() == self.hwnd {
                        let _ = SetFocus(self.hwnd);
                    }
                    SetCapture(self.hwnd);
                }
                self.drag = Some(Drag {
                    action,
                    rect,
                    start: m,
                    last: m,
                    moved: false,
                    double: msg == WM_LBUTTONDBLCLK,
                    side: self.side_target(),
                    scroll_grip: self.scroll().map_or(0., |s| s.grip(m.1)),
                    map_grip: self.navigator().map_or((0., 0.), |nav| nav.grip(m)),
                });
                self.update_drag();
                self.redraw()
            }
            WM_LBUTTONUP => {
                // The last motion may be coalesced by Windows. Commit the release point as well.
                if self.drag.as_ref().is_some_and(|d| {
                    matches!(
                        d.action,
                        Action::Area
                            | Action::Navigator
                            | Action::Scrollbar
                            | Action::Seek
                            | Action::Volume
                    ) && d.last != m
                }) {
                    self.update_drag();
                }
                if let Some(drag) = self.drag.take() {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    if action == drag.action {
                        if action == Action::Area {
                            if !drag.moved {
                                self.area_click(&drag);
                            }
                        } else {
                            self.act(action)
                        }
                    }
                    self.redraw()
                }
            }
            _ => {}
        }
        self.cursor()
    }
    fn area_click(&mut self, drag: &Drag) {
        let side = drag
            .side
            .filter(|start| self.side_target().is_some_and(|end| start.side == end.side));
        let action = match side.map(|n| n.side) {
            Some(Side::Previous) => Action::Prev,
            Some(Side::Next) => Action::Next,
            None => Action::Play,
        };
        if side.is_some_and(|n| n.direct) {
            self.act(action);
        } else if drag.double && self.photo() {
            if self.camera.zoom.is_some() || self.camera.moved() {
                self.camera.reset();
                self.update_transform();
            } else {
                self.zoom(1., self.mouse);
            }
        } else if side.is_some() || (drag.side.is_none() && self.kind != Kind::Photo) {
            // Only a direct arrow click is unambiguous. Let the second press
            // cancel the pending action for native zoom / fullscreen gestures.
            let delay = if side.is_some() {
                unsafe { GetDoubleClickTime() as u64 }
            } else {
                235
            };
            self.click = Some((Instant::now() + Duration::from_millis(delay), action));
            self.timer()
        }
    }
    fn wheel(&mut self, w: WPARAM, l: LPARAM) {
        let up = (w.0 >> 16) as i16 > 0;
        let (x, y) = shell::point(l);
        let mut pt = POINT { x, y };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut pt);
        }
        let point = (pt.x as f32 / self.d, pt.y as f32 / self.d);
        if self.panel == Some(Panel::Files)
            && self.panel_rect(Panel::Files).contains(point.0, point.1)
        {
            self.offset = if up {
                self.offset.saturating_sub(3)
            } else {
                (self.offset + 3).min(self.files.len().saturating_sub(self.rows()))
            };
            self.redraw()
        } else if self.timed() {
            self.key(if up { VK_UP } else { VK_DOWN }, true, false)
        } else {
            self.zoom(self.scale() * if up { 1.15 } else { 1. / 1.15 }, point)
        }
    }
    fn tick(&mut self) {
        let now = Instant::now();
        let g = self.arrows.tick(now);
        self.gesture(g);
        if let Some((_, action)) = self.click.filter(|(deadline, _)| now >= *deadline) {
            self.click = None;
            self.act(action)
        }
        if self
            .hint
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs_f32() > 2.1)
        {
            self.hint = None;
            self.redraw()
        }
        let idle = self.last_move.elapsed().as_secs_f32();
        if self.overlay_pending() {
            let old_bars = self.overlay.bars;
            let old_cursor = self.overlay.cursor_hidden();
            self.overlay.tick(self.mouse, now, self.over_dock());
            if self.overlay.cursor_hidden() && self.over_arrow() {
                self.overlay.input(self.mouse, now);
            }
            if old_bars != self.overlay.bars {
                trace(&format!("fullscreen controls {:?}", self.overlay.bars));
                self.tip = false;
                self.hot = if self.mouse.0 < 0. {
                    Action::None
                } else {
                    Action::Area
                };
                self.hits.clear();
                self.layout();
            }
            if old_cursor != self.overlay.cursor_hidden() && self.side_target().is_some() {
                self.redraw();
            }
            if (old_bars != self.overlay.bars || old_cursor != self.overlay.cursor_hidden())
                && self.mouse.0 >= 0.
            {
                self.cursor()
            }
        }
        if self.window_pending()
            && self
                .tools
                .expire(now, self.over_dock(), self.hot == Action::Navigator)
        {
            self.tip = false;
            self.hits.clear();
            self.layout();
        }
        let tip = !self.tip
            && self.popup.is_none()
            && self.focus == Action::None
            && self.drag.is_none()
            && !matches!(
                self.hot,
                Action::None
                    | Action::Area
                    | Action::Seek
                    | Action::Volume
                    | Action::Scrollbar
                    | Action::Navigator
                    | Action::Item(_)
            );
        if tip && idle >= 0.55 {
            self.tip = true;
            self.redraw()
        }
        if !self.arrows.pressed()
            && self.click.is_none()
            && self.hint.is_none()
            && !tip
            && !self.window_pending()
            && !self.overlay_pending()
        {
            unsafe {
                let _ = KillTimer(self.hwnd, 1);
                self.timer_set.set(false);
            }
        }
    }
    fn close(&mut self) {
        if self.closing || !self.confirm_edits() {
            return;
        }
        self.cancel();
        self.closing = true;
        if self.full() {
            shell::mark_fullscreen(self.hwnd, false);
        }
        unsafe {
            if self
                .engine
                .as_ref()
                .is_some_and(|tx| tx.send(Cmd::Quit).is_ok())
            {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                SetTimer(self.hwnd, 2, 2500, None);
            } else {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
    pub fn media_key(&mut self, cmd: u32) -> bool {
        if self.closing || !self.timed() || self.error.is_some() {
            return false;
        }
        // APPCOMMAND_MEDIA_* messages from keyboards and headsets.
        match cmd {
            11 => self.act(Action::Next),
            12 => self.act(Action::Prev),
            14 => self.act(Action::Play),
            13 => {
                if !self.status.paused {
                    self.act(Action::Play)
                }
                self.send(Cmd::Seek(0.))
            }
            46 => {
                if self.status.paused || self.status.ended {
                    self.act(Action::Play)
                }
            }
            47 => {
                if !self.status.paused && !self.status.ended {
                    self.act(Action::Play)
                }
            }
            _ => return false,
        }
        true
    }
    pub fn popup_open(&self) -> bool {
        self.popup.is_some()
    }
    pub fn event(&mut self, msg: u32, w: WPARAM, l: LPARAM) {
        if self.closing && !matches!(msg, WM_APP | WM_TIMER) {
            return;
        }
        if self.popup.is_some() && self.popup_event(msg, w, l) {
            return;
        }
        match msg {
            WM_APP => self.incoming(),
            WM_SETFOCUS => self.refocus(),
            WM_COMMAND
                if w.0 & 65535 == crate::editor::SOURCE_ID && w.0 >> 16 == EN_CHANGE as usize =>
            {
                if self
                    .editor
                    .as_ref()
                    .is_some_and(crate::editor::Editor::is_code)
                {
                    unsafe {
                        SetTimer(self.hwnd, 3, 220, None);
                    }
                }
                self.title();
                self.hint = None;
                self.redraw()
            }
            WM_PAINT => self.paint(),
            WM_SIZE => {
                if !unsafe { IsIconic(self.hwnd).as_bool() } {
                    self.update_window()
                }
            }
            WM_SETCURSOR => self.cursor(),
            WM_CLOSE => {
                self.cancel();
                self.spare_menu = None;
                if self.using_mpv {
                    if self.loading {
                        self.status.paused = true;
                    }
                    self.send(Cmd::Pause);
                }
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
            crate::tray::QUIT => self.close(),
            crate::tray::OPEN => {
                while let Some(paths) = crate::tray::next() {
                    crate::tray::show(self.hwnd);
                    if !paths.is_empty() {
                        self.open(paths)
                    }
                }
            }
            WM_TIMER if w.0 == context::PREFETCH => {
                unsafe {
                    let _ = KillTimer(self.hwnd, context::PREFETCH);
                }
                if !self.closing
                    && !self.loading
                    && self.drawn
                    && unsafe {
                        IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool()
                    }
                {
                    self.warm_actions();
                }
            }
            WM_TIMER if w.0 == 3 => {
                unsafe {
                    let _ = KillTimer(self.hwnd, 3);
                }
                if let Some(ed) = &self.editor {
                    ed.highlight();
                }
            }
            WM_TIMER if w.0 == 2 => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            WM_TIMER if !self.closing => self.tick(),
            WM_DROPFILES => self.open(shell::dropped(w)),
            shell::PICK => match shell::file_dialog(self.hwnd, w.0 != 0) {
                Ok(paths) => self.open(paths),
                Err(_) => self.hint("无法打开系统文件选择器"),
            },
            WM_KEYUP | WM_KEYDOWN => self.key(
                VIRTUAL_KEY(w.0 as u16),
                msg == WM_KEYDOWN,
                l.0 & (1 << 30) != 0,
            ),
            WM_KILLFOCUS | WM_CANCELMODE => {
                self.cancel();
                self.focus = Action::None;
                self.tip = false;
                if self.edge_controls() {
                    self.overlay.hide(self.mouse);
                    self.layout();
                } else if self.window_tools() {
                    self.timer();
                }
                self.redraw()
            }
            WM_CAPTURECHANGED => {
                if self.drag.take().is_some() {
                    if self.edge_controls() {
                        self.overlay.input(self.mouse, Instant::now());
                        self.timer();
                    } else if self.window_tools() {
                        self.timer();
                    }
                    self.cursor();
                    self.redraw();
                }
            }
            shell::DOC_MOTION
                if self.kind == Kind::Doc && self.popup.is_none() && self.drag.is_none() =>
            {
                let (x, y) = shell::point(l);
                let was_near = self.over_dock();
                self.mouse = (x as f32 / self.d, y as f32 / self.d);
                self.hot = Action::None;
                if self
                    .tools
                    .motion(was_near, self.over_dock(), Instant::now())
                {
                    self.layout();
                }
                if self.window_pending() {
                    self.timer();
                }
            }
            WM_CONTEXTMENU if self.drag.is_none() => self.context_menu(l),
            WM_MOUSEWHEEL => self.wheel(w, l),
            WM_MOUSEMOVE if self.drag.is_some() && w.0 & 1 == 0 => {}
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP => {
                self.mouse_event(msg, l)
            }
            shell::MOUSE_LEAVE if self.drag.is_none() => {
                // Disabled mpv children can report a leave while the mouse is
                // still over the viewer. Only a real departure cancels dwell.
                if self.edge_controls() || self.front() || self.arrow_layer.is_some() {
                    // An unavailable pointer (e.g. the desktop was locked) is
                    // not evidence that it has actually crossed a window edge.
                    let Some(p) = shell::cursor_point(self.hwnd, self.d) else {
                        return;
                    };
                    if Rect::new(0., 0., self.w, self.h).contains(p.0, p.1) {
                        return;
                    }
                }
                if self.window_tools() && self.over_dock() {
                    self.tools.motion(true, false, Instant::now());
                }
                self.overlay.leave(Instant::now());
                if self.window_tools() || self.auto_hide() {
                    self.timer();
                }
                self.hot = Action::None;
                self.mouse = (-1., -1.);
                self.tip = false;
                self.redraw();
            }
            _ => {}
        }
    }
}
