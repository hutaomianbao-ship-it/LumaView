//! Fluent-inspired surfaces. All dimensions are in DIPs, including the hit rectangles.
use super::*;
#[path = "dialog.rs"]
mod dialog;
#[path = "tray_menu.rs"]
pub(crate) mod tray_menu;
use crate::paint::{BOLD, CENTER, LATIN, LEFT, RIGHT};
use Rect as R;

#[derive(Clone, Copy)]
struct Palette {
    ink: u32,
    muted: u32,
    off: u32,
    accent: u32,
    on_accent: u32,
    over_accent: u32,
    bg: u32,
    canvas: u32,
    panel: u32,
    surface: u32,
    rule: u32,
    hover: u32,
    down: u32,
    selected: u32,
    track: u32,
    glow: u32,
    tip: u32,
}
const NIGHT: Palette = Palette {
    ink: 0xf4f6f9,
    muted: 0xacb7c4,
    off: 0x666d78,
    accent: 0x78ebd4,
    on_accent: 0x0a2b2b,
    over_accent: 0x91efdb,
    bg: 0x13171c,
    canvas: 0x0b0d10,
    panel: 0x181d23,
    surface: 0x252930,
    rule: 0x19ffffff,
    hover: 0x18ffffff,
    down: 0x28ffffff,
    selected: 0x1969e4c9,
    track: 0x40454e,
    glow: 0x2228b4ad,
    tip: 0x30343b,
};
const DAY: Palette = Palette {
    ink: 0x17232c,
    muted: 0x52616e,
    off: 0xa0aab1,
    accent: 0x00776b,
    on_accent: 0xffffff,
    over_accent: 0x00665a,
    bg: 0xf8fafb,
    canvas: 0xe9edf0,
    panel: 0xf3f6f8,
    surface: 0xffffff,
    rule: 0x21132e41,
    hover: 0x10132e41,
    down: 0x20132e41,
    selected: 0x19008279,
    track: 0xbfcbd2,
    glow: 0x275ed7d2,
    tip: 0xffffff,
};
fn sq(cx: f32, cy: f32, n: f32) -> R {
    R::new(cx - n / 2., cy - n / 2., n, n)
}
impl App {
    fn palette(&self) -> Palette {
        if self.light {
            DAY
        } else {
            NIGHT
        }
    }
    pub(super) fn paint(&mut self) {
        if unsafe { IsIconic(self.hwnd).as_bool() } {
            return;
        }
        let (w, h) = self.box_px;
        let mut c = match self.canvas.take() {
            Some(mut c) => {
                if c.resize(w, h, self.d * 96.).is_err() {
                    self.redraw();
                    return;
                }
                c
            }
            None => match Canvas::new(self.hwnd, w, h, self.d * 96.) {
                Ok(c) => c,
                Err(e) => {
                    trace(&format!("draw error {e}"));
                    return;
                }
            },
        };
        // Decoding starts before ShowWindow. Pick up any completed image or
        // preview before rendering so fast opens never flash a loading screen.
        if self.first && self.loading {
            self.incoming();
        }
        let p = self.palette();
        let hot_tip = self
            .hits
            .iter()
            .find(|h| h.action == self.hot && !h.tip.is_empty())
            .map(|h| h.tip);
        self.hits.clear();
        let active = self.active();
        c.start(if !active {
            p.bg
        } else if self.error.is_none()
            && !self.loading
            && !self.music()
            && (self.full() || self.kind == Kind::Movie)
        {
            0
        } else {
            p.canvas
        });
        if !active {
            self.welcome(&mut c)
        } else {
            c.release_home();
            self.content(&mut c);
            self.draw_map(&mut c);
        }
        if self.panel != Some(Panel::Files) {
            self.gallery.hide()
        }
        let bars = self.bars();
        if bars.title() {
            self.top(&mut c, hot_tip)
        }
        if let Some(panel) = self.panel {
            self.sidebar(&mut c, panel)
        }
        let native = self.front() || self.editor.is_some();
        if active && bars.dock() && native && !self.layer_failed {
            let mut layer = self.dock_layer.take();
            let count = self.hits.len();
            match crate::paint::Layer::draw(
                &mut layer,
                self.hwnd,
                self.dock_rect(),
                self.d,
                |canvas| self.bottom(canvas),
            ) {
                Ok(()) => self.dock_layer = layer,
                Err(e) => {
                    trace(&format!("dock layer failed {e}"));
                    self.hits.truncate(count);
                    self.layer_failed = true;
                    self.layout();
                }
            }
        } else {
            self.dock_layer = None;
        }
        if active && bars.dock() && self.dock_layer.is_none() {
            self.bottom(&c)
        }
        // Resolve the side target after the dock, navigator and panels have
        // registered their higher-priority hit areas.
        let side = self.visible_side();
        if let Some(nav) = side.filter(|_| self.using_mpv && !self.music() && !self.layer_failed) {
            let mut layer = self.arrow_layer.take();
            match crate::paint::Layer::draw(&mut layer, self.hwnd, nav.button, self.d, |canvas| {
                self.side_arrow(canvas, nav)
            }) {
                Ok(()) => self.arrow_layer = layer,
                Err(e) => {
                    trace(&format!("arrow layer failed {e}"));
                    self.layer_failed = true;
                    self.redraw();
                }
            }
        } else {
            self.arrow_layer = None;
        }
        self.sync_video(side);
        if let Some(nav) = side.filter(|_| self.arrow_layer.is_none()) {
            self.side_arrow(&c, nav);
        }
        if self.popup.is_none()
            && (self.edge_controls() || self.window_tools())
            && self.drag.is_none()
            && self.focus == Action::None
        {
            let hot = self.pick().0;
            if self.hot != hot {
                self.hot = hot;
                self.tip = false;
                self.redraw();
                if self.mouse.0 >= 0. {
                    self.cursor()
                }
            }
        }
        if self.focus != Action::None {
            if let Some(h) = self.hits.iter().find(|h| h.action == self.focus) {
                let r = h.rect;
                c.border(r, 7., p.accent);
                c.border(R::new(r.x - 1., r.y - 1., r.w + 2., r.h + 2.), 8., p.accent);
            } else {
                self.focus = Action::None;
            }
        }
        if let Some((ref text, _)) = self.hint.as_ref().filter(|_| self.editor.is_none()) {
            let width = (text.chars().count() as f32 * 14. + 32.).min(self.view().w - 12.);
            let r = R::new(
                self.view().cx() - width * 0.5,
                self.view().y + 12.,
                width,
                32.,
            );
            c.round(r, 10., p.tip);
            c.border(r, 10., p.rule);
            c.text(text, r, 13., CENTER, p.ink)
        }
        if self.tip && self.editor.is_none() && (!self.front() || self.hot == Action::PanelClose) {
            if let Some(hit) = self
                .hits
                .iter()
                .find(|h| h.action == self.hot && !h.tip.is_empty())
            {
                let width = hit
                    .tip
                    .chars()
                    .map(|ch| if ch.is_ascii() { 7. } else { 13. })
                    .sum::<f32>()
                    + 24.;
                let y = if hit.rect.y < 72. {
                    hit.rect.y + hit.rect.h + 7.
                } else {
                    hit.rect.y - 38.
                };
                let r = R::new(
                    (hit.rect.cx() - width / 2.).clamp(6., (self.w - width - 6.).max(6.)),
                    y,
                    width,
                    30.,
                );
                c.round(r, 6., p.tip);
                c.border(r, 6., p.rule);
                c.text(hit.tip, r, 12., CENTER, p.ink)
            }
        }
        if c.end().is_ok() {
            self.canvas = Some(c);
            if self.first {
                trace("window painted");
                self.first = false
            }
            if self.loading && !self.drawn && self.picture.is_some() {
                trace("preview painted");
                self.drawn = true
            }
            if self.waiting_for_paint {
                self.start_player()
            }
            if active && !self.loading && !self.drawn && self.error.is_none() {
                trace(&format!(
                    "ready {} {}x{}",
                    self.id, self.status.w, self.status.h
                ));
                trace(if self.bars().dock() {
                    "ready dock visible"
                } else {
                    "ready dock hidden"
                });
                self.drawn = true;
                // Never start extension discovery before the first real frame.
                unsafe {
                    SetTimer(self.hwnd, context::PREFETCH, 150, None);
                }
            }
        } else {
            self.redraw()
        }
    }
    fn hitbox(&mut self, action: Action, rect: R, tip: &'static str) -> bool {
        self.hits.push(Hit { action, rect, tip });
        self.hot == action && self.drag.as_ref().is_none_or(|d| d.action == action)
    }
    fn pressed(&self, a: Action) -> bool {
        self.drag.as_ref().is_some_and(|d| d.action == a)
    }
    fn btn(&mut self, c: &Canvas, a: Action, r: R, glyph: char, size: f32, tip: &'static str) {
        let p = self.palette();
        let on = match a {
            Action::List => self.panel == Some(Panel::Files),
            Action::Keys => self.panel == Some(Panel::Keys),
            Action::Repeat => self.opt.repeat,
            Action::Center => self.camera.moved(),
            _ => false,
        };
        let disabled = matches!(a, Action::Next | Action::Prev) && self.files.len() < 2;
        let over = !disabled && self.hitbox(a, r, tip);
        let caption = matches!(a, Action::Min | Action::Max | Action::Close);
        let pressed = self.pressed(a);
        let color = if disabled {
            p.off
        } else if over && a == Action::Close {
            0xffffff
        } else if on {
            p.accent
        } else if !over && r.cy() <= TITLE_H && !caption {
            p.muted
        } else {
            p.ink
        };
        if over || on {
            let fill = if a == Action::Close {
                0xcb3044
            } else if pressed {
                p.down
            } else if over {
                p.hover
            } else {
                p.selected
            };
            if caption {
                c.block(r, fill)
            } else {
                c.round(r, 7., fill)
            }
        }
        if a == Action::Full {
            c.fullscreen_icon(r, self.full(), pressed, color)
        } else {
            c.icon(glyph, r, if pressed { size - 1. } else { size }, color)
        }
    }
    fn top(&mut self, c: &mut Canvas, tip: Option<&str>) {
        let p = self.palette();
        let w = self.w;
        let cy = TITLE_H / 2.;
        let button = |x| sq(x, cy, 30.);
        if self.active() {
            c.block(R::new(0., 0., w, TITLE_H), p.bg);
            c.block(R::new(0., TITLE_H - 0.7, w, 0.7), p.rule);
            self.btn(
                c,
                if self.clean && !self.full() {
                    Action::Clean
                } else {
                    Action::Home
                },
                button(21.),
                '\u{e72b}',
                15.,
                if self.full() {
                    "返回首页"
                } else if self.clean {
                    "退出纯净窗口   Esc"
                } else {
                    "返回首页   Esc"
                },
            );
            c.block(R::new(41., cy - 7., 1., 14.), p.rule);
            self.btn(
                c,
                Action::Open,
                button(62.),
                '\u{e8e5}',
                15.,
                "打开文件   Ctrl + O",
            );
            self.btn(
                c,
                Action::Folder,
                button(95.),
                '\u{e838}',
                15.,
                "打开文件夹   Ctrl + Shift + O",
            );
            let mut label = name(&self.files[self.index]);
            if self.edited() {
                label.insert_str(0, "●  ")
            }
            let mut color = p.ink;
            if self.editor.is_some() {
                if let Some((text, _)) = &self.hint {
                    label = text.clone();
                    color = p.accent
                }
            }
            if self.tip && (self.front() || self.editor.is_some()) {
                if let Some(text) = tip {
                    label = text.to_string();
                    color = p.accent
                }
            }
            if self.arrows.active() != 0 {
                label = if self.arrows.active() > 0 {
                    "3×   向前快进"
                } else {
                    "3×   向后回看"
                }
                .into();
                color = p.accent;
            }
            let end = w - TITLE_ACTIONS - 5.;
            // Keep the filename centered in the entire window where there is space.
            let start = if w >= 704. {
                TITLE_ACTIONS + 5.
            } else {
                TITLE_LEADING + 6.
            };
            let info = self.status.w > 0 && self.photo() && !self.loading;
            if info && w >= 660. {
                let size = format!("{} × {}", self.status.w, self.status.h);
                c.text(
                    &size,
                    R::new(TITLE_LEADING + 5., 0., 100., TITLE_H),
                    11.5,
                    LEFT | LATIN,
                    p.muted,
                );
            }
            let start = if info && w >= 660. {
                start.max(221.)
            } else {
                start
            };
            c.text(
                &label,
                R::new(start, 0., end - start, TITLE_H),
                12.5,
                CENTER,
                color,
            );
            self.btn(
                c,
                Action::List,
                button(w - 212.),
                '\u{e99c}',
                15.,
                if self.editor.is_some() {
                    "文件列表   Ctrl + L"
                } else {
                    "文件列表   L"
                },
            );
        } else {
            c.mark(sq(23., cy, 20.));
            c.text("映格", R::new(41., 0., 35., TITLE_H), 13., BOLD, p.ink);
            c.text(
                "LumaView",
                R::new(75., 0., 68., TITLE_H),
                13.,
                LATIN | BOLD,
                p.muted,
            );
            self.btn(
                c,
                Action::Defaults,
                button(HOME_SETTINGS + 16.),
                '\u{e713}',
                14.,
                "管理 Windows 默认打开方式",
            );
            self.btn(
                c,
                Action::NewText,
                button(w - 212.),
                '\u{e8a5}',
                15.,
                "新建文本   Ctrl + N",
            );
        }
        self.btn(
            c,
            Action::Theme,
            button(w - 180.),
            if self.light { '\u{e7a1}' } else { '\u{e706}' },
            15.,
            if self.light {
                "切换到深色   T"
            } else {
                "切换到浅色   T"
            },
        );
        self.btn(
            c,
            Action::Keys,
            button(w - 148.),
            '\u{e765}',
            16.,
            "快捷键   F1",
        );
        c.block(R::new(w - 127., cy - 7., 1., 14.), p.rule);
        if self.full() {
            let exit = R::new(w - 117., cy - 14., 108., 28.);
            let over = self.hitbox(Action::ExitFull, exit, "退出全屏   Esc");
            c.round(exit, 6., if over { p.hover } else { p.surface });
            c.text(
                "退出全屏",
                R::new(exit.x + 10., exit.y, 62., exit.h),
                12.5,
                LEFT,
                p.ink,
            );
            c.text(
                "Esc",
                R::new(exit.x + 68., exit.y, 31., exit.h),
                12.,
                CENTER | LATIN,
                p.muted,
            );
            return;
        }
        let max = unsafe { IsZoomed(self.hwnd).as_bool() };
        for (i, action, glyph, title) in [
            (3, Action::Min, '\u{e921}', "最小化"),
            (
                2,
                Action::Max,
                if max { '\u{e923}' } else { '\u{e922}' },
                if max { "还原" } else { "最大化" },
            ),
            (1, Action::Close, '\u{e8bb}', "关闭"),
        ] {
            self.btn(
                c,
                action,
                R::new(w - i as f32 * 40., 0., 40., TITLE_H),
                glyph,
                11.,
                title,
            )
        }
    }

