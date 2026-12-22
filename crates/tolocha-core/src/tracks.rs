//! Audio and subtitle tracks of a channel and what the user chose for it (specification 003;
//! research.md R-35).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitle,
}

/// A track of the open channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// The engine's number, valid only while the channel is open.
    pub id: i64,
    pub kind: TrackKind,
    /// Position among those of its kind, from 1.
    pub ordinal: u32,
    pub language: Option<String>,
    pub title: Option<String>,
    pub selected: bool,
}

/// How a track is recognised the next time the channel is opened.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackRef {
    pub language: Option<String>,
    pub title: Option<String>,
    pub ordinal: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubtitleChoice {
    Off,
    Track(TrackRef),
}

/// What the user picked on a channel; `None` means never picked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackChoice {
    pub audio: Option<TrackRef>,
    pub subtitles: Option<SubtitleChoice>,
}

impl Track {
    pub fn reference(&self) -> TrackRef {
        TrackRef {
            language: self.language.clone(),
            title: self.title.clone(),
            ordinal: self.ordinal,
        }
    }
}

/// The track of this kind that `wanted` refers to (FR-029), in this order: same language and
/// title; same language, if only one has it; same position, only when nothing else is known.
pub fn find<'a>(tracks: &'a [Track], kind: TrackKind, wanted: &TrackRef) -> Option<&'a Track> {
    let of_kind = || tracks.iter().filter(move |t| t.kind == kind);
    if wanted.language.is_none() && wanted.title.is_none() {
        return of_kind().find(|t| t.ordinal == wanted.ordinal);
    }
    let same = |t: &&Track| t.language == wanted.language && t.title == wanted.title;
    if let Some(track) = of_kind()
        .filter(same)
        .find(|t| t.ordinal == wanted.ordinal)
        .or_else(|| of_kind().find(same))
    {
        return Some(track);
    }
    let language = wanted.language.as_ref()?;
    let mut spoken = of_kind().filter(|t| t.language.as_ref() == Some(language));
    spoken.next().filter(|_| spoken.next().is_none())
}
