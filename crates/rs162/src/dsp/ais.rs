//! Automatic Identification System (AIS) Demodulation Module
//!
//! This module provides a simplified AIS (Automatic Identification System) demodulator for marine VHF signals,
//! supporting sample rates of 96kHz and 288kHz. AIS operates at 161.975 MHz (Channel A) and 162.025 MHz (Channel B),
//! transmitting data at 9600 baud using GMSK modulation. The demodulator processes IQ samples through a modular DSP pipeline,
//! including downsampling, frequency rotation, filtering, frequency correction, symbol timing recovery, and message decoding.
//!
//! Key Features:
//! - Supports both AIS channels (A and B) with independent DSP pipelines.
//! - Modular DSP blocks for downsampling, filtering, frequency correction, and symbol recovery.
//! - Symbol timing recovery using Scatter PLL and phase search demodulation.
//! - Stateful message decoding with NRZI decoding, HDLC framing, bit stuffing, and CRC validation.
//! - Extracts and validates AIS messages, providing signal quality indicators and timestamps.
//!
//! Main Types:
//! - `AisDemodulator`: The main struct encapsulating the DSP pipeline and persistent decoder state.
//! - `AisDemodulatedMessage`: Represents a decoded AIS message, including payload, signal level, channel, and timestamp.
//!
//! Usage:
//! 1. Create an `AisDemodulator` instance with the desired sample rate.
//! 2. Feed IQ samples to the `demodulate` method to extract valid AIS messages.
//!
//! This module is designed for integration into SDR (Software Defined Radio) applications and AIS receivers.
//! It assumes the presence of supporting DSP blocks (FIR, CIC, AFC, PLL, etc.) in the crate.
//!

use crate::decode::nmea::NmeaAisMessage;
use crate::dsp::stats::{dbfs, round_db, ChannelStats, ChunkReport, NoiseFloor};
use crate::dsp::*;
use crate::prelude::Message;
use deku::reader::Reader;
use deku::DekuReader;
use num_complex::Complex;
use std::collections::HashSet;
use std::hash::Hash;
use std::io::Cursor;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// AIS operates at 161.975 MHz (Channel A) and 162.025 MHz (Channel B)
/// Data rate is 9600 baud using GMSK modulation
pub const AIS_FREQ_A: f64 = 161.975e6;
pub const AIS_FREQ_B: f64 = 162.025e6;
pub const AIS_BAUD_RATE: f64 = 9600.0;

/// Standard sampling rate for simplified AIS demodulation
pub const AIS_SAMPLE_RATE_96K: u32 = 96000;
pub const AIS_SAMPLE_RATE_288K: u32 = 288000;

const MAX_AIS_LENGTH: usize = 128 * 8; // max bits in AIS message including FCS
const MIN_TRAINING_BITS: usize = 18;
/// Max payload characters per NMEA sentence, 56 being typical for AIVDM
const MAX_FRAGMENT_LENGTH: usize = 56;
const EXPECTED_CRC: u16 = 0xF0B8;

/// AIS demodulated message
#[derive(Debug, Clone)]
pub struct AisDemodulatedMessage {
    /// The decoded AIS message payload, as a vector of bytes.
    /// This excludes the FCS (Frame Check Sequence) and is the result of differential decoding.
    pub bits: Vec<u8>,
    /// The mean power of the message in its channel, in dBFS
    /// (`10 log10(I² + Q²)`, full scale at 1.0).
    pub signal_level: f32,
    /// The level above the noise floor of the channel over the last second,
    /// in dB. `None` during the first 100 ms of signal.
    pub snr: Option<f32>,
    /// The carrier's offset from the channel's centre, in Hz (transmitter and
    /// receiver errors together), estimated in steps of about 50 Hz.
    pub frequency_offset: f32,
    /// The AIS channel on which the message was received.
    /// 'A' for 161.975 MHz, 'B' for 162.025 MHz.
    pub channel: char,
    /// The timestamp (seconds since UNIX epoch) when the message was decoded.
    /// Used for time correlation and logging.
    pub timestamp: f64,
    /// The NMEA sentences generated from this AIS message.
    pub nmea_sentences: Vec<String>,
}

impl PartialEq for AisDemodulatedMessage {
    fn eq(&self, other: &Self) -> bool {
        self.bits == other.bits && self.channel == other.channel
    }
}
impl Eq for AisDemodulatedMessage {}
impl Hash for AisDemodulatedMessage {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.bits.hash(state);
        self.channel.hash(state);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Training,
    StartFlag,
    DataFcs,
}
/// Decoder state for a single channel/phase combination
#[derive(Debug, Clone)]
struct DecoderState {
    /// The current state of the decoder state machine.
    /// Can be Training (searching for preamble), StartFlag (searching for HDLC flag), or DataFcs (collecting message bits).
    state: State,
    /// The position or progress within the current state.
    /// Used to count bits or symbols for state transitions.
    position: usize,
    /// The count of consecutive '1' bits, used for bit stuffing detection in HDLC framing.
    one_seq_count: u8,
    /// The previous decoded symbol value (0 or 1), used for NRZI decoding.
    prev_d: u8,
    /// The last decoded bit value, used for detecting alternating patterns in the preamble.
    last_bit: u8,
    /// The vector of bits currently being accumulated for the message.
    /// This is cleared when a new message starts and filled until a valid message is detected.
    msg_bits: Vec<u8>,
    /// The power of the samples of the current message, one per symbol.
    powers: Vec<f32>,
    /// The carrier offset (Hz) at the same samples.
    offsets: Vec<f32>,
    /// Symbols processed since the start, to place frames in time.
    symbols_seen: u64,
}

