//! The guides kept on this device (specification 005; data-model.md), one SQLite file per
//! playlist under `guides/`. A new guide is built apart and renamed over the old one, so a
//! failure never leaves half a guide.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, params};
use tolocha_core::guide::matching::{MatchKind, Matcher};
use tolocha_core::guide::schedule::{NowNext, Slot};
use tolocha_core::guide::xmltv::{XmltvSink, parse_xmltv};
use tolocha_core::guide::{
    GuideChannel, GuideError, GuideSummary, MAX_BYTES, MAX_PROGRAMMES, Programme, WINDOW_FUTURE,
    WINDOW_PAST, settle,
};
use tolocha_core::model::PlaylistId;
use tolocha_core::ports::GuideStore;

const VERSION: i64 = 1;

/// The guides under one data directory.
#[derive(Debug, Clone)]
pub struct SqliteGuides {
    dir: PathBuf,
}

impl SqliteGuides {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("guides"),
        }
    }

    fn path(&self, id: PlaylistId) -> PathBuf {
        self.dir.join(format!("{}.sqlite", id.0))
    }

    /// The stored guide, or `None` without one. A file of another version counts as none.
    fn open(&self, id: PlaylistId) -> Result<Option<Connection>, GuideError> {
        let path = self.path(id);
        if !path.exists() {
            return Ok(None);
        }
        let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(sql_error)?;
        let version: Result<i64, _> = conn.query_row("SELECT version FROM meta", [], |r| r.get(0));
        Ok((version == Ok(VERSION)).then_some(conn))
    }
}

fn sql_error(err: rusqlite::Error) -> GuideError {
    match err.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DiskFull) => GuideError::NoSpace,
        _ => GuideError::Io,
    }
}

fn io_error(err: &io::Error) -> GuideError {
    match err.kind() {
        io::ErrorKind::TimedOut => GuideError::Timeout,
        io::ErrorKind::StorageFull => GuideError::NoSpace,
        io::ErrorKind::Interrupted => GuideError::Cancelled,
        _ => GuideError::Io,
    }
}

/// Plain or gzip, told apart by the first bytes (contracts/guide-xmltv.md).
fn decompressed(reader: Box<dyn Read + Send>) -> Result<Box<dyn BufRead>, GuideError> {
    let mut reader = BufReader::with_capacity(64 * 1024, reader);
    let start = reader.fill_buf().map_err(|e| io_error(&e))?;
    if start.starts_with(b"\xfd7zXZ") || start.starts_with(b"PK\x03\x04") {
        return Err(GuideError::UnsupportedFormat);
    }
    Ok(if start.starts_with(b"\x1f\x8b") {
        let unpacked = flate2::bufread::MultiGzDecoder::new(reader);
        Box::new(BufReader::with_capacity(64 * 1024, unpacked))
    } else {
        Box::new(reader)
    })
}

/// Puts the programmes that are wanted into a temporary table, as they arrive.
struct Staging<'a> {
    matcher: Matcher,
    channels: Vec<GuideChannel>,
    matched: bool,
    insert: rusqlite::Statement<'a>,
    now: i64,
    stored: u64,
}

impl Staging<'_> {
    /// The channels come before the programmes; matching needs all of them.
    fn declare(&mut self) {
        if !self.matched {
            self.matched = true;
            self.matcher.channels(&std::mem::take(&mut self.channels));
        }
    }
}

impl XmltvSink for Staging<'_> {
    fn channel(&mut self, channel: GuideChannel) {
        if !self.matched {
            self.channels.push(channel);
        }
    }

    fn programme(&mut self, channel: &str, p: Programme) -> Result<(), GuideError> {
        self.declare();
        let Some(n) = self.matcher.wanted(channel) else {
            return Ok(());
        };
        // Outside the window there is nothing to keep; a missing end is decided later.
        if p.start >= self.now + WINDOW_FUTURE
            || p.stop.is_some_and(|s| s <= self.now - WINDOW_PAST)
        {
            return Ok(());
        }
        self.stored += 1;
        if self.stored > MAX_PROGRAMMES {
            return Err(GuideError::TooLarge);
        }
        self.insert
            .execute(params![
                n,
                p.start,
                p.stop,
                p.title,
                p.subtitle,
                p.description,
                p.category,
                p.season,
                p.episode
            ])
            .map_err(sql_error)?;
        Ok(())
    }
}

