//! Generic I/Q source for reading complex samples from any `Read` source.
//!
//! Formats with 16/32-bit samples are little-endian (Cs16, Cf32).

use desperado::{IqAsyncSource, IqFormat, IqSource, Result};
use futures::stream::StreamExt;
use futures::Stream as FuturesStream;
use num_complex::Complex;
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot, watch};

#[cfg(any(feature = "rtlsdr", feature = "soapy", feature = "hackrf"))]
use desperado::DeviceConfig;
#[cfg(any(
    feature = "rtlsdr",
    feature = "soapy",
    feature = "airspy",
    feature = "hackrf"
))]
use desperado::Gain;

#[cfg(feature = "airspy")]
use desperado::airspy::{
    AirspyConfig, AirspyGainMode, AsyncAirspySdrReader, DeviceSelector as AirspyDeviceSelector,
};
#[cfg(feature = "hackrf")]
use desperado::hackrf::HackRfConfig;
#[cfg(feature = "rtlsdr")]
use desperado::rtlsdr::{DeviceSelector, RtlSdrConfig};
#[cfg(feature = "soapy")]
use desperado::soapy::SoapyConfig;

use crate::dsp::ais::{AisDemodulatedMessage, AisDemodulator};
use crate::dsp::sample_rate::SampleRateAdapter;
use crate::dsp::stats::{DemodStats, DemodStatsTracker};

const DEFAULT_CHUNK_SAMPLES: usize = 8192;
const AIS_FREQ: u32 = 162_000_000;

// Recommended gain settings for AIS reception (max gain is best for 162 MHz)
#[cfg(feature = "rtlsdr")]
const RTLSDR_GAIN: f64 = 49.6; // Maximum gain for RTL-SDR
#[cfg(feature = "soapy")]
const SOAPY_GAIN: f64 = 49.6; // Maximum gain, same as RTL-SDR

/// The bias tee state wanted, and where to answer
type BiasTeeRequest = (bool, oneshot::Sender<Result<()>>);

/// Resampling, demodulation and statistics, for both kinds of sources
struct Pipeline {
    adapter: SampleRateAdapter,
    demodulator: AisDemodulator,
    tracker: DemodStatsTracker,
}

impl Pipeline {
    fn new(sample_rate: u32) -> Self {
        Self {
            adapter: SampleRateAdapter::new(sample_rate),
            demodulator: AisDemodulator::new(),
            tracker: DemodStatsTracker::new(f64::from(sample_rate)),
        }
    }

    /// Messages of one chunk, and the statistics when a second is complete.
    /// `arrival` is the time of a live chunk, `None` for recordings.
    fn process(
        &mut self,
        samples: &[Complex<f32>],
        arrival: Option<Instant>,
    ) -> (HashSet<AisDemodulatedMessage>, Option<DemodStats>) {
        let start = Instant::now();
        // Convert to 96 kHz using adapter
        let samples_96k = self.adapter.process(samples);
        let (messages, report) = self.demodulator.demodulate_with_report(&samples_96k);
        let busy = start.elapsed();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |now| now.as_secs_f64());
        let stats = self
            .tracker
            .record(samples, report, busy, timestamp, arrival);
        (messages, stats)
    }
}

pub struct AisIqSource {
    source: IqSource,
    pipeline: Pipeline,
    stats: Option<DemodStats>,
    message_buffer: VecDeque<AisDemodulatedMessage>,
}

impl AisIqSource {
    pub fn new(source: IqSource, sample_rate: u32) -> Self {
        Self {
            source,
            pipeline: Pipeline::new(sample_rate),
            stats: None,
            message_buffer: VecDeque::new(),
        }
    }

    /// Statistics over the last complete second of signal
    pub fn stats(&self) -> Option<&DemodStats> {
        self.stats.as_ref()
    }

    pub fn from_file<P: AsRef<Path>>(path: P, sample_rate: u32, format: IqFormat) -> Result<Self> {
        let source =
            IqSource::from_file(path, AIS_FREQ, sample_rate, DEFAULT_CHUNK_SAMPLES, format)?;
        Ok(Self::new(source, sample_rate))
    }

    pub fn from_tcp(addr: &str, port: u16, sample_rate: u32, format: IqFormat) -> Result<Self> {
        let source = IqSource::from_tcp(
            addr,
            port,
            AIS_FREQ,
            sample_rate,
            DEFAULT_CHUNK_SAMPLES,
            format,
        )?;
        Ok(Self::new(source, sample_rate))
    }

    /// Create an AIS IQ source from a DeviceConfig for SDR devices
    #[cfg(any(feature = "rtlsdr", feature = "soapy"))]
    pub fn from_device_config(config: DeviceConfig, sample_rate: u32) -> Result<Self> {
        let source = IqSource::from_device_config(config)?;
        Ok(Self::new(source, sample_rate))
    }

