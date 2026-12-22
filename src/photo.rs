//! Decode once on a COM worker. Only premultiplied pixels cross the thread boundary.
use crate::{
    model::{extension, Kind},
    Event, Inbox,
};
use std::{
    collections::VecDeque,
    fs::{File, Metadata},
    io::Read,
    path::{Path, PathBuf},
    ptr::null,
    sync::{mpsc, Arc},
    thread,
    time::{Duration, SystemTime},
};
use windows::{
    core::{w, Interface, Result, HSTRING, PROPVARIANT},
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::*,
        System::Com::{StructuredStorage::PropVariantToUInt16, *},
    },
};

pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub source: (u32, u32),
    pub data: Vec<u8>,
}
pub fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
pub fn asset(bytes: &[u8]) -> Result<Pixels> {
    memory(bytes, 8192)
}
pub fn memory(bytes: &[u8], cap: u32) -> Result<Pixels> {
    unsafe {
        let f = factory()?;
        let s = f.CreateStream()?;
        s.InitializeFromMemory(bytes)?;
        let dec = f.CreateDecoderFromStream(&s, null(), WICDecodeMetadataCacheOnDemand)?;
        decode(&f, &dec, false, cap)
    }
}

fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    unsafe {
        let Ok(reader) = frame.GetMetadataQueryReader() else {
            return 1;
        };
        for key in [
            w!("/app1/ifd/{ushort=274}"),
            w!("/ifd/{ushort=274}"),
            w!("/eXIf/ifd/{ushort=274}"),
        ] {
            let mut value = PROPVARIANT::default();
            if reader.GetMetadataByName(key, &mut value).is_ok() {
                if let Ok(n) = PropVariantToUInt16(&value) {
                    return n;
                }
            }
        }
    }
    1
}
unsafe fn decode(
    f: &IWICImagingFactory,
    dec: &IWICBitmapDecoder,
    exif: bool,
    max_side: u32,
) -> Result<Pixels> {
    let frame = dec.GetFrame(0)?;
    let mut src: IWICBitmapSource = frame.cast()?;
    let (mut w, mut h) = (0, 0);
    src.GetSize(&mut w, &mut h)?;
    let ori = if exif { orientation(&frame) } else { 1 };
    let source = if (5..=8).contains(&ori) {
        (h, w)
    } else {
        (w, h)
    };
    // Respect Direct2D texture limits and cap ONE decoded surface at 192 MiB.
    let ratio = (max_side as f64 / w.max(h) as f64).min((50331648. / (w as f64 * h as f64)).sqrt());
    if ratio < 1. {
        w = ((w as f64 * ratio) as u32).max(1);
        h = ((h as f64 * ratio) as u32).max(1);
        let scale = f.CreateBitmapScaler()?;
        scale.Initialize(&src, w, h, WICBitmapInterpolationModeFant)?;
        src = scale.cast()?;
    }
    let convert = f.CreateFormatConverter()?;
    convert.Initialize(
        &src,
        &GUID_WICPixelFormat32bppPBGRA,
        WICBitmapDitherTypeNone,
        None,
        0.,
        WICBitmapPaletteTypeCustom,
    )?;
    src = convert.cast()?;
    if (2..=8).contains(&ori) {
        let rot = f.CreateBitmapFlipRotator()?;
        let options = [0, 0, 8, 2, 16, 9, 1, 17, 3];
        rot.Initialize(&src, WICBitmapTransformOptions(options[ori as usize]))?;
        src = rot.cast()?;
        src.GetSize(&mut w, &mut h)?;
    }
    let mut data = vec![0; w as usize * h as usize * 4];
    src.CopyPixels(null(), w * 4, &mut data)?;
    Ok(Pixels {
        width: w,
        height: h,
        source,
        data,
    })
}

