//! The facade the application uses: it owns the threads that listen, announce, connect and
//! join. Only the methods that say so wait for the network.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tolocha_core::model::Timestamp;
use tolocha_core::ports::{ChangeLog, Changed, Peer, SecretStore};
use tolocha_core::sync::clock::{DeviceId, HybridClock};
use tolocha_core::sync::item::{Item, ListUid};
use tolocha_core::sync::merge::{Horizons, State, join_merge, merge};
use tolocha_core::sync::value::{MemberValue, from_hex, to_hex};

use crate::channel::{self, Receiver, Sender};
use crate::discovery::{Announcement, Kind as Heard, Radio};
use crate::identity::{self, Group, Identity};
use crate::pairing::{self, Code};
use crate::session;
use crate::wire::{self, Message, PROTOCOL};
use crate::{Error, PORT, Result, now_ms, random};

/// The first byte of a connection says what it is for.
const FOR_SESSION: u8 = b'S';
const FOR_JOINING: u8 = b'J';
/// Connections still agreeing at once; more are dropped.
const MAX_PENDING: usize = 8;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(100);
const POLL: Duration = Duration::from_millis(20);
/// A session that has brought nothing after this long has nothing to bring.
const SILENCE: Duration = Duration::from_secs(1);
/// For the sessions to end once told to.
const GOODBYE: Duration = Duration::from_millis(400);

#[derive(Debug, Clone)]
pub struct Config {
    /// TCP and UDP; 0 takes any free port, without announcements.
    pub port: u16,
    pub multicast: bool,
    pub name: String,
    pub platform: String,
    pub version: String,
    /// Waits between tries to reach a device before waiting to hear it.
    pub retries: Vec<Duration>,
    /// Between announcements while someone is missing.
    pub announce_every: Duration,
}

impl Config {
    pub fn new(name: &str, platform: &str, version: &str) -> Self {
        Self {
            port: PORT,
            multicast: true,
            name: name.to_owned(),
            platform: platform.to_owned(),
            version: version.to_owned(),
            retries: [1, 2, 4].map(Duration::from_secs).to_vec(),
            announce_every: Duration::from_secs(10),
        }
    }
}

/// Another device of the group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub device: DeviceId,
    pub name: String,
    pub platform: String,
    pub connected: bool,
    pub last_contact: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// A device has another protocol version.
    Incompatible,
    /// This device was taken out of the group.
    Removed,
    /// The port could not be opened.
    Network,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    pub in_group: bool,
    pub devices: Vec<Device>,
    /// Some device has not confirmed every change.
    pub pending: bool,
    pub problem: Option<Problem>,
}

/// A device showing a code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub address: SocketAddr,
}

#[derive(Debug)]
pub enum Event {
    /// Something of [`Status`] changed.
    State,
    /// Data arrived.
    Changed(Changed),
    /// The code shown was used, or is no longer good.
    CodeUsed,
    CodeExpired,
    /// The devices showing a code, while searching.
    Waiting(Vec<Found>),
    Joined,
    JoinFailed(Error),
    /// Another device asks this one to read again the file of a list it owns.
    RefreshRequested(ListUid),
}

type Events = Arc<dyn Fn(Event) + Send + Sync>;

pub(crate) struct Handle {
    pub id: u64,
    /// The device that opened the connection.
    initiator: DeviceId,
    socket: TcpStream,
    /// Where the other device accepts connections.
    address: SocketAddr,
    pub kick: Arc<AtomicBool>,
    /// Lists whose file the user wants read again by this device.
    pub refresh: Arc<Mutex<Vec<ListUid>>>,
    settled: Arc<AtomicBool>,
    since: Instant,
}

#[derive(Default)]
struct Retry {
    tried: usize,
    at: Option<Instant>,
}

#[derive(Default)]
pub(crate) struct Shared {
    pub sessions: HashMap<DeviceId, Handle>,
    retries: HashMap<DeviceId, Retry>,
    /// Devices that did not answer since sharing started: nobody waits for them.
    missed: HashSet<DeviceId>,
    code: Option<Code>,
    /// Devices showing a code, with when they were last heard.
    waiting: BTreeMap<SocketAddr, (String, Instant)>,
    pub problem: Option<Problem>,
    /// Where the listener is, while there is one.
    address: Option<SocketAddr>,
}