    #[cfg(feature = "rtlsdr")]
    pub fn from_rtlsdr(
        device: DeviceSelector,
        sample_rate: u32,
        gain: Option<f64>,
        bias_tee: bool,
    ) -> Result<Self> {
        let rtlsdr_config = RtlSdrConfig {
            device,
            center_freq: AIS_FREQ,
            sample_rate,
            gain: gain.map(Gain::Manual).unwrap_or(Gain::Manual(RTLSDR_GAIN)),
            bias_tee,
            freq_correction_ppm: 0,
        };
        let config = DeviceConfig::RtlSdr(rtlsdr_config);
        Self::from_device_config(config, sample_rate)
    }

    #[cfg(feature = "soapy")]
    pub fn from_soapy(
        args: &str,
        channel: usize,
        sample_rate: u32,
        gain: Option<f64>,
        bias_tee: bool,
    ) -> Result<Self> {
        let soapy_config = SoapyConfig {
            args: args.to_string(),
            center_freq: AIS_FREQ as f64,
            sample_rate: sample_rate as f64,
            channel,
            gain: gain.map(Gain::Manual).unwrap_or(Gain::Manual(SOAPY_GAIN)),
            bias_tee,
        };
        let config = DeviceConfig::Soapy(soapy_config);
        Self::from_device_config(config, sample_rate)
    }

    pub fn next_message(&mut self) -> Option<Result<AisDemodulatedMessage>> {
        if let Some(msg) = self.message_buffer.pop_front() {
            return Some(Ok(msg));
        }
        loop {
            match self.source.next() {
                Some(Ok(samples)) => {
                    let (messages, stats) = self.pipeline.process(&samples, None);
                    if stats.is_some() {
                        self.stats = stats;
                    }
                    self.message_buffer.extend(messages);
                    if let Some(msg) = self.message_buffer.pop_front() {
                        return Some(Ok(msg));
                    }
                }
                Some(Err(e)) => {
                    return Some(Err(e));
                }
                None => {
                    return None;
                }
            }
        }
    }
}

impl Iterator for AisIqSource {
    type Item = Result<AisDemodulatedMessage>;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_message()
    }
}

pub struct AisAsyncIqSource {
    pub handle: tokio::task::JoinHandle<()>,
    rx: mpsc::Receiver<Result<AisDemodulatedMessage>>,
    stats: watch::Receiver<Option<DemodStats>>,
    bias_tee: mpsc::UnboundedSender<BiasTeeRequest>,
}

impl AisAsyncIqSource {
    pub fn new(
        handle: tokio::task::JoinHandle<()>,
        rx: mpsc::Receiver<Result<AisDemodulatedMessage>>,
    ) -> Self {
        let (_, stats) = watch::channel(None);
        let (bias_tee, _) = mpsc::unbounded_channel();
        Self {
            handle,
            rx,
            stats,
            bias_tee,
        }
    }

    fn spawn(source: IqAsyncSource, sample_rate: u32) -> Self {
        let (tx, rx) = mpsc::channel(32);
        let (stats_tx, stats) = watch::channel(None);
        let (bias_tee, bias_tee_rx) = mpsc::unbounded_channel();
        let handle = spawn_demodulator(source, tx, stats_tx, bias_tee_rx, sample_rate);
        Self {
            handle,
            rx,
            stats,
            bias_tee,
        }
    }

    /// Statistics over the last complete second of signal, updated until the
    /// source ends
    pub fn stats(&self) -> watch::Receiver<Option<DemodStats>> {
        self.stats.clone()
    }