const SCHEMA: &str = "
CREATE TABLE meta (version INTEGER NOT NULL, built_at INTEGER NOT NULL);
CREATE TABLE guide_channels (n INTEGER PRIMARY KEY, guide_id TEXT NOT NULL);
CREATE TABLE links (match_kind TEXT NOT NULL, match_value TEXT NOT NULL, n INTEGER NOT NULL,
    PRIMARY KEY (match_kind, match_value)) WITHOUT ROWID;
CREATE TABLE programmes (n INTEGER NOT NULL, start INTEGER NOT NULL, stop INTEGER NOT NULL,
    title TEXT NOT NULL, subtitle TEXT, descr TEXT, category TEXT, season INTEGER,
    episode INTEGER, PRIMARY KEY (n, start)) WITHOUT ROWID;
CREATE TEMP TABLE staging (n INTEGER, start INTEGER, stop INTEGER, title TEXT, subtitle TEXT,
    descr TEXT, category TEXT, season INTEGER, episode INTEGER);
";

fn build(
    path: &Path,
    channels: &[(Option<String>, String)],
    input: &mut dyn BufRead,
    lang: &str,
    now: i64,
) -> Result<GuideSummary, GuideError> {
    let mut conn = Connection::open(path).map_err(sql_error)?;
    // The file is thrown away unless it is finished, so no journal is needed.
    conn.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;")
        .map_err(sql_error)?;
    conn.execute_batch(SCHEMA).map_err(sql_error)?;
    let tx = conn.transaction().map_err(sql_error)?;
    let (parsed, matcher) = {
        let insert = tx
            .prepare("INSERT INTO staging VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")
            .map_err(sql_error)?;
        let mut staging = Staging {
            matcher: Matcher::new(
                channels
                    .iter()
                    .map(|(id, name)| (id.as_deref(), name.as_str())),
            ),
            channels: Vec::new(),
            matched: false,
            insert,
            now,
            stored: 0,
        };
        let parsed = parse_xmltv(input, lang, MAX_BYTES, &mut staging)?;
        staging.declare();
        (parsed, staging.matcher)
    };
    let programmes = settle_all(&tx, now)?;
    if programmes == 0 {
        return Err(GuideError::NoMatch);
    }
    let guide_ids = matcher.guide_ids();
    for (n, guide_id) in guide_ids.iter().enumerate() {
        tx.execute(
            "INSERT INTO guide_channels VALUES (?1, ?2)",
            params![n as i64, guide_id],
        )
        .map_err(sql_error)?;
    }
    for (kind, value, n) in matcher.links() {
        let kind = match kind {
            MatchKind::Id => "id",
            MatchKind::Name => "name",
        };
        tx.execute(
            "INSERT OR IGNORE INTO links VALUES (?1, ?2, ?3)",
            params![kind, value, n],
        )
        .map_err(sql_error)?;
    }
    tx.execute("INSERT INTO meta VALUES (?1, ?2)", [VERSION, now])
        .map_err(sql_error)?;
    let channels: u32 = tx
        .query_row("SELECT COUNT(DISTINCT n) FROM programmes", [], |r| r.get(0))
        .map_err(sql_error)?;
    tx.commit().map_err(sql_error)?;
    Ok(GuideSummary {
        channels,
        programmes,
        discarded: parsed.discarded,
        truncated: parsed.truncated,
    })
}

