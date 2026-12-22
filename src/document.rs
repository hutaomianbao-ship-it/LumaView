//! Text decoding and saving are deliberately independent of the edit control.
//! Retain the input bytes for a safe reload and an external-change check.
use encoding_rs::{Encoding, BIG5, EUC_KR, GB18030, GBK, SHIFT_JIS, WINDOWS_1251, WINDOWS_1252};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    core::HSTRING,
    Win32::Storage::FileSystem::{MoveFileW, ReplaceFileW, REPLACE_FILE_FLAGS},
};

pub const MAX: usize = 32 * 1024 * 1024;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Codec {
    Utf8,
    U16Le,
    U16Be,
    U32Le,
    U32Be,
    Other(&'static Encoding),
}
pub const CHOICES: &[Codec] = &[
    Codec::Utf8,
    Codec::Other(GB18030),
    Codec::Other(BIG5),
    Codec::U16Le,
    Codec::U16Be,
    Codec::U32Le,
    Codec::U32Be,
    Codec::Other(SHIFT_JIS),
    Codec::Other(EUC_KR),
    Codec::Other(WINDOWS_1252),
    Codec::Other(WINDOWS_1251),
];
impl Codec {
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::U16Le => "UTF-16 LE",
            Self::U16Be => "UTF-16 BE",
            Self::U32Le => "UTF-32 LE",
            Self::U32Be => "UTF-32 BE",
            Self::Other(e) if e == GB18030 => "GB18030",
            Self::Other(e) => e.name(),
        }
    }
    fn signature(self) -> &'static [u8] {
        match self {
            Self::Utf8 => b"\xef\xbb\xbf",
            Self::U16Le => b"\xff\xfe",
            Self::U16Be => b"\xfe\xff",
            Self::U32Le => b"\xff\xfe\x00\x00",
            Self::U32Be => b"\x00\x00\xfe\xff",
            _ => &[],
        }
    }
    fn detect(bytes: &[u8]) -> Self {
        use Codec::*;
        for codec in [U32Le, U32Be, Utf8, U16Le, U16Be] {
            if bytes.starts_with(codec.signature()) {
                return codec;
            }
        }
        // BOM-less UTF-32 has an empty high byte and a low-valued plane.
        // For UTF-16, count zero bytes in alternating positions separately.
        let sample = &bytes[..bytes.len().min(4096)];
        if sample.len() >= 4 && bytes.len().is_multiple_of(4) {
            for le in [true, false] {
                if sample.as_chunks::<4>().0.iter().all(|chunk| {
                    let u = if le {
                        u32::from_le_bytes(*chunk)
                    } else {
                        u32::from_be_bytes(*chunk)
                    };
                    u != 0 && char::from_u32(u).is_some()
                }) {
                    return if le { U32Le } else { U32Be };
                }
            }
        }
        if sample.len() >= 2 && bytes.len().is_multiple_of(2) && sample.contains(&0) {
            let (mut a, mut b, mut breaks) = (0usize, 0usize, [0usize; 2]);
            for c in sample.as_chunks::<2>().0 {
                a += usize::from(c[0] == 0);
                b += usize::from(c[1] == 0);
                if c[0] == 0 && matches!(c[1], 9 | 10 | 13 | 32) {
                    breaks[0] += 1
                }
                if c[1] == 0 && matches!(c[0], 9 | 10 | 13 | 32) {
                    breaks[1] += 1
                }
            }
            if b > a * 3 && (b * 8 >= sample.len() || breaks[1] > 0) {
                return U16Le;
            }
            if a > b * 3 && (a * 8 >= sample.len() || breaks[0] > 0) {
                return U16Be;
            }
        }
        if std::str::from_utf8(bytes).is_ok() {
            return Utf8;
        }
        let mut detector = chardetng::EncodingDetector::new();
        detector.feed(bytes, true);
        let enc = detector.guess(None, false);
        if enc == GBK || enc == GB18030 {
            return Other(GB18030);
        }
        Other(enc)
    }
    fn decode(self, bytes: &[u8]) -> (String, bool) {
        match self {
            Self::Utf8 => {
                let s = String::from_utf8_lossy(bytes);
                let lossy = matches!(s, std::borrow::Cow::Owned(_));
                (s.into_owned(), lossy)
            }
            Self::U16Le | Self::U16Be | Self::Other(_) => {
                let encoding = match self {
                    Self::U16Le => encoding_rs::UTF_16LE,
                    Self::U16Be => encoding_rs::UTF_16BE,
                    Self::Other(e) => e,
                    _ => unreachable!(),
                };
                let (s, errors) = encoding.decode_without_bom_handling(bytes);
                (s.into_owned(), errors)
            }
            Self::U32Le | Self::U32Be => {
                let mut invalid = !bytes.len().is_multiple_of(4);
                let s = bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| {
                        let b = *b;
                        let u = if self == Self::U32Le {
                            u32::from_le_bytes(b)
                        } else {
                            u32::from_be_bytes(b)
                        };
                        char::from_u32(u).unwrap_or_else(|| {
                            invalid = true;
                            char::REPLACEMENT_CHARACTER
                        })
                    })
                    .collect();
                (s, invalid)
            }
        }
    }
    fn encode(self, text: &str, bom: bool) -> Result<Vec<u8>, String> {
        let mut bytes = if bom {
            self.signature().to_vec()
        } else {
            vec![]
        };
        match self {
            Self::Utf8 => bytes.extend_from_slice(text.as_bytes()),
            Self::U16Le | Self::U16Be => {
                for c in text.encode_utf16() {
                    bytes.extend(if self == Self::U16Le {
                        c.to_le_bytes()
                    } else {
                        c.to_be_bytes()
                    })
                }
            }
            Self::U32Le | Self::U32Be => {
                for ch in text.chars() {
                    let c = ch as u32;
                    bytes.extend(if self == Self::U32Le {
                        c.to_le_bytes()
                    } else {
                        c.to_be_bytes()
                    })
                }
            }
            Self::Other(e) => {
                let (encoded, _, errors) = e.encode(text);
                if errors || e.decode_without_bom_handling(&encoded).0 != text {
                    return Err(format!(
                        "{} 无法表示部分字符。请使用“另存为 UTF-8”以保留完整内容。",
                        self.label()
                    ));
                }
                bytes.extend_from_slice(&encoded)
            }
        }
        if bytes.len() > MAX {
            return Err("保存后将超过 32 MB，请减少内容后再试。".into());
        }
        Ok(bytes)
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Line {
    Windows,
    Unix,
    Classic,
}
impl Line {
    fn str(self) -> &'static str {
        match self {
            Self::Windows => "\r\n",
            Self::Unix => "\n",
            Self::Classic => "\r",
        }
    }
}
pub struct Document {
    pub binary_plist: bool,
    raw: Vec<u8>,
    pub text: String,
    pub codec: Codec,
    pub bom: bool,
    pub lossy: bool,
    line: Line,
    mixed: Vec<Line>,
}
impl Document {
    pub fn blank() -> Self {
        Self::from_bytes(vec![], None).unwrap()
    }
    pub fn load(path: &Path, manual: Option<Codec>) -> Result<Self, String> {
        let mut bytes = Vec::new();
        let f = File::open(path).map_err(|e| format!("无法读取文件。{e}"))?;
        f.take(MAX as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if crate::model::extension(path) == "plist" && bytes.starts_with(b"bplist") {
            if bytes.len() > MAX {
                return Err("PLIST 文件超过 32 MiB。".into());
            }
            let xml = plist_preview(&bytes)?;
            let mut doc = Self::from_bytes(xml, Some(Codec::Utf8))?;
            doc.binary_plist = true;
            doc.raw = bytes;
            return Ok(doc);
        }
        Self::from_bytes(bytes, manual)
    }
    pub fn reload(&self, manual: Option<Codec>) -> Result<Self, String> {
        Self::from_bytes(self.raw.clone(), manual)
    }
    fn from_bytes(raw: Vec<u8>, manual: Option<Codec>) -> Result<Self, String> {
        if raw.len() > MAX {
            return Err("文档过大，当前支持打开 32 MB 以内的文本。".into());
        }
        let codec = manual.unwrap_or_else(|| Codec::detect(&raw));
        let sig = codec.signature();
        let bom = !sig.is_empty() && raw.starts_with(sig);
        let (mut text, lossy) = codec.decode(if bom { &raw[sig.len()..] } else { &raw });
        if text.contains('\0') {
            return Err("文件含空字符，可能是二进制文件或编码不正确。".into());
        }
        let mut endings = Vec::new();
        let mut counts = [0usize; 3];
        let mut chars = text.bytes().peekable();
        while let Some(ch) = chars.next() {
            let e = match ch {
                b'\r' if chars.peek() == Some(&b'\n') => {
                    chars.next();
                    Line::Windows
                }
                b'\r' => Line::Classic,
                b'\n' => Line::Unix,
                _ => continue,
            };
            counts[e as usize] += 1;
            endings.push(e);
        }
        let line = if counts[1] > counts[0] && counts[1] >= counts[2] {
            Line::Unix
        } else if counts[2] > counts[0] {
            Line::Classic
        } else {
            Line::Windows
        };
        if counts[line as usize] == endings.len() {
            endings = Vec::new()
        }
        if text.contains('\r') {
            text = text.replace("\r\n", "\n").replace('\r', "\n")
        }
        Ok(Self {
            binary_plist: false,
            raw,
            text,
            codec,
            bom,
            lossy,
            line,
            mixed: endings,
        })
    }
    pub fn ending(&self) -> &'static str {
        if !self.mixed.is_empty() {
            return "混合";
        }
        match self.line {
            Line::Windows => "CRLF",
            Line::Unix => "LF",
            Line::Classic => "CR",
        }
    }
    fn encode(&self, source: &str, utf8: bool) -> Result<Vec<u8>, String> {
        if !utf8 && self.lossy {
            return Err("当前编码下有无法识别的字符。请重新选择编码，或另存为 UTF-8 副本。".into());
        }
        if !utf8 && self.text == source {
            return Ok(self.raw.clone());
        }
        let mut text = String::with_capacity(source.len());
        for (i, segment) in source.split('\n').enumerate() {
            if i > 0 {
                text.push_str(self.mixed.get(i - 1).unwrap_or(&self.line).str())
            }
            text.push_str(segment);
        }
        let codec = if utf8 { Codec::Utf8 } else { self.codec };
        codec.encode(&text, !utf8 && self.bom)
    }
    pub fn save(
        &mut self,
        path: &Path,
        source: &str,
        same: bool,
        utf8: bool,
    ) -> Result<(), String> {
        if self.binary_plist {
            return Err("二进制 PLIST 仅支持只读预览。".into());
        }
        if same && self.lossy {
            return Err("有未识别的字符，请先选择正确的编码，或另存到新文件。".into());
        }
        let bytes = self.encode(source, utf8)?;
        let codec = if utf8 { Codec::Utf8 } else { self.codec };
        let fresh = Self::from_bytes(bytes, Some(codec))?;
        if fresh.text != source {
            return Err("重新读取时内容会发生改变，已取消保存。".into());
        }
        atomic_write(path, &fresh.raw, same.then_some(self.raw.as_slice()))
            .map_err(|e| e.to_string())?;
        *self = fresh;
        Ok(())
    }
}

