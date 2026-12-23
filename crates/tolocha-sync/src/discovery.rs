//! Finding each other on the local network (research.md R-67): an announcement of our own
//! over UDP multicast. Its name is only there while a code is shown.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::Duration;

use crate::{Result, random};

pub const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 84, 76);
const MARK: &[u8; 4] = b"TLCH";
const VERSION: u8 = 1;
/// Mark, version, kind, number, tag and port.
const HEAD: usize = 4 + 1 + 1 + 16 + 16 + 2;
const MAX_NAME: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Member,
    /// Waiting for a device to join, with the name to pick it by.
    Joining(String),
}

#[derive(Clone, PartialEq, Eq)]
pub struct Announcement {
    pub kind: Kind,
    number: [u8; 16],
    tag: [u8; 16],
    pub port: u16,
}

impl std::fmt::Debug for Announcement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Announcement").finish_non_exhaustive()
    }
}

fn tag_of(key: &[u8; 32], number: &[u8; 16]) -> [u8; 16] {
    let mut tag = [0; 16];
    tag.copy_from_slice(&blake3::keyed_hash(key, number).as_bytes()[..16]);
    tag
}

impl Announcement {
    pub fn member(key: &[u8; 32], port: u16) -> Result<Self> {
        let number = random()?;
        Ok(Self {
            kind: Kind::Member,
            number,
            tag: tag_of(key, &number),
            port,
        })
    }

    pub fn joining(name: &str, port: u16) -> Result<Self> {
        let mut end = name.len().min(MAX_NAME);
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        Ok(Self {
            kind: Kind::Joining(name[..end].to_owned()),
            number: random()?,
            tag: [0; 16],
            port,
        })
    }

    /// A member of the group that has this key.
    pub fn from_group(&self, key: &[u8; 32]) -> bool {
        self.kind == Kind::Member && tag_of(key, &self.number) == self.tag
    }

    /// What tells one announcement from another.
    pub fn number(&self) -> [u8; 16] {
        self.number
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEAD + MAX_NAME);
        out.extend_from_slice(MARK);
        out.push(VERSION);
        out.push(u8::from(self.kind != Kind::Member));
        out.extend_from_slice(&self.number);
        out.extend_from_slice(&self.tag);
        out.extend_from_slice(&self.port.to_be_bytes());
        if let Kind::Joining(name) = &self.kind {
            out.extend_from_slice(name.as_bytes());
        }
        out
    }

    /// `None` for anything that is not an announcement: it is ignored without answer.
    pub fn decode(packet: &[u8]) -> Option<Self> {
        let (head, name) = packet.split_at_checked(HEAD)?;
        if &head[..4] != MARK || head[4] != VERSION || name.len() > MAX_NAME {
            return None;
        }
        let kind = match head[5] {
            0 if name.is_empty() => Kind::Member,
            1 => Kind::Joining(std::str::from_utf8(name).ok()?.to_owned()),
            _ => return None,
        };
        Some(Self {
            kind,
            number: head[6..22].try_into().ok()?,
            tag: head[22..38].try_into().ok()?,
            port: u16::from_be_bytes(head[38..40].try_into().ok()?),
        })
    }
}

/// The multicast socket.
#[derive(Debug)]
pub struct Radio {
    socket: UdpSocket,
    port: u16,
}

impl Radio {
    pub fn open(port: u16, wait: Duration) -> Result<Self> {
        let socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port))?;
        socket.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED)?;
        socket.set_multicast_ttl_v4(1)?;
        socket.set_read_timeout(Some(wait))?;
        Ok(Self { socket, port })
    }

    pub fn announce(&self, announcement: &Announcement) -> Result<()> {
        self.socket
            .send_to(&announcement.encode(), SocketAddrV4::new(GROUP, self.port))?;
        Ok(())
    }

    /// An announcement and where its device accepts connections; `None` after the wait.
    pub fn hear(&self) -> Option<(Announcement, SocketAddr)> {
        let mut packet = [0; HEAD + MAX_NAME + 1];
        let (n, mut from) = self.socket.recv_from(&mut packet).ok()?;
        let announcement = Announcement::decode(&packet[..n])?;
        from.set_port(announcement.port);
        Some((announcement, from))
    }
}