/// Moves the programmes from the temporary table, one channel at a time, applying the rules
/// for ends and overlaps.
fn settle_all(conn: &Connection, now: i64) -> Result<u32, GuideError> {
    let run = || -> rusqlite::Result<u32> {
        conn.execute_batch("CREATE INDEX temp.staging_order ON staging (n, start)")?;
        let mut read = conn.prepare(
            "SELECT n, start, stop, title, subtitle, descr, category, season, episode \
             FROM staging ORDER BY n, start, rowid",
        )?;
        let mut insert =
            conn.prepare("INSERT INTO programmes VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
        let mut total = 0;
        let mut channel: Vec<Programme> = Vec::new();
        let mut current = None;
        let mut flush = |n: Option<i64>, list: &mut Vec<Programme>| -> rusqlite::Result<()> {
            let Some(n) = n else { return Ok(()) };
            for p in settle(std::mem::take(list), now) {
                insert.execute(params![
                    n,
                    p.start,
                    p.stop,
                    p.title,
                    p.subtitle,
                    p.description,
                    p.category,
                    p.season,
                    p.episode
                ])?;
                total += 1;
            }
            Ok(())
        };
        let mut rows = read.query([])?;
        while let Some(row) = rows.next()? {
            let n: i64 = row.get(0)?;
            if current != Some(n) {
                flush(current, &mut channel)?;
                current = Some(n);
            }
            channel.push(Programme {
                start: row.get(1)?,
                stop: row.get(2)?,
                title: row.get(3)?,
                subtitle: row.get(4)?,
                description: row.get(5)?,
                category: row.get(6)?,
                season: row.get(7)?,
                episode: row.get(8)?,
            });
        }
        flush(current, &mut channel)?;
        Ok(total)
    };
    run().map_err(sql_error)
}

/// Windows does not rename over a file that is being read; reads are short, so try again.
fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && tries < 10 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            done => return done,
        }
    }
}

impl GuideStore for SqliteGuides {
    fn replace(
        &self,
        id: PlaylistId,
        channels: &[(Option<String>, String)],
        reader: Box<dyn Read + Send>,
        lang: &str,
        now: i64,
    ) -> Result<GuideSummary, GuideError> {
        let mut input = decompressed(reader)?;
        std::fs::create_dir_all(&self.dir).map_err(|e| io_error(&e))?;
        let building = self.dir.join(format!("{}.new", id.0));
        let _ = std::fs::remove_file(&building);
        let built = build(&building, channels, &mut input, lang, now).and_then(|summary| {
            replace_file(&building, &self.path(id)).map_err(|e| io_error(&e))?;
            Ok(summary)
        });
        if built.is_err() {
            let _ = std::fs::remove_file(&building);
        }
        built
    }

    fn links(&self, id: PlaylistId) -> Result<Vec<(MatchKind, String, u32)>, GuideError> {
        let Some(conn) = self.open(id)? else {
            return Ok(Vec::new());
        };
        let run = || -> rusqlite::Result<_> {
            let mut stmt = conn.prepare("SELECT match_kind, match_value, n FROM links")?;
            let rows = stmt.query_map([], |r| {
                let kind: String = r.get(0)?;
                let kind = if kind == "id" {
                    MatchKind::Id
                } else {
                    MatchKind::Name
                };
                Ok((kind, r.get(1)?, r.get(2)?))
            })?;
            rows.collect()
        };
        run().map_err(sql_error)
    }

    fn now_next(&self, id: PlaylistId, at: i64) -> Result<Vec<(u32, NowNext)>, GuideError> {
        let Some(conn) = self.open(id)? else {
            return Ok(Vec::new());
        };
        // One seek per channel by the primary key: the last that started and the next one.
        let run = || -> rusqlite::Result<Vec<(u32, NowNext)>> {
            let mut found: HashMap<u32, NowNext> = HashMap::new();
            let mut order = Vec::new();
            let slot = |r: &rusqlite::Row<'_>| -> rusqlite::Result<Slot> {
                Ok(Slot {
                    start: r.get(0)?,
                    stop: r.get(1)?,
                    title: r.get(2)?,
                })
            };
            let mut channels = conn.prepare("SELECT n FROM guide_channels ORDER BY n")?;
            let mut current = conn.prepare(
                "SELECT start, stop, title FROM programmes WHERE n = ?1 AND start <= ?2 \
                 ORDER BY start DESC LIMIT 2",
            )?;
            let mut next = conn.prepare(
                "SELECT start, stop, title FROM programmes WHERE n = ?1 AND start > ?2 \
                 ORDER BY start LIMIT 1",
            )?;
            let numbers = channels
                .query_map([], |r| r.get::<_, u32>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for n in numbers {
                let mut entry = NowNext::default();
                let mut started = current.query(params![n, at])?;
                if let Some(row) = started.next()? {
                    entry.current = Some(slot(row)?).filter(|s| s.stop > at);
                }
                if let Some(row) = started.next()? {
                    entry.previous = Some(slot(row)?);
                }
                if let Some(row) = next.query(params![n, at])?.next()? {
                    entry.next = Some(slot(row)?);
                }
                if entry != NowNext::default() {
                    order.push(n);
                    found.insert(n, entry);
                }
            }
            Ok(order
                .into_iter()
                .filter_map(|n| found.remove(&n).map(|e| (n, e)))
                .collect())
        };
        run().map_err(sql_error)
    }

