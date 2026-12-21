//! Diagnostics: a window snapshot written as a binary PPM image (debug builds) and the zapping
//! measurement of `--bench-zap`.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use slint::{Rgba8Pixel, SharedPixelBuffer};

pub fn write_ppm(path: &Path, buffer: &SharedPixelBuffer<Rgba8Pixel>) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    write!(out, "P6\n{} {}\n255\n", buffer.width(), buffer.height())?;
    for pixel in buffer.as_slice() {
        out.write_all(&[pixel.r, pixel.g, pixel.b])?;
    }
    out.flush()
}

/// `--bench-startup` reads the memory in use after this long without doing anything.
pub const IDLE_WAIT: Duration = Duration::from_secs(3);

/// The report of `--bench-startup` (SC-002, SC-007), as one line of JSON.
///
/// `rss_mb` counts all the memory in RAM, shared libraries (graphics driver included) too;
/// `private_mb` only what the app itself allocated.
pub fn startup_report(visible: Duration, memory: Option<Memory>) -> String {
    let mb =
        |kib: Option<u64>| kib.map_or_else(|| "null".to_owned(), |kib| (kib / 1024).to_string());
    format!(
        "{{\"visible_ms\":{},\"rss_mb\":{},\"private_mb\":{}}}",
        visible.as_millis(),
        mb(memory.map(|m| m.rss_kib)),
        mb(memory.map(|m| m.private_kib))
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub rss_kib: u64,
    pub private_kib: u64,
}

/// Time since the system started this process, loading of its libraries included. Linux only.
pub fn process_age() -> Option<Duration> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let uptime = std::fs::read_to_string("/proc/uptime").ok()?;
    age_from(&stat, &uptime)
}

fn age_from(stat: &str, uptime: &str) -> Option<Duration> {
    // The start time is the 22nd field, in clock ticks since boot (100 per second in the Linux
    // ABI). The second field is the program name, which may hold spaces.
    let ticks: u64 = stat
        .rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()?;
    let uptime: f64 = uptime.split_whitespace().next()?.parse().ok()?;
    Duration::try_from_secs_f64(uptime)
        .ok()?
        .checked_sub(Duration::from_millis(ticks.saturating_mul(10)))
}

/// Memory of this process held in RAM. Linux and Android only.
pub fn memory() -> Option<Memory> {
    memory_from(&std::fs::read_to_string("/proc/self/status").ok()?)
}

fn memory_from(status: &str) -> Option<Memory> {
    let field = |name: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    Some(Memory {
        rss_kib: field("VmRSS:")?,
        private_kib: field("RssAnon:")?,
    })
}

/// `--mem` samples the memory this often.
pub const MEM_PERIOD: Duration = Duration::from_secs(5);

/// The memory samples of `--mem`: one line per sample, with the maximum private memory so far
/// (the figure the constitution limits, research.md R-26).
#[derive(Debug, Default)]
pub struct MemWatch {
    max_private_kib: u64,
}

impl MemWatch {
    pub fn sample(&mut self, memory: Memory) -> String {
        self.max_private_kib = self.max_private_kib.max(memory.private_kib);
        format!(
            "mem rss_anon_kb={} vm_rss_kb={} max_rss_anon_kb={}",
            memory.private_kib, memory.rss_kib, self.max_private_kib
        )
    }
}

/// The playback timing counters that `--fps` reports with `--video-sync` (research.md R-27).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyncStats {
    pub drops: i64,
    pub delayed: i64,
    pub mistimed: i64,
    pub vsync_jitter: f64,
    pub display_fps: f64,
}

/// `--fps` reports the playback timing this often.
pub const SYNC_PERIOD: Duration = Duration::from_secs(10);

pub fn sync_line(stats: &SyncStats, mode: &str) -> String {
    format!(
        "sync drops={} delayed={} mistimed={} vsync_jitter={:.3} display_fps={:.2} mode={mode}",
        stats.drops, stats.delayed, stats.mistimed, stats.vsync_jitter, stats.display_fps
    )
}

/// Channel changes measured by `--bench-zap` (SC-004).
pub const ZAPS: usize = 20;

/// Times the changes of channel. The first channel opened only warms up and is not counted.
#[derive(Debug, Default)]
pub struct ZapBench {
    warmed: bool,
    /// A channel was opened and its outcome is not known yet.
    waiting: bool,
    /// Milliseconds to the first frame; `None` if it never came.
    samples: Vec<Option<u128>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ZapStep {
    /// Change to the next channel.
    Next,
    /// All measured: the report, as one line of JSON.
    Done(String),
}

impl ZapBench {
    /// A channel is being opened.
    pub fn opened(&mut self) {
        self.waiting = true;
    }

