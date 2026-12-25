//! One connection with a member of the group: rounds of changes and their confirmation,
//! the files of lists and the heartbeat.

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tolocha_core::ports::Peer;
use tolocha_core::sync::clock::DeviceId;
use tolocha_core::sync::item::{Item, Kind, ListUid};
use tolocha_core::sync::value::to_hex;

use crate::channel::{Frame, PIECE, Receiver, Sender};
use crate::identity;
use crate::sharing::{Event, Inner, lock, timestamp};
use crate::wire::{self, ByeReason, MAX_FILE, Message};
use crate::{Error, Result};

/// The most items of one round.
pub(crate) const MAX_ROUND: usize = 200_000;
const HEARTBEAT: Duration = Duration::from_secs(15);
const WAIT: Duration = Duration::from_millis(100);
/// Without a kick, how often the database is looked at.
const LOOK: Duration = Duration::from_secs(1);

/// Messages taken in before sending anything.
const TURN: usize = 64;

struct Incoming {
    /// `false` for one no longer asked for: it is let through and dropped.
    wanted: bool,
    hash: String,
    size: u64,
    received: u64,
    content: Vec<u8>,
}

/// What waits its turn to be sent. Sending a little and then reading keeps two devices that
/// send much at once from waiting for each other.
enum Outgoing {
    Message(Message),
    File(String),
}

struct Sending {
    hash: String,
    content: Vec<u8>,
    sent: usize,
}

struct Session<'a> {
    inner: &'a Inner,
    tx: Sender,
    peer: Peer,
    /// A round was sent and not confirmed.
    awaiting: bool,
    /// The member item of the other.
    other: String,
    /// The round sent takes the other out of the group.
    expelling: bool,
    round: Vec<Item>,
    asked: HashSet<(ListUid, String)>,
    incoming: Option<Incoming>,
    /// When the last piece of a file came.
    piece_at: Instant,
    outgoing: VecDeque<Outgoing>,
    sending: Option<Sending>,
    settled: Arc<AtomicBool>,
    /// The other was told that it has everything.
    told: bool,
}

/// What a session is told by whoever keeps it.
pub(crate) struct Link {
    pub device: DeviceId,
    /// The key it connected with.
    pub key: [u8; 32],
    pub address: String,
    /// The start of sharing it belongs to.
    pub generation: u64,
    pub kick: Arc<AtomicBool>,
    pub refresh: Arc<Mutex<Vec<ListUid>>>,
    /// What the other had when the session began has arrived.
    pub settled: Arc<AtomicBool>,
}

pub(crate) fn run(inner: &Inner, tx: Sender, mut rx: Receiver, link: &Link) -> Result<()> {
    let known = inner
        .changes
        .peers()?
        .into_iter()
        .find(|p| p.device == link.device);
    let mut peer = known.unwrap_or(Peer {
        device: link.device,
        sent_seq: 0,
        last_contact: None,
        last_address: None,
    });
    peer.last_contact = Some(timestamp());
    peer.last_address = Some(link.address.clone());
    inner.changes.save_peer(&peer)?;

    // Reading has its own thread, so that two sides sending much never wait for each other.
    let (frames, received) = mpsc::sync_channel(64);
    thread::spawn(move || {
        loop {
            let frame = rx.receive();
            let failed = frame.is_err();
            if frames.send(frame).is_err() || failed {
                break;
            }
        }
    });

    let mut session = Session {
        inner,
        tx,
        peer,
        awaiting: false,
        other: identity::member_key(link.device, &link.key),
        expelling: false,
        round: Vec::new(),
        asked: HashSet::new(),
        incoming: None,
        piece_at: Instant::now(),
        outgoing: VecDeque::new(),
        sending: None,
        settled: Arc::clone(&link.settled),
        told: false,
    };
    let result = session.serve(&received, link);
    session.tx.close();
    result
}

