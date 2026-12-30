//! Receiver and demodulator statistics for I/Q sources.
//!
//! [`DemodStatsTracker`] accumulates per-chunk observations and emits a
//! [`DemodStats`] snapshot for every second of *signal* (counted in samples,
//! not wall-clock time), so that a replayed recording gives the same figures
//! as a live receiver. Field names follow those of jet1090's `demod` statistics.
//!
//! Levels are in dBFS: `10 log10(I² + Q²)`, with full scale at 1.0. Message
//! levels and noise floors are measured in the AIS channel, after filtering.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use num_complex::Complex;
use serde::{Deserialize, Serialize};

/// I or Q at or above this fraction of full scale counts as clipped
const CLIP_THRESHOLD: f32 = 0.98;

/// Messages above this level (dBFS) count as strong signals
const STRONG_SIGNAL_DBFS: f32 = -3.0;

/// Samples (at 48 kHz) averaged into one noise estimate: 5 ms
const NOISE_BLOCK: usize = 240;
/// Noise estimates kept: one second
const NOISE_BLOCKS: usize = 200;
/// Noise estimates needed before a floor is given: 100 ms, almost four slots
const MIN_NOISE_BLOCKS: usize = 20;

/// Convert a power to dBFS.
pub(crate) fn dbfs(power: f32) -> f32 {
    10.0 * power.max(1e-12).log10()
}

/// Round to a resolution of `1 / scale`, to keep JSON output short
fn round(value: f64, scale: f64) -> f64 {
    (value * scale).round() / scale
}

