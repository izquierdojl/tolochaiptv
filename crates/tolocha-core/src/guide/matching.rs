//! Which channel of the guide belongs to each channel of the playlist (research.md R-59):
//! by `tvg-id`, then ignoring its case, then by a name that only one guide channel has.

use std::collections::HashMap;

use super::GuideChannel;
use crate::normalize::{normalize_name, strip_quality_suffixes};

/// How a playlist channel was matched (data-model.md `links.match_kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchKind {
    Id,
    Name,
}

/// The name both sides are compared by.
pub fn match_name(name: &str) -> String {
    strip_quality_suffixes(&normalize_name(name)).to_owned()
}

/// Built from the channels of the playlist; fed with those of the guide, and then asked which
/// programmes are worth keeping.
#[derive(Debug, Default)]
pub struct Matcher {
    playlist: Vec<(Option<String>, String)>,
    /// Lower-cased `tvg-id` → as written in the playlist.
    ids: HashMap<String, Vec<String>>,
    /// Guide id → what of the playlist it stands for, in the order of the guide.
    targets: HashMap<String, Vec<(MatchKind, String)>>,
    /// Guide ids that had programmes, in the order they were kept.
    kept: Vec<String>,
    numbers: HashMap<String, Option<u32>>,
    links: Vec<(MatchKind, String, u32)>,
}

impl Matcher {
    pub fn new<'a>(playlist: impl Iterator<Item = (Option<&'a str>, &'a str)>) -> Self {
        let playlist: Vec<(Option<String>, String)> = playlist
            .map(|(id, name)| (id.map(str::to_owned), name.to_owned()))
            .collect();
        let mut ids: HashMap<String, Vec<String>> = HashMap::new();
        for id in playlist.iter().filter_map(|(id, _)| id.as_ref()) {
            let same = ids.entry(id.to_lowercase()).or_default();
            if !same.contains(id) {
                same.push(id.clone());
            }
        }
        Self {
            playlist,
            ids,
            ..Self::default()
        }
    }

    /// The channels the guide declares.
    pub fn channels(&mut self, guide: &[GuideChannel]) {
        let exact: HashMap<&str, &str> = guide
            .iter()
            .map(|c| (c.id.as_str(), c.id.as_str()))
            .collect();
        let mut lower: HashMap<String, &str> = HashMap::new();
        let mut names: HashMap<String, Option<&str>> = HashMap::new();
        for channel in guide {
            lower
                .entry(channel.id.to_lowercase())
                .or_insert(&channel.id);
            for name in &channel.names {
                let name = match_name(name);
                if name.is_empty() {
                    continue;
                }
                names
                    .entry(name)
                    .and_modify(|id| {
                        if *id != Some(channel.id.as_str()) {
                            *id = None;
                        }
                    })
                    .or_insert(Some(&channel.id));
            }
        }
        for (tvg_id, name) in std::mem::take(&mut self.playlist) {
            let by_id = tvg_id.as_deref().and_then(|id| {
                let guide_id = exact
                    .get(id)
                    .copied()
                    .or_else(|| lower.get(&id.to_lowercase()).copied())?;
                Some((MatchKind::Id, id.to_owned(), guide_id))
            });
            let found = by_id.or_else(|| {
                let name = match_name(&name);
                let guide_id = names.get(&name).copied().flatten()?;
                Some((MatchKind::Name, name, guide_id))
            });
            if let Some((kind, value, guide_id)) = found {
                let targets = self.targets.entry(guide_id.to_owned()).or_default();
                if !targets.iter().any(|t| *t == (kind, value.clone())) {
                    targets.push((kind, value));
                }
            }
        }
        // A declared channel nobody matched is not matched again by its programmes.
        for channel in guide {
            if !self.targets.contains_key(&channel.id) {
                self.numbers.insert(channel.id.clone(), None);
            }
        }
    }

    /// The number under which the programmes of a guide channel are stored; `None` if no
    /// channel of the playlist needs them.
    pub fn wanted(&mut self, guide_id: &str) -> Option<u32> {
        if let Some(number) = self.numbers.get(guide_id) {
            return *number;
        }
        // Declared and matched, or not declared at all: then only the id can tell.
        let targets = self.targets.get(guide_id).cloned().unwrap_or_else(|| {
            self.ids
                .get(&guide_id.to_lowercase())
                .into_iter()
                .flatten()
                .map(|id| (MatchKind::Id, id.clone()))
                .collect()
        });
        let number = (!targets.is_empty()).then(|| {
            let number = u32::try_from(self.kept.len()).unwrap_or(u32::MAX);
            self.kept.push(guide_id.to_owned());
            for (kind, value) in targets {
                self.links.push((kind, value, number));
            }
            number
        });
        self.numbers.insert(guide_id.to_owned(), number);
        number
    }

    pub fn links(&self) -> Vec<(MatchKind, String, u32)> {
        self.links.clone()
    }

    /// Guide ids by number.
    pub fn guide_ids(&self) -> Vec<String> {
        self.kept.clone()
    }
}

/// The stored links, to find the guide channel of a playlist channel.
#[derive(Debug, Default, Clone)]
pub struct LinkTable {
    ids: HashMap<String, u32>,
    names: HashMap<String, u32>,
}

impl LinkTable {
    pub fn new(links: impl IntoIterator<Item = (MatchKind, String, u32)>) -> Self {
        let mut table = Self::default();
        for (kind, value, number) in links {
            match kind {
                MatchKind::Id => table.ids.insert(value, number),
                MatchKind::Name => table.names.insert(value, number),
            };
        }
        table
    }

    pub fn find(&self, tvg_id: Option<&str>, name: &str) -> Option<u32> {
        if let Some(number) = tvg_id.and_then(|id| self.ids.get(id)) {
            return Some(*number);
        }
        if self.names.is_empty() {
            return None;
        }
        self.names.get(&match_name(name)).copied()
    }
}