impl Session<'_> {
    fn serve(&mut self, received: &mpsc::Receiver<Result<Frame>>, link: &Link) -> Result<()> {
        let mut looked = Instant::now();
        let mut beat = Instant::now();
        self.ask_for_files()?;
        loop {
            let busy = self.sending.is_some() || !self.outgoing.is_empty();
            let mut wait = if busy { Duration::ZERO } else { WAIT };
            for _ in 0..TURN {
                match received.recv_timeout(wait) {
                    Ok(Ok(Frame::Message(message))) => {
                        if !self.take(*message)? {
                            return Ok(());
                        }
                    }
                    Ok(Ok(Frame::Piece(piece))) => self.piece(&piece)?,
                    Ok(Err(err)) => return Err(err),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return Ok(()),
                }
                wait = Duration::ZERO;
            }
            self.send_some()?;
            if !self.inner.alive(link.generation) {
                // A last change, such as where a video was left, goes before closing. What
                // is not confirmed is sent again next time.
                if !self.awaiting {
                    self.send_changes()?;
                }
                for waiting in std::mem::take(&mut self.outgoing) {
                    if let Outgoing::Message(message) = waiting {
                        self.tx.send(&message)?;
                    }
                }
                self.tx.send(&Message::Bye {
                    reason: ByeReason::Closing,
                })?;
                return Ok(());
            }
            if !self.awaiting
                && (link.kick.swap(false, Ordering::SeqCst) || looked.elapsed() >= LOOK)
            {
                looked = Instant::now();
                self.send_changes()?;
            }
            for list in std::mem::take(&mut *lock(&link.refresh)) {
                self.tx.send(&Message::RefreshFile { list })?;
            }
            if beat.elapsed() >= HEARTBEAT {
                beat = Instant::now();
                self.tx.send(&Message::Ping)?;
                // The other may have now what it did not have; but not while files arrive.
                if self.incoming.is_none() && self.piece_at.elapsed() >= HEARTBEAT {
                    self.asked.clear();
                    self.ask_for_files()?;
                }
            }
        }
    }

    fn send_changes(&mut self) -> Result<()> {
        // All of it at once: lists come before what belongs to them.
        let (items, until) = self
            .inner
            .changes
            .changes_since(self.peer.sent_seq, usize::MAX)?;
        if until <= self.peer.sent_seq {
            if !std::mem::replace(&mut self.told, true) {
                self.outgoing
                    .push_back(Outgoing::Message(Message::UpToDate));
            }
            return Ok(());
        }
        self.expelling = items
            .iter()
            .any(|i| i.kind == Kind::Member && i.deleted && i.key == self.other);
        let round = wire::rounds(items, until);
        self.outgoing
            .extend(round.into_iter().map(Outgoing::Message));
        self.awaiting = true;
        self.told = true;
        Ok(())
    }

    /// `false` ends the session.
    fn take(&mut self, message: Message) -> Result<bool> {
        match message {
            Message::Items { items, until } => {
                if !items.iter().all(wire::valid) || self.round.len() + items.len() > MAX_ROUND {
                    return Err(Error::Protocol);
                }
                self.round.extend(items);
                if let Some(seq) = until {
                    self.apply(seq)?;
                }
            }
            Message::Ack { seq } => {
                self.awaiting = false;
                self.peer.sent_seq = seq;
                self.peer.last_contact = Some(timestamp());
                self.inner.changes.save_peer(&self.peer)?;
                self.inner.emit(Event::State);
                // It has been told that it is no longer in.
                if self.expelling {
                    self.tx.send(&Message::Bye {
                        reason: ByeReason::Removed,
                    })?;
                    return Ok(false);
                }
            }
            Message::GetFile { hash } => {
                let queued = |o: &Outgoing| matches!(o, Outgoing::File(h) if *h == hash);
                if !self.sending.as_ref().is_some_and(|s| s.hash == hash)
                    && !self.outgoing.iter().any(queued)
                {
                    self.outgoing.push_back(Outgoing::File(hash));
                }
            }
            Message::File { hash, size } => {
                if size > MAX_FILE || self.incoming.is_some() {
                    return Err(Error::Protocol);
                }
                self.incoming = Some(Incoming {
                    wanted: self.asked.iter().any(|(_, h)| *h == hash),
                    hash,
                    size,
                    received: 0,
                    content: Vec::new(),
                });
                if size == 0 {
                    self.piece(&[])?;
                }
            }
            Message::RefreshFile { list } => self.inner.emit(Event::RefreshRequested(list)),
            Message::Bye { reason } => {
                self.inner.told_goodbye(reason)?;
                return Ok(false);
            }
            Message::UpToDate => self.settled.store(true, Ordering::SeqCst),
            Message::Ping | Message::Unknown => {}
            Message::Hello { .. } | Message::Confirm { .. } => return Err(Error::Protocol),
        }
        Ok(true)
    }

    fn apply(&mut self, seq: u64) -> Result<()> {
        let items = std::mem::take(&mut self.round);
        let changed = self.inner.changes.apply(items)?;
        // The other may be closing: what was applied is shown either way.
        let confirmed = self.tx.send(&Message::Ack { seq });
        if changed.is_empty() {
            self.settled.store(true, Ordering::SeqCst);
            return confirmed;
        }
        let members = changed.members;
        self.inner.emit(Event::Changed(changed));
        // After telling it: whoever waits for this finds the news already there.
        self.settled.store(true, Ordering::SeqCst);
        if members {
            let own = self.inner.changes.device()?;
            let public = identity::Identity::load(&*self.inner.secrets)?.keys.public;
            if identity::removed(&self.inner.changes.state()?, own, &public) {
                self.inner.told_goodbye(ByeReason::Removed)?;
            }
            self.inner.emit(Event::State);
        }
        confirmed?;
        self.ask_for_files()
    }

    fn ask_for_files(&mut self) -> Result<()> {
        for file in self.inner.changes.missing_files()? {
            if self.asked.insert((file.list, file.hash.clone())) {
                self.tx.send(&Message::GetFile { hash: file.hash })?;
            }
        }
        Ok(())
    }

    /// One message, or one piece of the file being sent. Messages go first: a file may take
    /// minutes.
    fn send_some(&mut self) -> Result<()> {
        let message = self
            .outgoing
            .iter()
            .position(|o| matches!(o, Outgoing::Message(_)));
        if let Some(Outgoing::Message(message)) = message.and_then(|at| self.outgoing.remove(at)) {
            return self.tx.send(&message);
        }
        if let Some(sending) = &mut self.sending {
            let end = (sending.sent + PIECE).min(sending.content.len());
            self.tx.send_piece(&sending.content[sending.sent..end])?;
            sending.sent = end;
            if end == sending.content.len() {
                self.sending = None;
            }
        } else if let Some(Outgoing::File(hash)) = self.outgoing.pop_front() {
            self.start_file(&hash)?;
        }
        Ok(())
    }

    fn start_file(&mut self, hash: &str) -> Result<()> {
        let Some(path) = self.inner.changes.file_path(hash)? else {
            return Ok(());
        };
        let Ok(content) = std::fs::read(path) else {
            return Ok(());
        };
        let size = content.len() as u64;
        if size > MAX_FILE || to_hex(blake3::hash(&content).as_bytes()) != hash {
            return Ok(());
        }
        self.tx.send(&Message::File {
            hash: hash.to_owned(),
            size,
        })?;
        if size > 0 {
            self.sending = Some(Sending {
                hash: hash.to_owned(),
                content,
                sent: 0,
            });
        }
        Ok(())
    }

    fn piece(&mut self, piece: &[u8]) -> Result<()> {
        self.piece_at = Instant::now();
        let Some(incoming) = &mut self.incoming else {
            return Err(Error::Protocol);
        };
        if incoming.wanted {
            incoming.content.extend_from_slice(piece);
        }
        incoming.received += piece.len() as u64;
        let length = incoming.received;
        if length > incoming.size {
            return Err(Error::Protocol);
        }
        if length < incoming.size {
            return Ok(());
        }
        let Some(done) = self.incoming.take() else {
            return Ok(());
        };
        if !done.wanted {
            return Ok(());
        }
        if to_hex(blake3::hash(&done.content).as_bytes()) != done.hash {
            return Err(Error::Protocol);
        }
        // More than one list may have the same content.
        let (lists, asked): (HashSet<_>, HashSet<_>) = std::mem::take(&mut self.asked)
            .into_iter()
            .partition(|(_, hash)| *hash == done.hash);
        self.asked = asked;
        for (list, _) in lists {
            let changed = self.inner.changes.store_file(list, &done.content)?;
            if !changed.is_empty() {
                self.inner.emit(Event::Changed(changed));
            }
        }
        Ok(())
    }
}