/// One symbol out of the phase search, with what was measured at its sample
#[derive(Debug, Clone, Copy)]
struct Symbol {
    value: f32,
    power: f32,
    offset_hz: f32,
}

/// Bursts found on one channel, counted once whatever the number of timing
/// phases that see them.
#[derive(Debug, Clone, Default)]
struct FrameCounter {
    /// Sample positions of the start flags found in the current chunk
    positions: Vec<u64>,
    last: Option<u64>,
}

impl FrameCounter {
    /// Start flags closer than this (samples at 48 kHz) belong to one burst;
    /// the shortest one lasts a slot, 1280 samples
    const SPACING: u64 = 640;

    fn take(&mut self) -> u64 {
        self.positions.sort_unstable();
        let mut count = 0;
        for position in self.positions.drain(..) {
            if self
                .last
                .is_none_or(|last| position >= last + Self::SPACING)
            {
                self.last = Some(position);
                count += 1;
            }
        }
        count
    }
}

impl Default for DecoderState {
    fn default() -> Self {
        Self {
            state: State::Training,
            position: 0,
            one_seq_count: 0,
            prev_d: 0,
            last_bit: 0,
            msg_bits: Vec::with_capacity(MAX_AIS_LENGTH),
            powers: Vec::with_capacity(MAX_AIS_LENGTH),
            offsets: Vec::with_capacity(MAX_AIS_LENGTH),
            symbols_seen: 0,
        }
    }
}

/// Simplified AIS demodulator for 96kHz sample rate using modular DSP blocks.
///
/// This struct contains all DSP blocks and persistent state needed to demodulate AIS signals.
/// Each field represents a stage in the DSP pipeline or persistent state for message decoding.
///
/// **Important:** This demodulator only operates at 96 kHz. If your input samples are at a
/// different rate (288 kHz or 3 MS/s), use [`sample_rate::SampleRateAdapter`] to
/// convert them to 96 kHz first.
pub struct AisDemodulator {
    /// Frequency rotation and channel splitting.
    /// Rotates the input IQ samples to separate channels A and B (±25kHz offset).
    rotate: rotate::Rotate,
    /// CIC5 downsampler for channel A.
    /// Reduces sample rate by a factor of 2 for channel A.
    ds2a: cic5::Downsample2CIC5,
    /// CIC5 downsampler for channel B.
    /// Reduces sample rate by a factor of 2 for channel B.
    ds2b: cic5::Downsample2CIC5,
    /// CIC5 filter for channel A.
    /// Applies a 5-stage CIC filter to channel A for smoothing.
    fcic5a: cic5::FilterCIC5,
    /// CIC5 filter for channel B.
    /// Applies a 5-stage CIC filter to channel B for smoothing.
    fcic5b: cic5::FilterCIC5,
    /// Automatic frequency correction for channel A.
    /// Estimates and corrects frequency offset for channel A using squared FFT.
    cgf_a: afc::SquareFreqOffsetCorrection,
    /// Automatic frequency correction for channel B.
    /// Estimates and corrects frequency offset for channel B using squared FFT.
    cgf_b: afc::SquareFreqOffsetCorrection,
    /// Coherent FIR filter for channel A.
    /// Applies a matched FIR filter to channel A for symbol recovery.
    fc_a: fir::FilterComplex,
    /// Coherent FIR filter for channel B.
    /// Applies a matched FIR filter to channel B for symbol recovery.
    fc_b: fir::FilterComplex,
    /// Scatter PLL for channel A (timing phase distribution).
    /// Distributes samples for channel A across multiple timing phases for symbol alignment.
    s_a: scatter::ScatterPLL,
    /// Scatter PLL for channel B (timing phase distribution).
    /// Distributes samples for channel B across multiple timing phases for symbol alignment.
    s_b: scatter::ScatterPLL,
    /// Phase search demodulators for channel A (one per timing phase).
    /// Each element demodulates symbols for a specific timing phase in channel A.
    cd_ema_a: Vec<ema::PhaseSearchEMA>,
    /// Phase search demodulators for channel B (one per timing phase).
    /// Each element demodulates symbols for a specific timing phase in channel B.
    cd_ema_b: Vec<ema::PhaseSearchEMA>,

    /// Persistent decoder states for channel A (one per timing phase).
    /// Maintains state for decoding messages that span multiple symbol vectors in channel A.
    decoder_states_a: Vec<DecoderState>,
    /// Persistent decoder states for channel B (one per timing phase).
    /// Maintains state for decoding messages that span multiple symbol vectors in channel B.
    decoder_states_b: Vec<DecoderState>,

    /// Noise floors of channels A and B.
    noise: [NoiseFloor; 2],
    /// Bursts found on channels A and B.
    frames: [FrameCounter; 2],
}

impl Default for AisDemodulator {
    fn default() -> Self {
        Self::new()
    }
}

