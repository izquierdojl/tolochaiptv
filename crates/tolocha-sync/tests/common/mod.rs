//! Devices in one process: memory stores, real connections on 127.0.0.1, no multicast.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tolocha_core::ports::{ChangeLog, SecretBackend};
use tolocha_core::sync::clock::{DeviceId, HybridClock};
use tolocha_core::sync::item::{Item, Kind, ListUid};
use tolocha_core::testing::{MemChangeLog, MemSecretStore};
use tolocha_sync::{Config, Event, Sharing};

pub struct Device {
    pub changes: Arc<MemChangeLog>,
    pub secrets: Arc<MemSecretStore>,
    pub sharing: Sharing,
    events: Mutex<Receiver<Event>>,
    id: DeviceId,
}

pub fn device(n: u8) -> Device {
    let id = DeviceId([n; 16]);
    let changes = Arc::new(MemChangeLog::new(id));
    let secrets = Arc::new(MemSecretStore::new(SecretBackend::System));
    let mut config = Config::new(&format!("device {n}"), "linux", "0.5.0");
    config.port = 0;
    config.multicast = false;
    config.retries = vec![Duration::from_millis(100); 3];
    let (send, events) = mpsc::channel();
    let send = Mutex::new(send);
    let sharing = Sharing::new(
        changes.clone(),
        secrets.clone(),
        config,
        Arc::new(move |event| {
            let _ = send.lock().unwrap().send(event);
        }),
    );
    Device {
        changes,
        secrets,
        sharing,
        events: Mutex::new(events),
        id,
    }
}

impl Device {
    pub fn id(&self) -> DeviceId {
        self.id
    }

    pub fn address(&self) -> SocketAddr {
        let port = self.sharing.address().unwrap().port();
        SocketAddr::from((Ipv4Addr::LOCALHOST, port))
    }

    /// The first event that `wanted` accepts.
    pub fn event<T>(&self, wanted: impl Fn(Event) -> Option<T>) -> T {
        let events = self.events.lock().unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let event = events.recv_timeout(left).expect("the event did not come");
            if let Some(found) = wanted(event) {
                return found;
            }
        }
    }

    /// A change made by the user of this device.
    pub fn write(&self, list: u8, kind: Kind, key: &str, value: serde_json::Value) {
        let mut clock = HybridClock::new(self.id);
        for item in self.changes.state().unwrap().items() {
            clock.observe(item.stamp);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        self.changes
            .apply(vec![Item {
                list: ListUid([list; 16]),
                kind,
                key: key.to_owned(),
                stamp: clock.tick(u64::try_from(now).unwrap()),
                deleted: value.is_null(),
                value,
            }])
            .unwrap();
    }

    pub fn list(&self, uid: u8, name: &str) {
        self.write(
            uid,
            Kind::List,
            "",
            serde_json::json!({
                "name": name,
                "source": {"kind": "url", "url": format!("http://tv.example/{name}.m3u")},
                "refresh": "daily",
                "guide_mode": "off",
            }),
        );
    }

    pub fn favorite(&self, list: u8, key: &str) {
        self.write(list, Kind::Favorite, key, serde_json::json!({"name": key}));
    }

    pub fn has(&self, list: u8, kind: Kind, key: &str) -> bool {
        self.changes
            .state()
            .unwrap()
            .get(ListUid([list; 16]), &kind, key)
            .is_some_and(|i| !i.deleted)
    }

    pub fn members(&self) -> usize {
        tolocha_sync::identity::members(&self.changes.state().unwrap()).len()
    }
}

#[track_caller]
pub fn eventually(what: &str, done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < until, "never: {what}");
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// `new` joins the group of `old` with the code it shows.
pub fn join(old: &Device, new: &Device) {
    let code = old.sharing.show_code().unwrap();
    new.sharing.join(old.address(), &code);
    new.event(|e| match e {
        Event::Joined => Some(()),
        Event::JoinFailed(err) => panic!("join failed: {err}"),
        _ => None,
    });
    let members = old.members();
    eventually("both see the members", || new.members() >= members);
}

pub fn raw(address: SocketAddr, purpose: u8) -> TcpStream {
    use std::io::Write;
    let mut stream = TcpStream::connect(address).unwrap();
    stream.write_all(&[purpose]).unwrap();
    stream
}

pub fn temp_file(content: &[u8]) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("tolocha-sync-{}-{n}", std::process::id()));
    std::fs::write(&path, content).unwrap();
    path
}