    fn welcome(&mut self, c: &mut Canvas) {
        let p = self.palette();
        let v = self.view();
        c.horizon(R::new(0., 0., v.w, self.h), self.light);
        let inset = (v.w * 0.042).clamp(16., 48.);
        let cy = self.h - (self.h * 0.111).clamp(40., 62.);
        let slim = v.w < 400.;
        let width = if slim { 111. } else { 130. };
        let x = if slim { v.cx() - width - 5. } else { inset };
        for (i, a, glyph, label, tip) in [
            (0, Action::Open, '\u{e8e5}', "打开文件", "Ctrl + O"),
            (
                1,
                Action::Folder,
                '\u{e838}',
                "打开文件夹",
                "Ctrl + Shift + O",
            ),
        ] {
            let mut b = R::new(x + i as f32 * (width + 10.), cy - 18., width, 36.);
            let over = self.hitbox(a, b, tip);
            if self.pressed(a) {
                b.y += 1.
            }
            let ink = if i == 0 { p.on_accent } else { p.ink };
            if i == 0 {
                c.round(b, 9., if over { p.over_accent } else { p.accent });
            } else {
                c.round(b, 9., if self.light { 0xedffffff } else { 0xc02c3744 });
                if over {
                    c.round(b, 9., p.hover)
                }
                c.border(b, 9., p.rule);
            }
            let left = b.cx() - if i == 0 { 38. } else { 44. };
            c.icon(glyph, sq(left + 8., b.cy(), 20.), 16., ink);
            c.text(label, R::new(left + 24., b.y, 70., b.h), 13., LEFT, ink);
        }
        if v.w >= 510. {
            c.text(
                "拖入文件或文件夹即可打开",
                R::new(
                    x + width * 2. + 24.,
                    cy - 17.,
                    v.w - inset - x - width * 2. - 24.,
                    34.,
                ),
                12.5,
                RIGHT,
                p.muted,
            );
        }
    }

