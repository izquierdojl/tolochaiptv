//! Sharing data between the devices of a user (specification 005, block B;
//! contracts/sync-protocol.md). Nothing here touches the network until [`Sharing`] is told to.

pub mod channel;
pub mod discovery;
pub mod identity;
pub mod pairing;
mod session;
mod sharing;
pub mod wire;

pub use sharing::{Config, Device, Event, Found, Problem, Sharing, Status};

/// UDP for announcements and TCP for everything else.
pub const PORT: u16 = 47853;

/// What can go wrong. No variant carries an address, a name or a key.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network: {0:?}")]
    Network(std::io::ErrorKind),
    #[error("the handshake failed")]
    Handshake,
    #[error("the other side sent something not valid")]
    Protocol,
    #[error("the other side uses another protocol version")]
    Incompatible,
    #[error("the code is wrong")]
    WrongCode,
    #[error("this device already belongs to a group")]
    AlreadyInGroup,
    #[error("storage failed")]
    Storage,
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Self::Network(err.kind())
    }
}

impl From<tolocha_core::ports::StoreError> for Error {
    fn from(err: tolocha_core::ports::StoreError) -> Self {
        log::warn!("sharing: storage: {err}");
        Self::Storage
    }
}

pub type Result<T> = std::result::Result<T, Error>;

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| Error::Storage)?;
    Ok(bytes)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}
