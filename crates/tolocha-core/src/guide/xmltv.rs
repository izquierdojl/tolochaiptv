//! A tolerant, streaming XMLTV reader (contracts/guide-xmltv.md). It never panics on any input
//! and resolves no external entity.

use std::cell::Cell;
use std::io::{self, BufRead, Read};
use std::rc::Rc;

use quick_xml::encoding::DecodingReader;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::{GuideChannel, GuideError, MAX_DESCRIPTION_CHARS, MAX_TEXT_CHARS, Programme};

/// `<tv>` has to show up within these bytes.
const SNIFF_BYTES: u64 = 64 * 1024;

/// Receives what the file holds, in order.
pub trait XmltvSink {
    fn channel(&mut self, channel: GuideChannel);
    /// An error stops the reading.
    fn programme(&mut self, channel: &str, programme: Programme) -> Result<(), GuideError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Parsed {
    pub discarded: u32,
    pub truncated: bool,
}

/// Counts the bytes read and stops at the limit.
struct Counted<'a> {
    inner: &'a mut dyn BufRead,
    read: Rc<Cell<u64>>,
    limit: u64,
}

impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let available = self.fill_buf()?;
        let n = available.len().min(buf.len());
        buf[..n].copy_from_slice(&available[..n]);
        self.consume(n);
        Ok(n)
    }
}

impl BufRead for Counted<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.read.get() > self.limit {
            return Err(io::Error::new(io::ErrorKind::FileTooLarge, "too large"));
        }
        self.inner.fill_buf()
    }

    fn consume(&mut self, amount: usize) {
        self.read.set(self.read.get() + amount as u64);
        self.inner.consume(amount);
    }
}

/// Which text is being collected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    DisplayName,
    Title,
    SubTitle,
    Description,
    Category,
    EpisodeNumber { xmltv_ns: bool },
}

/// A text in the language of the interface wins over the first one.
#[derive(Default)]
struct Localized {
    text: Option<String>,
    preferred: bool,
}

impl Localized {
    fn offer(&mut self, text: String, preferred: bool) {
        if !text.is_empty() && (self.text.is_none() || (preferred && !self.preferred)) {
            self.text = Some(text);
            self.preferred = preferred;
        }
    }
}

#[derive(Default)]
struct OpenProgramme {
    channel: Option<String>,
    start: Option<i64>,
    stop: Option<i64>,
    title: Localized,
    subtitle: Localized,
    description: Localized,
    category: Localized,
    season: Option<u32>,
    episode: Option<u32>,
}

struct State<'a> {
    lang: &'a str,
    channel: Option<GuideChannel>,
    programme: Option<OpenProgramme>,
    field: Option<(Field, bool)>,
    text: String,
    discarded: u32,
    valid: u64,
}

fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    let attribute = element.try_get_attribute(name).ok().flatten()?;
    let value = attribute.normalized_value(XmlVersion::Implicit1_0).ok()?;
    Some(value.into_owned())
}

/// Shortens to `max` characters.
fn cut(mut text: String, max: usize) -> String {
    if let Some((end, _)) = text.char_indices().nth(max) {
        text.truncate(end);
    }
    text
}

