//! The backup file (specification 005, block D; contracts/backup-format.md; research.md
//! R-69 and R-70). Written and read in blocks: the whole copy is never in memory.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use tolocha_core::model::{Language, StartupChannel};
use tolocha_core::ports::{ChangeLog, Changed, Store, StoreError};
use tolocha_core::sync::clock::HybridClock;
use tolocha_core::sync::item::{Item, Kind};
use tolocha_core::sync::merge::{Horizons, State, join_merge, merge};
use tolocha_core::sync::value::{ListValue, SharedSource, to_hex};
use unicode_normalization::UnicodeNormalization as _;

use crate::changes::SqliteChanges;
use crate::marks;
use crate::store::SqliteStore;

const MAGIC: &[u8; 8] = b"TOLOCHAB";
const FORMAT: u16 = 1;
const HEADER: usize = 8 + 2 + 12 + 16 + 7;
const BLOCK: usize = 1 << 20;
const TAG: usize = 16;
pub const MIN_PASSWORD: usize = 8;

/// What exporting uses.
const MEMORY_KIB: u32 = 19_456;
const PASSES: u32 = 4;
/// What is accepted when reading, against prepared files.
const MAX_MEMORY_KIB: u32 = 256 * 1024;
const MAX_PASSES: u32 = 16;
const MAX_JSON: u64 = 64 << 20;
const MAX_FILE: u64 = 64 << 20;
const MAX_TOTAL: u64 = 1 << 30;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupError {
    #[error("not a TolochaIPTV backup")]
    NotABackup,
    #[error("made by a newer version")]
    NewerFormat,
    #[error("wrong password or damaged file")]
    WrongPasswordOrDamaged,
    #[error("too large")]
    TooLarge,
    #[error("the password is too short")]
    WeakPassword,
    #[error("I/O error: {0}")]
    Io(String),
}

impl From<io::Error> for BackupError {
    fn from(err: io::Error) -> Self {
        Self::Io(err.kind().to_string())
    }
}

