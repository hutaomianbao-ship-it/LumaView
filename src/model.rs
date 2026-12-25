use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const PICTURES: &str = "jpg jpeg jpe jfif jfi png bmp dib webp tif tiff avif heic heif hif jxl jp2 j2k jpf jpx svg ico cur psd tga exr hdr dds qoi ppm pgm pbm pam pnm pcx xbm xpm wbmp jxr wdp dng cr2 cr3 nef arw orf raf rw2 pef srw";
pub const CLIPS: &str = "mp4 mkv webm mov avi wmv flv m4v ts mts m2ts m2t mpg mpeg mpe mpv mpegts m2v m1v mxf ogv ogm 3gp 3g2 3gpp rm rmvb asf vob divx f4v hevc h264 264 h265 265 av1 ivf dav dv y4m m4s m2p vro wtv amv bik nut mod tod";
pub const MUSIC: &str = "mp3 wav flac m4a aac ogg oga opus wma ape aif aiff aifc alac amr ac3 eac3 dts mka m4b mp2 mpc wavpack wv tak tta caf au snd dff dsf weba";
pub const TEXT: &str =
    "txt md markdown mdown mkd log nfo text ini cfg conf csv tsv srt lrc vtt ass plist rst";
pub const CODE: &str = "c h cpp hpp cc hh cxx hxx inl cs csx java kt kts swift go rs dart scala vb fs lua py pyw pyi rb php js mjs cjs jsx ts cts tsx vue svelte html htm xhtml css scss sass less json jsonl jsonc json5 xml xaml yaml yml toml sql sh bash zsh ps1 r gradle glsl hlsl wgsl shader cmake";
pub const MOTION: &str = "gif apng";
// All window hit-testing and drawing use the same device-independent geometry.
pub const TITLE_H: f32 = 36.;
pub const DOCK_RADIUS: f32 = 13.;
pub const DOCK_GAP: f32 = 12.;
pub const TITLE_ACTIONS: f32 = 228.;
pub const TITLE_LEADING: f32 = 112.;
pub const HOME_SETTINGS: f32 = 144.;
pub const START_W: i32 = 736;
pub const START_H: i32 = 450;
pub const MIN_W: i32 = 540;
pub const MIN_H: i32 = 350;
pub const HOLD: Duration = Duration::from_millis(280);
// Ordered from the top of the popup down. 3× is a temporary hold gesture.
pub const SPEEDS: [f64; 5] = [2., 1.5, 1., 0.75, 0.5];
pub const SPEED_LABELS: [&str; 5] = ["2×", "1.5×", "1.0×", "0.75×", "0.5×"];
pub const NORMAL_SPEED: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Photo,
    Movie,
    Animation,
    Music,
    Doc,
}
impl Kind {
    pub fn group(self) -> u8 {
        match self {
            Self::Music => 1,
            Self::Doc => 2,
            _ => 0,
        }
    }
    pub fn timed(self) -> bool {
        matches!(self, Self::Movie | Self::Music)
    }
}
pub fn extension(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
pub fn kind(p: &Path) -> Option<Kind> {
    static TYPES: std::sync::OnceLock<std::collections::HashMap<&'static str, Kind>> =
        std::sync::OnceLock::new();
    let ext = p.extension()?.to_str()?;
    let map = TYPES.get_or_init(|| {
        let mut map = std::collections::HashMap::new();
        for (set, kind) in [
            (PICTURES, Kind::Photo),
            (MOTION, Kind::Animation),
            (CLIPS, Kind::Movie),
            (MUSIC, Kind::Music),
            (TEXT, Kind::Doc),
            (CODE, Kind::Doc),
        ] {
            for suffix in set.split_ascii_whitespace() {
                map.entry(suffix).or_insert(kind);
            }
        }
        map
    });
    if ext.bytes().any(|b| b.is_ascii_uppercase()) {
        map.get(ext.to_ascii_lowercase().as_str()).copied()
    } else {
        map.get(ext).copied()
    }
}
// A .ts file may contain TypeScript or an MPEG transport stream.
// Probe only when opening or grouping, never from a paint callback.
pub fn open_kind(p: &Path) -> Option<Kind> {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ts")) {
        use std::io::Read;
        let mut buf = [0u8; 1024];
        if let Ok(n) = std::fs::File::open(p).and_then(|mut f| f.read(&mut buf)) {
            let b = &buf[..n];
            let video = [188, 192, 204].into_iter().any(|stride| {
                [0, 4]
                    .into_iter()
                    .any(|start| (0..3).all(|i| b.get(start + i * stride) == Some(&0x47)))
            });
            let utf16 = b.starts_with(&[255, 254]) || b.starts_with(&[254, 255]);
            if !video && (utf16 || !b.contains(&0)) {
                return Some(Kind::Doc);
            }
        }
    }
    kind(p)
}
pub fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn time(t: f64) -> String {
    let sec = t.max(0.) as u64;
    if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
    } else {
        format!("{:02}:{:02}", sec / 60, sec % 60)
    }
}
pub fn collect(paths: Vec<PathBuf>, group: Option<u8>) -> Vec<PathBuf> {
    use windows::{core::HSTRING, Win32::UI::Shell::StrCmpLogicalW};
    let siblings = group.is_some();
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            if let Ok(entries) = path.read_dir() {
                let mut list: Vec<_> = entries
                    .flatten()
                    .filter_map(|e| {
                        let name = e.file_name();
                        let k = kind(Path::new(&name))?;
                        let t = e.file_type().ok()?;
                        if !t.is_file() && !t.is_symlink() {
                            return None;
                        }
                        if let Some(want) = group {
                            let actual = if Path::new(&name)
                                .extension()
                                .is_some_and(|s| s.eq_ignore_ascii_case("ts"))
                            {
                                open_kind(&e.path())?
                            } else {
                                k
                            };
                            if actual.group() != want {
                                return None;
                            }
                        }
                        Some((HSTRING::from(name.as_os_str()), e.path()))
                    })
                    .collect();
                list.sort_unstable_by(|(a, _), (b, _)| unsafe { StrCmpLogicalW(a, b) }.cmp(&0));
                files.extend(list.into_iter().map(|(_, p)| p));
            }
        } else if siblings || kind(&path).is_some() {
            files.push(path)
        }
    }
    if !siblings {
        let mut seen = std::collections::HashSet::new();
        files.retain(|f| seen.insert(f.clone()));
    }
    files
}