    fn draw_map(&mut self, c: &mut Canvas) {
        if self.tools.map.is_none() {
            return;
        }
        let Some(nav) = self.navigator() else { return };
        let p = self.palette();
        self.hitbox(Action::Navigator, nav.panel, "");
        self.surface(c, nav.panel, 8.);
        let Some(photo) = &self.picture else { return };
        c.block(nav.image, p.canvas);
        c.photo(self.id, photo, nav.image, nav.bitmap, self.camera.turn);
        let a = nav.frame;
        let b = nav.image;
        for r in [
            R::new(b.x, b.y, b.w, a.y - b.y),
            R::new(b.x, a.y + a.h, b.w, b.y + b.h - a.y - a.h),
            R::new(b.x, a.y, a.x - b.x, a.h),
            R::new(a.x + a.w, a.y, b.x + b.w - a.x - a.w, a.h),
        ] {
            if r.w > 0. && r.h > 0. {
                c.block(r, 0x8805080a)
            }
        }
        c.border(a, 1., 0xffffff);
        c.border(
            R::new(a.x - 1., a.y - 1., a.w + 2., a.h + 2.),
            2.,
            0x80000000,
        );
    }

    fn surface(&self, c: &Canvas, r: R, radius: f32) {
        // The shadow keeps the controls legible over light and dark photographs.
        for (spread, alpha) in [(5., 0x06000000), (3., 0x0b000000), (1., 0x19000000)] {
            c.round(
                R::new(
                    r.x - spread,
                    r.y - spread + 2.,
                    r.w + 2. * spread,
                    r.h + 2. * spread,
                ),
                radius + spread,
                alpha,
            );
        }
        let fill = if self.light { 0xf5f9fbfc } else { 0xee171c23 };
        c.round(
            r,
            radius,
            if self.editor.is_some() {
                fill | 0xff000000
            } else {
                fill
            },
        );
        c.border(r, radius, if self.light { 0x22103149 } else { 0x36ffffff });
    }

    fn content(&mut self, c: &mut Canvas) {
        let v = self.view();
        let p = self.palette();
        if let Some(ref msg) = self.error {
            c.icon('\u{e946}', sq(v.cx(), v.cy() - 70., 45.), 35., p.accent);
            c.text(
                "无法打开文件",
                R::new(v.x, v.cy() - 40., v.w, 40.),
                21.,
                CENTER | BOLD,
                p.ink,
            );
            c.text(
                msg,
                R::new(v.x + 10., v.cy() + 5., v.w - 20., 28.),
                13.,
                CENTER,
                p.muted,
            );
            let r = R::new(v.cx() - 58., v.cy() + 54., 116., 38.);
            let over = self.hitbox(Action::Retry, r, "");
            c.round(r, 9., if over { p.over_accent } else { p.accent });
            c.text("重新加载", r, 14., CENTER | BOLD, p.on_accent);
        } else if self.editor.is_some() {
            c.block(
                R::new(0., v.y, self.w, self.h - v.y),
                if self.light { 0xfdfcfa } else { 0x181b1f },
            )
        } else if self.music() {
            self.hitbox(Action::Area, v, "");
            self.music_view(c);
        } else if self.loading {
            // Navigation belongs to the playlist, even while a decoder starts.
            // Keep the center inert until the media is ready.
            if self.kind != Kind::Doc && self.files.len() > 1 {
                let zone = v.w / 5.;
                for x in [v.x, v.x + v.w - zone] {
                    self.hitbox(Action::Area, R::new(x, v.y, zone, v.h), "");
                }
            }
            if let Some(p) = &self.picture {
                let (w, h) = (p.width as f32, p.height as f32);
                let z = if self.opt.fill && self.kind == Kind::Movie {
                    (v.w / w).max(v.h / h)
                } else {
                    (v.w / w).min(v.h / h)
                };
                let r = R::new(v.cx() - w * z / 2., v.cy() - h * z / 2., w * z, h * z);
                c.block(v, 0);
                if !c.photo(self.id, p, v, r, 0) {
                    self.picture = None;
                }
            } else {
                c.text(
                    "正在打开…",
                    R::new(v.x, v.cy() - 20., v.w, 40.),
                    15.,
                    CENTER,
                    p.muted,
                );
            }
        } else {
            self.hitbox(Action::Area, v, "");
            if let Some(ref p) = self.picture {
                let v = self.media_view();
                let z = self.scale() / self.d;
                let (w, h) = (p.source.0 as f32 * z, p.source.1 as f32 * z);
                // Snap the centered origin separately from the mouse delta.
                // On an odd-sized viewport at 150% DPI a half-pixel origin can
                // otherwise round in opposite directions across a single drag.
                let align = |base: f32, pan: f32| {
                    ((base * self.d).round() + (pan * self.d).round()) / self.d
                };
                let dest = R::new(
                    align(v.cx() - w / 2., self.camera.x),
                    align(v.cy() - h / 2., self.camera.y),
                    w,
                    h,
                );
                if !c.photo(self.id, p, v, dest, self.camera.turn) {
                    self.picture = None;
                    self.loading = true;
                    self.open_player(Kind::Photo)
                }
            }
        }
    }

