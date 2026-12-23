//! Use of the processor and memory of the whole system, for the information of the player
//! (specification 003, FR-035). Read off the UI thread, only while it is visible.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tolocha_ui::controllers::player::SystemStats;

const PERIOD: Duration = Duration::from_secs(1);
/// The use of the processor is a difference: the first one comes early.
const FIRST: Duration = Duration::from_millis(200);

/// Processor time since the system started, in any unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessorTimes {
    pub idle: u64,
    pub total: u64,
}

impl ProcessorTimes {
    /// Use between an earlier reading and this one.
    fn percent_since(self, before: Self) -> Option<u8> {
        let total = self.total.checked_sub(before.total).filter(|t| *t > 0)?;
        let idle = self.idle.saturating_sub(before.idle).min(total);
        u8::try_from((total - idle) * 100 / total).ok()
    }
}

/// Reads the system in a thread until it is dropped.
#[derive(Debug)]
pub struct SystemWatch {
    running: Arc<AtomicBool>,
}

impl SystemWatch {
    pub fn start(report: impl Fn(SystemStats) + Send + 'static) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let watched = Arc::clone(&running);
        let spawned = std::thread::Builder::new()
            .name("system-stats".into())
            .spawn(move || {
                let mut before = super::imp::processor_times();
                std::thread::sleep(FIRST);
                while watched.load(Ordering::Relaxed) {
                    let now = super::imp::processor_times();
                    report(SystemStats {
                        screen: super::screen_mode(),
                        processor_percent: now.zip(before).and_then(|(n, b)| n.percent_since(b)),
                        memory: super::imp::system_memory(),
                    });
                    before = now;
                    std::thread::sleep(PERIOD);
                }
            });
        if let Err(err) = spawned {
            log::warn!("could not start the system thread: {err}");
        }
        Self { running }
    }
}

impl Drop for SystemWatch {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

/// `/proc`, on Linux and Android.
#[cfg(not(target_os = "windows"))]
pub mod proc {
    use tolocha_ui::controllers::player::SystemMemory;

    use super::ProcessorTimes;

    /// `None` on Android, which does not let apps read it.
    pub fn processor_times() -> Option<ProcessorTimes> {
        times_from(&std::fs::read_to_string("/proc/stat").ok()?)
    }

    pub fn system_memory() -> Option<SystemMemory> {
        memory_from(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }

    /// `cpu user nice system idle iowait irq softirq steal guest…`; guest is already in user.
    pub(super) fn times_from(stat: &str) -> Option<ProcessorTimes> {
        let line = stat.lines().next()?.strip_prefix("cpu ")?;
        let times: Vec<u64> = line
            .split_whitespace()
            .take(8)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        Some(ProcessorTimes {
            idle: times.get(3)? + times.get(4).unwrap_or(&0),
            total: times.iter().sum(),
        })
    }

    pub(super) fn memory_from(meminfo: &str) -> Option<SystemMemory> {
        let kilobytes = |name: &str| -> Option<u64> {
            let line = meminfo.lines().find_map(|l| l.strip_prefix(name))?;
            line.split_whitespace().next()?.parse().ok()
        };
        let total = kilobytes("MemTotal:")?;
        let used = total.checked_sub(kilobytes("MemAvailable:")?)?;
        Some(SystemMemory {
            used: used * 1024,
            total: total * 1024,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn use_is_the_busy_share_between_two_readings() {
        let at = |idle, total| ProcessorTimes { idle, total };
        assert_eq!(at(175, 300).percent_since(at(100, 200)), Some(25));
        assert_eq!(at(100, 300).percent_since(at(100, 200)), Some(100));
        assert_eq!(at(100, 200).percent_since(at(100, 200)), None, "no time");
        assert_eq!(at(1, 2).percent_since(at(100, 200)), None, "went back");
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn reads_the_files_of_proc() {
        let stat = "cpu  100 5 45 800 40 3 7 0 60 0\ncpu0 1 2 3 4\n";
        let expected = ProcessorTimes {
            idle: 840,
            total: 1000,
        };
        assert_eq!(proc::times_from(stat), Some(expected));
        assert_eq!(proc::times_from("cpu  1 x 3"), None);
        assert_eq!(proc::times_from(""), None);

        let memory = proc::memory_from(
            "MemTotal:       1000 kB\nMemFree:  100 kB\nMemAvailable:    400 kB\n",
        )
        .unwrap();
        assert_eq!((memory.used, memory.total), (600 * 1024, 1000 * 1024));
        assert_eq!(proc::memory_from("MemTotal: 1000 kB\n"), None);
    }
}
