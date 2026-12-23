//! The encrypted connection (research.md R-66): Noise over TCP, `XXpsk3` to join a group and
//! `XX` afterwards.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use snow::{Builder, TransportState};

use crate::wire::{MAX_MESSAGE, Message};
use crate::{Error, Result};

const SESSION: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const JOIN: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";

const MAX_FRAME: usize = 65_535;
const TAG: usize = 16;
/// Room for content in a frame, after the byte that says what it is.
pub const PIECE: usize = MAX_FRAME - TAG - 1;

const PART: u8 = 0;
const LAST: u8 = 1;
const BINARY: u8 = 2;

/// The time to agree on a connection.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Silence after which the other side is gone.
pub const SILENCE: Duration = Duration::from_secs(45);

/// The keys of a device.
#[derive(Clone)]
pub struct Keys {
    pub private: [u8; 32],
    pub public: [u8; 32],
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Keys")
    }
}

impl Keys {
    pub fn generate() -> Result<Self> {
        let pair = Builder::new(SESSION.parse().map_err(|_| Error::Handshake)?)
            .generate_keypair()
            .map_err(|_| Error::Handshake)?;
        Ok(Self {
            private: pair.private.try_into().map_err(|_| Error::Handshake)?,
            public: pair.public.try_into().map_err(|_| Error::Handshake)?,
        })
    }
}

pub(crate) fn write_frame(stream: &mut TcpStream, frame: &[u8]) -> Result<()> {
    let length = u16::try_from(frame.len()).map_err(|_| Error::Protocol)?;
    let mut out = Vec::with_capacity(frame.len() + 2);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(frame);
    stream.write_all(&out)?;
    Ok(())
}

pub(crate) fn read_frame(stream: &mut TcpStream) -> Result<Vec<u8>> {
    let mut length = [0; 2];
    stream.read_exact(&mut length)?;
    let mut frame = vec![0; usize::from(u16::from_be_bytes(length))];
    stream.read_exact(&mut frame)?;
    Ok(frame)
}

pub struct Sender {
    stream: TcpStream,
    noise: Arc<Mutex<TransportState>>,
}

pub struct Receiver {
    stream: TcpStream,
    noise: Arc<Mutex<TransportState>>,
}

impl std::fmt::Debug for Sender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sender")
    }
}

impl std::fmt::Debug for Receiver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Receiver")
    }
}

#[derive(Debug)]
pub enum Frame {
    Message(Box<Message>),
    /// A piece of the file being sent.
    Piece(Vec<u8>),
}

/// Agrees on an encrypted connection; `psk` while joining. Returns the public key of the other.
pub fn open(
    mut stream: TcpStream,
    initiator: bool,
    keys: &Keys,
    psk: Option<&[u8; 32]>,
) -> Result<(Sender, Receiver, [u8; 32])> {
    stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
    stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;
    let pattern = if psk.is_some() { JOIN } else { SESSION };
    let mut builder = Builder::new(pattern.parse().map_err(|_| Error::Handshake)?)
        .local_private_key(&keys.private)
        .map_err(|_| Error::Handshake)?;
    if let Some(psk) = psk {
        builder = builder.psk(3, psk).map_err(|_| Error::Handshake)?;
    }
    let mut noise = if initiator {
        builder.build_initiator()
    } else {
        builder.build_responder()
    }
    .map_err(|_| Error::Handshake)?;
    let mut buffer = vec![0; MAX_FRAME];
    let mut writing = initiator;
    while !noise.is_handshake_finished() {
        if writing {
            let n = noise
                .write_message(&[], &mut buffer)
                .map_err(|_| Error::Handshake)?;
            write_frame(&mut stream, &buffer[..n])?;
        } else {
            let frame = read_frame(&mut stream)?;
            noise
                .read_message(&frame, &mut buffer)
                .map_err(|_| Error::Handshake)?;
        }
        writing = !writing;
    }
    let remote = noise
        .get_remote_static()
        .and_then(|key| <[u8; 32]>::try_from(key).ok())
        .ok_or(Error::Handshake)?;
    let noise = Arc::new(Mutex::new(
        noise.into_transport_mode().map_err(|_| Error::Handshake)?,
    ));
    stream.set_read_timeout(Some(SILENCE))?;
    stream.set_write_timeout(Some(SILENCE))?;
    let reader = stream.try_clone()?;
    Ok((
        Sender {
            stream,
            noise: Arc::clone(&noise),
        },
        Receiver {
            stream: reader,
            noise,
        },
        remote,
    ))
}

impl Sender {
    fn frame(&mut self, kind: u8, content: &[u8]) -> Result<()> {
        let mut plain = Vec::with_capacity(content.len() + 1);
        plain.push(kind);
        plain.extend_from_slice(content);
        let mut sealed = vec![0; plain.len() + TAG];
        let n = self
            .noise
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write_message(&plain, &mut sealed)
            .map_err(|_| Error::Protocol)?;
        write_frame(&mut self.stream, &sealed[..n])
    }

    pub fn send(&mut self, message: &Message) -> Result<()> {
        let text = serde_json::to_vec(message).map_err(|_| Error::Protocol)?;
        if text.len() > MAX_MESSAGE {
            return Err(Error::Protocol);
        }
        let mut pieces = text.chunks(PIECE).peekable();
        while let Some(piece) = pieces.next() {
            let kind = if pieces.peek().is_some() { PART } else { LAST };
            self.frame(kind, piece)?;
        }
        Ok(())
    }

    /// Part of a file, at most [`PIECE`] bytes.
    pub fn send_piece(&mut self, piece: &[u8]) -> Result<()> {
        if piece.len() > PIECE {
            return Err(Error::Protocol);
        }
        self.frame(BINARY, piece)
    }

    pub fn close(&self) {
        // Already gone is as good.
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }

    pub(crate) fn socket(&self) -> Result<TcpStream> {
        Ok(self.stream.try_clone()?)
    }
}

impl Receiver {
    /// The next message or piece. Fails after [`SILENCE`].
    pub fn receive(&mut self) -> Result<Frame> {
        let mut text = Vec::new();
        loop {
            let sealed = read_frame(&mut self.stream)?;
            let mut plain = vec![0; sealed.len()];
            let n = self
                .noise
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .read_message(&sealed, &mut plain)
                .map_err(|_| Error::Protocol)?;
            plain.truncate(n);
            let Some(&kind) = plain.first() else {
                return Err(Error::Protocol);
            };
            match kind {
                BINARY if text.is_empty() => return Ok(Frame::Piece(plain.split_off(1))),
                PART | LAST => {
                    text.extend_from_slice(&plain[1..]);
                    if text.len() > MAX_MESSAGE {
                        return Err(Error::Protocol);
                    }
                    if kind == LAST {
                        return serde_json::from_slice(&text)
                            .map(|m| Frame::Message(Box::new(m)))
                            .map_err(|_| Error::Protocol);
                    }
                }
                _ => return Err(Error::Protocol),
            }
        }
    }

    /// The next message; a piece of a file is not expected.
    pub fn message(&mut self) -> Result<Message> {
        match self.receive()? {
            Frame::Message(message) => Ok(*message),
            Frame::Piece(_) => Err(Error::Protocol),
        }
    }
}