// Stream the preview so shared references cannot expand into an unbounded tree.
fn plist_preview(bytes: &[u8]) -> Result<Vec<u8>, String> {
    use plist::stream::{BinaryReader, Event, Writer, XmlWriter};
    let mut xml = Vec::new();
    let mut depth = 0usize;
    let invalid = |e: plist::Error| format!("无法预览二进制 PLIST。{e}");
    struct Bounded<'a>(&'a mut Vec<u8>);
    impl Write for Bounded<'_> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if buf.len() > MAX - self.0.len() {
                return Err(io::Error::other("展开后的预览超过 32 MiB"));
            }
            self.0.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut writer = XmlWriter::new(Bounded(&mut xml));
    for ev in BinaryReader::new(io::Cursor::new(bytes)) {
        let ev = match ev.map_err(invalid)? {
            start @ (Event::StartArray(_) | Event::StartDictionary(_)) => {
                depth += 1;
                if depth > 256 {
                    return Err("PLIST 嵌套层数过多。".into());
                }
                start
            }
            Event::EndCollection => {
                depth = depth.saturating_sub(1);
                Event::EndCollection
            }
            Event::Uid(id) => Event::String(format!("UID({})", id.get()).into()),
            Event::String(s) if s.contains('\0') => Event::String(s.replace('\0', r"\0").into()),
            other => other,
        };
        writer.write(ev).map_err(invalid)?;
    }
    Ok(xml)
}

