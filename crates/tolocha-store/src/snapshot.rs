//! Binary snapshot cache (research.md R-07).
//!
//! Layout: `TOLO` · format version (u16 LE) · payload length (u64 LE) · BLAKE3 of the payload
//! (32 bytes) · postcard payload. Anything that does not match is discarded and the playlist is
//! parsed again from its source.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use tolocha_core::ports::StoreError;
use tolocha_core::snapshot::PlaylistSnapshot;

pub const MAGIC: &[u8; 4] = b"TOLO";
/// Bump whenever the serialized shape of `PlaylistSnapshot` changes.
pub const FORMAT_VERSION: u16 = 1;
const HEADER_LEN: usize = 4 + 2 + 8 + 32;

pub fn encode(snapshot: &PlaylistSnapshot) -> Result<Vec<u8>, StoreError> {
    let payload = postcard::to_stdvec(snapshot).map_err(|e| StoreError::Io(e.to_string()))?;
    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(blake3::hash(&payload).as_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// `None` when the data is truncated, foreign, from another format version or corrupt.
pub fn decode(bytes: &[u8]) -> Option<PlaylistSnapshot> {
    let (header, payload) = bytes.split_at_checked(HEADER_LEN)?;
    let (magic, rest) = header.split_at(4);
    let (version, rest) = rest.split_at(2);
    let (len, digest) = rest.split_at(8);
    if magic != MAGIC || u16::from_le_bytes(version.try_into().ok()?) != FORMAT_VERSION {
        return None;
    }
    if u64::from_le_bytes(len.try_into().ok()?) != payload.len() as u64 {
        return None;
    }
    if blake3::hash(payload).as_bytes() != digest {
        return None;
    }
    postcard::from_bytes(payload).ok()
}

/// Writes to a temporary file in the same directory, syncs it and renames it over `path`.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut file = File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)
}

pub(crate) fn read(path: &Path) -> io::Result<Option<PlaylistSnapshot>> {
    match fs::read(path) {
        Ok(bytes) => Ok(decode(&bytes)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}
