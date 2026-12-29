//! Subtitle preferences and live track changes on the playback worker.
use super::{c, Api, Kind};
use std::{ffi::CStr, fs, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Subtitles {
    pub visible: bool,
    pub external: bool,
}

impl Default for Subtitles {
    fn default() -> Self {
        Self {
            visible: true,
            external: true,
        }
    }
}

impl Subtitles {
    fn parse(s: &str) -> Self {
        let mut settings = Self::default();
        for line in s.lines() {
            match line.trim() {
                "visible=false" => settings.visible = false,
                "external=false" => settings.external = false,
                _ => {}
            }
        }
        settings
    }

    pub fn load() -> Self {
        fs::read_to_string(crate::tray::dir().join("subtitles.txt"))
            .map(|s| Self::parse(&s))
            .unwrap_or_default()
    }

    fn encode(self) -> String {
        format!("visible={}\nexternal={}\n", self.visible, self.external)
    }

    pub fn save(self) -> io::Result<()> {
        fs::write(crate::tray::dir().join("subtitles.txt"), self.encode())
    }

    fn auto(self, kind: Kind) -> &'static str {
        if kind == Kind::Movie && self.external {
            "exact"
        } else {
            "no"
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SubtitleSource {
    #[default]
    None,
    Embedded,
    External,
}

impl Api {
    pub(super) fn prepare_subtitles(&self, kind: Kind, prefs: Subtitles) {
        self.set("sub-auto", prefs.auto(kind));
        // A manually selected track ID is local to the previous movie.
        self.set("sid", if kind == Kind::Movie { "auto" } else { "no" });
        self.set("sub-visibility", if prefs.visible { "yes" } else { "no" });
    }

    pub(super) fn subtitle_source(&self) -> SubtitleSource {
        if self.number(c"current-tracks/sub/id").is_none() {
            SubtitleSource::None
        } else if self.flag(c"current-tracks/sub/external") {
            SubtitleSource::External
        } else {
            SubtitleSource::Embedded
        }
    }

    fn is_subtitle(&self, index: usize) -> bool {
        unsafe {
            let kind = (self.text)(self.handle, c(&format!("track-list/{index}/type")).as_ptr());
            if kind.is_null() {
                return false;
            }
            let sub = CStr::from_ptr(kind) == c"sub";
            (self.free)(kind.cast());
            sub
        }
    }

    pub(super) fn update_subtitles(&self, old: Subtitles, prefs: Subtitles) {
        if old.visible != prefs.visible {
            self.set("sub-visibility", if prefs.visible { "yes" } else { "no" });
        }
        if old.external == prefs.external {
            return;
        }
        self.set("sub-auto", prefs.auto(Kind::Movie));
        if prefs.external {
            self.set("sid", "auto");
            self.cmd(&["rescan-external-files", "reselect"]);
            return;
        }

        // sub-auto affects future scans only. Remove the current file's sidecars
        // backwards because each removal shifts the remaining track indices.
        let replace = self.subtitle_source() == SubtitleSource::External;
        let mut first = None;
        let mut default = None;
        let count = self.number(c"track-list/count").unwrap_or_default() as usize;
        for index in (0..count).rev() {
            if !self.is_subtitle(index) {
                continue;
            }
            let key = |name| c(&format!("track-list/{index}/{name}"));
            let Some(id) = self.number(&key("id")).map(|id| id as u64) else {
                continue;
            };
            if self.flag(&key("external")) {
                self.cmd(&["sub-remove", &id.to_string()]);
            } else {
                first = Some(id);
                if self.flag(&key("default")) {
                    default = Some(id);
                }
            }
        }
        if replace {
            if let Some(id) = default.or(first) {
                self.set("sid", id);
            } else {
                self.set("sid", "no");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_switches_round_trip() {
        for visible in [false, true] {
            for external in [false, true] {
                let prefs = Subtitles { visible, external };
                assert_eq!(Subtitles::parse(&prefs.encode()), prefs);
                assert_eq!(
                    prefs.auto(Kind::Movie),
                    if external { "exact" } else { "no" }
                );
                for kind in [Kind::Animation, Kind::Music, Kind::Photo, Kind::Doc] {
                    assert_eq!(prefs.auto(kind), "no");
                }
            }
        }
    }

    #[test]
    fn keep_previous_defaults_for_missing_or_invalid_settings() {
        assert_eq!(Subtitles::parse(""), Subtitles::default());
        assert_eq!(
            Subtitles::parse("invalid\r\nexternal=false\r\n"),
            Subtitles {
                visible: true,
                external: false
            }
        );
    }
}