impl AisDemodulator {
    /// Create a new AIS demodulator instance for 96 kHz sample rate.
    ///
    /// Initializes all DSP blocks and persistent state required for AIS demodulation.
    ///
    /// **Note:** This demodulator only accepts 96 kHz input. Use
    /// [`sample_rate::SampleRateAdapter`] to convert from other sample rates.
    ///
    /// # Example
    ///
    /// ```
    /// use rs162::dsp::ais::AisDemodulator;
    ///
    /// let mut demod = AisDemodulator::new();
    /// // Feed 96 kHz samples to demod.demodulate()
    /// ```
    pub fn new() -> Self {
        Self {
            rotate: rotate::Rotate::new(std::f32::consts::PI * 25000.0 / 48000.0),
            ds2a: cic5::Downsample2CIC5::new(),
            ds2b: cic5::Downsample2CIC5::new(),
            fcic5a: cic5::FilterCIC5::new(),
            fcic5b: cic5::FilterCIC5::new(),
            cgf_a: afc::SquareFreqOffsetCorrection::with_params(512, 187, false),
            cgf_b: afc::SquareFreqOffsetCorrection::with_params(512, 187, false),
            fc_a: fir::FilterComplex::with_taps(fir::COHERENT_TAPS),
            fc_b: fir::FilterComplex::with_taps(fir::COHERENT_TAPS),
            s_a: scatter::ScatterPLL::new(5), // 48000 / 9600 = 5
            s_b: scatter::ScatterPLL::new(5), // 48000 / 9600 = 5
            // Initialize 5 phase search states (48kHz / 9600 baud = 5 samples per symbol)
            cd_ema_a: (0..5)
                .map(|_| ema::PhaseSearchEMA::with_params(3))
                .collect(),
            cd_ema_b: (0..5)
                .map(|_| ema::PhaseSearchEMA::with_params(3))
                .collect(),
            // Initialize decoder states for 5 phases per channel
            decoder_states_a: vec![DecoderState::default(); 5],
            decoder_states_b: vec![DecoderState::default(); 5],
            noise: Default::default(),
            frames: Default::default(),
        }
    }

    /// Demodulate a slice of IQ samples and extract AIS messages.
    ///
    /// This is the main entry point for AIS demodulation. It processes the input samples
    /// through the DSP pipeline, including frequency rotation, filtering,
    /// frequency correction, symbol timing recovery, and message decoding.
    ///
    /// **Important:** Input samples must be at 96 kHz. Use
    /// [`sample_rate::SampleRateAdapter`] to convert from other rates.
    ///
    /// Returns a set of valid AIS messages detected in the input.
    pub fn demodulate(&mut self, iq_samples: &[Complex<f32>]) -> HashSet<AisDemodulatedMessage> {
        self.demodulate_with_report(iq_samples).0
    }

    /// Demodulate as [`AisDemodulator::demodulate`] does, and report what
    /// [`stats::DemodStatsTracker`] needs.
    pub fn demodulate_with_report(
        &mut self,
        iq_samples: &[Complex<f32>],
    ) -> (HashSet<AisDemodulatedMessage>, ChunkReport) {
        if iq_samples.is_empty() {
            return (HashSet::new(), self.report(&HashSet::new()));
        }

        let mut tag = Tag::default();

        // Step 1: Rotate ±25kHz and split into channels A and B (at 96kHz)
        let (channel_a, channel_b) = self.rotate.receive_dual(iq_samples, &mut tag);

        // Step 2: Downsample to 48kHz (CIC5 by 2)
        let ds2a = self.ds2a.receive(&channel_a, &mut tag);
        let ds2b = self.ds2b.receive(&channel_b, &mut tag);

        // Step 3: Apply CIC5 filter (no downsampling, at 48kHz)
        let fcic5a = self.fcic5a.receive(&ds2a, &mut tag);
        let fcic5b = self.fcic5b.receive(&ds2b, &mut tag);

        // Step 4: Automatic Frequency Correction
        let cgf_a = self.cgf_a.receive(&fcic5a, &mut tag);
        let cgf_b = self.cgf_b.receive(&fcic5b, &mut tag);

        // Step 5: Coherent FIR filter
        let fc_a = self.fc_a.receive(&cgf_a, &mut tag);
        let fc_b = self.fc_b.receive(&cgf_b, &mut tag);

        // The timing phase that takes the first sample of this chunk
        let (first_a, first_b) = (self.s_a.next_phase(), self.s_b.next_phase());

        // Step 6: Scatter PLL - distribute across timing phases
        let s_a = self.s_a.receive_scatter(&fc_a, &mut tag);
        let s_b = self.s_b.receive_scatter(&fc_b, &mut tag);

        // Power in each channel, before the matched filter
        for (noise, samples) in self.noise.iter_mut().zip([&cgf_a, &cgf_b]) {
            for sample in samples {
                noise.push(sample.norm_sqr());
            }
        }

        let mut messages = HashSet::new();

        // Step 7: Phase Search demodulation for each timing phase
        // Step 8: Decode messages from symbols
        for (i, samples) in s_a.iter().enumerate() {
            let syms = self.cd_ema_a[i].receive(samples, &mut tag);
            let syms = measure(&syms, &cgf_a, (i + 5 - first_a) % 5, &self.cgf_a);
            messages.extend(self.decode_ais_message_stateful(&syms, 'A', i));
        }

        for (i, samples) in s_b.iter().enumerate() {
            let syms = self.cd_ema_b[i].receive(samples, &mut tag);
            let syms = measure(&syms, &cgf_b, (i + 5 - first_b) % 5, &self.cgf_b);
            messages.extend(self.decode_ais_message_stateful(&syms, 'B', i));
        }

        let report = self.report(&messages);
        (messages, report)
    }