impl From<StoreError> for BackupError {
    fn from(err: StoreError) -> Self {
        Self::Io(err.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    /// What is here stays; what the copy has and was deleted since comes back.
    Combine,
    /// The copy takes the place of what is here, settings included.
    Replace,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct BackupSettings {
    #[serde(default)]
    language: String,
    #[serde(default)]
    startup_channel: String,
    #[serde(default)]
    update_check: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupFile {
    /// Where the content starts, after the JSON.
    offset: u64,
    length: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct BackupList {
    items: Vec<Item>,
    #[serde(default)]
    file: Option<BackupFile>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Backup {
    format: u16,
    #[serde(default)]
    app_version: String,
    #[serde(default)]
    created_at: u64,
    #[serde(default)]
    device_name: String,
    #[serde(default)]
    settings: BackupSettings,
    lists: Vec<BackupList>,
}

/// What exporting left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportReport {
    pub lists: usize,
    /// Names of the file lists too large to go with their content.
    pub without_content: Vec<String>,
}

/// What a backup holds, to show before importing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub device_name: String,
    pub app_version: String,
    pub created_at: u64,
    pub lists: Vec<String>,
    pub without_content: Vec<String>,
}

/// A backup read and checked, not yet applied. Its files wait in a directory of their own.
#[derive(Debug)]
pub struct Opened {
    backup: Backup,
    /// (hash, path) of each content.
    files: Vec<(String, PathBuf)>,
    dir: PathBuf,
}

impl Drop for Opened {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn list_value(list: &BackupList) -> Option<ListValue> {
    let item = list.items.iter().find(|i| i.kind == Kind::List)?;
    serde_json::from_value(item.value.clone()).ok()
}

impl Opened {
    pub fn summary(&self) -> Summary {
        let mut lists = Vec::new();
        let mut without_content = Vec::new();
        for list in &self.backup.lists {
            let Some(value) = list_value(list) else {
                continue;
            };
            if matches!(value.source, SharedSource::File { .. }) && list.file.is_none() {
                without_content.push(value.name.clone());
            }
            lists.push(value.name);
        }
        lists.sort();
        Summary {
            device_name: self.backup.device_name.clone(),
            app_version: self.backup.app_version.clone(),
            created_at: self.backup.created_at,
            lists,
            without_content,
        }
    }
}

struct Header {
    bytes: [u8; HEADER],
    memory: u32,
    passes: u32,
    lanes: u32,
}

fn read_header(input: &mut dyn Read) -> Result<Header, BackupError> {
    let mut bytes = [0; HEADER];
    input
        .read_exact(&mut bytes[..8])
        .map_err(|_| BackupError::NotABackup)?;
    if &bytes[..8] != MAGIC {
        return Err(BackupError::NotABackup);
    }
    input
        .read_exact(&mut bytes[8..10])
        .map_err(|_| BackupError::WrongPasswordOrDamaged)?;
    match u16::from_le_bytes([bytes[8], bytes[9]]) {
        FORMAT => {}
        0 => return Err(BackupError::WrongPasswordOrDamaged),
        _ => return Err(BackupError::NewerFormat),
    }
    input
        .read_exact(&mut bytes[10..])
        .map_err(|_| BackupError::WrongPasswordOrDamaged)?;
    let number =
        |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let (memory, passes, lanes) = (number(10), number(14), number(18));
    Ok(Header {
        bytes,
        memory,
        passes,
        lanes,
    })
}

/// Whether the file looks like a backup that can be read, before asking for the password.
pub fn check_header(input: &mut dyn Read) -> Result<(), BackupError> {
    read_header(input).map(drop)
}

fn cipher(password: &str, header: &Header) -> Result<ChaCha20Poly1305, BackupError> {
    let damaged = BackupError::WrongPasswordOrDamaged;
    if header.memory > MAX_MEMORY_KIB || header.passes > MAX_PASSES || header.lanes != 1 {
        return Err(damaged);
    }
    let params = Params::new(header.memory, header.passes, header.lanes, Some(32))
        .map_err(|_| damaged.clone())?;
    let password: String = password.nfc().collect();
    let salt = &header.bytes[22..38];
    let mut key = [0; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|_| damaged)?;
    Ok(ChaCha20Poly1305::new(&key.into()))
}

/// Prefix, number of the block and whether it is the last one.
fn nonce(header: &Header, number: u32, last: bool) -> [u8; 12] {
    let mut nonce = [0; 12];
    nonce[..7].copy_from_slice(&header.bytes[38..45]);
    nonce[7..11].copy_from_slice(&number.to_be_bytes());
    nonce[11] = u8::from(last);
    nonce
}

struct Encrypt<'a> {
    out: &'a mut dyn Write,
    cipher: ChaCha20Poly1305,
    header: Header,
    block: Vec<u8>,
    number: u32,
}

impl Encrypt<'_> {
    fn seal(&mut self, last: bool) -> io::Result<()> {
        let nonce = nonce(&self.header, self.number, last);
        let sealed = self
            .cipher
            .encrypt(
                &nonce.into(),
                Payload {
                    msg: &self.block,
                    aad: &self.header.bytes,
                },
            )
            .map_err(|_| io::Error::other("encryption failed"))?;
        self.out.write_all(&sealed)?;
        self.block.clear();
        self.number += 1;
        Ok(())
    }
}

impl Write for Encrypt<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        // A full block is only sealed once more comes: the last one is marked.
        if self.block.len() == BLOCK && !data.is_empty() {
            self.seal(false)?;
        }
        let take = data.len().min(BLOCK - self.block.len());
        self.block.extend_from_slice(&data[..take]);
        Ok(take)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Decrypt<'a> {
    input: &'a mut dyn Read,
    cipher: ChaCha20Poly1305,
    header: Header,
    /// The block read ahead, to know which one is the last.
    ahead: Vec<u8>,
    plain: Vec<u8>,
    at: usize,
    number: u32,
    done: bool,
}

fn damaged() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "damaged")
}