impl State<'_> {
    fn start(&mut self, element: &BytesStart<'_>) {
        let field = match element.name().as_ref() {
            "channel" => {
                self.channel = attribute(element, "id").map(|id| GuideChannel {
                    id,
                    names: Vec::new(),
                });
                return;
            }
            "programme" => {
                self.programme = Some(OpenProgramme {
                    channel: attribute(element, "channel").filter(|c| !c.is_empty()),
                    start: attribute(element, "start").and_then(|t| parse_time(&t)),
                    stop: attribute(element, "stop").and_then(|t| parse_time(&t)),
                    ..OpenProgramme::default()
                });
                return;
            }
            "display-name" if self.channel.is_some() => Field::DisplayName,
            "title" if self.programme.is_some() => Field::Title,
            "sub-title" if self.programme.is_some() => Field::SubTitle,
            "desc" if self.programme.is_some() => Field::Description,
            "category" if self.programme.is_some() => Field::Category,
            "episode-num" if self.programme.is_some() => Field::EpisodeNumber {
                xmltv_ns: attribute(element, "system").as_deref() == Some("xmltv_ns"),
            },
            _ => return,
        };
        let preferred = attribute(element, "lang").is_some_and(|lang| {
            let primary = lang.split(['-', '_']).next().unwrap_or_default();
            primary.eq_ignore_ascii_case(self.lang)
        });
        self.field = Some((field, preferred));
        self.text.clear();
    }

    fn append(&mut self, text: &str) {
        // Enough for the longest field; the rest of a huge text is not kept.
        if self.field.is_some() && self.text.len() < 8 * MAX_DESCRIPTION_CHARS {
            self.text.push_str(text);
        }
    }

    fn end(&mut self, name: &str, sink: &mut dyn XmltvSink) -> Result<(), GuideError> {
        match name {
            "channel" => {
                if let Some(channel) = self.channel.take() {
                    sink.channel(channel);
                }
            }
            "programme" => {
                if let Some(open) = self.programme.take() {
                    self.finish(open, sink)?;
                }
            }
            "display-name" | "title" | "sub-title" | "desc" | "category" | "episode-num" => {
                self.field_done();
            }
            _ => {}
        }
        Ok(())
    }

    fn field_done(&mut self) {
        let Some((field, preferred)) = self.field.take() else {
            return;
        };
        let max = match field {
            Field::Description => MAX_DESCRIPTION_CHARS,
            _ => MAX_TEXT_CHARS,
        };
        let text = cut(self.text.trim().to_owned(), max);
        if field == Field::DisplayName {
            if let Some(channel) = &mut self.channel
                && !text.is_empty()
            {
                channel.names.push(text);
            }
            return;
        }
        let Some(programme) = &mut self.programme else {
            return;
        };
        match field {
            Field::DisplayName => {}
            Field::Title => programme.title.offer(text, preferred),
            Field::SubTitle => programme.subtitle.offer(text, preferred),
            Field::Description => programme.description.offer(text, preferred),
            Field::Category => programme.category.offer(text, preferred),
            Field::EpisodeNumber { xmltv_ns } => {
                let (season, episode) = if xmltv_ns {
                    from_xmltv_ns(&text)
                } else {
                    from_onscreen(&text)
                };
                programme.season = programme.season.or(season);
                programme.episode = programme.episode.or(episode);
            }
        }
    }

    fn finish(&mut self, open: OpenProgramme, sink: &mut dyn XmltvSink) -> Result<(), GuideError> {
        let (Some(channel), Some(start), Some(title)) = (open.channel, open.start, open.title.text)
        else {
            self.discarded = self.discarded.saturating_add(1);
            return Ok(());
        };
        self.valid += 1;
        sink.programme(
            &channel,
            Programme {
                start,
                stop: open.stop,
                title,
                subtitle: open.subtitle.text,
                description: open.description.text,
                category: open.category.text,
                season: open.season,
                episode: open.episode,
            },
        )
    }
}

/// `season . episode . part`, each counted from zero and with an optional `/total`.
fn from_xmltv_ns(text: &str) -> (Option<u32>, Option<u32>) {
    let mut parts = text.split('.').map(|part| {
        let number = part.split('/').next().unwrap_or_default().trim();
        number.parse::<u32>().ok().and_then(|n| n.checked_add(1))
    });
    (parts.next().flatten(), parts.next().flatten())
}

/// `S02E03`, `T2 E3` and the like.
fn from_onscreen(text: &str) -> (Option<u32>, Option<u32>) {
    let upper = text.to_ascii_uppercase();
    let number_after = |letters: &[char]| {
        let at = upper.find(letters)?;
        let digits: String = upper[at + 1..]
            .trim_start()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    };
    (number_after(&['S', 'T']), number_after(&['E']))
}