    fn side_arrow(&self, c: &Canvas, nav: SideNav) {
        let r = nav.button;
        let p = self.palette();
        let pressed = self.drag.as_ref().is_some_and(|d| d.side.is_some());
        let accent = nav.direct || pressed;
        if !self.front() {
            c.dot(r.cx(), r.cy() + 2., r.h / 2. + 2., 0x20000000);
        }
        let bg = if accent {
            p.accent
        } else if self.light {
            0xeef9fbfc
        } else {
            0xd5171c23
        };
        c.dot(r.cx(), r.cy(), r.h / 2., bg);
        c.border(
            r,
            r.h / 2.,
            if self.light { 0x28103149 } else { 0x44ffffff },
        );
        c.icon(
            if nav.side == Side::Previous {
                '\u{e76b}'
            } else {
                '\u{e76c}'
            },
            r,
            if pressed { 15. } else { 17. },
            if accent { p.on_accent } else { p.ink },
        );
    }
    // Playback ticks only change the floating controls. Leave the underlying
    // window and its hit-test map alone until geometry or pointer state changes.
    pub(super) fn refresh_transport(&mut self) {
        if !self.front() || self.dock_layer.is_none() || self.layer_failed {
            self.redraw();
            return;
        }
        let count = self.hits.len();
        let mut layer = self.dock_layer.take();
        let ok =
            crate::paint::Layer::draw(&mut layer, self.hwnd, self.dock_rect(), self.d, |canvas| {
                self.bottom(canvas)
            })
            .is_ok();
        self.hits.truncate(count);
        if ok {
            self.dock_layer = layer
        } else {
            self.redraw()
        }
    }
    fn bottom(&mut self, c: &Canvas) {
        let dock = self.dock_rect();
        self.hitbox(Action::None, dock, "");
        self.surface(c, dock, DOCK_RADIUS);
        if self.photo() && self.error.is_none() {
            self.photo_bar(c);
            return;
        }
        let cy = if self.timed() && self.error.is_none() {
            dock.y + dock.h - 21.
        } else {
            dock.cy()
        };
        self.full_button(c, dock.x + dock.w - 23., cy);
        if self.error.is_some() {
            self.pager(c, dock.x + 7., cy)
        } else if self.kind == Kind::Doc {
            self.text_bar(c, cy)
        } else {
            self.transport(c, cy, dock.y)
        }
    }

    fn full_button(&mut self, c: &Canvas, x: f32, y: f32) {
        self.btn(
            c,
            Action::Full,
            sq(x, y, 30.),
            '\u{e740}',
            15.,
            if self.full() {
                "退出全屏   Esc"
            } else {
                "全屏   F11"
            },
        );
    }

    fn pager(&mut self, c: &Canvas, left: f32, cy: f32) {
        let p = self.palette();
        self.btn(
            c,
            Action::Prev,
            sq(left + 15., cy, 30.),
            '\u{e76b}',
            13.,
            "上一个   ←",
        );
        let number = R::new(left + 30., cy - 15., 60., 30.);
        if self.hitbox(Action::Counter, number, "浏览缩略图   L") {
            c.round(number, 6., p.hover)
        }
        let count = self.files.len();
        let label = if count < 1000 {
            format!("{} / {}", self.index + 1, count)
        } else {
            format!("{}", self.index + 1)
        };
        c.text(&label, number, 12., CENTER | LATIN | BOLD, p.ink);
        self.btn(
            c,
            Action::Next,
            sq(left + 105., cy, 30.),
            '\u{e76c}',
            13.,
            "下一个   →",
        );
    }

    fn photo_bar(&mut self, c: &Canvas) {
        let r = self.dock_rect();
        let p = self.palette();
        let cy = r.cy();
        let left = r.x + 6.;
        let line = if self.light { 0x30132e41 } else { 0x32ffffff };
        let divider = |x| c.block(R::new(left + x, cy - 8., 0.85, 16.), line);
        self.pager(c, left, cy);
        divider(126.);
        self.btn(
            c,
            Action::Minus,
            sq(left + 148., cy, 30.),
            '\u{e738}',
            13.,
            "缩小   −",
        );
        let z = R::new(left + 163., cy - 15., 56., 30.);
        if self.hitbox(Action::Actual, z, "原始大小   1") {
            c.round(z, 6., p.hover)
        }
        let zoom = self.scale() * 100.;
        let label = if zoom < 10. {
            format!("{zoom:.1}%")
        } else {
            format!("{zoom:.0}%")
        };
        c.text(&label, z, 13., CENTER | LATIN | BOLD, p.ink);
        self.btn(
            c,
            Action::Plus,
            sq(left + 234., cy, 30.),
            '\u{e710}',
            13.,
            "放大   +",
        );
        divider(256.);
        self.btn(
            c,
            Action::Fit,
            sq(left + 278., cy, 30.),
            '\u{e9a6}',
            15.,
            "适应窗口并居中   0",
        );
        self.btn(
            c,
            Action::Center,
            sq(left + 310., cy, 30.),
            '\u{e81d}',
            15.,
            "居中，保持缩放   C",
        );
        self.btn(
            c,
            Action::Rotate,
            sq(left + 342., cy, 30.),
            '\u{e7ad}',
            15.,
            "向右旋转   R",
        );
        if self.kind == Kind::Animation {
            self.btn(
                c,
                Action::Play,
                sq(left + 374., cy, 30.),
                if self.status.paused {
                    '\u{f5b0}'
                } else {
                    '\u{e769}'
                },
                15.,
                "播放 / 暂停   空格",
            );
        }
        divider(r.w - 48.);
        self.full_button(c, r.x + r.w - 22., cy);
    }