impl Decrypt<'_> {
    fn block(input: &mut dyn Read) -> io::Result<Vec<u8>> {
        let mut block = Vec::new();
        input.take((BLOCK + TAG) as u64).read_to_end(&mut block)?;
        Ok(block)
    }

    fn open_next(&mut self) -> io::Result<()> {
        let current = std::mem::take(&mut self.ahead);
        self.ahead = Self::block(self.input)?;
        let last = self.ahead.is_empty();
        let nonce = nonce(&self.header, self.number, last);
        self.plain = self
            .cipher
            .decrypt(
                &nonce.into(),
                Payload {
                    msg: &current,
                    aad: &self.header.bytes,
                },
            )
            .map_err(|_| damaged())?;
        self.at = 0;
        self.number = self.number.checked_add(1).ok_or_else(damaged)?;
        self.done = last;
        Ok(())
    }
}

impl Read for Decrypt<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.at == self.plain.len() {
            if self.done {
                return Ok(0);
            }
            self.open_next()?;
        }
        let n = out.len().min(self.plain.len() - self.at);
        out[..n].copy_from_slice(&self.plain[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

fn language_code(language: Language) -> String {
    language.code().to_owned()
}

/// Exports and imports the data of one store.
#[derive(Debug, Clone)]
pub struct Backups {
    store: SqliteStore,
    changes: SqliteChanges,
}

impl Backups {
    pub fn new(store: SqliteStore, changes: SqliteChanges) -> Self {
        Self { store, changes }
    }

    /// Where the content of a list is on this device.
    fn content_paths(&self) -> Result<Vec<(String, PathBuf)>, StoreError> {
        use tolocha_core::ports::StoredSource as Source;
        Ok(self
            .store
            .playlists()?
            .into_iter()
            .filter_map(|p| match p.source {
                Source::File { path } | Source::ImportedFile { stored: path, .. } => {
                    Some((p.name.as_str().to_owned(), path))
                }
                Source::Url { .. } => None,
            })
            .collect())
    }

    pub fn export(
        &self,
        password: &str,
        device_name: &str,
        app_version: &str,
        out: &mut dyn Write,
    ) -> Result<ExportReport, BackupError> {
        if password.nfc().count() < MIN_PASSWORD {
            return Err(BackupError::WeakPassword);
        }
        let state = self.changes.state()?;
        let paths = self.content_paths()?;
        let mut report = ExportReport::default();
        let mut lists = Vec::new();
        let mut files: Vec<(PathBuf, u64)> = Vec::new();
        let mut offset = 0;
        for uid in state.lists() {
            let items: Vec<Item> = state
                .items()
                .filter(|i| i.list == uid && !i.deleted && i.kind != Kind::Member)
                .cloned()
                .collect();
            let mut list = BackupList { items, file: None };
            let Some(mut value) = list_value(&list) else {
                continue;
            };
            if let SharedSource::File { hash, size, .. } = &mut value.source {
                let path = paths.iter().find(|p| p.0 == value.name).map(|p| &p.1);
                let content = path.and_then(|p| {
                    let length = std::fs::metadata(p).ok()?.len();
                    (length <= MAX_FILE).then(|| (p.clone(), length))
                });
                match content {
                    Some((path, length)) => {
                        // Before reading it: the whole copy has a limit.
                        if offset + length > MAX_TOTAL {
                            return Err(BackupError::TooLarge);
                        }
                        *size = length;
                        *hash = hash_file(&path)?;
                        list.file = Some(BackupFile { offset, length });
                        offset += length;
                        files.push((path, length));
                    }
                    None => report.without_content.push(value.name.clone()),
                }
                for item in list.items.iter_mut().filter(|i| i.kind == Kind::List) {
                    item.value = serde_json::to_value(&value).unwrap_or_default();
                }
            }
            report.lists += 1;
            lists.push(list);
        }
        let settings = self.store.settings()?;
        let backup = Backup {
            format: FORMAT,
            app_version: app_version.to_owned(),
            created_at: marks::now_ms(),
            device_name: device_name.to_owned(),
            settings: BackupSettings {
                language: language_code(settings.language),
                startup_channel: match settings.startup_channel {
                    StartupChannel::LastWatched => "last".into(),
                    StartupChannel::None => "none".into(),
                },
                update_check: settings.update_check,
            },
            lists,
        };
        let json = serde_json::to_vec(&backup).map_err(|_| BackupError::TooLarge)?;
        if json.len() as u64 > MAX_JSON || json.len() as u64 + offset > MAX_TOTAL {
            return Err(BackupError::TooLarge);
        }

        let mut bytes = [0; HEADER];
        bytes[..8].copy_from_slice(MAGIC);
        bytes[8..10].copy_from_slice(&FORMAT.to_le_bytes());
        bytes[10..14].copy_from_slice(&MEMORY_KIB.to_le_bytes());
        bytes[14..18].copy_from_slice(&PASSES.to_le_bytes());
        bytes[18..22].copy_from_slice(&1u32.to_le_bytes());
        getrandom::fill(&mut bytes[22..]).map_err(|_| BackupError::Io("no randomness".into()))?;
        let header = Header {
            bytes,
            memory: MEMORY_KIB,
            passes: PASSES,
            lanes: 1,
        };
        let cipher = cipher(password, &header)?;
        out.write_all(&header.bytes)?;
        let encrypt = Encrypt {
            out,
            cipher,
            header,
            block: Vec::with_capacity(BLOCK),
            number: 0,
        };
        let mut gzip = GzEncoder::new(encrypt, Compression::default());
        let length = u32::try_from(json.len()).map_err(|_| BackupError::TooLarge)?;
        gzip.write_all(&length.to_le_bytes())?;
        gzip.write_all(&json)?;
        for (path, length) in files {
            let copied = io::copy(&mut std::fs::File::open(path)?.take(length), &mut gzip)?;
            if copied != length {
                return Err(BackupError::Io("a list changed while exporting".into()));
            }
        }
        let mut encrypt = gzip.finish()?;
        encrypt.seal(true)?;
        Ok(report)
    }

    /// Reads and checks a whole backup without changing anything.
    pub fn open(&self, input: &mut dyn Read, password: &str) -> Result<Opened, BackupError> {
        let header = read_header(input)?;
        let cipher = cipher(password, &header)?;
        let ahead = Decrypt::block(input)?;
        let decrypt = Decrypt {
            input,
            cipher,
            header,
            ahead,
            plain: Vec::new(),
            at: 0,
            number: 0,
            done: false,
        };
        let dir = self.store.dir().join("import");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        read_content(decrypt, dir).map_err(|err| match err {
            BackupError::Io(_) => BackupError::WrongPasswordOrDamaged,
            other => other,
        })
    }

    /// Applies an opened backup, all of it or nothing.
    pub fn apply(&self, opened: Opened, mode: ImportMode) -> Result<Changed, BackupError> {
        let mut incoming = State::default();
        merge(
            &mut incoming,
            opened.backup.lists.iter().flat_map(|l| l.items.clone()),
            &Horizons::new(),
        );
        let device = self.changes.device()?;
        let mut clock = HybridClock::new(device);
        let (changed, result) = match mode {
            ImportMode::Combine => {
                // The same rule as joining a group, with the copy as the one that arrives.
                let merged =
                    join_merge(incoming, self.changes.state()?, &mut clock, marks::now_ms());
                let items = merged.clone().into_items();
                (self.changes.apply(items)?, merged)
            }
            ImportMode::Replace => {
                // The group is not part of the copy: who is in it stays as it is.
                merge(&mut incoming, self.changes.members()?, &Horizons::new());
                (self.changes.replace(incoming.clone())?, incoming)
            }
        };
        self.restore_files(&opened, &result)?;
        if mode == ImportMode::Replace {
            self.restore_settings(&opened.backup.settings)?;
        }
        Ok(changed)
    }

    /// Copies the content of the file lists where each list expects it.
    fn restore_files(&self, opened: &Opened, state: &State) -> Result<(), BackupError> {
        let imported = self.store.dir().join("imported");
        for item in state.items().filter(|i| i.kind == Kind::List && !i.deleted) {
            let Ok(value) = serde_json::from_value::<ListValue>(item.value.clone()) else {
                continue;
            };
            let SharedSource::File { hash, .. } = value.source else {
                continue;
            };
            let target = imported.join(format!("{}.m3u", to_hex(&item.list.0)));
            let source = opened.files.iter().find(|f| f.0 == hash).map(|f| &f.1);
            let wanted = self
                .content_paths()?
                .into_iter()
                .any(|(_, path)| path == target && !target.exists());
            if let (Some(source), true) = (source, wanted) {
                std::fs::create_dir_all(&imported)?;
                std::fs::copy(source, &target)?;
            }
        }
        Ok(())
    }

    fn restore_settings(&self, backup: &BackupSettings) -> Result<(), BackupError> {
        let mut settings = self.store.settings()?;
        match backup.language.as_str() {
            "es" => settings.language = Language::Es,
            "en" => settings.language = Language::En,
            _ => {}
        }
        match backup.startup_channel.as_str() {
            "last" => settings.startup_channel = StartupChannel::LastWatched,
            "none" => settings.startup_channel = StartupChannel::None,
            _ => {}
        }
        settings.update_check = backup.update_check;
        Ok(self.store.save_settings(&settings)?)
    }
}

fn hash_file(path: &Path) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    io::copy(&mut std::fs::File::open(path)?, &mut hasher)?;
    Ok(to_hex(hasher.finalize().as_bytes()))
}

/// The JSON and the files that follow it, checked against the limits.
fn read_content(decrypt: Decrypt<'_>, dir: PathBuf) -> Result<Opened, BackupError> {
    let damaged = |_| BackupError::WrongPasswordOrDamaged;
    let mut gzip = GzDecoder::new(decrypt);
    let mut length = [0; 4];
    gzip.read_exact(&mut length).map_err(damaged)?;
    let length = u64::from(u32::from_le_bytes(length));
    if length > MAX_JSON {
        return Err(BackupError::TooLarge);
    }
    let mut json = Vec::new();
    (&mut gzip)
        .take(length)
        .read_to_end(&mut json)
        .map_err(damaged)?;
    let backup: Backup =
        serde_json::from_slice(&json).map_err(|_| BackupError::WrongPasswordOrDamaged)?;
    let mut opened = Opened {
        backup,
        files: Vec::new(),
        dir,
    };
    let mut wanted: Vec<(u64, u64, String)> = opened
        .backup
        .lists
        .iter()
        .filter_map(|list| {
            let file = list.file.as_ref()?;
            let SharedSource::File { hash, .. } = list_value(list)?.source else {
                return None;
            };
            Some((file.offset, file.length, hash))
        })
        .collect();
    wanted.sort_by_key(|f| f.0);
    let mut at = 0;
    for (n, (offset, length_of_file, hash)) in wanted.into_iter().enumerate() {
        if offset != at || length_of_file > MAX_FILE {
            return Err(BackupError::WrongPasswordOrDamaged);
        }
        at += length_of_file;
        if at + length > MAX_TOTAL {
            return Err(BackupError::TooLarge);
        }
        let path = opened.dir.join(format!("{n}.m3u"));
        let mut file = std::fs::File::create(&path)?;
        let copied = io::copy(&mut (&mut gzip).take(length_of_file), &mut file).map_err(damaged)?;
        if copied != length_of_file || hash_file(&path)? != hash {
            return Err(BackupError::WrongPasswordOrDamaged);
        }
        opened.files.push((hash, path));
    }
    // To the end, so that a cut or altered tail is noticed.
    let rest = io::copy(&mut gzip, &mut io::sink()).map_err(damaged)?;
    let mut after = [0; 1];
    if rest != 0 || gzip.into_inner().read(&mut after).map_err(damaged)? != 0 {
        return Err(BackupError::WrongPasswordOrDamaged);
    }
    Ok(opened)
}
