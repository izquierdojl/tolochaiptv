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
}