    fn transport(&mut self, c: &Canvas, cy: f32, top: f32) {
        let p = self.palette();
        let dock = self.dock_rect();
        let w = dock.w;
        let left = dock.x;
        let right = left + w;
        let t = self.status;
        let bar = R::new(left + 15., top + 8., w - 30., 15.);
        let hover = self.hitbox(Action::Seek, bar, "") || self.pressed(Action::Seek);
        let ratio = if t.length > 0. {
            (t.time / t.length).clamp(0., 1.) as f32
        } else {
            0.
        };
        let fill = bar.w * ratio;
        let h = if hover { 4. } else { 2.5 };
        let track = R::new(bar.x, bar.cy() - h / 2., bar.w, h);
        c.round(track, h / 2., p.track);
        if fill > 0. {
            c.round(R::new(track.x, track.y, fill, h), h / 2., p.accent)
        }
        c.dot(
            bar.x + fill,
            bar.cy(),
            if hover { 5.5 } else { 3.5 },
            p.accent,
        );

        let wide = w >= 600.;
        let long = t.length >= 3600.;
        let time_w = if long { 134. } else { 96. };
        let label = if self.loading {
            "正在打开…".into()
        } else if hover {
            format!("定位  {}", time(t.length * bar.part(self.mouse.0)))
        } else {
            format!("{}  /  {}", time(t.time), time(t.length))
        };
        c.text(
            &label,
            R::new(left + 15., cy - 14., time_w, 28.),
            12.5,
            LATIN | BOLD,
            if hover { p.accent } else { p.ink },
        );
        let vol = self.opt.volume;
        let vx = left + time_w + 31.;
        self.btn(
            c,
            Action::Mute,
            sq(vx, cy, 30.),
            if vol > 0 { '\u{e767}' } else { '\u{e74f}' },
            15.,
            "静音 / 恢复   M",
        );

        // Reserve room for all three movie buttons even at the minimum window
        // width. Only shift the transport when the centered row would overlap.
        let compact = w < 572.;
        let cx = if self.kind == Kind::Movie {
            let reserved = if wide {
                319.
            } else if compact {
                264.
            } else {
                287.
            };
            dock.cx().min(right - reserved)
        } else {
            dock.cx()
        };
        let side = if wide { 74. } else { 42. };
        let available = (cx - side - 22.) - (vx + 19.);
        if available >= 44. {
            let r = R::new(vx + 19., cy - 12., available.min(70.), 24.);
            let over = self.hitbox(Action::Volume, r, "") || self.pressed(Action::Volume);
            let n = r.w * vol as f32 / 100.;
            c.round(R::new(r.x, cy - 1.5, r.w, 3.), 1.5, p.track);
            let col = if over { p.accent } else { p.muted };
            if n > 0. {
                c.round(R::new(r.x, cy - 1.5, n, 3.), 1.5, col)
            }
            c.dot(r.x + n, cy, if over { 5. } else { 3.5 }, col);
        }

        self.btn(
            c,
            Action::Prev,
            sq(cx - side, cy, 30.),
            '\u{e892}',
            14.,
            "上一个   PgUp",
        );
        if wide {
            self.btn(
                c,
                Action::Back5,
                sq(cx - 42., cy, 30.),
                '\u{eb9e}',
                15.,
                "快退 5 秒   ←",
            );
        }
        let r = sq(cx, cy, 32.);
        let over = self.hitbox(Action::Play, r, "播放 / 暂停   空格");
        c.dot(
            cx,
            cy,
            if self.pressed(Action::Play) {
                14.5
            } else {
                16.
            },
            if over { p.over_accent } else { p.accent },
        );
        c.icon(
            if t.ended {
                '\u{ef3b}'
            } else if t.paused {
                '\u{f5b0}'
            } else {
                '\u{e769}'
            },
            r,
            14.,
            p.on_accent,
        );
        if wide {
            self.btn(
                c,
                Action::Ahead5,
                sq(cx + 42., cy, 30.),
                '\u{eb9d}',
                15.,
                "快进 5 秒   →",
            );
        }
        self.btn(
            c,
            Action::Next,
            sq(cx + side, cy, 30.),
            '\u{e893}',
            14.,
            "下一个   PgDn",
        );
        self.btn(
            c,
            Action::Repeat,
            sq(right - 57., cy, 30.),
            '\u{e8ed}',
            16.,
            if self.music() {
                "单曲循环"
            } else {
                "单个循环"
            },
        );

        let rate = if self.kind == Kind::Movie {
            let button = |offset, width| R::new(right - offset, cy - 13., width, 26.);
            let (sub, rate, r) = if compact {
                (button(201., 35.), button(162., 40.), button(118., 44.))
            } else {
                (button(224., 42.), button(176., 44.), button(126., 50.))
            };
            let show = self.subtitle_menu_open()
                || (self.opt.subtitles.visible
                    && self.status.subtitle != mpv::SubtitleSource::None);
            let over = self.hitbox(Action::Subtitles, sub, "字幕设置   S / Shift+S");
            c.round(
                sub,
                7.,
                if over {
                    p.hover
                } else if show {
                    p.selected
                } else {
                    p.surface
                },
            );
            c.text(
                "字幕",
                sub,
                12.5,
                CENTER | BOLD,
                if show { p.accent } else { p.ink },
            );

            let fill = self.opt.fill;
            let over = self.hitbox(
                Action::Fill,
                r,
                if fill {
                    "恢复原始比例   V"
                } else {
                    "等比放大，裁切填充   V"
                },
            );
            c.round(
                r,
                7.,
                if over {
                    p.hover
                } else if fill {
                    p.selected
                } else {
                    p.surface
                },
            );
            c.text(
                if fill { "填充" } else { "原比例" },
                r,
                12.5,
                CENTER | BOLD,
                if fill { p.accent } else { p.ink },
            );
            rate
        } else {
            R::new(right - 132., cy - 13., 51., 26.)
        };
        let r = rate;
        let over = self.hitbox(Action::Speed, r, "选择播放速度")
            || self.popup.as_ref().is_some_and(|m| m.rows.is_empty());
        let boost = self.arrows.active() != 0;
        c.round(
            r,
            7.,
            if over {
                p.hover
            } else if boost {
                p.selected
            } else {
                p.surface
            },
        );
        c.text(
            if boost {
                "3×"
            } else {
                SPEED_LABELS[SPEEDS
                    .iter()
                    .position(|&s| s == self.opt.speed)
                    .unwrap_or(NORMAL_SPEED)]
            },
            r,
            12.5,
            CENTER | BOLD | LATIN,
            if boost || self.opt.speed != 1. {
                p.accent
            } else {
                p.ink
            },
        );
    }
    pub(super) fn paint_popup(&mut self) {
        use super::speed::{HEIGHT, PAD, ROW, WIDTH};
        let p = self.palette();
        let Some(menu) = self.popup.as_mut() else {
            return;
        };
        let c = &mut menu.canvas;
        c.start(p.panel);
        if let Some(last) = menu.rows.last() {
            let width = context::WIDTH;
            c.border(
                R::new(0.5, 0.5, width - 1., last.top + ROW + PAD - 1.),
                11.,
                p.rule,
            );
            for (i, row) in menu.rows.iter().enumerate() {
                if row.group {
                    c.block(R::new(13., row.top - 5., width - 26., 1.), p.rule);
                }
                let r = R::new(PAD, row.top + 1., width - 2. * PAD, ROW - 2.);
                let over = menu.hover == Some(i);
                if over {
                    c.round(
                        r,
                        7.,
                        if menu.pressed == Some(i) {
                            p.down
                        } else {
                            p.selected
                        },
                    );
                }
                if let context::Command::Subtitle(which) = row.cmd {
                    let enabled = match which {
                        SubtitleSwitch::Visibility => {
                            let source = match self.status.subtitle {
                                mpv::SubtitleSource::None if self.loading => "检测中",
                                mpv::SubtitleSource::None => "无可用字幕",
                                mpv::SubtitleSource::Embedded => "内嵌字幕",
                                mpv::SubtitleSource::External => "外挂字幕",
                            };
                            c.text(source, R::new(83., r.y, 72., r.h), 11.5, LEFT, p.muted);
                            self.opt.subtitles.visible
                        }
                        SubtitleSwitch::External => self.opt.subtitles.external,
                    };
                    c.text(&row.label, R::new(17., r.y, 111., r.h), 13., LEFT, p.ink);
                    c.text(
                        row.key,
                        R::new(width - 117., r.y, 54., r.h),
                        11.5,
                        RIGHT | LATIN,
                        p.muted,
                    );
                    let rail = R::new(width - 49., r.cy() - 8.5, 32., 17.);
                    c.round(rail, 8.5, if enabled { p.accent } else { p.track });
                    c.dot(
                        rail.x + if enabled { 23.5 } else { 8.5 },
                        rail.cy(),
                        6.,
                        if enabled { p.on_accent } else { p.ink },
                    );
                    continue;
                }
                let accent = over || row.icon == '\u{e73e}';
                c.icon(
                    row.icon,
                    sq(23., r.cy(), 22.),
                    15.,
                    if accent { p.accent } else { p.muted },
                );
                c.text(
                    &row.label,
                    R::new(
                        43.,
                        r.y,
                        width
                            - if row.key.is_empty() {
                                53.
                            } else {
                                68. + if row.key.is_ascii() {
                                    row.key.len() as f32 * 6.6
                                } else {
                                    row.key.chars().count() as f32 * 12.
                                }
                            },
                        r.h,
                    ),
                    13.,
                    LEFT,
                    if over { p.accent } else { p.ink },
                );
                if !row.key.is_empty() {
                    c.text(
                        row.key,
                        R::new(width - 105., r.y, 87., r.h),
                        12.,
                        RIGHT | LATIN,
                        p.muted,
                    );
                }
            }
            let _ = c.end();
            return;
        }
        c.border(R::new(0.5, 0.5, WIDTH - 1., HEIGHT - 1.), 11., p.rule);
        for (i, label) in SPEED_LABELS.iter().enumerate() {
            let r = R::new(PAD, PAD + i as f32 * ROW + 1., WIDTH - 2. * PAD, ROW - 2.);
            let selected = menu.selected == i;
            let over = menu.hover == Some(i);
            if over || selected {
                let fill = if over && menu.pressed == Some(i) {
                    p.down
                } else if selected {
                    p.selected
                } else {
                    p.hover
                };
                c.round(r, 7., fill);
            }
            if selected {
                c.icon('\u{e73e}', sq(17., r.cy(), 15.), 10., p.accent);
            }
            let color = if selected { p.accent } else { p.ink };
            let weight = if selected || i == NORMAL_SPEED {
                BOLD
            } else {
                0
            };
            c.text(label, r, 13., CENTER | LATIN | weight, color);
            if i == NORMAL_SPEED && !selected {
                c.block(R::new(r.x + 3., r.cy() - 0.5, 7., 1.), p.muted);
                c.block(R::new(r.x + r.w - 10., r.cy() - 0.5, 7., 1.), p.muted);
            }
        }
        let _ = c.end();
    }