pub(crate) struct Inner {
    pub changes: Arc<dyn ChangeLog>,
    pub secrets: Arc<dyn SecretStore>,
    pub config: Mutex<Config>,
    events: Events,
    pub state: Mutex<Shared>,
    /// Sharing with the group.
    pub running: AtomicBool,
    searching: AtomicBool,
    /// Each start or stop of the threads ends the previous ones.
    generation: AtomicU64,
    pending: AtomicUsize,
    port: AtomicU16,
    session_ids: AtomicU64,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone)]
pub struct Sharing {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Sharing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sharing").finish_non_exhaustive()
    }
}

impl Sharing {
    pub fn new(
        changes: Arc<dyn ChangeLog>,
        secrets: Arc<dyn SecretStore>,
        config: Config,
        events: Events,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                changes,
                secrets,
                config: Mutex::new(config),
                events,
                state: Mutex::default(),
                running: AtomicBool::new(false),
                searching: AtomicBool::new(false),
                generation: AtomicU64::new(0),
                pending: AtomicUsize::new(0),
                port: AtomicU16::new(0),
                session_ids: AtomicU64::new(0),
            }),
        }
    }

    /// Where connections are accepted, while they are.
    pub fn address(&self) -> Option<SocketAddr> {
        lock(&self.inner.state).address
    }

    pub fn in_group(&self) -> bool {
        Identity::load(&*self.inner.secrets).is_ok_and(|i| i.group.is_some())
    }

    /// Shares with the group, if this device is in one.
    pub fn start(&self) {
        if !self.in_group() || self.inner.running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.inner.listen();
        self.inner.spawn(Inner::connector);
        if lock(&self.inner.config).multicast {
            self.inner.spawn(Inner::radio);
        }
    }

    /// Closes everything: nothing stays listening.
    pub fn stop(&self) {
        let showing = lock(&self.inner.state).code.is_some();
        self.inner.stop();
        if showing {
            self.inner.emit(Event::CodeExpired);
        }
    }

    /// A new code for a device to join with. Creates the group if there is none.
    pub fn show_code(&self) -> Result<String> {
        let inner = &self.inner;
        let mut identity = Identity::load(&*inner.secrets)?;
        if identity.group.is_none() {
            identity.group = Some(Group {
                group_id: to_hex(&random::<16>()?),
                announce_key: to_hex(&random::<32>()?),
            });
            identity.save(&*inner.secrets)?;
            inner
                .changes
                .replace(identity::without_members(inner.changes.state()?))?;
            identity::set_member(
                &*inner.changes,
                inner.changes.device()?,
                Some(&inner.own_member(&identity)),
            )?;
        }
        let code = Code::new(Instant::now())?;
        let digits = code.digits().to_owned();
        lock(&inner.state).code = Some(code);
        self.start();
        Ok(digits)
    }

    pub fn cancel_code(&self) {
        lock(&self.inner.state).code = None;
    }

    /// Listens for devices showing a code, until [`Sharing::stop_search`].
    pub fn search(&self) {
        if self.inner.searching.swap(true, Ordering::SeqCst) {
            return;
        }
        lock(&self.inner.state).waiting.clear();
        if lock(&self.inner.config).multicast {
            self.inner.spawn(Inner::radio);
        }
    }

    pub fn stop_search(&self) {
        self.inner.searching.store(false, Ordering::SeqCst);
    }

    /// Joins the group of the device at `address` with the code it shows. The answer is an
    /// event.
    pub fn join(&self, address: SocketAddr, code: &str) {
        let inner = Arc::clone(&self.inner);
        let code = code.to_owned();
        thread::spawn(move || match inner.join(address, &code) {
            Ok(changed) => {
                inner.searching.store(false, Ordering::SeqCst);
                let sharing = Sharing {
                    inner: Arc::clone(&inner),
                };
                sharing.start();
                inner.emit(Event::Changed(changed));
                inner.emit(Event::Joined);
            }
            Err(err) => inner.emit(Event::JoinFailed(err)),
        });
    }

    /// Takes a device out of the group.
    pub fn remove(&self, device: DeviceId) -> Result<()> {
        identity::set_member(&*self.inner.changes, device, None)?;
        self.sync_now();
        self.inner.emit(Event::State);
        Ok(())
    }

    /// Stops sharing: the others are told if they are there, and the data stays.
    pub fn leave(&self) -> Result<()> {
        let inner = &self.inner;
        if self.in_group() {
            identity::set_member(&*inner.changes, inner.changes.device()?, None)?;
            self.sync_now();
            // A moment for the sessions to say it.
            let until = Instant::now() + Duration::from_secs(2);
            while !lock(&inner.state).sessions.is_empty() && Instant::now() < until {
                thread::sleep(TICK);
            }
        }
        inner.forget_group()?;
        lock(&inner.state).problem = None;
        Ok(())
    }

    /// Sends what is pending to the devices in contact, now.
    pub fn push(&self) {
        for handle in lock(&self.inner.state).sessions.values() {
            handle.kick.store(true, Ordering::SeqCst);
        }
    }

    /// Sends what is pending and tries again to reach whoever is missing.
    pub fn sync_now(&self) {
        self.push();
        lock(&self.inner.state).retries.clear();
    }

    /// Sends what is pending and waits until the devices in contact confirm it, at most `limit`.
    /// `true` if they all did, or there is none. It blocks: not for the interface thread.
    pub fn flush(&self, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        self.push();
        while !self.confirmed() {
            if Instant::now() >= until {
                return false;
            }
            thread::sleep(POLL);
        }
        true
    }

    fn confirmed(&self) -> bool {
        let connected: Vec<DeviceId> = lock(&self.inner.state).sessions.keys().copied().collect();
        if connected.is_empty() {
            return true;
        }
        let changes = &self.inner.changes;
        let (Ok(last), Ok(peers)) = (changes.last_seq(), changes.peers()) else {
            return false;
        };
        connected.iter().all(|device| {
            peers
                .iter()
                .any(|p| p.device == *device && p.sent_seq >= last)
        })
    }

    /// Waits until what the other devices had has arrived, at most `limit`, without waiting for
    /// those that do not answer. It blocks: not for the interface thread.
    pub fn catch_up(&self, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        while !self.caught_up() {
            if Instant::now() >= until {
                return false;
            }
            thread::sleep(POLL);
        }
        true
    }

    fn caught_up(&self) -> bool {
        let Ok(peers) = self.inner.changes.peers() else {
            return true;
        };
        let state = lock(&self.inner.state);
        peers.iter().filter(|p| p.last_address.is_some()).all(|p| {
            match state.sessions.get(&p.device) {
                // One of an earlier version never says that it has nothing to send.
                Some(session) => {
                    session.settled.load(Ordering::SeqCst) || session.since.elapsed() >= SILENCE
                }
                None => state.missed.contains(&p.device),
            }
        })
    }

    /// Closes everything, after sending what is pending and waiting for its confirmation at most
    /// `limit`. It blocks.
    pub fn close(&self, limit: Duration) {
        if !self.flush(limit) {
            log::info!("sharing: closing with changes not confirmed yet");
        }
        self.stop();
        // A moment for the sessions to say goodbye.
        let until = Instant::now() + GOODBYE;
        while !lock(&self.inner.state).sessions.is_empty() && Instant::now() < until {
            thread::sleep(POLL);
        }
    }

    /// Asks the device that has the file of a list to read it again.
    pub fn refresh_file(&self, list: ListUid) {
        let state = lock(&self.inner.state);
        for handle in state.sessions.values() {
            lock(&handle.refresh).push(list);
        }
    }

    /// The name the others see.
    pub fn set_name(&self, name: &str) -> Result<()> {
        let inner = &self.inner;
        lock(&inner.config).name = name.to_owned();
        let identity = Identity::load(&*inner.secrets)?;
        if identity.group.is_some() {
            identity::set_member(
                &*inner.changes,
                inner.changes.device()?,
                Some(&inner.own_member(&identity)),
            )?;
            self.sync_now();
        }
        Ok(())
    }

    /// Reads the database: not for the interface thread.
    pub fn status(&self) -> Result<Status> {
        let inner = &self.inner;
        let in_group = self.in_group();
        let own = inner.changes.device()?;
        let members = identity::members(&inner.changes.state()?);
        let peers = inner.changes.peers()?;
        let last = inner.changes.last_seq()?;
        let state = lock(&inner.state);
        let mut pending = false;
        let devices = members
            .into_iter()
            .filter(|(device, _)| in_group && *device != own)
            .map(|(device, member)| {
                let peer = peers.iter().find(|p| p.device == device);
                pending |= peer.is_none_or(|p| p.sent_seq < last);
                Device {
                    device,
                    name: member.name,
                    platform: member.platform,
                    connected: state.sessions.contains_key(&device),
                    last_contact: peer.and_then(|p| p.last_contact),
                }
            })
            .collect();
        Ok(Status {
            in_group,
            devices,
            pending,
            problem: state.problem,
        })
    }
}

