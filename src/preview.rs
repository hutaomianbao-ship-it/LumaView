//! Obtain the first decoded frame without waiting for the GPU and audio devices.
//! The headless handle is independent from the playback handle and never writes files.
use super::{Api, Handle, Str};
use crate::photo::Pixels;
use std::{
    ffi::CStr,
    path::Path,
    ptr::null,
    time::{Duration, Instant},
};

#[repr(C)]
union Value {
    int: i64,
    string: Str,
    list: *const NodeList,
    bytes: *const ByteArray,
}
#[repr(C)]
struct Node {
    value: Value,
    format: i32,
}
#[repr(C)]
struct NodeList {
    count: i32,
    values: *const Node,
    keys: *const Str,
}
#[repr(C)]
struct ByteArray {
    data: *const u8,
    len: usize,
}

impl Node {
    // libmpv owns this map until mpv_free_node_contents. Check the tag before
    // reading any union member and copy out only bounded, well-formed BGR frames.
    unsafe fn pixels(&self) -> Option<Pixels> {
        if self.format != 8 {
            return None;
        }
        let map = self.value.list.as_ref()?;
        let (mut w, mut h, mut stride, mut bytes, mut bgr) = (0usize, 0usize, 0usize, None, false);
        for i in 0..map.count as usize {
            let key = CStr::from_ptr(*map.keys.add(i)).to_bytes();
            let v = &*map.values.add(i);
            match (key, v.format) {
                (b"w", 4) => w = v.value.int.try_into().ok()?,
                (b"h", 4) => h = v.value.int.try_into().ok()?,
                (b"stride", 4) => stride = v.value.int.try_into().ok()?,
                (b"format", 1) => bgr = CStr::from_ptr(v.value.string).to_bytes() == b"bgr0",
                (b"data", 9) => bytes = v.value.bytes.as_ref(),
                _ => {}
            }
        }
        let bytes = bytes?;
        if !bgr
            || w == 0
            || h == 0
            || w > 8192
            || h > 8192
            || w * h > 50331648
            || stride < w * 4
            || stride.checked_mul(h)? > bytes.len
            || bytes.data.is_null()
        {
            return None;
        }
        let mut data = Vec::with_capacity(w * h * 4);
        for row in 0..h {
            data.extend_from_slice(std::slice::from_raw_parts(
                bytes.data.add(row * stride),
                w * 4,
            ))
        }
        for a in data.iter_mut().skip(3).step_by(4) {
            *a = 255
        }
        Some(Pixels {
            width: w as u32,
            height: h as u32,
            source: (w as u32, h as u32),
            data,
        })
    }
}
unsafe fn grab(a: &Api) -> Option<Pixels> {
    type Run = unsafe extern "C" fn(Handle, *const Str, *mut Node) -> i32;
    type Free = unsafe extern "C" fn(*mut Node);
    let run = a._dll.get::<Run>(b"mpv_command_ret\0").ok()?;
    let free = a._dll.get::<Free>(b"mpv_free_node_contents\0").ok()?;
    let mut node = Node {
        value: Value { int: 0 },
        format: 0,
    };
    let args = [c"screenshot-raw".as_ptr(), c"video".as_ptr(), null()];
    if run(a.handle, args.as_ptr(), &mut node) < 0 {
        return None;
    }
    let result = node.pixels();
    free(&mut node);
    result
}
pub(crate) fn read(path: &Path, preview: bool) -> Option<Pixels> {
    let a = Api::new(0).ok()?;
    if !a.cmd(&["loadfile", &path.to_string_lossy(), "replace"]) {
        return None;
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(if preview { 450 } else { 2500 }) {
        let e = unsafe { &*(a.wait)(a.handle, 0.025) };
        match e.kind {
            1 | 7 => return None,
            21 => {
                let w = a.number(c"width")?;
                let h = a.number(c"height")?;
                if w * h > 50331648. || w <= 0. || h <= 0. {
                    return None;
                }
                let mut img = unsafe { grab(&a) }?;
                if !preview {
                    img.source = (w as u32, h as u32)
                }
                return Some(img);
            }
            _ => {}
        }
    }
    None
}