    /// Turn the bias tee (DC voltage on the antenna connector) on or off without
    /// interrupting reception, on an RTL-SDR or an Airspy; an error for the
    /// other sources.
    ///
    /// The returned future only waits for the answer. Keep reading messages in
    /// the meantime: the demodulator may be waiting for room to deliver them.
    pub fn set_bias_tee(
        &self,
        on: bool,
    ) -> impl std::future::Future<Output = Result<()>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        let sent = self.bias_tee.send((on, reply)).is_ok();
        async move {
            let stopped = || desperado::Error::other("the I/Q source has stopped");
            if !sent {
                return Err(stopped());
            }
            answer.await.unwrap_or_else(|_| Err(stopped()))
        }
    }

    /// Close the consumer and wait for the demodulator to stop its IQ source.
    pub async fn stop(&mut self) -> std::result::Result<(), tokio::task::JoinError> {
        self.rx.close();
        (&mut self.handle).await
    }

    pub async fn from_file<P: AsRef<Path>>(
        path: P,
        sample_rate: u32,
        format: IqFormat,
    ) -> Result<AisAsyncIqSource> {
        let source =
            IqAsyncSource::from_file(path, AIS_FREQ, sample_rate, DEFAULT_CHUNK_SAMPLES, format)
                .await?;
        Ok(Self::spawn(source, sample_rate))
    }

    pub fn from_stdin(sample_rate: u32, format: IqFormat) -> AisAsyncIqSource {
        let source =
            IqAsyncSource::from_stdin(AIS_FREQ, sample_rate, DEFAULT_CHUNK_SAMPLES, format);
        Self::spawn(source, sample_rate)
    }

    pub async fn from_tcp(
        addr: &str,
        port: u16,
        sample_rate: u32,
        format: IqFormat,
    ) -> Result<AisAsyncIqSource> {
        let source = IqAsyncSource::from_tcp(
            addr,
            port,
            AIS_FREQ,
            sample_rate,
            DEFAULT_CHUNK_SAMPLES,
            format,
        )
        .await?;
        Ok(Self::spawn(source, sample_rate))
    }

    /// Create an async AIS IQ source from a DeviceConfig for SDR devices
    #[cfg(any(feature = "rtlsdr", feature = "soapy", feature = "hackrf"))]
    pub async fn from_device_config(
        config: DeviceConfig,
        sample_rate: u32,
    ) -> Result<AisAsyncIqSource> {
        let source = IqAsyncSource::from_device_config(&config).await?;
        Ok(Self::spawn(source, sample_rate))
    }

    #[cfg(feature = "rtlsdr")]
    pub fn from_rtlsdr(
        device: DeviceSelector,
        sample_rate: u32,
        gain: Gain,
        bias_tee: bool,
    ) -> impl std::future::Future<Output = Result<AisAsyncIqSource>> {
        let rtlsdr_config = RtlSdrConfig {
            device,
            center_freq: AIS_FREQ,
            sample_rate,
            gain,
            bias_tee,
            freq_correction_ppm: 0,
        };
        let config = DeviceConfig::RtlSdr(rtlsdr_config);
        Self::from_device_config(config, sample_rate)
    }

    #[cfg(feature = "soapy")]
    pub fn from_soapy(
        args: &str,
        sample_rate: u32,
        gain: Gain,
        bias_tee: bool,
    ) -> impl std::future::Future<Output = Result<AisAsyncIqSource>> {
        let soapy_config = SoapyConfig {
            args: args.to_string(),
            center_freq: AIS_FREQ as f64,
            sample_rate: sample_rate as f64,
            channel: 0,
            gain,
            bias_tee,
        };
        let config = DeviceConfig::Soapy(soapy_config);
        Self::from_device_config(config, sample_rate)
    }

    #[cfg(feature = "airspy")]
    pub async fn from_airspy(
        device: AirspyDeviceSelector,
        sample_rate: u32,
        gain: Gain,
        bias_tee: bool,
        lna_gain: Option<u8>,
        mixer_gain: Option<u8>,
        vga_gain: Option<u8>,
    ) -> Result<AisAsyncIqSource> {
        let airspy_config = AirspyConfig {
            device,
            center_freq: AIS_FREQ,
            sample_rate,
            gain,
            bias_tee,
            packing: false,
            lna_gain,
            mixer_gain,
            vga_gain,
            gain_mode: AirspyGainMode::default(),
        };
        let source = IqAsyncSource::Airspy(AsyncAirspySdrReader::new(&airspy_config)?);
        Ok(Self::spawn(source, sample_rate))
    }

    #[cfg(feature = "hackrf")]
    pub fn from_hackrf(
        device_index: usize,
        sample_rate: u32,
        gain: Gain,
        amp_enable: bool,
        bias_tee: bool,
    ) -> impl std::future::Future<Output = Result<AisAsyncIqSource>> {
        let hackrf_config = HackRfConfig {
            device_index,
            center_freq: AIS_FREQ as u64,
            sample_rate,
            gain,
            amp_enable,
            bias_tee,
        };
        let config = DeviceConfig::HackRf(hackrf_config);
        Self::from_device_config(config, sample_rate)
    }
}

impl FuturesStream for AisAsyncIqSource {
    type Item = Result<AisDemodulatedMessage>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx)
    }
}

pub fn spawn_demodulator_task(
    source: IqAsyncSource,
    tx: mpsc::Sender<Result<AisDemodulatedMessage>>,
    sample_rate: u32,
) -> tokio::task::JoinHandle<()> {
    let (_, bias_tee) = mpsc::unbounded_channel();
    spawn_demodulator(source, tx, watch::channel(None).0, bias_tee, sample_rate)
}