    fn sidebar(&mut self, c: &mut Canvas, panel: Panel) {
        let p = self.palette();
        let v = self.panel_rect(panel);
        let bounds = R::new(v.x, v.y, v.w, self.h - v.y);
        let (x, y, w) = (bounds.x, bounds.y, bounds.w);
        c.block(bounds, p.panel);
        let edge = if panel == Panel::Files { x + w - 1. } else { x };
        c.block(R::new(edge, y, 1., bounds.h), p.rule);
        let title = if panel == Panel::Keys {
            "快捷键".into()
        } else {
            format!("文件列表   ·   {}", self.files.len())
        };
        c.text(&title, R::new(x + 20., y, w - 74., 52.), 16., BOLD, p.ink);
        self.btn(
            c,
            Action::PanelClose,
            sq(x + w - 28., y + 26., 32.),
            '\u{e711}',
            13.,
            "关闭侧栏",
        );
        c.block(R::new(x + 16., y + 52., w - 32., 1.), p.rule);
        if panel == Panel::Keys {
            let keys = if self.kind == Kind::Doc {
                [
                    ("新建文本", "Ctrl + N"),
                    ("打开文件", "Ctrl + O"),
                    ("保存", "Ctrl + S"),
                    ("另存为", "Ctrl + Shift + S"),
                    ("预览 / 编辑 Markdown", "Ctrl + M"),
                    ("重新选择编码", "Ctrl + E"),
                    ("文件列表", "Ctrl + L"),
                    ("放大 / 缩小", "Ctrl + / −"),
                    ("重置字号", "Ctrl + 0"),
                    ("全选", "Ctrl + A"),
                    ("复制 / 粘贴", "Ctrl + C / V"),
                    ("撤销 / 重做", "Ctrl + Z / Y"),
                    ("快捷键", "F1"),
                    ("全屏 / 返回", "F11 / Esc"),
                ]
            } else {
                [
                    ("打开文件", "Ctrl + O"),
                    ("打开文件夹", "Ctrl + Shift + O"),
                    ("切换文件", "PgUp  /  PgDn"),
                    ("缩略图列表", "L"),
                    if self.kind == Kind::Movie {
                        ("显示 / 隐藏字幕", "S")
                    } else {
                        ("拖动图片", "按住左键移动")
                    },
                    if self.kind == Kind::Movie {
                        ("原比例 / 填充", "V")
                    } else {
                        ("图片缩放", "滚轮  /  +  −")
                    },
                    if self.kind == Kind::Movie {
                        ("自动加载外挂字幕", "Shift + S")
                    } else {
                        ("适应窗口 / 原始大小", "0  /  1")
                    },
                    if self.kind == Kind::Movie {
                        ("切换深浅主题", "T")
                    } else {
                        ("居中 / 向右旋转", "C  /  R")
                    },
                    ("播放或暂停", "空格"),
                    ("快退或快进 5 秒", "←  /  →"),
                    ("3 倍速回看或快进", "长按  ←  /  →"),
                    ("音量 / 静音", "↑  ↓  /  M"),
                    ("纯净窗口", "H"),
                    ("全屏 / 返回", "F11  /  Esc"),
                ]
            };
            let step = ((v.h - 60.) / keys.len() as f32).min(40.);
            let size = if step < 20. {
                11.
            } else if step < 24. {
                12.
            } else {
                13.
            };
            for (i, (label, key)) in keys.iter().enumerate() {
                let y = y + 56. + i as f32 * step;
                let accent = matches!(i, 4 | 10);
                c.text(label, R::new(x + 18., y, w - 140., step), size, LEFT, p.ink);
                let kw = key
                    .chars()
                    .map(|ch| if ch.is_ascii() { size * 0.57 } else { size })
                    .sum::<f32>()
                    + 20.;
                let b = R::new(x + w - kw - 18., y + (step - 22.) / 2., kw, 22.);
                if step >= 26. {
                    c.round(b, 5., if accent { p.selected } else { p.surface });
                    c.border(b, 5., p.rule)
                }
                c.text(
                    key,
                    R::new(b.x, y, kw, step),
                    size - 0.5,
                    if step >= 26. { CENTER } else { RIGHT },
                    if accent { p.accent } else { p.muted },
                );
            }
        } else {
            let count = self.files.len();
            let rows = self.rows();
            self.offset = self.offset.min(count.saturating_sub(rows));
            self.gallery
                .show(&self.tx, self.group, &self.files, self.offset, rows);
            for (row, i) in (self.offset..count).take(rows).enumerate() {
                let r = R::new(x + 10., y + 60. + row as f32 * 64., w - 22., 60.);
                let over = self.hitbox(Action::Item(i), r, "");
                let selected = i == self.index;
                if selected || over {
                    c.round(r, 8., if selected { p.selected } else { p.hover })
                }
                if selected {
                    c.round(R::new(r.x, r.cy() - 12., 3., 24.), 1.5, p.accent)
                }
                let file = &self.files[i];
                let item_kind = if selected {
                    Some(self.kind)
                } else if self.kind == Kind::Doc && extension(file) == "ts" {
                    Some(Kind::Doc)
                } else {
                    kind(file)
                };
                let code_file =
                    item_kind == Some(Kind::Doc) && crate::code::language(file).is_some();
                let t = R::new(r.x + 12., r.y + 10., 60., 40.);
                c.round(t, 4., p.surface);
                if let Some(Some(pixels)) = self.gallery.cache.get(file) {
                    c.thumbnail(t, pixels)
                } else {
                    c.icon(
                        match item_kind {
                            Some(Kind::Movie) => '\u{e714}',
                            Some(Kind::Music) => '\u{e8d6}',
                            Some(Kind::Doc) if code_file => '\u{e943}',
                            Some(Kind::Doc) => '\u{e8a5}',
                            _ => '\u{e91b}',
                        },
                        t,
                        18.,
                        p.muted,
                    )
                }
                let label = match item_kind {
                    Some(Kind::Movie) => "视频",
                    Some(Kind::Music) => "音乐",
                    Some(Kind::Doc) if code_file => "代码",
                    Some(Kind::Doc) => "文本",
                    Some(Kind::Animation) => "动图",
                    _ => "图片",
                };
                let meta = format!("{}   ·   {}", extension(file).to_uppercase(), label);
                c.text(
                    &name(file),
                    R::new(r.x + 84., r.y + 7., r.w - 94., 24.),
                    13.,
                    LEFT,
                    if selected { p.accent } else { p.ink },
                );
                c.text(
                    &meta,
                    R::new(r.x + 84., r.y + 31., r.w - 94., 20.),
                    11.5,
                    LEFT,
                    p.muted,
                );
            }
            if let Some(s) = self.scroll() {
                let hover = self.hitbox(Action::Scrollbar, s.track, "");
                let grabbed = self.pressed(Action::Scrollbar);
                let width = if hover || grabbed { 6. } else { 3. };
                let color = if grabbed {
                    p.accent
                } else if hover {
                    p.muted
                } else {
                    p.off
                };
                c.round(
                    R::new(s.track.cx() - width * 0.5, s.thumb.y, width, s.thumb.h),
                    width * 0.5,
                    color,
                );
            }
        }
    }
}

