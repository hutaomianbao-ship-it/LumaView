//! Offline SVG rendering. Only data embedded in the document is resolved.
use crate::photo::Pixels;
use resvg::{tiny_skia, usvg};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

fn fonts() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let root =
            PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()))
                .join("Fonts");
        let mut db = usvg::fontdb::Database::new();
        for f in [
            "arial.ttf",
            "arialbd.ttf",
            "segoeui.ttf",
            "times.ttf",
            "consola.ttf",
            "msyh.ttc",
            "msyhbd.ttc",
        ] {
            if let Ok(buf) = fs::read(root.join(f)) {
                db.load_font_data(buf)
            }
        }
        db.set_sans_serif_family("Arial");
        db.set_serif_family("Times New Roman");
        db.set_monospace_family("Consolas");
        Arc::new(db)
    })
    .clone()
}
pub fn read(path: &Path) -> Option<Pixels> {
    render(path, 3072.)
}
pub fn thumbnail(path: &Path) -> Option<Pixels> {
    render(path, 168.)
}
fn render(path: &Path, max: f32) -> Option<Pixels> {
    if path.metadata().ok()?.len() > 32 * 1024 * 1024 {
        return None;
    }
    let data = fs::read(path).ok()?;
    // Parse plain SVG only; no external image links, scripts or stylesheets.
    let mut opt = usvg::Options {
        font_family: "Arial".into(),
        languages: vec!["zh-CN".into(), "en".into()],
        ..Default::default()
    };
    opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let xml = std::str::from_utf8(&data).ok()?;
    if xml.contains("<text") {
        opt.fontdb = fonts()
    }
    let tree = usvg::Tree::from_str(xml, &opt).ok()?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    let source = (w.round().max(1.) as u32, h.round().max(1.) as u32);
    let factor = (max / w.max(h)).min(32.);
    let width = (w * factor).round().clamp(1., max) as u32;
    let height = (h * factor).round().clamp(1., max) as u32;
    let mut pix = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(factor, factor),
        &mut pix.as_mut(),
    );
    let mut data = pix.take();
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2)
    }
    Some(Pixels {
        width,
        height,
        source,
        data,
    })
}