    fn report(&mut self, messages: &HashSet<AisDemodulatedMessage>) -> ChunkReport {
        let mut channels = [ChannelStats::default(); 2];
        for (index, name) in ['A', 'B'].into_iter().enumerate() {
            channels[index] = ChannelStats {
                noise_floor: self.noise[index].power().map(|p| round_db(dbfs(p))),
                frames_detected: self.frames[index].take(),
                messages: messages.iter().filter(|m| m.channel == name).count() as u64,
            };
        }
        ChunkReport {
            messages: messages.iter().map(|m| (m.signal_level, m.snr)).collect(),
            channels,
        }
    }

    /// Stateful AIS message decoder for a single channel and timing phase.
    ///
    /// Processes a slice of demodulated symbols, updating the persistent decoder state.
    /// Handles NRZI decoding, HDLC framing, bit stuffing, and CRC validation.
    /// Returns a vector of valid AIS messages detected in the symbol stream.
    fn decode_ais_message_stateful(
        &mut self,
        symbols: &[Symbol],
        channel: char,
        index: usize,
    ) -> Vec<AisDemodulatedMessage> {
        let mut accumulator = vec![];
        let (decoder_state, noise, frames) = match channel {
            'A' => (
                &mut self.decoder_states_a[index],
                &self.noise[0],
                &mut self.frames[0],
            ),
            'B' => (
                &mut self.decoder_states_b[index],
                &self.noise[1],
                &mut self.frames[1],
            ),
            _ => panic!("Invalid channel"),
        };

        if symbols.is_empty() {
            return accumulator;
        }

        // Initialize prev_d from first symbol if this is the first call
        if decoder_state.state == State::Training && decoder_state.position == 0 {
            if let Some(&first) = symbols.first() {
                decoder_state.prev_d = if first.value > 0.0 { 1 } else { 0 };
            }
        }

        for &s in symbols.iter() {
            decoder_state.symbols_seen += 1;
            let d: u8 = if s.value > 0.0 { 1 } else { 0 };

            // NRZI decode: transition = 0, no transition = 1
            let bit: u8 = if d == decoder_state.prev_d { 1 } else { 0 };
            decoder_state.prev_d = d;

            match decoder_state.state {
                State::Training => {
                    // Look for alternating pattern (preamble)
                    if bit != decoder_state.last_bit {
                        decoder_state.position += 1;
                    } else if decoder_state.position > MIN_TRAINING_BITS {
                        decoder_state.state = State::StartFlag;
                        decoder_state.position = if bit == 1 { 3 } else { 1 };
                    } else {
                        decoder_state.position = 0;
                    }
                }

                State::StartFlag => {
                    if decoder_state.position == 7 {
                        if bit == 0 {
                            decoder_state.state = State::DataFcs;
                            decoder_state.msg_bits.clear();
                            decoder_state.one_seq_count = 0;
                            decoder_state.position = 0;
                            decoder_state.powers.clear();
                            decoder_state.offsets.clear();
                            frames
                                .positions
                                .push(decoder_state.symbols_seen * 5 + index as u64);
                        } else {
                            decoder_state.state = State::Training;
                            decoder_state.position = 0;
                        }
                    } else if bit == 1 {
                        decoder_state.position += 1;
                    } else {
                        decoder_state.state = State::Training;
                        decoder_state.position = 0;
                    }
                }

                State::DataFcs => {
                    decoder_state.msg_bits.push(bit);
                    decoder_state.position += 1;
                    decoder_state.powers.push(s.power);
                    decoder_state.offsets.push(s.offset_hz);

                    if bit == 1 {
                        if decoder_state.one_seq_count == 5 {
                            // End of message detected
                            // Remove flag bits
                            for _ in 1..=7 {
                                if !decoder_state.msg_bits.is_empty() {
                                    decoder_state.msg_bits.pop();
                                }
                            }

                            let bytes = Self::pack_bits_to_bytes_lsb(&decoder_state.msg_bits);

                            if bytes.len() >= 3 {
                                let calc_crc = Self::crc16(&bytes);
                                if calc_crc == EXPECTED_CRC {
                                    // Symbols come out a few samples late: the
                                    // power at the end flag may be past the burst.
                                    let powers = &decoder_state.powers;
                                    let powers = &powers[..powers.len() - 7];
                                    let level =
                                        dbfs(powers.iter().sum::<f32>() / powers.len() as f32);
                                    let snr = noise.power().map(|n| round_db(level - dbfs(n)));
                                    let offsets = &mut decoder_state.offsets;
                                    let middle = offsets.len() / 2;
                                    let frequency_offset = offsets
                                        .select_nth_unstable_by(middle, f32::total_cmp)
                                        .1
                                        .round();

                                    let data = &bytes[..bytes.len() - 2];
                                    let rxtime = SystemTime::now()
                                        .duration_since(UNIX_EPOCH)
                                        .unwrap()
                                        .as_secs_f64();
                                    let msg = AisDemodulatedMessage {
                                        bits: data.to_vec(),
                                        signal_level: round_db(level),
                                        snr,
                                        frequency_offset,
                                        channel,
                                        timestamp: rxtime,
                                        nmea_sentences: vec![],
                                    };
                                    if msg.validate() {
                                        accumulator.push(msg);
                                    }
                                }
                            }

                            decoder_state.state = State::Training;
                            decoder_state.position = 0;
                        } else {
                            decoder_state.one_seq_count += 1;
                        }
                    } else {
                        if decoder_state.one_seq_count == 5 {
                            // Remove stuffed zero
                            if !decoder_state.msg_bits.is_empty() {
                                decoder_state.msg_bits.pop();
                                decoder_state.position -= 1;
                            }
                        }
                        decoder_state.one_seq_count = 0;
                    }

                    // Prevent runaway messages
                    if decoder_state.msg_bits.len() >= MAX_AIS_LENGTH {
                        decoder_state.state = State::Training;
                        decoder_state.position = 0;
                        decoder_state.one_seq_count = 0;
                        decoder_state.msg_bits.clear();
                    }
                }
            }

            decoder_state.last_bit = bit;
        }

        accumulator
    }