impl App {
    fn music_view(&self, c: &mut Canvas) {
        let v = self.media_view();
        let p = self.palette();
        let track = &self.track;
        if !self.bars().dock() && !self.loading {
            let playing = !self.status.paused && !self.status.ended && self.opt.volume > 0;
            let level = if playing { self.status.level } else { 0. };
            let t = self.status.time as f32;
            let cy = self.dock_rect().cy();
            for i in -18..=18 {
                let x = i as f32;
                let weight = 1. - (x / 19.).abs().powf(1.6);
                let pulse =
                    (t * 7. - x * 0.54).sin() * 0.24 + (t * 11. + x * 1.27).sin() * 0.16 + 0.6;
                let height = 3. + weight * level * pulse * 34.;
                let alpha = (54. + weight * (80. + level * 120.)) as u32;
                c.round(
                    R::new(v.cx() + x * 6. - 1.5, cy - height * 0.5, 3., height),
                    1.5,
                    p.accent | (alpha << 24),
                );
            }
        }
        let narrow = v.w < 556.;
        let art = if narrow {
            (v.h - 151.).min(v.w * 0.6).clamp(86., 240.)
        } else {
            (v.h * 0.64).min(v.w * 0.32).min(398.)
        };
        let gap = (v.w * 0.045).clamp(28., 68.);
        let width = v.w.min(1170.) * 0.81;
        let left = v.cx() - width * 0.5;
        let r = if narrow {
            sq(v.cx(), v.cy() - 64., art)
        } else {
            sq(left + art * 0.5, v.cy(), art)
        };
        c.glow(sq(r.cx(), r.cy(), art * 2.6), p.glow);
        if let Some(cover) = &track.cover {
            c.round(sq(r.cx(), r.cy() + 4., art + 16.), 10., 0x17000000);
            c.round(sq(r.cx(), r.cy(), art + 10.), 6., p.surface);
            c.thumbnail(r, cover);
        } else {
            // A record drawn at native resolution, including a pressed label and grooves.
            let x = r.cx();
            let y = r.cy();
            c.dot(x, y + 5., art * 0.505, 0x25000000);
            c.dot(x, y, art * 0.50, 0x42494e);
            c.dot(x, y, art * 0.496, 0x101419);
            for i in (0..26).rev() {
                let rad = art * (0.216 + i as f32 * 0.0104);
                c.dot(x, y, rad, if i % 8 == 0 { 0x343a3f } else { 0x242a31 });
                c.dot(x, y, rad - 0.95, 0x171c22);
            }
            c.dot(x, y, art * 0.20, 0x70e3cb);
            c.dot(x, y, art * 0.178, 0x56c5b4);
            c.dot(x, y, art * 0.174, 0x70e3cb);
            c.icon(
                '\u{e8d6}',
                sq(x, y - art * 0.095, art * 0.12),
                art * 0.087,
                0x133939,
            );
            c.dot(x, y, art * 0.022, 0x173c3b);
            c.dot(x, y, art * 0.012, p.canvas);
        }
        let (x, y, w, style) = if narrow {
            (v.x + 14., r.y + art + 19., v.w - 28., CENTER)
        } else {
            (
                r.x + art + gap,
                v.cy() - 69.,
                (width - art - gap).max(140.),
                LEFT,
            )
        };
        let scale = if narrow {
            0.72
        } else {
            (v.w / 1010.).clamp(0.8, 1.24)
        };
        let line = |dy: f32, h: f32| R::new(x, y + dy * scale, w, h * scale);
        let state = if self.loading {
            "正在打开"
        } else if self.status.ended {
            "播放结束"
        } else if self.status.paused {
            "已暂停"
        } else {
            "正在播放"
        };
        let label = if self.files.len() > 1 {
            format!("{state}    {} / {}", self.index + 1, self.files.len())
        } else {
            state.into()
        };
        c.text(&label, line(0., 22.), 12.5, style | BOLD, p.accent);
        c.text(
            &track.title,
            line(28., 48.),
            (32. * scale).max(20.),
            style | BOLD,
            p.ink,
        );
        let byline = match (track.artist.is_empty(), track.album.is_empty()) {
            (false, false) => format!("{}   ·   {}", track.artist, track.album),
            (true, false) => track.album.clone(),
            (false, true) => track.artist.clone(),
            _ => String::new(),
        };
        c.text(
            &byline,
            line(81., 29.),
            (17. * scale).max(14.),
            style,
            p.muted,
        );
        c.text(
            &track.details,
            line(if byline.is_empty() { 85. } else { 127. }, 24.),
            13.,
            style | LATIN,
            p.muted,
        );
    }
}

