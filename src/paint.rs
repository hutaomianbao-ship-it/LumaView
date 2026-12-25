//! Retained DirectWrite formats and Direct2D resources, rebuilt on target loss.
use crate::{
    model::Rect,
    photo::{self, Pixels},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{Arc, Weak},
};
use windows::{
    core::{w, Interface, Result},
    Foundation::Numerics::Matrix3x2,
    Win32::{
        Foundation::{HWND, POINT, RECT, SIZE},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        UI::WindowsAndMessaging::*,
    },
};

pub const LEFT: u8 = 0;
pub const CENTER: u8 = 1;
pub const RIGHT: u8 = 2;
pub const BOLD: u8 = 4;
pub const ICON: u8 = 8;
pub const LATIN: u8 = 16;
fn rgba(v: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((v >> 16) & 255) as f32 / 255.,
        g: ((v >> 8) & 255) as f32 / 255.,
        b: (v & 255) as f32 / 255.,
        a: if v < 0x01000000 {
            1.
        } else {
            (v >> 24) as f32 / 255.
        },
    }
}
fn box_f(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}
fn pixel_format() -> D2D1_PIXEL_FORMAT {
    D2D1_PIXEL_FORMAT {
        format: DXGI_FORMAT_B8G8R8A8_UNORM,
        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
    }
}
pub struct Canvas {
    rt: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    dw: IDWriteFactory,
    fluent: bool,
    fonts: RefCell<HashMap<(u16, u8), IDWriteTextFormat>>,
    picture: Option<(u64, ID2D1Bitmap)>,
    thumbs: Vec<(Weak<Pixels>, ID2D1Bitmap)>,
    mark: Option<ID2D1Bitmap>,
    wall: Option<(bool, ID2D1Bitmap)>,
    size: (u32, u32),
    dpi: f32,
}
fn bitmap(rt: &ID2D1RenderTarget, p: &Pixels) -> Result<ID2D1Bitmap> {
    let size = D2D_SIZE_U {
        width: p.width,
        height: p.height,
    };
    unsafe {
        rt.CreateBitmap(
            size,
            Some(p.data.as_ptr().cast()),
            p.width * 4,
            &D2D1_BITMAP_PROPERTIES {
                pixelFormat: pixel_format(),
                dpiX: 96.,
                dpiY: 96.,
            },
        )
    }
}
impl Canvas {
    pub fn new(hwnd: HWND, width: u32, height: u32, dpi: f32) -> Result<Self> {
        Self::create(hwnd, width, height, dpi, None)
    }
    fn create(hwnd: HWND, width: u32, height: u32, dpi: f32, dc: Option<HDC>) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            // Fall back to the legacy Windows icon family on older desktops.
            static FLUENT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let fluent = *FLUENT.get_or_init(|| {
                let mut fonts = None;
                let _ = dw.GetSystemFontCollection(&mut fonts, false);
                fonts.is_some_and(|fonts| {
                    let mut index = 0;
                    let mut exists = Default::default();
                    let _ = fonts.FindFamilyName(w!("Segoe Fluent Icons"), &mut index, &mut exists);
                    exists.as_bool()
                })
            });
            let prop = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                dpiX: dpi,
                dpiY: dpi,
                ..Default::default()
            };
            let target = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U { width, height },
                presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
            };
            let rt: ID2D1RenderTarget = if let Some(dc) = dc {
                let rt = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: pixel_format(),
                    ..prop
                })?;
                rt.BindDC(
                    dc,
                    &RECT {
                        left: 0,
                        top: 0,
                        right: width as _,
                        bottom: height as _,
                    },
                )?;
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                rt.cast()?
            } else {
                factory.CreateHwndRenderTarget(&prop, &target)?.cast()?
            };
            let brush = rt.CreateSolidColorBrush(&rgba(0xffffff), None)?;
            Ok(Self {
                rt,
                dw,
                fluent,
                brush,
                mark: None,
                fonts: RefCell::new(HashMap::new()),
                picture: None,
                thumbs: Vec::new(),
                wall: None,
                size: (width, height),
                dpi,
            })
        }
    }
    pub fn resize(&mut self, width: u32, height: u32, dpi: f32) -> Result<()> {
        unsafe {
            if self.size != (width, height) {
                self.rt
                    .cast::<ID2D1HwndRenderTarget>()?
                    .Resize(&D2D_SIZE_U { width, height })?;
                self.size = (width, height);
            }
            if self.dpi != dpi {
                self.rt.SetDpi(dpi, dpi);
                self.dpi = dpi;
            }
            Ok(())
        }
    }
    pub fn start(&mut self, bg: u32) {
        self.thumbs.retain(|(img, _)| img.strong_count() != 0);
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&rgba(bg)));
        }
    }
    pub fn end(&self) -> Result<()> {
        unsafe { self.rt.EndDraw(None, None) }
    }
    fn color(&self, v: u32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&rgba(v));
        }
        &self.brush
    }
    pub fn block(&self, r: Rect, color: u32) {
        unsafe { self.rt.FillRectangle(&box_f(r), self.color(color)) }
    }
    pub fn round(&self, r: Rect, radius: f32, color: u32) {
        unsafe {
            self.rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: box_f(r),
                    radiusX: radius,
                    radiusY: radius,
                },
                self.color(color),
            )
        }
    }
    pub fn border(&self, r: Rect, radius: f32, color: u32) {
        unsafe {
            self.rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: box_f(r),
                    radiusX: radius,
                    radiusY: radius,
                },
                self.color(color),
                1.,
                None,
            )
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, color: u32) {
        unsafe {
            self.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x, y },
                    radiusX: r,
                    radiusY: r,
                },
                self.color(color),
            )
        }
    }
    pub fn text(&self, text: &str, r: Rect, size: f32, style: u8, color: u32) {
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        let k = ((size * 2.) as u16, style);
        let mut fonts = self.fonts.borrow_mut();
        unsafe {
            let f = fonts.entry(k).or_insert_with(|| {
                let font = if style & ICON != 0 {
                    if self.fluent {
                        w!("Segoe Fluent Icons")
                    } else {
                        w!("Segoe MDL2 Assets")
                    }
                } else if style & LATIN != 0 {
                    w!("Segoe UI")
                } else {
                    w!("Microsoft YaHei UI")
                };
                let weight = if style & BOLD == 0 {
                    DWRITE_FONT_WEIGHT_NORMAL
                } else if style & LATIN != 0 {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_BOLD
                };
                let f = self
                    .dw
                    .CreateTextFormat(
                        font,
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        w!("zh-CN"),
                    )
                    .unwrap();
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = f.SetTextAlignment(match style & 3 {
                    CENTER => DWRITE_TEXT_ALIGNMENT_CENTER,
                    RIGHT => DWRITE_TEXT_ALIGNMENT_TRAILING,
                    _ => DWRITE_TEXT_ALIGNMENT_LEADING,
                });
                if style & ICON == 0 {
                    if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&f) {
                        let _ = f.SetTrimming(
                            &DWRITE_TRIMMING {
                                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                                ..Default::default()
                            },
                            &sign,
                        );
                    }
                }
                f
            });
            let chars: Vec<_> = text.encode_utf16().collect();
            self.rt.DrawText(
                &chars,
                &*f,
                &box_f(r),
                self.color(color),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    pub fn icon(&self, ch: char, r: Rect, size: f32, color: u32) {
        self.text(&ch.to_string(), r, size, ICON | CENTER, color)
    }
    // Four distinct corners, separate from the title bar's maximize square.
    pub fn fullscreen_icon(&self, r: Rect, inward: bool, pressed: bool, color: u32) {
        let outside = if pressed { 6. } else { 7. };
        let inner = 2.;
        let length = outside - inner + 1.;
        for dx in [-1., 1.] {
            for dy in [-1., 1.] {
                let x = r.cx() + dx * if inward { inner } else { outside };
                let y = r.cy() + dy * if inward { inner } else { outside };
                let left = r.cx() + if dx < 0. { -outside } else { inner } - 0.5;
                let top = r.cy() + if dy < 0. { -outside } else { inner } - 0.5;
                self.round(Rect::new(left, y - 0.8, length, 1.6), 0.8, color);
                self.round(Rect::new(x - 0.8, top, 1.6, length), 0.8, color);
            }
        }
    }
    pub fn mark(&mut self, r: Rect) {
        if self.mark.is_none() {
            self.mark = photo::asset(include_bytes!("../assets/mark.png"))
                .and_then(|p| bitmap(&self.rt, &p))
                .ok()
        }
        let Some(mark) = &self.mark else { return };
        unsafe {
            self.rt.DrawBitmap(
                mark,
                Some(&box_f(r)),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            )
        }
    }
    /// Home only. Loading a file directly never decodes the landscape.
    pub fn horizon(&mut self, r: Rect, light: bool) {
        let bg = if light { 0xf4f8fb } else { 0x0c141e };
        if self.wall.as_ref().map(|(mode, _)| *mode) != Some(light) {
            let bytes: &[u8] = if light {
                include_bytes!("../assets/day.jpg")
            } else {
                include_bytes!("../assets/night.jpg")
            };
            self.wall = photo::asset(bytes)
                .and_then(|p| bitmap(&self.rt, &p))
                .ok()
                .map(|b| (light, b));
        }
        let Some((_, bmp)) = &self.wall else { return };
        // A cover crop keeps the sun on-screen even in tall, narrow windows.
        let size = unsafe { bmp.GetSize() };
        let z = (r.w / size.width).max(r.h / size.height);
        let w = r.w / z;
        let h = r.h / z;
        let src = Rect::new((size.width - w) * 0.82, (size.height - h) * 0.60, w, h);
        unsafe {
            self.rt.DrawBitmap(
                bmp,
                Some(&box_f(r)),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                Some(&box_f(src)),
            );
            let stops = [
                (0., 1.),
                (0.26, 0.06),
                (0.55, 0.),
                (0.71, 0.10),
                (0.87, 0.93),
                (1., 1.),
            ]
            .map(|(position, alpha)| {
                let mut color = rgba(bg);
                color.a = alpha;
                D2D1_GRADIENT_STOP { position, color }
            });
            let Ok(colors) = self.rt.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) else {
                return;
            };
            let geometry = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x: 0., y: r.y },
                endPoint: D2D_POINT_2F {
                    x: 0.,
                    y: r.y + r.h,
                },
            };
            if let Ok(brush) = self.rt.CreateLinearGradientBrush(&geometry, None, &colors) {
                self.rt.FillRectangle(&box_f(r), &brush);
            }
        }
    }
    pub fn release_home(&mut self) {
        self.wall = None;
        self.mark = None;
    }
    pub fn glow(&self, r: Rect, color: u32) {
        unsafe {
            let mut fade = rgba(color);
            fade.a = 0.;
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.,
                    color: rgba(color),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.,
                    color: fade,
                },
            ];
            let Ok(colors) = self.rt.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) else {
                return;
            };
            let geometry = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F {
                    x: r.cx(),
                    y: r.cy(),
                },
                radiusX: r.w * 0.5,
                radiusY: r.h * 0.5,
                ..Default::default()
            };
            if let Ok(brush) = self.rt.CreateRadialGradientBrush(&geometry, None, &colors) {
                self.rt.FillRectangle(&box_f(r), &brush);
            }
        }
    }
    pub fn thumbnail(&mut self, r: Rect, p: &photo::Image) {
        // Upload each decoded thumbnail once per render target. A weak reference
        // lets the gallery evict it without keeping a second copy of its pixels.
        let b = if let Some((_, b)) = self
            .thumbs
            .iter()
            .find(|(img, _)| img.as_ptr() == Arc::as_ptr(p))
        {
            b
        } else if let Ok(b) = bitmap(&self.rt, p) {
            self.thumbs.push((Arc::downgrade(p), b));
            &self.thumbs.last().unwrap().1
        } else {
            return;
        };
        {
            let (w, h) = (p.width as f32, p.height as f32);
            let scale = (r.w / w).max(r.h / h);
            let sw = r.w / scale;
            let sh = r.h / scale;
            let src = Rect::new((w - sw) / 2., (h - sh) / 2., sw, sh);
            unsafe {
                self.rt.DrawBitmap(
                    b,
                    Some(&box_f(r)),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    Some(&box_f(src)),
                )
            }
        }
    }
    pub fn clear_photo(&mut self) {
        self.picture = None
    }
    pub fn photo(&mut self, id: u64, p: &Pixels, view: Rect, dest: Rect, turn: u32) -> bool {
        if self.picture.as_ref().map(|pair| pair.0) != Some(id) {
            self.picture = bitmap(&self.rt, p).ok().map(|img| (id, img))
        }
        let Some((_, bmp)) = &self.picture else {
            return false;
        };
        unsafe {
            self.rt
                .PushAxisAlignedClip(&box_f(view), D2D1_ANTIALIAS_MODE_ALIASED);
            let (cos, sin) = [(1., 0.), (0., 1.), (-1., 0.), (0., -1.)][turn as usize % 4];
            let (x, y) = (dest.cx(), dest.cy());
            self.rt.SetTransform(&Matrix3x2 {
                M11: cos,
                M12: sin,
                M21: -sin,
                M22: cos,
                M31: x - x * cos + y * sin,
                M32: y - x * sin - y * cos,
            });
            self.rt.DrawBitmap(
                bmp,
                Some(&box_f(dest)),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
            self.rt.SetTransform(&Matrix3x2 {
                M11: 1.,
                M22: 1.,
                ..Default::default()
            });
            self.rt.PopAxisAlignedClip();
        }
        true
    }
}