    /// Compute CRC-16 for AIS message validation.
    ///
    /// Calculates the CRC-16 checksum over the provided data using the AIS polynomial.
    /// Used to validate message integrity after decoding.
    fn crc16(data: &[u8]) -> u16 {
        let mut crc: u16 = 0xFFFF;
        let poly: u16 = 0x8408;
        for &byte in data {
            let mut b = byte;
            for _ in 0..8 {
                let mix = (crc ^ (b as u16)) & 0x01;
                crc >>= 1;
                if mix != 0 {
                    crc ^= poly;
                }
                b >>= 1;
            }
        }
        crc
    }

    /// Pack a slice of bits (LSB-first) into a vector of bytes.
    ///
    /// Converts a vector of bits (u8, 0 or 1) into bytes, with the least significant bit first.
    /// Used for assembling the decoded AIS message payload.
    fn pack_bits_to_bytes_lsb(bits: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(bits.len().div_ceil(8));

        for chunk in bits.chunks(8) {
            let mut byte = 0u8;
            for (i, &bit) in chunk.iter().enumerate() {
                if bit != 0 {
                    byte |= 1 << i; // LSB-first
                }
            }
            bytes.push(byte);
        }

        bytes
    }
}

impl AisDemodulatedMessage {
    /// Validate the AIS message structure and content.
    ///
    /// Checks the message type, length, and numeric sender MMSI range. A valid
    /// frame CRC does not guarantee a semantically valid AIS identity. Leading
    /// zeroes in coast/group identities are valid; country lookup is not required.
    /// Returns true if the message is valid and can be processed further.
    pub fn validate(&self) -> bool {
        // Message length in bits (excluding FCS)
        let bit_len = self.bits.len() * 8;

        // The common header contains 6 type bits, 2 repeat bits and a 30-bit MMSI.
        if bit_len < 38 {
            return false;
        }
        let mmsi =
            u32::from_be_bytes([self.bits[1], self.bits[2], self.bits[3], self.bits[4]]) >> 2;
        if !(1..=999_999_999).contains(&mmsi) {
            return false;
        }

        // Message type: first 6 bits (MSB first in first byte)
        let msg_type = (self.bits[0] >> 2) & 0x3F;

        if !(1..=27).contains(&msg_type) {
            return false;
        }

        // Minimum lengths for each type
        const ML: [usize; 27] = [
            149, 149, 149, 168, 418, 88, 72, 56, 168, 70, 168, 72, 40, 40, 88, 92, 80, 168, 312,
            70, 271, 145, 154, 160, 72, 60, 96,
        ];

        bit_len >= ML[msg_type as usize - 1]
    }

    /// Convert an AIS demodulated message to one or more NMEA sentences (AIVDM), fragmenting if needed.
    ///
    /// Fragmented messages take successive sequential message identifiers (0 to
    /// 9), so that receivers do not mix the fragments of different messages.
    pub fn encode_nmea(&self) -> Self {
        static NEXT_ID: AtomicU8 = AtomicU8::new(0);
        // Only fragmented messages use up an identifier
        let id = if self.bits.len() * 8 > MAX_FRAGMENT_LENGTH * 6 {
            NEXT_ID.fetch_add(1, Ordering::Relaxed) % 10
        } else {
            0
        };
        self.encode_nmea_with_id(id)
    }