    /// The open channel showed its first frame after `time`, or failed (`None`). Later news of
    /// the same channel is ignored.
    pub fn outcome(&mut self, time: Option<Duration>) -> Option<ZapStep> {
        if !std::mem::take(&mut self.waiting) {
            return None;
        }
        if std::mem::replace(&mut self.warmed, true) {
            self.samples.push(time.map(|t| t.as_millis()));
        }
        Some(if self.samples.len() < ZAPS {
            ZapStep::Next
        } else {
            ZapStep::Done(self.report())
        })
    }

    fn report(&self) -> String {
        let mut times: Vec<u128> = self.samples.iter().filter_map(|s| *s).collect();
        times.sort_unstable();
        let number = |n: Option<u128>| n.map_or_else(|| "null".to_owned(), |n| n.to_string());
        let median = match times.len() {
            0 => None,
            n => Some(u128::midpoint(times[(n - 1) / 2], times[n / 2])),
        };
        let samples: Vec<String> = self.samples.iter().map(|s| number(*s)).collect();
        format!(
            "{{\"zaps\":{},\"failed\":{},\"median_ms\":{},\"max_ms\":{},\"first_frame_ms\":[{}]}}",
            self.samples.len(),
            self.samples.len() - times.len(),
            number(median),
            number(times.last().copied()),
            samples.join(",")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Option<Duration> {
        Some(Duration::from_millis(n))
    }

    #[test]
    fn reads_the_age_and_memory_of_the_process() {
        let stat = "7 (a b) S 1 1 1 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 500 0 0";
        assert_eq!(
            age_from(stat, "6.25 1.0"),
            Some(Duration::from_millis(1_250))
        );
        let memory = memory_from("Name:\tx\nVmRSS:\t  2048 kB\nRssAnon:\t1024 kB\n");
        assert_eq!(
            startup_report(Duration::from_millis(420), memory),
            "{\"visible_ms\":420,\"rss_mb\":2,\"private_mb\":1}"
        );
    }

    #[test]
    fn measures_twenty_changes_after_the_warm_up() {
        let mut bench = ZapBench::default();
        bench.opened();
        assert_eq!(bench.outcome(ms(9_000)), Some(ZapStep::Next));
        assert_eq!(bench.outcome(None), None, "nothing is open");
        for n in 1..20 {
            bench.opened();
            assert_eq!(bench.outcome(ms(n * 100)), Some(ZapStep::Next));
        }
        bench.opened();
        let Some(ZapStep::Done(report)) = bench.outcome(None) else {
            unreachable!("twenty changes were measured");
        };
        assert!(
            report.starts_with("{\"zaps\":20,\"failed\":1,\"median_ms\":1000,\"max_ms\":1900,"),
            "{report}"
        );
        assert!(report.ends_with("1900,null]}"), "{report}");
    }

    #[test]
    fn mem_watch_formats_one_line_and_keeps_the_maximum() {
        let mut watch = MemWatch::default();
        let first = Memory {
            rss_kib: 301_880,
            private_kib: 143_212,
        };
        assert_eq!(
            watch.sample(first),
            "mem rss_anon_kb=143212 vm_rss_kb=301880 max_rss_anon_kb=143212"
        );
        let peak = Memory {
            rss_kib: 310_000,
            private_kib: 150_004,
        };
        assert!(watch.sample(peak).ends_with("max_rss_anon_kb=150004"));
        let lower = Memory {
            rss_kib: 290_000,
            private_kib: 120_000,
        };
        assert_eq!(
            watch.sample(lower),
            "mem rss_anon_kb=120000 vm_rss_kb=290000 max_rss_anon_kb=150004"
        );
    }

    #[test]
    fn mem_reads_the_status_of_a_process_without_rss_anon() {
        // Old kernels do not report RssAnon: there is nothing to measure.
        assert_eq!(memory_from("Name:\tx\nVmRSS:\t 2048 kB\n"), None);
    }

    #[test]
    fn sync_line_has_the_fields_of_the_contract() {
        let stats = SyncStats {
            drops: 0,
            delayed: 2,
            mistimed: 14,
            vsync_jitter: 0.012,
            display_fps: 50.0,
        };
        assert_eq!(
            sync_line(&stats, "display-resample"),
            "sync drops=0 delayed=2 mistimed=14 vsync_jitter=0.012 display_fps=50.00 \
             mode=display-resample"
        );
    }
}