impl App {
    fn text_bar(&mut self, c: &Canvas, cy: f32) {
        let p = self.palette();
        let Some(ed) = self.editor.as_ref() else {
            return;
        };
        let (zoom, md, reading, dirty, new_file, lossy) = (
            ed.zoom,
            ed.markdown,
            ed.reading,
            ed.dirty(),
            ed.new_file,
            ed.doc.lossy,
        );
        let encoding = format!(
            "{}{}",
            ed.doc.codec.label(),
            if ed.doc.bom { " BOM" } else { "" }
        );
        let binary_plist = ed.doc.binary_plist;
        let ending = ed.doc.ending();
        let dock = self.dock_rect();
        let w = dock.w;
        let tight = md && w < 588.;
        let shift = if tight { 56. } else { 0. } - dock.x;
        if !tight {
            self.btn(
                c,
                Action::NewText,
                sq(dock.x + 30., cy, 34.),
                '\u{e8a5}',
                16.,
                "新建文本   Ctrl + N",
            );
            c.block(R::new(dock.x + 55., cy - 9., 1., 18.), p.rule);
        }
        self.btn(
            c,
            Action::Minus,
            sq(80. - shift, cy, 32.),
            '\u{e738}',
            14.,
            "缩小字号   Ctrl + −",
        );
        let r = R::new(100. - shift, cy - 16., 56., 32.);
        if self.hitbox(Action::Fit, r, "重置字号   Ctrl + 0") {
            c.round(r, 6., p.hover)
        }
        c.text(&format!("{zoom}%"), r, 13., LATIN | CENTER | BOLD, p.ink);
        self.btn(
            c,
            Action::Plus,
            sq(176. - shift, cy, 32.),
            '\u{e710}',
            14.,
            "放大字号   Ctrl + +",
        );
        c.block(R::new(200. - shift, cy - 9., 1., 18.), p.rule);
        let x = dock.x + w - 153.;
        if binary_plist {
            c.text(
                "二进制 PLIST  ·  只读",
                R::new(210. - shift, cy - 17., w - 272., 34.),
                13.,
                CENTER | BOLD,
                p.muted,
            );
            return;
        }
        let save = R::new(x, cy - 17., 65., 34.);
        let more = R::new(x + 65., cy - 17., 27., 34.);
        let hover = self.hitbox(Action::Save, save, "保存   Ctrl + S");
        let options = self.hitbox(Action::SaveMore, more, "另存为 / 另存为 UTF-8");
        let focus = dirty || new_file;
        let col = if focus { p.on_accent } else { p.ink };
        let surface = R::new(save.x, save.y, 92., 34.);
        c.round(surface, 8., if focus { p.accent } else { p.surface });
        if options || hover {
            c.round(if options { more } else { save }, 7., p.hover)
        }
        c.border(surface, 8., p.rule);
        c.text("保存", save, 13., CENTER | BOLD, col);
        c.block(
            R::new(more.x, cy - 8., 1., 16.),
            if focus { 0x4d132e41 } else { p.rule },
        );
        c.icon('\u{e70d}', more, 11., col);
        if md {
            let r = R::new(x - 100., cy - 17., 90., 34.);
            let over = self.hitbox(Action::Read, r, "在 Markdown 原文和预览之间切换   Ctrl + M");
            c.round(r, 8., if over { p.hover } else { p.selected });
            c.icon(
                if reading { '\u{e70f}' } else { '\u{e7b3}' },
                sq(r.x + 21., cy, 24.),
                14.,
                p.accent,
            );
            c.text(
                if reading { "编辑" } else { "预览" },
                R::new(r.x + 32., r.y, 48., 34.),
                13.,
                CENTER | BOLD,
                p.accent,
            )
        }
        let end = x - if md { 109. } else { 10. };
        let r = R::new(
            210. - shift,
            cy - 17.,
            (end - 210. + shift - if lossy { 24. } else { 0. }).min(if encoding.len() <= 6 {
                91.
            } else {
                127.
            }),
            34.,
        );
        if !new_file
            && self.hitbox(
                Action::Encoding,
                r,
                if lossy {
                    "请检查文件编码   Ctrl + E"
                } else {
                    "按指定编码重新打开   Ctrl + E"
                },
            )
        {
            c.round(r, 7., p.hover)
        }
        let col = if lossy {
            if self.light {
                0x9a4500
            } else {
                0xffc181
            }
        } else {
            p.muted
        };
        c.text(
            &encoding,
            R::new(r.x + 7., r.y, r.w - 33., 34.),
            12.5,
            LEFT | LATIN,
            col,
        );
        if !new_file {
            c.icon('\u{e70d}', sq(r.x + r.w - 15., cy, 20.), 10., col)
        }
        if lossy {
            c.icon('\u{e7ba}', sq(r.x + r.w + 12., cy, 22.), 14., col)
        } else if end >= r.x + r.w + 44. {
            c.text(
                ending,
                R::new(r.x + r.w, r.y, 44., 34.),
                12.,
                LATIN | CENTER,
                p.muted,
            )
        }
    }
}
