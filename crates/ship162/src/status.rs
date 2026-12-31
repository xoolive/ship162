use std::{
    borrow::Cow,
    fmt,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
    time::Duration,
};

use rs162::dsp::stats::DemodStats;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc::UnboundedSender, watch};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "f64", into = "f64")]
pub struct RetryDelay(Duration);

impl RetryDelay {
    const DEFAULT: Self = Self(Duration::from_secs(5));

    pub(crate) const fn duration(self) -> Duration {
        self.0
    }
}

impl TryFrom<f64> for RetryDelay {
    type Error = &'static str;

    fn try_from(seconds: f64) -> Result<Self, Self::Error> {
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err("retry delay must be finite and greater than zero");
        }

        let duration =
            Duration::try_from_secs_f64(seconds).map_err(|_| "retry delay is out of range")?;
        if duration.is_zero() {
            return Err("retry delay is too small");
        }

        Ok(Self(duration))
    }
}

impl From<RetryDelay> for f64 {
    fn from(delay: RetryDelay) -> Self {
        delay.duration().as_secs_f64()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "strategy", rename_all = "snake_case")]
pub enum RetryPolicy {
    Fixed {
        #[serde(rename = "delay_seconds")]
        delay: RetryDelay,
    },
    // TODO we might want to implement exponential backoff but keeping it simple for now
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self::Fixed {
            delay: RetryDelay::DEFAULT,
        }
    }
}

