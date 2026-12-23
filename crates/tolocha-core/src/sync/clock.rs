//! A hybrid logical clock: milliseconds, a counter and the device (research.md R-64).

use serde::{Deserialize, Serialize};

/// The random identifier of a device.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct DeviceId(pub [u8; 16]);

/// When a change was made. Ordered by time, then counter, then device.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Stamp {
    pub ms: u64,
    pub counter: u32,
    pub device: DeviceId,
}

impl Stamp {
    /// Older than any change: what was there before changes were stamped.
    pub const OLDEST: Self = Self {
        ms: 0,
        counter: 0,
        device: DeviceId([0; 16]),
    };
}

/// Makes stamps that always grow, whatever the system clock does.
#[derive(Debug, Clone)]
pub struct HybridClock {
    device: DeviceId,
    ms: u64,
    counter: u32,
    started: bool,
}

impl HybridClock {
    pub fn new(device: DeviceId) -> Self {
        Self {
            device,
            ms: 0,
            counter: 0,
            started: false,
        }
    }

    pub fn device(&self) -> DeviceId {
        self.device
    }

    /// A stamp for a change made at `now_ms`, after every one made or seen before.
    pub fn tick(&mut self, now_ms: u64) -> Stamp {
        if now_ms > self.ms || !self.started {
            self.ms = now_ms.max(self.ms);
            self.counter = 0;
        } else {
            self.counter = match self.counter.checked_add(1) {
                Some(counter) => counter,
                None => {
                    self.ms += 1;
                    0
                }
            };
        }
        self.started = true;
        Stamp {
            ms: self.ms,
            counter: self.counter,
            device: self.device,
        }
    }

    /// Takes into account a stamp received or read back.
    pub fn observe(&mut self, stamp: Stamp) {
        if (stamp.ms, stamp.counter) >= (self.ms, self.counter) {
            self.ms = stamp.ms;
            self.counter = stamp.counter;
            self.started = true;
        }
    }
}