impl Inner {
    pub fn emit(&self, event: Event) {
        (self.events)(event);
    }

    pub fn alive(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }

    fn spawn(self: &Arc<Self>, run: fn(&Arc<Self>, u64)) {
        let inner = Arc::clone(self);
        let generation = self.generation.load(Ordering::SeqCst);
        thread::spawn(move || run(&inner, generation));
    }

    fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        self.searching.store(false, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
        let mut state = lock(&self.state);
        for handle in state.sessions.values() {
            handle.kick.store(true, Ordering::SeqCst);
        }
        state.code = None;
        state.retries.clear();
        state.missed.clear();
        state.address = None;
    }

    pub fn forget_group(&self) -> Result<()> {
        self.stop();
        let mut identity = Identity::load(&*self.secrets)?;
        identity.group = None;
        identity.keys = channel::Keys::generate()?;
        identity.save(&*self.secrets)?;
        for peer in self.changes.peers()? {
            self.changes.remove_peer(peer.device)?;
        }
        self.emit(Event::State);
        Ok(())
    }

    pub fn own_member(&self, identity: &Identity) -> MemberValue {
        let config = lock(&self.config);
        MemberValue {
            public_key: to_hex(&identity.keys.public),
            name: config.name.clone(),
            platform: config.platform.clone(),
            version: config.version.clone(),
        }
    }

