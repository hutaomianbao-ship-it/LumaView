//! Interaction rules shared by fullscreen photos, animated images and video.
//! Points and movement thresholds are in DIPs, so the intent is the same at any DPI.
use std::time::{Duration, Instant};

type Point = (f32, f32);
const EDGE: f32 = 40.;
const REARM: f32 = 18.;
const SLOP: f32 = 5.;
const DWELL: Duration = Duration::from_millis(360);
const IDLE: Duration = Duration::from_millis(1800);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Bars {
    #[default]
    Hidden,
    Title,
    Dock,
    Both,
}
impl Bars {
    pub fn title(self) -> bool {
        matches!(self, Self::Title | Self::Both)
    }
    pub fn dock(self) -> bool {
        matches!(self, Self::Dock | Self::Both)
    }
}

#[derive(Default)]
pub struct Overlay {
    pub bars: Bars,
    dwell: Option<(Bars, Point, Instant)>,
    last_input: Option<Instant>,
    last_point: Option<Point>,
    // Do not wake the controls underneath a parked mouse after a resize,
    // auto-hide, button release, or a pan ending near the edge.
    parked: Option<Point>,
    departed: Option<Instant>,
}

fn distance(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

impl Overlay {
    pub fn hide(&mut self, point: Point) {
        *self = Self {
            last_point: Some(point),
            parked: Some(point),
            ..Self::default()
        }
    }
    pub fn input(&mut self, point: Point, now: Instant) {
        self.last_point = Some(point);
        self.last_input = Some(now);
        self.parked = Some(point);
        self.departed = None;
        self.dwell = None;
    }
    // Changing files must not remove the controls under a stationary pointer.
    // A hidden toolbar stays hidden on keyboard-only navigation.
    pub fn file_changed(&mut self, point: Point, now: Instant) {
        if self.bars.dock() {
            self.bars = Bars::Dock;
            self.input(point, now);
        } else if self.bars == Bars::Hidden && self.last_input.is_some() {
            // Keep the pointer active for repeated side clicks, without
            // revealing the title bar or bottom dock.
            self.input(point, now);
        } else {
            self.hide(point);
        }
    }
    pub fn leave(&mut self, now: Instant) {
        if self.bars.dock() {
            self.last_input = Some(now);
        }
        self.dwell = None;
        self.last_point = None;
        self.parked = None;
        self.departed = None;
    }
    pub fn motion(&mut self, point: Point, height: f32, now: Instant) {
        // Even a one-pixel exit from a hovered dock starts a fresh timeout.
        if self.bars.dock() || self.last_point.is_none_or(|p| distance(p, point) > SLOP) {
            self.last_point = Some(point);
            self.last_input = Some(now);
        }
        // Clipping an embedded video can generate a single mouse move at a
        // different coordinate. Don't rearm the old resting spot on that alone.
        if let Some(parked) = self.parked {
            if distance(parked, point) < REARM {
                self.departed = None;
                self.dwell = None;
                return;
            }
            let left = *self.departed.get_or_insert(now);
            if now.duration_since(left) >= Duration::from_millis(95) {
                self.parked = None;
                self.departed = None;
            }
        }
        let edge = if point.1 < EDGE && !self.bars.title() {
            Bars::Title
        } else if point.1 >= height - EDGE && !self.bars.dock() {
            Bars::Dock
        } else {
            self.dwell = None;
            return;
        };
        if self
            .dwell
            .is_none_or(|(bar, p, _)| bar != edge || distance(p, point) > SLOP)
        {
            self.dwell = Some((edge, point, now))
        }
    }
    pub fn pending(&self, over_dock: bool) -> bool {
        self.dwell.is_some() || (self.last_input.is_some() && !(self.bars.dock() && over_dock))
    }
    pub fn cursor_hidden(&self) -> bool {
        self.bars == Bars::Hidden && self.last_input.is_none()
    }
    pub fn tick(&mut self, point: Point, now: Instant, over_dock: bool) {
        if !self.pending(over_dock) {
            return;
        }
        if let Some((bar, _, start)) = self.dwell {
            if now.duration_since(start) >= DWELL {
                self.bars = bar;
                self.input(point, now);
                return;
            }
        }
        if self
            .last_input
            .is_some_and(|t| now.duration_since(t) >= IDLE)
        {
            // A video clip resize may have reported a single synthetic move
            // just after the bar appeared. Preserve the last intentional
            // interaction as the parked origin in that case.
            let anchor = self.parked.unwrap_or(point);
            self.hide(point);
            self.parked = Some(anchor);
        }
    }
}

/// A window keeps its draggable title. A sweep near the bottom brings the
/// controls back immediately. Fullscreen uses the independent dwell rules above.
#[derive(Default)]
pub struct WindowTools {
    pub dock: Option<Instant>,
    pub map: Option<Instant>,
}

impl WindowTools {
    pub fn reveal(&mut self, now: Instant) {
        self.dock = Some(now);
    }

    pub fn motion(&mut self, y: f32, height: f32, now: Instant) -> bool {
        if y < height - 76. || y >= height {
            return false;
        }
        let show = self.dock.is_none();
        self.reveal(now);
        show
    }

    /// Keep a hovered control usable and stop polling when nothing can expire.
    pub fn pending(&self, over_dock: bool, over_map: bool) -> bool {
        (self.dock.is_some() && !over_dock) || (self.map.is_some() && !over_map)
    }

    pub fn expire(&mut self, now: Instant, over_dock: bool, over_map: bool) -> bool {
        let mut changed = false;
        for (time, held) in [(&mut self.dock, over_dock), (&mut self.map, over_map)] {
            if let Some(t) = *time {
                if !held && now.saturating_duration_since(t) >= IDLE {
                    *time = None;
                    changed = true;
                }
            }
        }
        changed
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn window_tools_wait_while_hovered_and_hide_independently() {
        let start = Instant::now();
        let mut ui = WindowTools::default();
        ui.reveal(start);
        ui.map = Some(start);
        assert!(!ui.expire(start + IDLE, true, true));
        assert!(!ui.pending(true, true));
        assert!(ui.expire(start + IDLE, false, true));
        assert!(ui.dock.is_none() && ui.map.is_some());
        assert!(!ui.motion(300., 450., start + IDLE));
        assert!(ui.motion(396., 450., start + IDLE));
        assert!(!ui.motion(397., 450., start + IDLE));
        assert!(ui.expire(start + IDLE, false, false));
        assert!(ui.map.is_none() && ui.dock.is_some());
        assert!(ui.expire(start + IDLE * 2, false, false));
        assert!(!ui.pending(false, false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const H: f32 = 720.;
    #[test]
    fn hovered_dock_survives_navigation_then_waits_for_mouse_exit() {
        let mut o = Overlay::default();
        let t = Instant::now();
        let p = (600., H - 13.);
        o.motion(p, H, t);
        o.tick(p, t + DWELL, true);
        assert_eq!(o.bars, Bars::Dock);
        for i in 1..=3 {
            o.tick(p, t + IDLE * i, true);
            assert_eq!(o.bars, Bars::Dock);
            o.file_changed(p, t + IDLE * i);
            assert!(!o.pending(true));
            assert!(!o.cursor_hidden());
        }
        let leave = t + IDLE * 5;
        let outside = (600., H - 11.);
        o.motion(outside, H, leave);
        assert!(o.pending(false));
        o.tick(outside, leave + IDLE / 2, false);
        assert_eq!(o.bars, Bars::Dock);
        o.tick(outside, leave + IDLE, false);
        assert_eq!(o.bars, Bars::Hidden);
        o.file_changed(outside, leave + IDLE * 2);
        assert_eq!(o.bars, Bars::Hidden);
    }
    #[test]
    fn leaving_the_window_restarts_a_held_dock_timer() {
        let mut o = Overlay::default();
        let t = Instant::now();
        o.bars = Bars::Both;
        o.file_changed((300., 700.), t);
        assert_eq!(o.bars, Bars::Dock);
        o.leave(t + IDLE * 4);
        o.tick((-1., -1.), t + IDLE * 4, false);
        assert_eq!(o.bars, Bars::Dock);
        o.tick((-1., -1.), t + IDLE * 5, false);
        assert_eq!(o.bars, Bars::Hidden);
    }
    #[test]
    fn changing_files_with_a_side_click_keeps_the_pointer_active() {
        let mut o = Overlay::default();
        let t = Instant::now();
        let p = (36., H / 2.);
        o.input(p, t);
        o.file_changed(p, t + DWELL);
        assert_eq!(o.bars, Bars::Hidden);
        assert!(!o.cursor_hidden());
        o.tick(p, t + DWELL + IDLE, false);
        assert!(o.cursor_hidden());
    }
    #[test]
    fn entry_and_jitter_cannot_reveal_bars() {
        let t = Instant::now();
        let mut o = Overlay::default();
        o.hide((970., 701.));
        for i in 0..=50 {
            let p = (970. + (i % 4) as f32, 700.);
            let now = t + Duration::from_millis(i * 100);
            o.motion(p, H, now);
            o.tick(p, now, false);
            assert_eq!(o.bars, Bars::Hidden);
            assert!(o.cursor_hidden());
        }
        assert!(!o.pending(false));
    }
    #[test]
    fn dwell_must_be_continuous_and_still() {
        let mut o = Overlay::default();
        let t = Instant::now();
        let middle = (500., 300.);
        o.hide(middle);
        o.motion((500., 12.), H, t);
        o.motion(middle, H, t + DWELL / 2);
        o.tick(middle, t + DWELL, false);
        assert_eq!(o.bars, Bars::Hidden);
        for i in 1..=10 {
            let now = t + DWELL + Duration::from_millis(100 * i);
            let p = (500. + i as f32 * 20., 15.);
            o.motion(p, H, now);
            o.tick(p, now, false);
            assert_eq!(o.bars, Bars::Hidden);
        }
        o.leave(t + DWELL);
        o.tick(middle, t + IDLE * 2, false);
        assert_eq!(o.bars, Bars::Hidden);
    }
    #[test]
    fn idle_timeout_outside_the_dock_preserves_edge_rearm() {
        for (point, bar) in [((300., 2.), Bars::Title), ((300., 700.), Bars::Dock)] {
            let mut o = Overlay::default();
            let t = Instant::now();
            o.hide((300., 300.));
            o.motion(point, H, t);
            o.tick(point, t + DWELL - Duration::from_millis(1), false);
            assert_eq!(o.bars, Bars::Hidden);
            o.tick(point, t + DWELL, false);
            assert_eq!(o.bars, bar);
            o.tick(point, t + DWELL + IDLE, false);
            assert!(o.cursor_hidden());
            assert!(!o.pending(false));
            o.motion((310., point.1), H, t + IDLE * 2);
            o.tick(point, t + IDLE * 2 + DWELL, false);
            assert_eq!(o.bars, Bars::Hidden);
            o.motion((340., point.1), H, t + IDLE * 3);
            o.tick(point, t + IDLE * 3 + DWELL, false);
            assert_eq!(o.bars, bar)
        }
    }
    #[test]
    fn single_spurious_motion_cannot_reactivate_parked_edge() {
        let mut o = Overlay::default();
        let now = Instant::now();
        let edge = (120., 710.);
        o.hide(edge);
        o.motion((350., 310.), H, now);
        o.motion((122., 712.), H, now + Duration::from_millis(20));
        o.tick(edge, now + DWELL * 2, false);
        assert_eq!(o.bars, Bars::Hidden);
    }
    #[test]
    fn clip_resize_cannot_retrigger_dock_after_timeout() {
        let mut o = Overlay::default();
        let now = Instant::now();
        let edge = (400., 706.);
        let middle = (850., 171.);
        o.motion(edge, H, now);
        o.tick(edge, now + DWELL, false);
        assert_eq!(o.bars, Bars::Dock);
        o.motion(middle, H, now + DWELL + Duration::from_millis(4));
        o.tick(middle, now + DWELL + IDLE * 2, false);
        o.motion((401., 707.), H, now + DWELL + IDLE * 3);
        o.tick((401., 707.), now + DWELL * 2 + IDLE * 3, false);
        assert_eq!(o.bars, Bars::Hidden);
    }
    #[test]
    fn press_drag_and_release_cancel_edge_intent() {
        let mut o = Overlay::default();
        let t = Instant::now();
        let p = (100., 710.);
        o.motion(p, H, t);
        o.input(p, t + DWELL / 2);
        o.motion((102., 712.), H, t + DWELL);
        o.tick(p, t + DWELL * 2, false);
        assert_eq!(o.bars, Bars::Hidden);
    }
}