// Small premultiplied surfaces above native video and RichEdit. The disabled
// child leaves hit testing and mouse capture with the main window.
pub struct Layer {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    canvas: Option<Canvas>,
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            self.canvas.take();
            if !self.hwnd.is_invalid() {
                let _ = DestroyWindow(self.hwnd);
            }
            if !self.old.is_invalid() {
                SelectObject(self.dc, self.old);
            }
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(self.bitmap);
            }
            let _ = DeleteDC(self.dc);
        }
    }
}
impl Layer {
    unsafe fn surface(parent: HWND, w: i32, h: i32, d: f32) -> Result<Self> {
        let dc = CreateCompatibleDC(None);
        let mut layer = Self {
            hwnd: HWND::default(),
            dc,
            bitmap: HBITMAP::default(),
            old: HGDIOBJ::default(),
            canvas: None,
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        layer.bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        layer.old = SelectObject(dc, layer.bitmap);
        layer.canvas = Some(Canvas::create(parent, w as _, h as _, 96. * d, Some(dc))?);
        Ok(layer)
    }
    pub unsafe fn popup(hwnd: HWND, w: i32, h: i32, d: f32) -> Result<Self> {
        Self::surface(hwnd, w, h, d)
    }
    unsafe fn new(parent: HWND, w: i32, h: i32, d: f32) -> Result<Self> {
        let mut layer = Self::surface(parent, w, h, d)?;
        layer.hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!(""),
            WS_CHILD | WS_DISABLED,
            0,
            0,
            w,
            h,
            parent,
            None,
            None,
            None,
        )?;
        Ok(layer)
    }
    pub unsafe fn present(&self, hwnd: HWND, draw: impl FnOnce(&Canvas)) -> Result<()> {
        let c = self.canvas.as_ref().unwrap();
        c.rt.BeginDraw();
        c.rt.Clear(Some(&D2D1_COLOR_F::default()));
        draw(c);
        c.end()?;
        let blend = BLENDFUNCTION {
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as _,
            ..Default::default()
        };
        UpdateLayeredWindow(
            hwnd,
            None,
            None,
            Some(&SIZE {
                cx: c.size.0 as _,
                cy: c.size.1 as _,
            }),
            self.dc,
            Some(&POINT::default()),
            None,
            Some(&blend),
            ULW_ALPHA,
        )
    }
    pub fn draw(
        slot: &mut Option<Self>,
        parent: HWND,
        r: Rect,
        d: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        let x = ((r.x - 7.) * d).floor() as i32;
        let y = ((r.y - 7.) * d).floor() as i32;
        let w = ((r.w + 16.) * d).ceil() as i32;
        let h = ((r.h + 16.) * d).ceil() as i32;
        unsafe {
            if slot
                .as_ref()
                .and_then(|l| l.canvas.as_ref())
                .is_none_or(|c| c.size != (w as _, h as _) || c.dpi != 96. * d)
            {
                *slot = Some(Self::new(parent, w, h, d)?);
            }
            let l = slot.as_ref().unwrap();
            let c = l.canvas.as_ref().unwrap();
            c.rt.BeginDraw();
            c.rt.Clear(Some(&D2D1_COLOR_F::default()));
            c.rt.SetTransform(&Matrix3x2 {
                M11: 1.,
                M22: 1.,
                M31: -(x as f32) / d,
                M32: -(y as f32) / d,
                ..Default::default()
            });
            draw(c);
            c.end()?;
            let blend = BLENDFUNCTION {
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as _,
                ..Default::default()
            };
            UpdateLayeredWindow(
                l.hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: w, cy: h }),
                l.dc,
                Some(&POINT::default()),
                None,
                Some(&blend),
                ULW_ALPHA,
            )?;
            if !IsWindowVisible(l.hwnd).as_bool()
                || GetWindow(l.hwnd, GW_HWNDPREV).is_ok_and(|other| {
                    GetWindowLongW(other, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 == 0
                })
            {
                SetWindowPos(
                    l.hwnd,
                    HWND_TOP,
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                )?;
            }
        }
        Ok(())
    }
}