pub(crate) fn round_db(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

/// The noise power of one AIS channel over the last second.
///
/// Transmissions last 26.7 ms or more; the 20th percentile of 5 ms averages
/// falls between them unless the channel is occupied over 80 % of the time.
#[derive(Debug, Clone, Default)]
pub(crate) struct NoiseFloor {
    sum: f32,
    count: usize,
    blocks: VecDeque<f32>,
}

impl NoiseFloor {
    pub(crate) fn push(&mut self, power: f32) {
        self.sum += power;
        self.count += 1;
        if self.count == NOISE_BLOCK {
            if self.blocks.len() == NOISE_BLOCKS {
                self.blocks.pop_front();
            }
            self.blocks.push_back(self.sum / NOISE_BLOCK as f32);
            self.sum = 0.0;
            self.count = 0;
        }
    }

    /// The noise power, `None` during the first 100 ms of signal
    pub(crate) fn power(&self) -> Option<f32> {
        if self.blocks.len() < MIN_NOISE_BLOCKS {
            return None;
        }
        let mut blocks: Vec<f32> = self.blocks.iter().copied().collect();
        let rank = (blocks.len() - 1) / 5;
        Some(*blocks.select_nth_unstable_by(rank, f32::total_cmp).1)
    }
}

/// Level percentiles of the messages, in dBFS
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SignalLevels {
    pub p10: f32,
    pub p50: f32,
    pub p90: f32,
    pub max: f32,
}

/// Statistics of one AIS channel
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ChannelStats {
    /// Noise level in the channel, in dBFS; `None` during the first 100 ms
    pub noise_floor: Option<f32>,
    /// Bursts whose training sequence and start flag were found
    pub frames_detected: u64,
    /// Messages that passed the CRC and the identity checks
    pub messages: u64,
}

/// Statistics over about one second of signal from an I/Q source
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DemodStats {
    /// When the window ended, in seconds since the epoch (system time, as
    /// the timestamp of messages)
    pub timestamp: f64,
    /// Duration of signal in the window, in seconds
    pub duration: f64,
    /// Nominal sample rate of the source, in samples per second
    pub sample_rate: f64,
    /// Mean input level over the whole captured band, in dBFS
    pub input_level: f32,
    /// Fraction of input samples with I or Q at or above 98% of full scale
    pub clipped: f64,
    /// Level of the messages, `None` without messages
    pub signal: Option<SignalLevels>,
    /// Median signal-to-noise ratio of the messages, in dB
    pub snr: Option<f32>,
    /// Messages above -3 dBFS, a sign of excessive gain
    pub strong_signals: u64,
    /// Bursts whose training sequence and start flag were found
    pub frames_detected: u64,
    /// Messages that passed the CRC and the identity checks
    pub messages: u64,
    /// Demodulation time over signal duration; above 1, the receiver cannot
    /// keep up in real time
    pub cpu_load: f64,
    /// Live receivers only: samples missing since the start of the stream,
    /// estimated from the wall clock (one buffer of tolerance)
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub sample_deficit: Option<u64>,
    /// 161.975 MHz
    pub channel_a: ChannelStats,
    /// 162.025 MHz
    pub channel_b: ChannelStats,
}

/// What the demodulator found in one chunk
#[derive(Debug, Clone, Default)]
pub struct ChunkReport {
    /// Level (dBFS) and signal-to-noise ratio (dB) of each message
    pub messages: Vec<(f32, Option<f32>)>,
    /// Counts of this chunk, and the current noise floors, for channels A and B
    pub channels: [ChannelStats; 2],
}

#[derive(Default)]
struct Window {
    samples: u64,
    clipped: u64,
    power: f64,
    levels: Vec<f32>,
    snrs: Vec<f32>,
    channels: [ChannelStats; 2],
    busy: Duration,
}

/// Accumulates chunk observations into one [`DemodStats`] per second of signal
pub struct DemodStatsTracker {
    sample_rate: f64,
    total_samples: u64,
    /// Live receivers: arrival of the first chunk, and samples up to it
    clock: Option<(Instant, u64)>,
    window: Window,
}

impl DemodStatsTracker {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            total_samples: 0,
            clock: None,
            window: Window::default(),
        }
    }

    /// Record one chunk of samples, as read from the source, and what was
    /// demodulated from it in `busy` time.
    ///
    /// `arrival` is the wall-clock arrival of a live chunk, `None` for files.
    /// Returns a snapshot when the window reaches one second of signal.
    pub fn record(
        &mut self,
        chunk: &[Complex<f32>],
        report: ChunkReport,
        busy: Duration,
        timestamp: f64,
        arrival: Option<Instant>,
    ) -> Option<DemodStats> {
        let window = &mut self.window;
        for sample in chunk {
            window.power += f64::from(sample.norm_sqr());
            if sample.re.abs() >= CLIP_THRESHOLD || sample.im.abs() >= CLIP_THRESHOLD {
                window.clipped += 1;
            }
        }
        window.samples += chunk.len() as u64;
        window.busy += busy;
        for (level, snr) in report.messages {
            window.levels.push(level);
            window.snrs.extend(snr);
        }
        for (total, chunk) in window.channels.iter_mut().zip(report.channels) {
            total.noise_floor = chunk.noise_floor;
            total.frames_detected += chunk.frames_detected;
            total.messages += chunk.messages;
        }
        self.total_samples += chunk.len() as u64;

        let sample_deficit = arrival.map(|now| {
            let (start, base) = *self.clock.get_or_insert((now, self.total_samples));
            let expected = now.duration_since(start).as_secs_f64() * self.sample_rate;
            let received = (self.total_samples - base) as f64;
            (expected - received - chunk.len() as f64).max(0.0) as u64
        });

        if (window.samples as f64) < self.sample_rate {
            return None;
        }
        let window = std::mem::take(&mut self.window);
        Some(snapshot(
            window,
            self.sample_rate,
            timestamp,
            sample_deficit,
        ))
    }
}