pub fn small(f: &IWICImagingFactory, path: &Path) -> Option<Pixels> {
    unsafe {
        let dec = f
            .CreateDecoderFromFilename(
                &HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        decode(f, &dec, true, 168).ok()
    }
}
pub type Image = Arc<Pixels>;
pub type Picture = std::result::Result<Image, Kind>;
pub enum Job {
    Track(u64, PathBuf),
    Preview(u64, PathBuf),
    View(u64, PathBuf),
    Preload(Vec<PathBuf>),
    Clear,
}
struct Cached {
    path: PathBuf,
    stamp: (u64, Option<SystemTime>),
    image: Image,
}
fn stamp(m: &Metadata) -> (u64, Option<SystemTime>) {
    (m.len(), m.modified().ok())
}
fn animated(path: &Path, ext: &str) -> bool {
    if ext != "png" && ext != "webp" {
        return false;
    }
    let mut buf = [0; 4096];
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let n = f.read(&mut buf).unwrap_or(0);
    if ext == "webp" {
        return n > 20 && &buf[12..16] == b"VP8X" && buf[20] & 2 != 0;
    }
    // acTL must appear before IDAT.
    let mut i = 8;
    while i + 8 <= n {
        let len = u32::from_be_bytes(buf[i..i + 4].try_into().unwrap()) as usize;
        match &buf[i + 4..i + 8] {
            b"acTL" => return true,
            b"IDAT" => return false,
            _ => i += len + 12,
        }
    }
    false
}
fn load(f: &Option<IWICImagingFactory>, path: &Path, cache: &mut VecDeque<Cached>) -> Picture {
    let key = stamp(&path.metadata().map_err(|_| Kind::Photo)?);
    if let Some(i) = cache.iter().position(|c| c.path == path && key == c.stamp) {
        let entry = cache.remove(i).unwrap();
        let img = entry.image.clone();
        cache.push_front(entry);
        return Ok(img);
    }
    let ext = extension(path);
    let pixels = if ext == "svg" {
        crate::svg::read(path).ok_or(Kind::Photo)?
    } else {
        decode_file(f, path, &ext)?
    };
    let img = Arc::new(pixels);
    cache.retain(|c| c.path != path);
    cache.push_front(Cached {
        path: path.to_owned(),
        stamp: key,
        image: img.clone(),
    });
    while cache.len() > 4
        || cache.iter().map(|c| c.image.data.len()).sum::<usize>() > 224 * 1024 * 1024
    {
        cache.pop_back();
    }
    Ok(img)
}
fn decode_file(
    f: &Option<IWICImagingFactory>,
    path: &Path,
    ext: &str,
) -> std::result::Result<Pixels, Kind> {
    if animated(path, ext) {
        return Err(Kind::Animation);
    }
    let f = f.as_ref().ok_or(Kind::Photo)?;
    unsafe {
        let dec = f
            .CreateDecoderFromFilename(
                &HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|_| Kind::Photo)?;
        if dec.GetContainerFormat().ok() == Some(GUID_ContainerFormatGif)
            && dec.GetFrameCount().unwrap_or(1) > 1
        {
            return Err(Kind::Animation);
        }
        decode(f, &dec, true, 8192).map_err(|_| Kind::Photo)
    }
}
pub fn worker(out: Inbox) -> mpsc::Sender<Job> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let f = factory().ok();
        let mut cache = VecDeque::new();
        let mut next: VecDeque<PathBuf> = VecDeque::new();
        loop {
            let job = if next.is_empty() {
                rx.recv().ok()
            } else {
                match rx.recv_timeout(Duration::from_millis(60)) {
                    Ok(v) => Some(v),
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(path) = next.pop_front() {
                            let _: Picture = load(&f, &path, &mut cache);
                        }
                        continue;
                    }
                    Err(_) => None,
                }
            };
            let Some(job) = job else { break };
            let mut current = None;
            for j in std::iter::once(job).chain(rx.try_iter()) {
                match j {
                    Job::Track(id, path) => {
                        next.clear();
                        current = Some((id, path, 2))
                    }
                    Job::View(id, path) => {
                        next.clear();
                        current = Some((id, path, 0))
                    }
                    Job::Preview(id, path) => {
                        next.clear();
                        current = Some((id, path, 1))
                    }
                    Job::Preload(paths) => next = paths.into(),
                    Job::Clear => {
                        cache.clear();
                        next.clear();
                        current = None;
                    }
                }
            }
            if let Some((id, path, peek)) = current {
                if peek == 2 {
                    out.send(Event::Track(id, crate::music::Track::read(&path)))
                } else if peek == 1 {
                    if let Some(p) = crate::mpv::preview::read(&path, true) {
                        out.send(Event::Preview(id, Arc::new(p)))
                    }
                } else {
                    let img = load(&f, &path, &mut cache).or_else(|k| {
                        if k == Kind::Photo && extension(&path) != "svg" {
                            crate::mpv::preview::read(&path, false)
                                .map(Arc::new)
                                .ok_or(k)
                        } else {
                            Err(k)
                        }
                    });
                    out.send(Event::Photo(id, img))
                }
            }
        }
        drop(f);
        unsafe { CoUninitialize() }
    });
    tx
}