    fn encode_nmea_with_id(&self, message_id: u8) -> Self {
        // 1. Encode bits to AIS 6-bit ASCII
        let payload = encode_ais_6bit_ascii(&self.bits);

        // 2. Fragment payload
        let max_payload_len = MAX_FRAGMENT_LENGTH;
        let mut sentences = Vec::new();
        let total_fragments = payload.len().div_ceil(max_payload_len) as u8;

        for i in 0..total_fragments {
            let start = (i as usize) * max_payload_len;
            let end = ((i as usize + 1) * max_payload_len).min(payload.len());
            let frag_payload = &payload[start..end];

            // Fill bits: only for last fragment
            let fill_bits = if i == total_fragments - 1 {
                let total_bits = self.bits.len() * 8;
                (6 - (total_bits % 6)) % 6
            } else {
                0
            };

            // Build NmeaAisMessage
            let nmea_msg = NmeaAisMessage {
                message_type: "AIVDM".to_string(),
                fragment_count: total_fragments,
                fragment_number: i + 1,
                message_id: if total_fragments > 1 {
                    Some(message_id.to_string())
                } else {
                    None
                },
                channel: self.channel,
                payload: frag_payload.to_string(),
                fill_bits: fill_bits as u8,
                checksum: 0, // Will be computed below
            };

            // Serialize to NMEA sentence
            let fields = [
                nmea_msg.message_type.clone(),
                nmea_msg.fragment_count.to_string(),
                nmea_msg.fragment_number.to_string(),
                nmea_msg.message_id.clone().unwrap_or_default(),
                nmea_msg.channel.to_string(),
                nmea_msg.payload.clone(),
                nmea_msg.fill_bits.to_string(),
            ];
            let data_part = fields.join(",");
            let checksum = data_part.bytes().fold(0u8, |acc, b| acc ^ b);
            let sentence = format!("!{}*{:02X}", data_part, checksum);

            sentences.push(sentence);
        }
        Self {
            bits: self.bits.clone(),
            signal_level: self.signal_level,
            snr: self.snr,
            frequency_offset: self.frequency_offset,
            channel: self.channel,
            timestamp: self.timestamp,
            nmea_sentences: sentences,
        }
    }

    pub fn decode(&self) -> Option<Message> {
        // Only the common 38-bit header is universal. Some complete messages
        // (e.g. type 20) are shorter than 14 bytes; the typed reader validates
        // the fields required by each message type.
        if self.bits.len() < 5 {
            return None;
        }
        let cursor = Cursor::new(&self.bits);
        let mut reader = Reader::new(cursor);
        Message::from_reader_with_ctx(&mut reader, ()).ok()
    }
}

/// Pair the symbols of one timing phase with the power and carrier offset at
/// their samples, `first` being the phase's first sample in the chunk.
fn measure(
    symbols: &[f32],
    samples: &[Complex<f32>],
    first: usize,
    afc: &afc::SquareFreqOffsetCorrection,
) -> Vec<Symbol> {
    symbols
        .iter()
        .zip(samples.iter().enumerate().skip(first).step_by(5))
        .map(|(&value, (position, sample))| Symbol {
            value,
            power: sample.norm_sqr(),
            offset_hz: afc.offset_hz(position),
        })
        .collect()
}

/// Encode binary payload as AIS 6-bit ASCII string (MSB-first, matching NMEA standard)
fn encode_ais_6bit_ascii(bytes: &[u8]) -> String {
    let mut result = String::new();
    let mut bit_buffer = 0u32;
    let mut bits_in_buffer = 0;

    for &byte in bytes {
        // Add byte to buffer (MSB-first)
        bit_buffer = (bit_buffer << 8) | (byte as u32);
        bits_in_buffer += 8;

        // Extract 6-bit groups while we have enough bits
        while bits_in_buffer >= 6 {
            let six_bit_val = ((bit_buffer >> (bits_in_buffer - 6)) & 0x3F) as u8;
            result.push(ais_6bit_to_char(six_bit_val));
            bits_in_buffer -= 6;
        }
    }

    // Handle remaining bits (pad with zeros if needed)
    if bits_in_buffer > 0 {
        let six_bit_val = ((bit_buffer << (6 - bits_in_buffer)) & 0x3F) as u8;
        result.push(ais_6bit_to_char(six_bit_val));
    }

    result
}