    fn day(
        &self,
        id: PlaylistId,
        channel: u32,
        from: i64,
        to: i64,
    ) -> Result<Vec<Programme>, GuideError> {
        let Some(conn) = self.open(id)? else {
            return Ok(Vec::new());
        };
        let run = || -> rusqlite::Result<Vec<Programme>> {
            // The one that started before and goes on into the range, then those inside.
            let mut stmt = conn.prepare(
                "SELECT start, stop, title, season, episode FROM programmes \
                 WHERE n = ?1 AND start < ?3 AND start >= COALESCE(\
                   (SELECT start FROM programmes WHERE n = ?1 AND start <= ?2 \
                    ORDER BY start DESC LIMIT 1), ?2) \
                 AND stop > ?2 ORDER BY start",
            )?;
            let rows = stmt.query_map(params![channel, from, to], |r| {
                Ok(Programme {
                    start: r.get(0)?,
                    stop: r.get(1)?,
                    title: r.get(2)?,
                    season: r.get(3)?,
                    episode: r.get(4)?,
                    ..Programme::default()
                })
            })?;
            rows.collect()
        };
        run().map_err(sql_error)
    }

    fn grid(
        &self,
        id: PlaylistId,
        channels: &[u32],
        from: i64,
        to: i64,
    ) -> Result<Vec<(u32, Vec<Slot>)>, GuideError> {
        let Some(conn) = self.open(id)? else {
            return Ok(Vec::new());
        };
        let run = || -> rusqlite::Result<Vec<(u32, Vec<Slot>)>> {
            let mut stmt = conn.prepare(
                "SELECT start, stop, title FROM programmes \
                 WHERE n = ?1 AND start < ?3 AND start >= COALESCE(\
                   (SELECT start FROM programmes WHERE n = ?1 AND start <= ?2 \
                    ORDER BY start DESC LIMIT 1), ?2) \
                 AND stop > ?2 ORDER BY start",
            )?;
            channels
                .iter()
                .map(|&n| {
                    let slots = stmt
                        .query_map(params![n, from, to], |r| {
                            Ok(Slot {
                                start: r.get(0)?,
                                stop: r.get(1)?,
                                title: r.get(2)?,
                            })
                        })?
                        .collect::<rusqlite::Result<_>>()?;
                    Ok((n, slots))
                })
                .collect()
        };
        run().map_err(sql_error)
    }

    fn programme(
        &self,
        id: PlaylistId,
        channel: u32,
        start: i64,
    ) -> Result<Option<Programme>, GuideError> {
        let Some(conn) = self.open(id)? else {
            return Ok(None);
        };
        let found = conn.query_row(
            "SELECT start, stop, title, subtitle, descr, category, season, episode \
             FROM programmes WHERE n = ?1 AND start = ?2",
            params![channel, start],
            |r| {
                Ok(Programme {
                    start: r.get(0)?,
                    stop: r.get(1)?,
                    title: r.get(2)?,
                    subtitle: r.get(3)?,
                    description: r.get(4)?,
                    category: r.get(5)?,
                    season: r.get(6)?,
                    episode: r.get(7)?,
                })
            },
        );
        match found {
            Ok(programme) => Ok(Some(programme)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(err) => Err(sql_error(err)),
        }
    }

    fn remove(&self, id: PlaylistId) -> Result<(), GuideError> {
        match std::fs::remove_file(self.path(id)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io_error(&e)),
        }
    }
}
