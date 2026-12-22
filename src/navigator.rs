//! Overview for zoomed stills. All math uses the rotated, displayed image in DIPs.
//! Navigation is absolute, so coalesced moves and long drags never accumulate error.
use crate::model::{Camera, Rect};

#[derive(Debug, Clone, Copy)]
pub struct Navigator {
    pub image: Rect,
    pub frame: Rect,
    pub panel: Rect,
    pub bitmap: Rect,
    scale: f32,
    bounds: (f32, f32),
}

impl Navigator {
    pub fn new(camera: &Camera, view: Rect, w: f32, h: f32) -> Option<Self> {
        if w <= 0. || h <= 0. || view.w < 158. || view.h < 172. {
            return None;
        }
        let zoom = camera.scale(w, h, view);
        let (mut width, mut height) = (w * zoom, h * zoom);
        let turned = camera.turn % 2 == 1;
        if turned {
            std::mem::swap(&mut width, &mut height);
        }
        if width <= view.w + 1. && height <= view.h + 1. {
            return None;
        }
        let scale = (116. / width).min(86. / height);
        let (mw, mh) = (width * scale, height * scale);
        let panel = Rect::new(
            view.x + 12.,
            view.y + 12.,
            mw.max(24.) + 10.,
            mh.max(24.) + 10.,
        );
        let image = Rect::new(panel.cx() - mw / 2., panel.cy() - mh / 2., mw, mh);
        let bitmap = if turned {
            Rect::new(image.cx() - mh / 2., image.cy() - mw / 2., mh, mw)
        } else {
            image
        };
        // Panning the canvas may intentionally leave empty space in the viewport.
        // Intersect the actual visible rectangle with the image for the overview.
        let axis = |mid: f32, length: f32, offset: f32, span: f32| {
            let lo = mid - length / 2.;
            let hi = mid + length / 2.;
            let a = (mid - (offset + span / 2.) * scale).clamp(lo, hi);
            let b = (mid - (offset - span / 2.) * scale).clamp(lo, hi);
            let len = (b - a).max(3.).min(length);
            ((a - (len - b + a) / 2.).clamp(lo, (hi - len).max(lo)), len)
        };
        let (x, fw) = axis(image.cx(), mw, camera.x, view.w);
        let (y, fh) = axis(image.cy(), mh, camera.y, view.h);
        Some(Self {
            image,
            bitmap,
            panel,
            scale,
            frame: Rect::new(x, y, fw, fh),
            bounds: (
                (width - view.w).max(0.) * 0.5,
                (height - view.h).max(0.) * 0.5,
            ),
        })
    }

    pub fn grip(&self, point: (f32, f32)) -> (f32, f32) {
        if self.frame.contains(point.0, point.1) {
            (point.0 - self.frame.cx(), point.1 - self.frame.cy())
        } else {
            (0., 0.)
        }
    }

    pub fn locate(&self, camera: &mut Camera, point: (f32, f32), grip: (f32, f32)) {
        let delta = |mid: f32, value: f32, grip: f32, bound: f32| {
            ((mid - value + grip) / self.scale).clamp(-bound, bound)
        };
        camera.x = delta(self.image.cx(), point.0, grip.0, self.bounds.0);
        camera.y = delta(self.image.cy(), point.1, grip.1, self.bounds.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const VIEW: Rect = Rect {
        x: 0.,
        y: 36.,
        w: 736.,
        h: 414.,
    };

    #[test]
    fn fitting_images_do_not_need_a_map() {
        let cam = Camera::default();
        for (w, h) in [(640., 360.), (3000., 10000.), (4000., 2250.), (0., 0.)] {
            assert!(Navigator::new(&cam, VIEW, w, h).is_none())
        }
    }
    #[test]
    fn click_and_drag_at_all_rotations() {
        for turn in 0..4 {
            let mut cam = Camera {
                turn,
                zoom: Some(1.),
                ..Default::default()
            };
            let map = Navigator::new(&cam, VIEW, 2400., 1200.).unwrap();
            assert_eq!(map.image.w > map.image.h, turn % 2 == 0);
            let start = (map.frame.cx() + 3., map.frame.cy() + 2.);
            let grip = map.grip(start);
            map.locate(&mut cam, start, grip);
            assert!(!cam.moved());
            map.locate(&mut cam, (start.0 + 6., start.1 - 4.), grip);
            assert!((cam.x * map.scale + 6.).abs() < 0.001);
            assert!((cam.y * map.scale - 4.).abs() < 0.001);
            map.locate(&mut cam, (-300., 900.), (0., 0.));
            assert_eq!((cam.x, cam.y), (map.bounds.0, -map.bounds.1));
            let map = Navigator::new(&cam, VIEW, 2400., 1200.).unwrap();
            assert!((map.frame.x - map.image.x).abs() < 0.001);
            assert!((map.frame.y + map.frame.h - map.image.y - map.image.h).abs() < 0.001);
        }
    }

    #[test]
    fn narrow_panorama_has_a_usable_target_and_no_horizontal_drift() {
        let mut cam = Camera {
            zoom: Some(1.),
            ..Default::default()
        };
        let nav = Navigator::new(&cam, VIEW, 64., 32000.).unwrap();
        assert!(nav.panel.w >= 34. && nav.frame.h >= 3.);
        nav.locate(&mut cam, (0., 0.), (0., 0.));
        assert_eq!(cam.x, 0.);
        assert_eq!(cam.y, (32000. - VIEW.h) * 0.5);
    }
}