impl RetryPolicy {
    fn delay(self, _attempt: u32) -> Duration {
        match self {
            Self::Fixed { delay } => delay.duration(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceId(usize);

impl SourceId {
    pub(crate) const fn from_index(index: usize) -> Self {
        Self(index + 1)
    }

    const fn get(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceStatus {
    Connecting,
    Connected,
    #[cfg(feature = "mqtt")]
    Reconnecting {
        reason: Cow<'static, str>,
    },
    Finished,
    Stopped,
    Disconnected {
        reason: Cow<'static, str>,
        retry_in: Option<Duration>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEvent {
    source_id: SourceId,
    source: Arc<str>,
    status: SourceStatus,
}

impl SourceEvent {
    pub(crate) fn connecting(source_id: SourceId, source: impl Into<Arc<str>>) -> Self {
        Self {
            source_id,
            source: source.into(),
            status: SourceStatus::Connecting,
        }
    }

    pub(crate) const fn source_id(&self) -> SourceId {
        self.source_id
    }

    pub(crate) fn source(&self) -> &str {
        &self.source
    }

    pub(crate) fn status(&self) -> &SourceStatus {
        &self.status
    }

    pub(crate) fn terminal_error(&self) -> Option<String> {
        match &self.status {
            SourceStatus::Disconnected {
                reason,
                retry_in: None,
            } => Some(format!("{}: {reason}", self.source)),
            _ => None,
        }
    }

    pub(crate) fn log(&self) {
        match &self.status {
            #[cfg(feature = "mqtt")]
            SourceStatus::Reconnecting { reason } => {
                tracing::warn!(
                    source = self.source.as_ref(),
                    reason = reason.as_ref(),
                    "source reconnecting"
                );
            }
            SourceStatus::Finished | SourceStatus::Stopped => {
                tracing::info!(source = self.source.as_ref(), status = ?self.status, "source ended");
            }
            SourceStatus::Connecting => {
                tracing::info!(
                    source_id = self.source_id.get(),
                    source = self.source.as_ref(),
                    status = "connecting",
                    "source connecting"
                );
            }
            SourceStatus::Connected => {
                tracing::info!(
                    source_id = self.source_id.get(),
                    source = self.source.as_ref(),
                    status = "connected",
                    "source connected"
                );
            }
            SourceStatus::Disconnected {
                reason,
                retry_in: Some(retry_in),
            } => {
                tracing::warn!(
                    source_id = self.source_id.get(),
                    source = self.source.as_ref(),
                    status = "disconnected",
                    reason = reason.as_ref(),
                    retry_seconds = retry_in.as_secs_f64(),
                    "source disconnected; retrying"
                );
            }
            SourceStatus::Disconnected {
                reason,
                retry_in: None,
            } => {
                tracing::warn!(
                    source_id = self.source_id.get(),
                    source = self.source.as_ref(),
                    status = "disconnected",
                    reason = reason.as_ref(),
                    "source disconnected"
                );
            }
        }
    }
}

impl fmt::Display for SourceEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.status {
            SourceStatus::Connecting => write!(f, "{}: connecting", self.source),
            SourceStatus::Connected => write!(f, "{}: connected", self.source),
            #[cfg(feature = "mqtt")]
            SourceStatus::Reconnecting { reason } => {
                write!(f, "{}: {reason}; reconnecting", self.source)
            }
            SourceStatus::Finished => write!(f, "{}: finished", self.source),
            SourceStatus::Stopped => write!(f, "{}: stopped", self.source),
            SourceStatus::Disconnected {
                reason,
                retry_in: Some(retry_in),
            } => write!(
                f,
                "{}: {reason}; retrying in {}s",
                self.source,
                retry_in.as_secs_f64()
            ),
            SourceStatus::Disconnected {
                reason,
                retry_in: None,
            } => write!(f, "{}: {reason}; disconnected", self.source),
        }
    }
}

/// Receiver statistics of an I/Q source, once per second of signal
#[derive(Debug, Clone, Serialize)]
pub struct SourceStats {
    #[serde(skip)]
    pub source_id: SourceId,
    /// The source label, as in the `metadata` of messages
    pub source: String,
    pub demod: DemodStats,
}

#[derive(Debug, Clone)]
pub struct SourceReporter {
    source_id: SourceId,
    source: Arc<str>,
    status_tx: UnboundedSender<SourceEvent>,
}

impl SourceReporter {
    pub(crate) fn new(
        source_id: SourceId,
        source: impl Into<Arc<str>>,
        status_tx: UnboundedSender<SourceEvent>,
    ) -> Self {
        Self {
            source_id,
            source: source.into(),
            status_tx,
        }
    }

    pub(crate) fn report(&self, status: SourceStatus) {
        let _ = self.status_tx.send(SourceEvent {
            source_id: self.source_id,
            source: Arc::clone(&self.source),
            status,
        });
    }
}

/// Whether the bias tee of a receiver should be on, shared by the interface and
/// the source. It survives reconnections, so that an LNA stays powered.
#[derive(Debug, Clone)]
pub struct BiasTee(watch::Sender<bool>);

impl BiasTee {
    #[cfg_attr(not(any(feature = "rtlsdr", feature = "airspy")), allow(dead_code))]
    pub(crate) fn new(on: bool) -> Self {
        Self(watch::Sender::new(on))
    }

    pub(crate) fn is_on(&self) -> bool {
        *self.0.borrow()
    }

    pub(crate) fn set(&self, on: bool) {
        self.0.send_replace(on);
    }

    pub(crate) fn subscribe(&self) -> watch::Receiver<bool> {
        self.0.subscribe()
    }
}

#[derive(Debug)]
pub struct SourceRuntime {
    reporter: SourceReporter,
    retry_policy: RetryPolicy,
    failed_attempts: AtomicU32,
    stats_tx: Option<UnboundedSender<SourceStats>>,
    bias_tee: Option<BiasTee>,
}

impl SourceRuntime {
    pub(crate) fn new(
        source_id: SourceId,
        source: impl Into<Arc<str>>,
        status_tx: UnboundedSender<SourceEvent>,
        retry_policy: RetryPolicy,
    ) -> Self {
        Self {
            reporter: SourceReporter::new(source_id, source, status_tx),
            retry_policy,
            failed_attempts: AtomicU32::new(0),
            stats_tx: None,
            bias_tee: None,
        }
    }

    /// Report the receiver statistics of an I/Q source to `stats_tx`
    pub(crate) fn with_stats(mut self, stats_tx: UnboundedSender<SourceStats>) -> Self {
        self.stats_tx = Some(stats_tx);
        self
    }

    /// Let `bias_tee` switch the bias tee of the receiver while it is running
    #[cfg_attr(not(any(feature = "rtlsdr", feature = "airspy")), allow(dead_code))]
    pub(crate) fn with_bias_tee(mut self, bias_tee: BiasTee) -> Self {
        self.bias_tee = Some(bias_tee);
        self
    }

    pub(crate) fn bias_tee(&self) -> Option<&BiasTee> {
        self.bias_tee.as_ref()
    }

    pub(crate) fn source(&self) -> &str {
        &self.reporter.source
    }

    pub(crate) fn report(&self, status: SourceStatus) {
        if matches!(&status, SourceStatus::Connected) {
            self.failed_attempts.store(0, Ordering::Relaxed);
        }
        self.reporter.report(status);
    }

    /// A reception by this source, for the message metadata
    pub(crate) fn reception(&self, timestamp: f64) -> crate::sources::Reception {
        crate::sources::Reception {
            source: self.reporter.source.to_string(),
            timestamp,
            signal_level: None,
            snr: None,
            frequency_offset: None,
            source_id: Some(self.reporter.source_id),
        }
    }

    pub(crate) fn report_stats(&self, demod: DemodStats) {
        if let Some(stats_tx) = &self.stats_tx {
            let _ = stats_tx.send(SourceStats {
                source_id: self.reporter.source_id,
                source: self.reporter.source.to_string(),
                demod,
            });
        }
    }

    pub(crate) fn next_retry_in(&self) -> Duration {
        let attempt = self.failed_attempts.fetch_add(1, Ordering::Relaxed);
        self.retry_policy.delay(attempt)
    }
}

pub(crate) trait ReconnectingSource {
    fn runtime(&self) -> &SourceRuntime;

    async fn connect_once(&self) -> anyhow::Result<()>;

    async fn run(&self) {
        loop {
            self.runtime().report(SourceStatus::Connecting);
            let reason = match self.connect_once().await {
                Ok(()) => Cow::Borrowed("connection closed"),
                Err(error) => Cow::Owned(error.to_string()),
            };
            let retry_in = self.runtime().next_retry_in();
            self.runtime().report(SourceStatus::Disconnected {
                reason,
                retry_in: Some(retry_in),
            });
            tokio::time::sleep(retry_in).await;
        }
    }
}