/// Reads a guide, preferring texts in `lang` (`es`, `en`). At most `max_bytes` are read.
pub fn parse_xmltv(
    input: &mut dyn BufRead,
    lang: &str,
    max_bytes: u64,
    sink: &mut dyn XmltvSink,
) -> Result<Parsed, GuideError> {
    let read = Rc::new(Cell::new(0));
    let counted = Counted {
        inner: input,
        read: Rc::clone(&read),
        limit: max_bytes,
    };
    let mut reader = Reader::from_reader(DecodingReader::new(counted));
    let mut buffer = Vec::new();
    let mut state = State {
        lang,
        channel: None,
        programme: None,
        field: None,
        text: String::new(),
        discarded: 0,
        valid: 0,
    };
    let mut in_guide = false;
    let truncated = loop {
        buffer.clear();
        let event = reader.read_event_into(&mut buffer);
        if read.get() > max_bytes {
            return Err(GuideError::TooLarge);
        }
        if !in_guide && read.get() > SNIFF_BYTES {
            return Err(GuideError::NotAGuide);
        }
        match event {
            Ok(Event::Decl(declaration)) => {
                // The declared encoding, before anything that uses it is decoded.
                if let Some(encoding) = declaration.encoder() {
                    reader.get_mut().set_encoding(encoding);
                }
            }
            Ok(Event::Start(element)) => {
                if in_guide {
                    state.start(&element);
                } else if element.name().as_ref() == "tv" {
                    in_guide = true;
                } else {
                    return Err(GuideError::NotAGuide);
                }
            }
            Ok(Event::Empty(element)) => {
                if in_guide {
                    let name = element.name().as_ref().to_owned();
                    state.start(&element);
                    state.end(&name, sink)?;
                } else if element.name().as_ref() == "tv" {
                    break false;
                } else {
                    return Err(GuideError::NotAGuide);
                }
            }
            Ok(Event::End(element)) => {
                let name = element.name().as_ref().to_owned();
                if name == "tv" {
                    break false;
                }
                state.end(&name, sink)?;
            }
            Ok(Event::Text(text)) => state.append(&text.xml10_content()),
            Ok(Event::CData(data)) => state.append(&data.xml10_content()),
            Ok(Event::GeneralRef(reference)) => {
                if let Ok(Some(c)) = reference.resolve_char_ref() {
                    state.append(c.encode_utf8(&mut [0; 4]));
                } else if let Some(text) = quick_xml::escape::resolve_predefined_entity(&reference)
                {
                    state.append(text);
                }
            }
            Ok(Event::Eof) => break true,
            Ok(_) => {}
            Err(_) if in_guide && state.valid > 0 => break true,
            Err(quick_xml::Error::Io(err)) => {
                return Err(match err.kind() {
                    io::ErrorKind::FileTooLarge => GuideError::TooLarge,
                    io::ErrorKind::TimedOut => GuideError::Timeout,
                    io::ErrorKind::Interrupted => GuideError::Cancelled,
                    _ => GuideError::Io,
                });
            }
            Err(_) => return Err(GuideError::NotAGuide),
        }
    };
    if !in_guide {
        return Err(GuideError::NotAGuide);
    }
    Ok(Parsed {
        discarded: state.discarded,
        truncated,
    })
}

/// `YYYYMMDDhhmm[ss] [±hhmm]` as seconds since 1970; without a zone it is UTC.
pub fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim();
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits != 12 && digits != 14 {
        return None;
    }
    let number = |from: usize, len: usize| text.get(from..from + len)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(4, 2)?, number(6, 2)?);
    let (hour, minute) = (number(8, 2)?, number(10, 2)?);
    let second = if digits == 14 { number(12, 2)? } else { 0 };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=days_in_month).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let zone = text[digits..].trim();
    let offset = match zone.get(..1) {
        None => 0,
        Some(sign @ ("+" | "-")) => {
            let value = zone.get(1..).filter(|v| v.len() == 4)?;
            let value: i64 = value.parse().ok()?;
            let seconds = (value / 100) * 3600 + (value % 100) * 60;
            if sign == "+" { seconds } else { -seconds }
        }
        Some(_) if zone.eq_ignore_ascii_case("utc") || zone.eq_ignore_ascii_case("z") => 0,
        Some(_) => return None,
    };
    // Days since 1970-01-01 of the proleptic Gregorian calendar.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}