fn ais_6bit_to_char(val: u8) -> char {
    match val {
        0..=39 => (val + 48) as char,
        40..=63 => (val + 56) as char,
        _ => '?',
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::{Message, MessageAssembler};

    use super::*;

    fn message_with_mmsi(mmsi: u32) -> AisDemodulatedMessage {
        let mut bits = vec![0; 21];
        bits[0] = 1 << 2; // A complete type-1 position report.
        bits[1..5].copy_from_slice(&(mmsi << 2).to_be_bytes());
        AisDemodulatedMessage {
            bits,
            signal_level: 1.0,
            snr: None,
            frequency_offset: 0.0,
            channel: 'A',
            timestamp: 0.0,
            nmea_sentences: vec![],
        }
    }

    #[test]
    fn validates_numeric_identity_without_country_or_station_type_policy() {
        for mmsi in [1, 2_270_001, 4_128_215, 477_996_922, 999_999_999] {
            assert!(
                message_with_mmsi(mmsi).validate(),
                "rejected numeric MMSI {mmsi}"
            );
        }
        for mmsi in [0, 1_000_000_000, 0x3fff_ffff] {
            assert!(
                !message_with_mmsi(mmsi).validate(),
                "accepted invalid MMSI {mmsi}"
            );
        }
        for length in 0..5 {
            let mut message = message_with_mmsi(477_996_922);
            message.bits.truncate(length);
            assert!(!message.validate());
        }
    }

    fn decode_wire_frame(frame: &[u8]) -> Vec<AisDemodulatedMessage> {
        // Enter after the start flag: exercise de-stuffing, CRC and semantic
        // validation without relying on hardware, sample timing or RF fixtures.
        let mut demodulator = AisDemodulator::new();
        demodulator.decoder_states_a[0].state = State::DataFcs;
        demodulator.decoder_states_a[0].prev_d = 0;
        let mut bits = Vec::new();
        let mut ones = 0;
        for byte in frame {
            for shift in 0..8 {
                let bit = (byte >> shift) & 1;
                bits.push(bit);
                ones = if bit == 1 { ones + 1 } else { 0 };
                if ones == 5 {
                    bits.push(0);
                    ones = 0;
                }
            }
        }
        bits.extend([0, 1, 1, 1, 1, 1, 1, 0]); // HDLC end flag.
        let mut level = 0_u8;
        let symbols = bits
            .into_iter()
            .map(|bit| {
                if bit == 0 {
                    level ^= 1;
                }
                Symbol {
                    value: if level == 1 { 1.0 } else { -1.0 },
                    power: 0.01,
                    offset_hz: 0.0,
                }
            })
            .collect::<Vec<_>>();
        demodulator.decode_ais_message_stateful(&symbols, 'A', 0)
    }

    #[test]
    fn rejects_crc_valid_all_ones_mmsi_from_reported_capture() {
        let frame = [
            0x04, 0xff, 0xff, 0xff, 0xff, 0xc0, 0x3f, 0xf0, 0x04, 0x93, 0xe1, 0xad, 0x9c, 0x18,
            0x3e, 0x13, 0xb4, 0x24, 0xc1, 0x02, 0xc3, 0xfa, 0x08,
        ];
        assert_eq!(AisDemodulator::crc16(&frame), EXPECTED_CRC);
        assert!(decode_wire_frame(&frame).is_empty());
    }

    #[test]
    fn preserves_valid_frames_and_still_rejects_bad_crc() {
        let message = message_with_mmsi(477_996_922);
        let mut frame = message.bits.clone();
        let fcs = !AisDemodulator::crc16(&frame);
        frame.extend_from_slice(&fcs.to_le_bytes());
        let decoded = decode_wire_frame(&frame);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].bits, message.bits);
        assert_eq!(decoded[0].signal_level, -20.0);
        assert_eq!(decoded[0].snr, None); // No noise measured yet.
        *frame.last_mut().unwrap() ^= 1;
        assert!(decode_wire_frame(&frame).is_empty());
    }

    #[test]
    fn short_type20_frame_preserves_its_leading_zero_coast_identity() {
        let message = AisDemodulatedMessage {
            bits: vec![
                0x50, 0x00, 0xfb, 0xf7, 0x5c, 0x25, 0x01, 0xeb, 0xb8, 0xf6, 0x87, 0xae, 0xe0,
            ],
            signal_level: 1.0,
            snr: None,
            frequency_offset: 0.0,
            channel: 'B',
            timestamp: 0.0,
            nmea_sentences: vec![],
        };
        assert!(message.validate());
        let decoded = message
            .decode()
            .expect("valid short AIS messages must not be discarded");
        assert_eq!(decoded.mmsi(), 4_128_215); // 004128215, not a seven-digit ship MMSI.
        let Message::DataLinkManagementMessage(slots) = decoded else {
            panic!("expected a type-20 message");
        };
        assert_eq!(
            (
                slots.offset1,
                slots.number1,
                slots.timeout1,
                slots.increment1
            ),
            (592, 1, 7, 750)
        );
        assert_eq!(
            (
                slots.offset2,
                slots.number2,
                slots.timeout2,
                slots.increment2
            ),
            (Some(986), Some(1), Some(7), Some(750))
        );
        assert_eq!(slots.offset3, None);
        assert_eq!(slots.offset4, None);
    }

    #[test]
    fn test_encode_nmea() {
        // Example AIS message bits (each u8 is a byte, as produced by pack_bits_to_bytes_lsb)
        let bits = vec![
            20, 58, 86, 192, 110, 0, 0, 0, 1, 1, 96, 231, 124, 181, 32, 20, 212, 6, 3, 21, 20, 115,
            192, 0, 0, 0, 0, 0, 0, 99, 3, 4, 70, 15, 192, 24, 240, 0, 193, 96, 32, 21, 146, 20, 0,
            0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let msg = AisDemodulatedMessage {
            bits: bits.clone(),
            signal_level: 42.0,
            snr: None,
            frequency_offset: 0.0,
            channel: 'B',
            timestamp: 1_700_000_000.0,
            nmea_sentences: vec![],
        };

        // Validate message structure
        assert!(msg.validate(), "AIS message should be valid");

        // Convert to NMEA sentences
        let nmea_encoded = msg.encode_nmea_with_id(1);
        assert!(
            !nmea_encoded.nmea_sentences.is_empty(),
            "Should produce at least one NMEA sentence"
        );

        // Check sentence contents
        assert_eq!(
            nmea_encoded.nmea_sentences[0],
            "!AIVDM,2,1,1,B,53aFh6p000010F3WO;DP5=@60iDDLt000000001S0hA63t0Ht031H20E,0*7F"
        );
        assert_eq!(
            nmea_encoded.nmea_sentences[1],
            "!AIVDM,2,2,1,B,TQ@000000000000,2*53"
        );

        let sentence_refs: Vec<&str> = nmea_encoded
            .nmea_sentences
            .iter()
            .map(|s| s.as_str())
            .collect();
        let message = Message::from_nmea(&sentence_refs).unwrap();

        if let Message::StaticAndVoyageData(msg) = message {
            assert_eq!(msg.mmsi, 244690971);
            assert_eq!(msg.destination, "LE HAVRE");
            assert_eq!(msg.shipname, "HASTA LUEGO");
            assert_eq!(msg.callsign, "PE 9725");
        } else {
            panic!("Decoded message is not StaticAndVoyageData");
        }
    }

    #[test]
    fn interleaved_fragments_of_two_messages_are_not_mixed() {
        let messages = [244_690_971_u32, 477_996_922].map(|mmsi| {
            let mut message = message_with_mmsi(mmsi);
            message.bits.resize(53, 0);
            message.bits[0] = 5 << 2;
            message
        });
        let [first, second] = messages.each_ref().map(|m| m.encode_nmea().nmea_sentences);
        assert_eq!((first.len(), second.len()), (2, 2));
        let mut assembler = MessageAssembler::new();
        let mut received = Vec::new();
        for sentence in [&first[0], &second[0], &first[1], &second[1]] {
            let fragment = NmeaAisMessage::parse(sentence).unwrap();
            received.extend(assembler.add_fragment(fragment).unwrap());
        }
        assert_eq!(received.len(), 2);
        for (bits, message) in received.iter().zip(&messages) {
            assert_eq!(bits[..53], message.bits[..]);
        }
    }

    /// The bits of a burst on air: training sequence, flag, stuffed frame, flag
    fn burst_bits(message: &AisDemodulatedMessage) -> Vec<u8> {
        let mut frame = message.bits.clone();
        let fcs = !AisDemodulator::crc16(&frame);
        frame.extend_from_slice(&fcs.to_le_bytes());
        let mut bits: Vec<u8> = (0..32).map(|i| i % 2).collect();
        bits.extend([0, 1, 1, 1, 1, 1, 1, 0]);
        let mut ones = 0;
        for byte in frame {
            for shift in 0..8 {
                let bit = (byte >> shift) & 1;
                bits.push(bit);
                ones = if bit == 1 { ones + 1 } else { 0 };
                if ones == 5 {
                    bits.push(0);
                    ones = 0;
                }
            }
        }
        bits.extend([0, 1, 1, 1, 1, 1, 1, 0]);
        bits
    }

    /// Add an MSK burst at 96 kHz to `iq`
    fn transmit(
        iq: &mut [Complex<f32>],
        start: usize,
        message: &AisDemodulatedMessage,
        carrier_hz: f64,
        amplitude: f32,
    ) {
        let (mut nrzi, mut phase) = (1.0, 0.0);
        let mut position = start;
        for bit in burst_bits(message) {
            if bit == 0 {
                nrzi = -nrzi;
            }
            for _ in 0..10 {
                let frequency = carrier_hz + nrzi * 2400.0;
                phase += std::f64::consts::TAU * frequency / 96_000.0;
                iq[position] += Complex::from_polar(amplitude, phase as f32);
                position += 1;
            }
        }
    }

    #[test]
    fn levels_are_measured_per_message_and_per_channel() {
        // White noise of known power over 96 kHz, from a linear congruential
        // generator: no dependency, and the same signal at each run.
        let mut seed = 1_u32;
        let mut uniform = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 23) as f32 - 1.0
        };
        let mut iq: Vec<Complex<f32>> = (0..96_000)
            .map(|_| Complex::new(uniform(), uniform()) * 0.002)
            .collect();
        let loud = message_with_mmsi(477_996_922);
        let mut faint = message_with_mmsi(244_690_971);
        faint.channel = 'B';
        // Overlapping bursts, 20 dB apart, off their channels' centres
        transmit(&mut iq, 40_000, &loud, -25_000.0 + 400.0, 0.5);
        transmit(&mut iq, 40_300, &faint, 25_000.0 - 300.0, 0.05);

        let mut demodulator = AisDemodulator::new();
        let mut messages = Vec::new();
        let mut frames = [0; 2];
        for chunk in iq.chunks(2731) {
            let (found, report) = demodulator.demodulate_with_report(chunk);
            messages.extend(found);
            for (total, channel) in frames.iter_mut().zip(report.channels) {
                *total += channel.frames_detected;
            }
        }
        assert_eq!(frames, [1, 1]);
        for (sent, level, offset) in [(&loud, -6.0, 400.0), (&faint, -26.0, -300.0)] {
            let received = messages
                .iter()
                .find(|m| m.bits == sent.bits)
                .expect("the burst should be decoded");
            assert_eq!(received.channel, sent.channel);
            assert!(
                (received.signal_level - level).abs() < 1.5,
                "level {} instead of {level}",
                received.signal_level
            );
            assert!(
                (received.frequency_offset - offset).abs() < 60.0,
                "offset {} instead of {offset}",
                received.frequency_offset
            );
        }
        let snr = |sent: &AisDemodulatedMessage| {
            messages
                .iter()
                .find(|m| m.bits == sent.bits)
                .and_then(|m| m.snr)
                .unwrap()
        };
        assert!((snr(&loud) - snr(&faint) - 20.0).abs() < 2.0);
    }
}