    pub fn hello(&self) -> Result<Message> {
        let device = to_hex(&self.changes.device()?.0);
        let config = lock(&self.config);
        Ok(Message::Hello {
            protocol: PROTOCOL,
            version: config.version.clone(),
            name: config.name.clone(),
            platform: config.platform.clone(),
            device,
            port: self.port.load(Ordering::SeqCst),
        })
    }

    fn listen(self: &Arc<Self>) {
        let port = lock(&self.config).port;
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port))
            .and_then(|l| l.set_nonblocking(true).map(|()| l));
        let listener = match listener {
            Ok(listener) => listener,
            Err(err) => {
                log::warn!("sharing: cannot listen: {:?}", err.kind());
                lock(&self.state).problem = Some(Problem::Network);
                self.emit(Event::State);
                return;
            }
        };
        if let Ok(address) = listener.local_addr() {
            self.port.store(address.port(), Ordering::SeqCst);
            lock(&self.state).address = Some(address);
        }
        let inner = Arc::clone(self);
        let generation = self.generation.load(Ordering::SeqCst);
        thread::spawn(move || {
            while inner.alive(generation) {
                match listener.accept() {
                    Ok((stream, from)) => inner.accept(stream, from),
                    Err(_) => thread::sleep(TICK),
                }
                inner.expire_code();
            }
        });
    }

    fn expire_code(&self) {
        let expired = {
            let mut state = lock(&self.state);
            let expired = state
                .code
                .as_ref()
                .is_some_and(|c| !c.alive(Instant::now()));
            if expired {
                state.code = None;
            }
            expired
        };
        if expired {
            self.emit(Event::CodeExpired);
        }
    }

    fn accept(self: &Arc<Self>, mut stream: TcpStream, from: SocketAddr) {
        if self.pending.fetch_add(1, Ordering::SeqCst) >= MAX_PENDING {
            self.pending.fetch_sub(1, Ordering::SeqCst);
            return;
        }
        let inner = Arc::clone(self);
        thread::spawn(move || {
            use std::io::Read;
            let mut purpose = [0];
            let ready = stream
                .set_nonblocking(false)
                .and_then(|()| stream.set_read_timeout(Some(channel::HANDSHAKE_TIMEOUT)))
                .and_then(|()| stream.read_exact(&mut purpose));
            let result = match ready {
                Ok(()) if purpose[0] == FOR_SESSION => inner.answer(stream, from),
                Ok(()) if purpose[0] == FOR_JOINING => inner.admit(stream, from),
                _ => Ok(()),
            };
            inner.pending.fetch_sub(1, Ordering::SeqCst);
            if let Err(err) = result {
                log::info!("sharing: a connection ended: {err}");
            }
        });
    }

    /// The device that shows the code admits another (steps 2 to 5 of "Unión").
    fn admit(&self, mut stream: TcpStream, from: SocketAddr) -> Result<()> {
        // Every connection that starts counts, however it ends.
        let code = lock(&self.state)
            .code
            .as_mut()
            .and_then(|c| c.attempt(Instant::now()));
        let Some(code) = code else { return Ok(()) };
        let identity = Identity::load(&*self.secrets)?;
        let group = identity.group.clone().ok_or(Error::Handshake)?;
        let psk = pairing::exchange(&mut stream, &code, true)?;
        let (mut tx, mut rx, key) = channel::open(stream, false, &identity.keys, Some(&psk))?;
        // Used: no other connection may have it, even while this one goes on.
        lock(&self.state).code = None;
        tx.send(&self.hello()?)?;
        tx.send(&Message::Confirm {
            group_id: group.group_id,
            announce_key: group.announce_key,
        })?;
        let Message::Hello {
            protocol,
            version,
            name,
            platform,
            device,
            port,
        } = rx.message()?
        else {
            return Err(Error::Protocol);
        };
        if protocol != PROTOCOL {
            return Err(Error::Incompatible);
        }
        let device = DeviceId(from_hex(&device).ok_or(Error::Protocol)?);
        identity::set_member(
            &*self.changes,
            device,
            Some(&MemberValue {
                public_key: to_hex(&key),
                name,
                platform,
                version,
            }),
        )?;
        self.changes.save_peer(&Peer {
            device,
            sent_seq: 0,
            last_contact: Some(timestamp()),
            last_address: Some(SocketAddr::new(from.ip(), port).to_string()),
        })?;
        let state = self.changes.state()?;
        for message in wire::rounds(state.into_items(), 0) {
            tx.send(&message)?;
        }
        let Message::Ack { .. } = rx.message()? else {
            return Err(Error::Protocol);
        };
        self.emit(Event::CodeUsed);
        self.emit(Event::State);
        Ok(())
    }

    /// The other side of joining, on the new device.
    fn join(&self, address: SocketAddr, code: &str) -> Result<Changed> {
        use std::io::Write;
        let mut identity = Identity::load(&*self.secrets)?;
        if identity.group.is_some() {
            return Err(Error::AlreadyInGroup);
        }
        let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
        stream.write_all(&[FOR_JOINING])?;
        // Whatever fails up to the confirmation is, to the user, the code.
        let psk = pairing::exchange(&mut stream, code, false).map_err(|_| Error::WrongCode)?;
        let (mut tx, mut rx, key) = channel::open(stream, true, &identity.keys, Some(&psk))
            .map_err(|_| Error::WrongCode)?;
        let Message::Hello {
            protocol,
            version: _,
            name: _,
            platform: _,
            device,
            port,
        } = rx.message().map_err(|_| Error::WrongCode)?
        else {
            return Err(Error::Protocol);
        };
        if protocol != PROTOCOL {
            return Err(Error::Incompatible);
        }
        let Message::Confirm {
            group_id,
            announce_key,
        } = rx.message()?
        else {
            return Err(Error::Protocol);
        };
        let device = DeviceId(from_hex(&device).ok_or(Error::Protocol)?);
        tx.send(&self.hello()?)?;
        let theirs = read_state(&mut rx)?;
        // The member the other says it is must have the key it connected with.
        if !identity::members(&theirs)
            .iter()
            .any(|(d, m)| *d == device && m.public_key == to_hex(&key))
        {
            return Err(Error::Protocol);
        }
        let mine = identity::without_members(self.changes.state()?);
        let mut clock = HybridClock::new(self.changes.device()?);
        for item in mine.items().chain(theirs.items()) {
            clock.observe(item.stamp);
        }
        let joined = join_merge(mine, theirs, &mut clock, now_ms());
        let changed = self.changes.replace(joined)?;
        identity.group = Some(Group {
            group_id,
            announce_key,
        });
        identity.save(&*self.secrets)?;
        self.changes.save_peer(&Peer {
            device,
            sent_seq: 0,
            last_contact: Some(timestamp()),
            last_address: Some(SocketAddr::new(address.ip(), port).to_string()),
        })?;
        tx.send(&Message::Ack { seq: 0 })?;
        lock(&self.state).problem = None;
        Ok(changed)
    }

    /// An ordinary session opened by another device.
    fn answer(self: &Arc<Self>, stream: TcpStream, from: SocketAddr) -> Result<()> {
        let identity = Identity::load(&*self.secrets)?;
        if identity.group.is_none() || !self.running.load(Ordering::SeqCst) {
            return Ok(());
        }
        let (tx, rx, key) = channel::open(stream, false, &identity.keys, None)?;
        self.begin(tx, rx, key, from, false)
    }

    fn connect(self: &Arc<Self>, address: SocketAddr) -> Result<()> {
        use std::io::Write;
        let identity = Identity::load(&*self.secrets)?;
        let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
        stream.write_all(&[FOR_SESSION])?;
        let (tx, rx, key) = channel::open(stream, true, &identity.keys, None)?;
        self.begin(tx, rx, key, address, true)
    }

    /// Greets, checks that the other is a member and keeps the session until it ends.
    fn begin(
        self: &Arc<Self>,
        mut tx: Sender,
        mut rx: Receiver,
        key: [u8; 32],
        from: SocketAddr,
        ours: bool,
    ) -> Result<()> {
        tx.send(&self.hello()?)?;
        let (protocol, device, port) = match rx.message()? {
            Message::Hello {
                protocol,
                device,
                port,
                ..
            } => (
                protocol,
                DeviceId(from_hex(&device).ok_or(Error::Protocol)?),
                port,
            ),
            // Whoever it is has not said so yet: only a member may say that we are out.
            Message::Bye { .. } => return Ok(()),
            _ => return Err(Error::Protocol),
        };
        let bye = |tx: &mut Sender, reason| tx.send(&Message::Bye { reason });
        if protocol != PROTOCOL {
            bye(&mut tx, wire::ByeReason::Incompatible)?;
            self.problem(Problem::Incompatible);
            return Err(Error::Incompatible);
        }
        let state = self.changes.state()?;
        let public = to_hex(&key);
        let member = identity::members(&state)
            .into_iter()
            .any(|(d, m)| d == device && m.public_key == public);
        if !member {
            let reason = if identity::removed(&state, device, &key) {
                wire::ByeReason::Removed
            } else {
                wire::ByeReason::NotAMember
            };
            bye(&mut tx, reason)?;
            return Ok(());
        }
        let own = self.changes.device()?;
        if device == own {
            return Ok(());
        }
        let generation = self.generation.load(Ordering::SeqCst);
        let address = SocketAddr::new(from.ip(), port);
        let id = self.session_ids.fetch_add(1, Ordering::SeqCst);
        let kick = Arc::new(AtomicBool::new(true));
        let refresh = Arc::new(Mutex::new(Vec::new()));
        let settled = Arc::new(AtomicBool::new(false));
        {
            let mut shared = lock(&self.state);
            let initiator = if ours { own } else { device };
            if let Some(old) = shared.sessions.get(&device) {
                // Crossed connections: the one the lower identifier opened stays.
                if old.initiator != initiator && old.initiator == own.min(device) {
                    return Ok(());
                }
                let _ = old.socket.shutdown(std::net::Shutdown::Both);
            }
            shared.sessions.insert(
                device,
                Handle {
                    id,
                    initiator,
                    socket: tx.socket()?,
                    address,
                    kick: Arc::clone(&kick),
                    refresh: Arc::clone(&refresh),
                    settled: Arc::clone(&settled),
                    since: Instant::now(),
                },
            );
            shared.retries.remove(&device);
        }
        self.emit(Event::State);
        let link = session::Link {
            device,
            key,
            address: address.to_string(),
            generation,
            kick,
            refresh,
            settled,
        };
        let result = session::run(self, tx, rx, &link);
        {
            let mut shared = lock(&self.state);
            if shared.sessions.get(&device).is_some_and(|h| h.id == id) {
                shared.sessions.remove(&device);
            }
        }
        // One that left, or was taken out and told, is not looked for again.
        if !self.is_member(device) {
            self.changes.remove_peer(device)?;
        }
        self.emit(Event::State);
        result
    }

    fn is_member(&self, device: DeviceId) -> bool {
        self.member_devices().is_none_or(|m| m.contains(&device))
    }

    /// `None` if it cannot be known now.
    fn member_devices(&self) -> Option<Vec<DeviceId>> {
        let mut state = State::default();
        merge(&mut state, self.changes.members().ok()?, &Horizons::new());
        Some(
            identity::members(&state)
                .into_iter()
                .map(|(device, _)| device)
                .collect(),
        )
    }

    pub fn problem(&self, problem: Problem) {
        lock(&self.state).problem = Some(problem);
        self.emit(Event::State);
    }

    pub fn told_goodbye(&self, reason: wire::ByeReason) -> Result<()> {
        match reason {
            wire::ByeReason::Removed => {
                self.forget_group()?;
                self.problem(Problem::Removed);
            }
            wire::ByeReason::Incompatible => self.problem(Problem::Incompatible),
            wire::ByeReason::NotAMember | wire::ByeReason::Closing => {}
        }
        Ok(())
    }

    /// Tries the last known address of each device that is missing.
    fn connector(self: &Arc<Self>, generation: u64) {
        while self.alive(generation) {
            for (device, address) in self.due() {
                let inner = Arc::clone(self);
                thread::spawn(move || {
                    if let Err(err) = inner.connect(address) {
                        log::debug!("sharing: {} not reached: {err}", short(device));
                        lock(&inner.state).missed.insert(device);
                    }
                });
            }
            thread::sleep(TICK);
        }
    }

    fn due(&self) -> Vec<(DeviceId, SocketAddr)> {
        let Ok(peers) = self.changes.peers() else {
            return Vec::new();
        };
        let retries = lock(&self.config).retries.clone();
        let now = Instant::now();
        let mut state = lock(&self.state);
        let mut due = Vec::new();
        for peer in peers {
            if state.sessions.contains_key(&peer.device) {
                continue;
            }
            let Some(address) = peer.last_address.and_then(|a| a.parse().ok()) else {
                continue;
            };
            let retry = state.retries.entry(peer.device).or_default();
            // The first try and three more (principle IX); after that, only when heard.
            if retry.tried > retries.len() || retry.at.is_some_and(|at| now < at) {
                continue;
            }
            retry.at = retries.get(retry.tried).map(|wait| now + *wait);
            retry.tried += 1;
            due.push((peer.device, address));
        }
        due
    }

    /// Announces and listens, while sharing or searching.
    fn radio(self: &Arc<Self>, generation: u64) {
        let (port, every, name) = {
            let config = lock(&self.config);
            (config.port, config.announce_every, config.name.clone())
        };
        let radio = match Radio::open(port, TICK) {
            Ok(radio) => radio,
            Err(err) => {
                // The other thread of this kind may already be there.
                log::info!("sharing: no announcements: {err}");
                return;
            }
        };
        let mut next = Instant::now();
        // Our own announcements come back: they are not answered.
        let mut sent = std::collections::VecDeque::new();
        while self.alive(generation)
            && (self.running.load(Ordering::SeqCst) || self.searching.load(Ordering::SeqCst))
        {
            let identity = Identity::load(&*self.secrets).ok();
            let key = identity
                .and_then(|i| i.group)
                .and_then(|g| g.announce_key());
            let joining = lock(&self.state).code.is_some();
            if Instant::now() >= next && self.running.load(Ordering::SeqCst) {
                let port = self.port.load(Ordering::SeqCst);
                let announcement = if joining {
                    Announcement::joining(&name, port).ok()
                } else if let Some(key) = &key
                    && self.someone_missing()
                {
                    Announcement::member(key, port).ok()
                } else {
                    None
                };
                if let Some(announcement) = announcement {
                    sent.push_back(announcement.number());
                    if sent.len() > 8 {
                        sent.pop_front();
                    }
                    let _ = radio.announce(&announcement);
                }
                next = Instant::now() + if joining { every / 5 } else { every };
            }
            if let Some((heard, from)) = radio.hear()
                && !sent.contains(&heard.number())
            {
                self.heard(&heard, from, key.as_ref());
            }
        }
    }

    fn someone_missing(&self) -> bool {
        let Ok(peers) = self.changes.peers() else {
            return false;
        };
        let Some(members) = self.member_devices() else {
            return false;
        };
        let state = lock(&self.state);
        peers
            .iter()
            .any(|p| members.contains(&p.device) && !state.sessions.contains_key(&p.device))
    }

    fn heard(self: &Arc<Self>, heard: &Announcement, from: SocketAddr, key: Option<&[u8; 32]>) {
        match &heard.kind {
            Heard::Joining(name) if self.searching.load(Ordering::SeqCst) => {
                let found = {
                    let mut state = lock(&self.state);
                    let now = Instant::now();
                    let new = state.waiting.insert(from, (name.clone(), now)).is_none();
                    state
                        .waiting
                        .retain(|_, (_, at)| now - *at < Duration::from_secs(10));
                    new.then(|| {
                        state
                            .waiting
                            .iter()
                            .map(|(&address, (name, _))| Found {
                                name: name.clone(),
                                address,
                            })
                            .collect()
                    })
                };
                if let Some(found) = found {
                    self.emit(Event::Waiting(found));
                }
            }
            Heard::Member if key.is_some_and(|key| heard.from_group(key)) => {
                // Someone of the group is there, maybe at a new address: the handshake tells
                // who it is.
                let connected = lock(&self.state)
                    .sessions
                    .values()
                    .any(|h| h.address == from);
                if !connected && self.someone_missing() {
                    let inner = Arc::clone(self);
                    thread::spawn(move || {
                        if let Err(err) = inner.connect(from) {
                            log::debug!("sharing: announced device not reached: {err}");
                        }
                    });
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn timestamp() -> Timestamp {
    Timestamp::from_millis(i64::try_from(now_ms()).unwrap_or(i64::MAX))
}

pub(crate) fn short(device: DeviceId) -> String {
    to_hex(&device.0[..4])
}

/// The whole state the other side sends while joining.
fn read_state(rx: &mut Receiver) -> Result<State> {
    let mut all: Vec<Item> = Vec::new();
    loop {
        let Message::Items { items, until } = rx.message()? else {
            return Err(Error::Protocol);
        };
        if !items.iter().all(wire::valid) || all.len() + items.len() > session::MAX_ROUND {
            return Err(Error::Protocol);
        }
        all.extend(items);
        if until.is_some() {
            break;
        }
    }
    let mut state = State::default();
    merge(&mut state, all, &Horizons::new());
    Ok(state)
}