fn spawn_demodulator(
    mut source: IqAsyncSource,
    tx: mpsc::Sender<Result<AisDemodulatedMessage>>,
    stats_tx: watch::Sender<Option<DemodStats>>,
    mut bias_tee: mpsc::UnboundedReceiver<BiasTeeRequest>,
    sample_rate: u32,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut pipeline = Pipeline::new(sample_rate);
        // File/stdin/TCP readers have no hardware: neither workers to join at
        // the end, nor a sample clock to compare with ours.
        let live = !matches!(
            source,
            IqAsyncSource::IqAsyncFile(_)
                | IqAsyncSource::IqAsyncZstdFile(_)
                | IqAsyncSource::IqAsyncStdin(_)
                | IqAsyncSource::IqAsyncTcp(_)
        );

        'read: loop {
            // Closing the AIS consumer must also wake an idle/stalled IQ reader.
            let chunk = tokio::select! {
                biased;
                _ = tx.closed() => break,
                Some((on, reply)) = bias_tee.recv() => {
                    let _ = reply.send(source.set_bias_tee(on));
                    continue;
                }
                chunk = source.next() => chunk,
            };
            match chunk {
                Some(Ok(samples)) => {
                    let arrival = live.then(Instant::now);
                    let (messages, stats) = pipeline.process(&samples, arrival);
                    if stats.is_some() {
                        stats_tx.send_replace(stats);
                    }
                    for msg in messages {
                        if tx.send(Ok(msg)).await.is_err() {
                            break 'read;
                        }
                    }
                }
                Some(Err(e)) => {
                    let _ = tx.send(Err(e)).await;
                    break;
                }
                None => break,
            }
        }
        if live {
            if let Err(error) = source.stop().await {
                tracing::warn!(%error, "Unable to stop IQ source cleanly");
            }
        }
    })
}

#[cfg(test)]
mod stats_tests {
    use super::*;

    #[test]
    fn statistics_account_for_every_message() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/ais_96k.bin");
        let source = IqSource::from_file(path, AIS_FREQ, 96_000, 8192, IqFormat::Cu8).unwrap();
        let mut pipeline = Pipeline::new(96_000);
        // Complete the last second with silence, to get its snapshot
        let silence = vec![Complex::new(0.0, 0.0); 8192];
        let chunks = source
            .map(|chunk| chunk.unwrap())
            .chain(std::iter::repeat_n(silence, 12));
        let (mut decoded, mut counted, mut frames) = (0, 0, 0);
        for chunk in chunks {
            let (messages, stats) = pipeline.process(&chunk, None);
            decoded += messages.len() as u64;
            if let Some(stats) = stats {
                counted += stats.messages;
                frames += stats.frames_detected;
                assert_eq!(stats.sample_deficit, None);
            }
        }
        assert_eq!(decoded, 56);
        assert_eq!(counted, decoded);
        assert!(frames >= decoded, "{frames} frames for {decoded} messages");
    }
}

#[cfg(test)]
mod shutdown_tests {
    use super::*;
    use std::time::Duration;
    use tokio::net::TcpListener;
    use tokio::time::timeout;

    #[tokio::test]
    async fn explicit_stop_joins_an_idle_iq_reader() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut source = AisAsyncIqSource::from_tcp("127.0.0.1", port, 288_000, IqFormat::Cu8)
            .await
            .unwrap();
        let (_connection, _) = listener.accept().await.unwrap();
        timeout(Duration::from_secs(2), source.stop())
            .await
            .expect("stop must wake an idle reader")
            .unwrap();
        assert!(source.handle.is_finished());
    }

    #[tokio::test]
    async fn bias_tee_requests_are_answered_without_iq_samples() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut source = AisAsyncIqSource::from_tcp("127.0.0.1", port, 288_000, IqFormat::Cu8)
            .await
            .unwrap();
        let (_connection, _) = listener.accept().await.unwrap();
        // A TCP stream has no bias tee: the refusal comes from the I/Q source
        let refused = timeout(Duration::from_secs(2), source.set_bias_tee(true))
            .await
            .expect("an idle reader must answer")
            .unwrap_err();
        assert!(refused.to_string().contains("bias tee"), "{refused}");
        source.stop().await.unwrap();
        let stopped = source.set_bias_tee(true).await.unwrap_err();
        assert!(stopped.to_string().contains("stopped"), "{stopped}");
    }

    #[tokio::test]
    async fn dropping_consumer_wakes_demodulator_without_iq_samples() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let source =
            IqAsyncSource::from_tcp("127.0.0.1", port, AIS_FREQ, 288_000, 1024, IqFormat::Cu8)
                .await
                .unwrap();
        let (_connection, _) = listener.accept().await.unwrap();
        let (tx, rx) = mpsc::channel(1);
        let handle = spawn_demodulator_task(source, tx, 288_000);
        drop(rx);
        timeout(Duration::from_secs(2), handle)
            .await
            .expect("a dropped consumer must wake an idle reader")
            .unwrap();
    }
}