fn snapshot(
    mut window: Window,
    sample_rate: f64,
    timestamp: f64,
    sample_deficit: Option<u64>,
) -> DemodStats {
    let samples = window.samples as f64;
    let duration = samples / sample_rate;
    window.levels.sort_unstable_by(f32::total_cmp);
    window.snrs.sort_unstable_by(f32::total_cmp);
    let percentile = |values: &[f32], p: f64| {
        let last = values.len().checked_sub(1)?;
        Some(values[(last as f64 * p).round() as usize])
    };
    let levels = &window.levels;
    let signal = levels.last().and_then(|&max| {
        Some(SignalLevels {
            p10: percentile(levels, 0.1)?,
            p50: percentile(levels, 0.5)?,
            p90: percentile(levels, 0.9)?,
            max,
        })
    });
    let [channel_a, channel_b] = window.channels;
    DemodStats {
        timestamp,
        duration: round(duration, 1e3),
        sample_rate,
        input_level: round_db(dbfs((window.power / samples) as f32)),
        clipped: round(window.clipped as f64 / samples, 1e6),
        signal,
        snr: percentile(&window.snrs, 0.5),
        strong_signals: levels.iter().filter(|&&l| l > STRONG_SIGNAL_DBFS).count() as u64,
        frames_detected: channel_a.frames_detected + channel_b.frames_detected,
        messages: channel_a.messages + channel_b.messages,
        cpu_load: round(window.busy.as_secs_f64() / duration, 1e4),
        sample_deficit,
        channel_a,
        channel_b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_floor_ignores_transmissions() {
        let mut floor = NoiseFloor::default();
        for _ in 0..NOISE_BLOCK * (MIN_NOISE_BLOCKS - 1) {
            floor.push(1e-4);
        }
        assert_eq!(floor.power(), None);
        // Two slots out of three occupied, 30 dB stronger
        for slot in 0..36 {
            for _ in 0..1280 {
                floor.push(if slot % 3 == 0 { 1e-4 } else { 1e-1 });
            }
        }
        assert!((dbfs(floor.power().unwrap()) + 40.0).abs() < 0.1);
    }

    #[test]
    fn one_snapshot_per_second_of_signal() {
        let mut tracker = DemodStatsTracker::new(1000.0);
        let mut chunk = vec![Complex::new(0.1, 0.0); 100];
        chunk[0] = Complex::new(1.0, 0.0);
        let mut snapshots = vec![];
        for i in 0..25 {
            let mut report = ChunkReport::default();
            report.channels[1].frames_detected = 2;
            if i == 0 {
                report.messages = vec![(-30.0, None), (-10.0, Some(20.0)), (-2.0, Some(28.0))];
                report.channels[1].messages = 3;
            }
            snapshots.extend(tracker.record(
                &chunk,
                report,
                Duration::from_millis(10),
                f64::from(i),
                None,
            ));
        }
        assert_eq!(snapshots.len(), 2);
        let first = &snapshots[0];
        assert_eq!(first.duration, 1.0);
        assert_eq!(first.clipped, 0.01);
        assert_eq!((first.frames_detected, first.messages), (20, 3));
        assert_eq!(first.channel_a, ChannelStats::default());
        assert_eq!(first.strong_signals, 1);
        let signal = first.signal.unwrap();
        assert_eq!((signal.p10, signal.p50, signal.max), (-30.0, -10.0, -2.0));
        assert_eq!(first.cpu_load, 0.1);
        assert_eq!(first.sample_deficit, None);
        assert!(snapshots[1].signal.is_none() && snapshots[1].snr.is_none());
    }

    #[test]
    fn live_deficit_is_measured_against_the_wall_clock() {
        let mut tracker = DemodStatsTracker::new(1000.0);
        let chunk = vec![Complex::new(0.1, 0.0); 100];
        let start = Instant::now();
        // Chunks arrive every 100 ms, but the third one is 400 ms late
        let last = [0, 100, 600, 700, 800, 900, 1000, 1100, 1200, 1300]
            .into_iter()
            .filter_map(|delay| {
                tracker.record(
                    &chunk,
                    ChunkReport::default(),
                    Duration::ZERO,
                    0.0,
                    Some(start + Duration::from_millis(delay)),
                )
            })
            .last();
        assert_eq!(last.unwrap().sample_deficit, Some(300));
    }
}
