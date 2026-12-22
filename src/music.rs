//! Tag reading is independent of audio playback. Unsupported or corrupt tags
//! should never prevent a track from playing.
use crate::{model::extension, photo};
use lofty::{picture::PictureType, prelude::*};
use std::{path::Path, sync::Arc};

#[derive(Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub details: String,
    pub cover: Option<photo::Image>,
}
fn clean(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(320)
        .collect()
}
impl Track {
    pub fn basic(path: &Path) -> Self {
        Self {
            title: clean(&path.file_stem().unwrap_or_default().to_string_lossy()),
            details: extension(path).to_ascii_uppercase(),
            ..Default::default()
        }
    }
    pub fn read(path: &Path) -> Self {
        let mut track = Self::basic(path);
        if let Ok(audio) = lofty::read_from_path(path) {
            let props = audio.properties();
            if let Some(rate) = props.sample_rate().filter(|x| *x != 0) {
                track
                    .details
                    .push_str(&format!("   ·   {} kHz", rate as f64 / 1000.));
            }
            if let Some(depth) = props.bit_depth().filter(|x| *x != 0) {
                track.details.push_str(&format!("   ·   {depth} bit"));
            } else if let Some(rate) = props.audio_bitrate().filter(|x| *x != 0) {
                track.details.push_str(&format!("   ·   {rate} kbps"));
            }
            if let Some(tag) = audio.primary_tag().or_else(|| audio.first_tag()) {
                if let Some(title) = tag.title().filter(|s| !s.trim().is_empty()) {
                    track.title = clean(&title);
                }
                if let Some(value) = tag.artist() {
                    track.artist = clean(&value);
                }
                if let Some(value) = tag.album() {
                    track.album = clean(&value);
                }
            }
            let pictures = || audio.tags().iter().flat_map(|t| t.pictures());
            if let Some(pic) = pictures()
                .find(|p| p.pic_type() == PictureType::CoverFront)
                .or_else(|| pictures().next())
            {
                track.cover = photo::memory(pic.data(), 1024).ok().map(Arc::new);
            }
        }
        if track.cover.is_none() {
            if let Some(folder) = path.parent() {
                for name in ["cover.jpg", "cover.png", "folder.jpg", "front.jpg"] {
                    let candidate = folder.join(name);
                    if candidate
                        .metadata()
                        .is_ok_and(|m| m.is_file() && m.len() <= 24 * 1024 * 1024)
                    {
                        if let Ok(bytes) = std::fs::read(candidate) {
                            if let Ok(img) = photo::memory(&bytes, 1024) {
                                track.cover = Some(Arc::new(img));
                                break;
                            }
                        }
                    }
                }
            }
        }
        track
    }
}
