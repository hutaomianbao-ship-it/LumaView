//! Only decode visible rows. Superseded scroll requests are dropped, and thumbnails
//! stay in memory so browsing never creates a library or alters the user's folder.
use crate::{
    model::{extension, kind, Kind},
    photo::{self, Image, Pixels},
    Event, Inbox,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    thread,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

const W: u32 = 168;
const H: u32 = 112;
type Request = (u64, Vec<PathBuf>);
type Span = (u64, usize, usize, usize);

#[derive(Default)]
pub struct Browser {
    tx: Option<mpsc::Sender<Request>>,
    span: Option<Span>,
    pub cache: HashMap<PathBuf, Option<Image>>,
}

impl Browser {
    pub fn show(
        &mut self,
        out: &Inbox,
        group: u64,
        files: &[PathBuf],
        offset: usize,
        count: usize,
    ) {
        let end = (offset + count).min(files.len());
        let span = (group, offset, end, files.len());
        if self.span == Some(span) {
            return;
        }
        self.span = Some(span);
        let visible = &files[offset..end];
        if self.cache.len() > 48 {
            self.cache.retain(|p, _| visible.contains(p))
        }
        let paths = visible
            .iter()
            .filter(|p| {
                !matches!(kind(p), Some(Kind::Doc | Kind::Music)) && !self.cache.contains_key(*p)
            })
            .cloned()
            .collect();
        let tx = self.tx.get_or_insert_with(|| worker(out.clone()));
        let _ = tx.send((group, paths));
    }
    pub fn hide(&mut self) {
        if self.span.take().is_some() {
            if let Some(tx) = &self.tx {
                let _ = tx.send((0, vec![]));
            }
        }
    }
    pub fn clear(&mut self) {
        self.hide();
        self.cache.clear();
    }
}

fn worker(out: Inbox) -> mpsc::Sender<Request> {
    let (tx, rx) = mpsc::channel::<Request>();
    thread::spawn(move || {
        let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        let factory = photo::factory().ok();
        let mut queued = None;
        while let Some(mut req) = queued.take().or_else(|| rx.recv().ok()) {
            if let Some(new) = rx.try_iter().last() {
                req = new
            }
            let (id, paths) = req;
            for path in paths {
                if let Ok(new) = rx.try_recv() {
                    queued = Some(new);
                    break;
                }
                let result = if kind(&path) != Some(Kind::Movie) {
                    factory.as_ref().and_then(|f| photo::small(f, &path))
                } else {
                    None
                }
                .or_else(|| fallback(&path));
                out.send(Event::Thumb(id, path, result.map(Arc::new)));
            }
        }
        drop(factory);
        if init {
            unsafe { CoUninitialize() }
        }
    });
    tx
}
fn fallback(path: &Path) -> Option<Pixels> {
    let src = if extension(path) == "svg" {
        crate::svg::thumbnail(path)
    } else {
        crate::mpv::preview::read(path, true)
    }?;
    let scale = (W as f32 / src.width as f32)
        .min(H as f32 / src.height as f32)
        .min(1.);
    let width = ((src.width as f32 * scale) as u32).max(1);
    let height = ((src.height as f32 * scale) as u32).max(1);
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let row = (y * src.height / height) * src.width;
        for x in 0..width {
            let n = ((row + x * src.width / width) * 4) as usize;
            data.extend_from_slice(&src.data[n..n + 4])
        }
    }
    Some(Pixels {
        width,
        height,
        source: src.source,
        data,
    })
}