#[derive(Debug, PartialEq)]
pub enum Gesture {
    Tap(i8),
    Begin(i8),
    End,
}
#[derive(Default)]
pub struct Arrows(Option<(i8, Instant, bool)>);
impl Arrows {
    pub fn press(&mut self, dir: i8, now: Instant) -> Option<Gesture> {
        if self.0.is_some_and(|(d, _, _)| d == dir) {
            return None;
        }
        let stop = self.cancel();
        self.0 = Some((dir, now, false));
        stop
    }
    pub fn tick(&mut self, now: Instant) -> Option<Gesture> {
        let (d, t, active) = self.0.as_mut()?;
        if !*active && now.duration_since(*t) >= HOLD {
            *active = true;
            Some(Gesture::Begin(*d))
        } else {
            None
        }
    }
    pub fn release(&mut self, dir: i8) -> Option<Gesture> {
        let (d, _, active) = self.0?;
        if d != dir {
            return None;
        }
        self.0 = None;
        Some(if active {
            Gesture::End
        } else {
            Gesture::Tap(d)
        })
    }
    pub fn cancel(&mut self) -> Option<Gesture> {
        self.0
            .take()
            .and_then(|(_, _, active)| active.then_some(Gesture::End))
    }
    pub fn active(&self) -> i8 {
        self.0
            .map_or(0, |(d, _, active)| if active { d } else { 0 })
    }
    pub fn pressed(&self) -> bool {
        self.0.is_some()
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn cx(self) -> f32 {
        self.x + self.w / 2.
    }
    pub fn cy(self) -> f32 {
        self.y + self.h / 2.
    }
    pub fn part(self, x: f32) -> f64 {
        ((x - self.x) / self.w).clamp(0., 1.) as f64
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Previous,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SideNav {
    pub side: Side,
    pub button: Rect,
    pub direct: bool,
}

impl SideNav {
    // Use the visible content area so an open sidebar never becomes a target.
    pub fn at(view: Rect, (x, y): (f32, f32)) -> Option<Self> {
        if !view.contains(x, y) {
            return None;
        }
        let zone = view.w / 5.;
        let inset = 36_f32.min(zone * 0.5);
        let (side, cx) = if x < view.x + zone {
            (Side::Previous, view.x + inset)
        } else if x >= view.x + view.w - zone {
            (Side::Next, view.x + view.w - inset)
        } else {
            return None;
        };
        let radius = 20_f32.min(inset - 3.);
        if radius <= 0. {
            return None;
        }
        let cy = view.cy();
        let button = Rect::new(cx - radius, cy - radius, 2. * radius, 2. * radius);
        Some(Self {
            side,
            button,
            direct: (x - cx).hypot(y - cy) <= radius,
        })
    }
}

/// Geometry for a vertical, row-based scrollbar. Its hit target is wider than the indicator.
#[derive(Clone, Copy, Debug)]
pub struct Scroll {
    pub track: Rect,
    pub thumb: Rect,
    range: usize,
}
impl Scroll {
    pub fn new(track: Rect, count: usize, rows: usize, offset: usize) -> Option<Self> {
        let range = count.saturating_sub(rows);
        if range == 0 || track.h <= 20. {
            return None;
        }
        let h = (track.h * rows as f32 / count as f32).max(20.);
        let y = track.y + (track.h - h) * offset.min(range) as f32 / range as f32;
        Some(Self {
            track,
            thumb: Rect::new(track.x, y, track.w, h),
            range,
        })
    }
    // Clicking outside the thumb jumps to the pointer. Grabbing inside keeps
    // the specific point on the thumb attached to the mouse until release.
    pub fn grip(&self, y: f32) -> f32 {
        if y >= self.thumb.y && y <= self.thumb.y + self.thumb.h {
            y - self.thumb.y
        } else {
            self.thumb.h * 0.5
        }
    }
    pub fn offset(&self, y: f32, grip: f32) -> usize {
        let ratio = ((y - grip - self.track.y) / (self.track.h - self.thumb.h)).clamp(0., 1.);
        (ratio * self.range as f32).round() as usize
    }
}

#[derive(Default)]
pub struct Camera {
    pub zoom: Option<f32>,
    pub x: f32,
    pub y: f32,
    pub turn: u32,
}
impl Camera {
    pub fn fit(&self, w: f32, h: f32, view: Rect) -> f32 {
        let (w, h) = if self.turn % 2 == 1 { (h, w) } else { (w, h) };
        (view.w / w).min(view.h / h)
    }
    pub fn scale(&self, w: f32, h: f32, view: Rect) -> f32 {
        self.zoom.unwrap_or_else(|| self.fit(w, h, view).min(1.))
    }
    pub fn reset(&mut self) {
        self.zoom = None;
        self.x = 0.;
        self.y = 0.
    }
    pub fn limit(&mut self, w: f32, h: f32, view: Rect) {
        let z = self.scale(w, h, view);
        let (w, h) = if self.turn % 2 == 1 { (h, w) } else { (w, h) };
        // Permit panning at every zoom, keeping a reachable piece on both axes.
        let bound = |image: f32, canvas: f32| {
            let grip = 48_f32.min(image * 0.5).min(canvas * 0.5);
            ((image + canvas) * 0.5 - grip).max(0.)
        };
        let dx = bound(w * z, view.w);
        let dy = bound(h * z, view.h);
        self.x = self.x.clamp(-dx, dx);
        self.y = self.y.clamp(-dy, dy)
    }
    pub fn pan(&mut self, w: f32, h: f32, view: Rect, dx: f32, dy: f32) {
        self.x += dx;
        self.y += dy;
        self.limit(w, h, view);
    }
    pub fn moved(&self) -> bool {
        self.x.abs() > 0.1 || self.y.abs() > 0.1
    }
    pub fn center(&mut self) {
        self.x = 0.;
        self.y = 0.;
    }
    pub fn zoom_at(&mut self, w: f32, h: f32, view: Rect, point: (f32, f32), z: f32) {
        let old = self.scale(w, h, view);
        let (x, y) = (point.0 - view.cx(), point.1 - view.cy());
        let z = z.clamp(0.002, 64.);
        self.x = x - (x - self.x) * z / old;
        self.y = y - (y - self.y) * z / old;
        self.zoom = Some(z);
        self.limit(w, h, view)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outer_fifths_follow_the_viewport_and_exclude_chrome() {
        let v = Rect::new(268., 36., 600., 350.);
        let side = |x| SideNav::at(v, (x, v.cy())).map(|n| n.side);
        assert_eq!(side(267.), None);
        assert_eq!(side(268.), Some(Side::Previous));
        assert_eq!(side(387.9), Some(Side::Previous));
        assert_eq!(side(388.), None);
        assert_eq!(side(747.9), None);
        assert_eq!(side(748.), Some(Side::Next));
        assert_eq!(side(868.), None);
        assert!(SideNav::at(v, (304., v.cy())).unwrap().direct);
        assert!(!SideNav::at(v, (304., 90.)).unwrap().direct);
        assert!(SideNav::at(v, (304., 35.)).is_none());
        assert!(SideNav::at(v, (304., 386.)).is_none());
    }
    #[test]
    fn arrows() {
        let mut k = Arrows::default();
        let t = Instant::now();
        for dir in [-1, 1] {
            assert_eq!(k.press(dir, t), None);
            assert_eq!(k.tick(t + HOLD - Duration::from_millis(1)), None);
            assert_eq!(k.release(dir), Some(Gesture::Tap(dir)));
            assert_eq!(k.release(dir), None);
            k.press(dir, t);
            assert_eq!(k.tick(t + HOLD), Some(Gesture::Begin(dir)));
            assert_eq!(k.press(dir, t + HOLD), None);
            assert_eq!(k.tick(t + HOLD * 2), None);
            assert_eq!(k.release(dir), Some(Gesture::End));
            assert_eq!(k.cancel(), None);
        }
    }
    #[test]
    fn chord_and_focus_loss() {
        let mut k = Arrows::default();
        let t = Instant::now();
        k.press(-1, t);
        k.tick(t + HOLD);
        assert_eq!(k.press(1, t + HOLD), Some(Gesture::End));
        assert_eq!(k.release(-1), None);
        assert_eq!(k.tick(t + HOLD * 2), Some(Gesture::Begin(1)));
        assert_eq!(k.cancel(), Some(Gesture::End));
        assert_eq!(k.release(1), None);
        k.press(1, t);
        assert_eq!(k.cancel(), None);
        assert_eq!(k.release(1), None);
    }
    #[test]
    fn clock() {
        assert_eq!(time(3661.1), "1:01:01");
        assert_eq!(time(-1.), "00:00")
    }
    #[test]
    fn formats() {
        assert_eq!(kind(Path::new("样张.JpEg")), Some(Kind::Photo));
        assert_eq!(kind(Path::new("x.MKV")), Some(Kind::Movie));
        assert_eq!(kind(Path::new("Info.PLiST")), Some(Kind::Doc));
        assert_eq!(kind(Path::new("hello.txt")), Some(Kind::Doc));
        assert_eq!(kind(Path::new("readme.MD")), Some(Kind::Doc));
        for ext in MUSIC.split_whitespace() {
            assert_eq!(kind(Path::new(&format!("a.{ext}"))), Some(Kind::Music))
        }
        assert_eq!(kind(Path::new("unknown.exe")), None)
    }
    #[test]
    fn drag_small_fit_zoom_and_rotation() {
        let v = Rect::new(0., 48., 800., 600.);
        for (w, h, z, turn) in [
            (360., 180., None, 0),
            (1600., 1200., None, 0),
            (120., 220., Some(1.), 1),
            (1600., 900., Some(2.), 3),
        ] {
            let mut c = Camera {
                zoom: z,
                turn,
                ..Default::default()
            };
            c.pan(w, h, v, 102., -55.);
            assert_eq!((c.x, c.y), (102., -55.));
            c.limit(w, h, v);
            assert_eq!((c.x, c.y), (102., -55.));
            c.center();
            assert!(!c.moved());
            assert_eq!((c.zoom, c.turn), (z, turn));
        }
    }
    #[test]
    fn pan_extreme_and_return_without_a_dead_zone() {
        let v = Rect::new(0., 0., 800., 600.);
        let mut c = Camera::default();
        c.pan(320., 140., v, 10000., -10000.);
        assert_eq!((c.x, c.y), (512., -322.));
        c.pan(320., 140., v, -9., 12.);
        assert_eq!((c.x, c.y), (503., -310.));
        c.limit(8., 8., v);
        assert_eq!((c.x, c.y), (400., -300.));
        c.reset();
        assert!(!c.moved());
    }
    #[test]
    fn scrollbar_grip_and_limits() {
        let track = Rect::new(780., 108., 14., 400.);
        assert!(Scroll::new(track, 4, 5, 1).is_none());
        for count in [6, 17, 10000] {
            let s = Scroll::new(track, count, 5, 1).unwrap();
            let y = s.thumb.y + 6.;
            assert_eq!(s.offset(y, s.grip(y)), 1);
            assert_eq!(s.offset(0., s.grip(y)), 0);
            assert_eq!(s.offset(800., s.grip(y)), count - 5);
            assert_eq!(s.grip(0.), s.thumb.h / 2.);
        }
    }
    #[test]
    fn zoom_anchor() {
        let mut c = Camera::default();
        let v = Rect::new(0., 0., 800., 600.);
        c.zoom_at(1600., 1200., v, (500., 300.), 1.);
        assert_eq!(c.x, -100.);
        assert_eq!(c.y, 0.);
        c.zoom_at(1600., 1200., v, (500., 300.), 0.5);
        assert_eq!(c.x, 0.);
        c.turn = 1;
        assert_eq!(c.fit(1600., 1200., v), 0.375);
    }
}