fn atomic_write(path: &Path, bytes: &[u8], expected: Option<&[u8]>) -> io::Result<()> {
    static N: AtomicUsize = AtomicUsize::new(0);
    let exists = path.try_exists()?;
    let dest = if exists {
        fs::canonicalize(path)?
    } else {
        path.to_owned()
    };
    let tmp = dest.with_file_name(format!(
        ".lumaview-{}-{}.tmp",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let write = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if let Some(original) = expected {
            if !exists
                || fs::metadata(&dest)?.len() != original.len() as u64
                || fs::read(&dest)? != original
            {
                return Err(io::Error::other(
                    "原文件已被其他程序修改或删除。为保留两个版本，请另存为新文件。",
                ));
            }
        }
        let out = HSTRING::from(dest.as_os_str());
        let new = HSTRING::from(tmp.as_os_str());
        unsafe {
            if exists {
                ReplaceFileW(&out, &new, None, REPLACE_FILE_FLAGS(0), None, None)
            } else {
                MoveFileW(&new, &out)
            }
        }
        .map_err(|e| io::Error::other(e.to_string()))
    })();
    if write.is_err() {
        let _ = fs::remove_file(tmp);
    }
    write
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_signatures_and_auto_detection() {
        let text = "映格 你好 😀\r\n二行";
        for codec in [
            Codec::Utf8,
            Codec::U16Le,
            Codec::U16Be,
            Codec::U32Le,
            Codec::U32Be,
        ] {
            for bom in [true, false] {
                let bytes = codec.encode(text, bom).unwrap();
                let doc = Document::from_bytes(bytes.clone(), None).unwrap();
                assert_eq!(
                    doc.codec,
                    codec,
                    "Detected {} for {} (bom={bom})",
                    doc.codec.label(),
                    codec.label()
                );
                assert_eq!(doc.text, "映格 你好 😀\n二行");
                assert_eq!(doc.bom, bom);
                assert_eq!(
                    doc.encode(&format!("{}!", doc.text), false).unwrap(),
                    codec.encode(&format!("{text}!"), bom).unwrap()
                );
            }
        }
    }
    #[test]
    fn legacy_chinese() {
        for s in [
            "中文测试",
            "你好，世界！",
            "这是一份使用简体中文编码的文本文档，阅读和编辑都应该正常。\r\n第二行",
        ] {
            let bytes = Codec::Other(GB18030).encode(s, false).unwrap();
            let doc = Document::from_bytes(bytes, None).unwrap();
            assert_eq!(doc.text, s.replace("\r\n", "\n"), "{}", doc.codec.label());
        }
        let s = "這是一份繁體中文測試文件，請確認所有文字都可以正確顯示。";
        let data = Codec::Other(BIG5).encode(s, false).unwrap();
        let doc = Document::from_bytes(data, None).unwrap();
        assert_eq!(doc.text, s, "{}", doc.codec.label());
    }
    #[test]
    fn invalid_and_unrepresentable() {
        let d = Document::from_bytes(vec![255, 254, 10], None).unwrap();
        assert!(d.lossy);
        assert!(d.encode("foo", false).is_err());
        assert!(Codec::Other(WINDOWS_1252).encode("中文", false).is_err());
        assert!(Document::from_bytes(vec![0; 32], None).is_err());
    }
    #[test]
    fn line_breaks_and_empty() {
        for s in ["", "1", "1\n", "1\r2\r", "1\r\n2\r\n", "1\n2\r\n3\r4"] {
            let doc = Document::from_bytes(s.as_bytes().to_vec(), None).unwrap();
            assert_eq!(
                doc.encode(&format!("{}!", doc.text), false).unwrap(),
                format!("{s}!").as_bytes()
            )
        }
    }
    #[test]
    fn changed_file_is_never_overwritten() {
        let path = std::env::temp_dir().join(format!(
            "luma-test-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut d = Document::blank();
        d.save(&path, "测试\n今天", false, false).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "测试\r\n今天");
        d.save(&path, "编辑成功", true, false).unwrap();
        fs::write(&path, "这份文件刚被其他程序改过").unwrap();
        assert!(d.save(&path, "不可覆盖", true, false).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "这份文件刚被其他程序改过"
        );
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn binary_plist_read_only_and_corrupt_input() {
    let path = std::env::temp_dir().join(format!("lumaview-{}-test.PLiST", std::process::id()));
    let mut original = Vec::new();
    plist::Value::String("配置 & 示例".into())
        .to_writer_binary(&mut original)
        .unwrap();
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    file.write_all(&original).unwrap();
    drop(file);
    let mut doc = Document::load(&path, None).unwrap();
    assert!(doc.binary_plist && doc.text.contains("配置 &amp; 示例"));
    assert!(doc.save(&path, "overwrite", true, false).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    fs::remove_file(path).unwrap();
    assert!(plist_preview(b"bplist00").is_err());
}
