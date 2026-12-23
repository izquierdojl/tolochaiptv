//! Joining a device to a group (contracts/sync-protocol.md "Unión"): an 8-digit code, SPAKE2
//! to turn it into a key that cannot be guessed offline, and Noise `XXpsk3` with it.

use std::net::TcpStream;
use std::time::{Duration, Instant};

use spake2::{Ed25519Group, Identity as Side, Password, Spake2};

use crate::channel::{HANDSHAKE_TIMEOUT, read_frame, write_frame};
use crate::{Error, Result, random};

/// How long a code is good for.
pub const CODE_LIFE: Duration = Duration::from_secs(600);
/// Connections that may try a code, however they end.
pub const ATTEMPTS: u8 = 5;
const DIGITS: usize = 8;

pub struct Code {
    digits: String,
    until: Instant,
    attempts: u8,
}

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Code")
            .field("attempts", &self.attempts)
            .finish_non_exhaustive()
    }
}

impl Code {
    pub fn new(now: Instant) -> Result<Self> {
        const SPAN: u32 = 100_000_000;
        // Past this the last values would be more likely than the rest.
        let fair = u32::MAX - u32::MAX % SPAN;
        let number = loop {
            let n = u32::from_le_bytes(random()?);
            if n < fair {
                break n % SPAN;
            }
        };
        Ok(Self {
            digits: format!("{number:0DIGITS$}"),
            until: now + CODE_LIFE,
            attempts: ATTEMPTS,
        })
    }

    pub fn digits(&self) -> &str {
        &self.digits
    }

    pub fn alive(&self, now: Instant) -> bool {
        self.attempts > 0 && now < self.until
    }

    /// Spends one attempt and gives the code to check it, unless it is no longer good.
    pub fn attempt(&mut self, now: Instant) -> Option<String> {
        if !self.alive(now) {
            return None;
        }
        self.attempts -= 1;
        Some(self.digits.clone())
    }
}

/// The key both sides reach only with the same code. `shows` for the device showing it.
pub fn exchange(stream: &mut TcpStream, code: &str, shows: bool) -> Result<[u8; 32]> {
    stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
    stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;
    let password = Password::new(code.as_bytes());
    let (a, b) = (Side::new(b"tolocha-shows"), Side::new(b"tolocha-types"));
    let (state, mine) = if shows {
        Spake2::<Ed25519Group>::start_a(&password, &a, &b)
    } else {
        Spake2::<Ed25519Group>::start_b(&password, &a, &b)
    };
    let theirs = if shows {
        let theirs = read_frame(stream)?;
        write_frame(stream, &mine)?;
        theirs
    } else {
        write_frame(stream, &mine)?;
        read_frame(stream)?
    };
    let shared = state.finish(&theirs).map_err(|_| Error::Handshake)?;
    Ok(*blake3::hash(&shared).as_bytes())
}
