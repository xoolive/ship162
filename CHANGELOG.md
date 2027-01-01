# Changelog

## [Unreleased]

## [0.4.0] - 2027-01-01

### Compatibility

- The aisstream.io source is removed: a configuration file with an `aisstream` source is rejected at startup, and builds must no longer name the `aisstream` feature.
- `signal_level` has new values: it is now in dBFS (negative), and measures the message rather than the chunk around it. Adapt any threshold.
- MQTT messages give `null` for unavailable values, and their rate of turn in degrees per minute.
- `rs162::dsp::ais::AisDemodulatedMessage` has new fields: code that builds this structure must fill them in.

### Added

- Messages from I/Q sources carry their signal-to-noise ratio (`snr`, dB) and carrier offset (`frequency_offset`, Hz) in `metadata`.
- Receiver statistics for I/Q sources, once per second of signal: input level, clipping, noise floor of each AIS channel, levels and SNR of the messages, bursts detected and messages decoded, CPU load and, for live receivers, missing samples. They are shown in the sources panel (`S`) and published to the Redis topic `<topic>:sensors`. In `rs162`: `dsp::stats`, `AisIqSource::stats` and `AisAsyncIqSource::stats`.
- Switch the bias tee of an RTL-SDR or an Airspy while receiving, in interactive mode: `B`, then the number of the receiver. The sources panel (`S`) shows its state, which is kept when the receiver is reconnected. In `rs162`: `AisAsyncIqSource::set_bias_tee`.
- Documentation site, built with Zensical from `docs/`. The readme only keeps the essentials.

### Changed

- The `mqtt` feature of `ship162` is enabled by default: `cargo install ship162` now includes the MQTT source.
- `rs162::dsp::ais::AisDemodulatedMessage` has new fields, `snr` and `frequency_offset`.
- Update Desperado and its SDR wrappers to 0.7.0.

### Removed

- The aisstream.io source: the service [closed on 31 December 2026](https://aisstream.io). Remove `aisstream` from the configuration file, and the `aisstream` feature of `ship162` and `rs162` from your builds (`rs162::sources::aisstream`).

### Fixed

- `signal_level` is now the mean power of the message in its channel, in dBFS (negative values). It was computed as `10 + log10(x)`, over the whole chunk rather than the message, and messages from channel A were given the level of channel B.
- Fragmented NMEA sentences from I/Q sources take successive message identifiers (0 to 9) instead of always 1, so that clients do not mix the fragments of different messages.
- A lost NMEA fragment no longer blocks its message identifier (later messages with another number of fragments were rejected), nor completes a later message. Fragments are assembled in order, separately for each channel.
- Document where the configuration file is read on macOS and Windows when `$XDG_CONFIG_HOME` is not set.
- `$SHIP162_CONFIG` replaces the default configuration file, which is no longer read (an invalid one prevented startup).
- MQTT messages no longer give unavailable values as real ones (course 360, speed 102.3, rate of turn -128, position 181/91, IMO number 0), and their rate of turn is in degrees per minute, as for the other sources, instead of the raw AIS indicator.
- Airspy samples were at half scale, so that clipping was hardly ever detected. Levels in dBFS (`signal_level`, `input_level`, `noise_floor`) rise by 6 dB; the SNR is unchanged.
- The bias tee of an RTL-SDR or an Airspy is turned off when ship162 ends.

## [0.3.0] - 2026-11-09

### Compatibility

- The MQTT library error API changes with the move from Paho to rumqttc; downstream callers matching `MqttError` must adapt to the new variants.
- JSON output adds reception `metadata`, and multi-source duplicates are merged by default. Use `--no-deduplication` to retain separate messages.
- Existing MQTT client-ID strings and unrecognised IQ filenames keep their previous configuration defaults.

### Changed

- Update Desperado and its SDR wrappers to 0.5.2. IQ replay now infers sample rate and format from GQRX/rtl_sdr filenames (including `.zst`), with explicit `sample_rate` and `format` overrides. Unrecognised filenames retain CU8/288 kHz defaults. Format aliases such as `U8`, `S16_LE` and `fc` are accepted; top-level sample rates also accept SI strings such as `"1.536 MHz"`. Reject recognised captures not centered on 162 MHz and unsupported SDRuno WAV containers.
- Replace the Paho C library with the pure-Rust [rumqttc](https://github.com/bytebeamio/rumqtt) client for the Digitraffic MQTT source: building with `--features mqtt` no longer needs cmake or OpenSSL. TLS uses rustls with the ring provider and the bundled Mozilla root certificates. The source keeps its behaviour: a failed first connection is reported to the caller, later disconnections are retried with a growing delay (1 to 30 s) and the subscription is renewed.
- `rs162::sources::mqtt::MqttError::Connection` now holds the error message instead of a Paho error, and a new `Address` variant reports unsupported broker URIs (`tcp://`, `mqtt://`, `ws://` and `wss://` are accepted).

### Added

- Merge receptions of the same message from several sources, in two stages: identical raw AIS bits less than `deduplication` ms apart (default 1000), and, for decoded feeds such as MQTT, the same vessel and position (or identical content) less than `soft_deduplication` ms apart (default 3000). Receptions from one source are never merged, and ambiguous ones stay separate. `--no-deduplication` disables it; a single source is never delayed.
- Every JSON message now has a `metadata` list with each reception's source label, timestamp and signal level.
- Connect the MQTT source through an HTTP `CONNECT` proxy when `https_proxy` (or `http_proxy`, `all_proxy`) is set, honouring `no_proxy`, with Basic credentials from the proxy URL. New `rs162::sources::proxy` module.
- Send a `Digitraffic-User` header, as Digitraffic asks of its clients.
- Include MQTT support in prebuilt release binaries, now that it has no C build dependencies.
- Add an [aisstream.io](https://aisstream.io) source (`aisstream` feature, enabled by default): subscribe to one or more bounding boxes with optional MMSI and message type filters, and convert position (types 1–3, 18, 19) and static (types 5, 24) reports to AIS messages. The API key is given by `key` or `key_file` (exclusive), or else by `AISSTREAM_API_KEY`, and is never printed. The connection negotiates `permessage-deflate` compression.
- Open aisstream.io and `ws://` WebSocket connections through the same HTTP `CONNECT` proxy settings.
- Configure the aisstream.io endpoint with `url` (default `wss://stream.aisstream.io/v0/stream`).
- Configure the MQTT broker, topic and client ID: `mqtt = { url, topic, client_id }`, all optional (Digitraffic, `vessels-v2/#` and a random `ship162-` ID by default), or `mqtt://?url=…&topic=…&client_id=…` on the command line. `mqtt = "<client id>"` keeps working. The source label now shows the broker URL.

## [0.2.1] - 2026-10-25

### Changed

- Deserialize source configuration through typed, Serde-derived raw inputs and `TryFrom` validation, preserving supported formats and strict field checks while improving diagnostics.

### Fixed

- Avoid repeating the underlying SoapySDR/driver error in the sources panel.
- Accept nested RTL-SDR sample rates and structured SoapySDR `{ args, sample_rate }` tables (with their respective features), alongside canonical source-level settings; reject conflicting rates explicitly.
- Preserve source and field details in TOML configuration errors, and name disabled backend features instead of reporting a generic untagged-enum failure.
- Add configuration-loading regressions for mixed TCP/MQTT/WebSocket/RTL inputs, structured SoapySDR settings, and builds without optional backend support.

## [0.2.0] - 2026-10-24

Changes since [v0.1.5](https://github.com/xoolive/ship162/releases/tag/v0.1.5).

### Added

- Supervise live RTL-SDR, Airspy, HackRF and Soapy IQ sources: reconnect after failures with a five-second retry delay, stopping and joining the previous reader first.
- Report source connection, reconnection, failure, completion and shutdown states. Register every configured source before rendering, including quiet MQTT receivers.
- Add Jet1090-style TUI source indicators (`● ○ ↻ ✕`), a source-details panel (`S`), centered contextual controls and top-of-list navigation.
- Add a warnings/errors window (`E`), unread-error badge, bounded diagnostic history and grouping of repeated events. Retained diagnostics are printed to stderr after restoring the terminal on quit.
- Configure fixed-delay reconnect policies for TCP and WebSocket sources through TOML `retry` settings.
- Track MQTT connection and reconnection callbacks independently of incoming AIS messages.
- Add CI checks for isolated feature configurations and regressions covering source shutdown, finite-file CLI behavior, MQTT lifecycle, AIS validation and TUI rendering/navigation.

### Fixed

- Reject zero and out-of-range sender MMSIs in CRC-valid IQ frames. Check numeric bounds before MMSI metadata lookup without filtering on country tables or coordinates.
- Decode valid AIS messages shorter than 14 bytes, including type-20 coast-station reports with leading-zero identities.
- Read optional type-20 slot-reservation fields in big-endian order.
- Stop and join IQ demodulators on shutdown, including idle readers and headless SIGINT/SIGTERM/SIGHUP handling.
- Propagate IQ read errors, terminate after all finite sources finish, and return failure for missing or truncated recordings.
- Observe source-task failures and abort timed-out tasks instead of silently detaching them.
- Reject invalid IQ sample rates and Airspy serials before starting readers.
- Restore the terminal on finite-source completion and UI failure; allow quit to interrupt Redis retry waits.
- Keep diagnostics separate from JSON output and TUI stdout. Reject conflicting interactive/verbose/stdout-log combinations and report config/log-file failures with context.
- Ignore the expected `vessels-v2/status` MQTT service topic without suppressing malformed AIS payloads or unknown-topic errors.
- Fix HackRF-only builds and skip RTL-SDR examples when that feature is disabled.
- Replace the SSH recursion macro with an explicitly boxed recursive call, avoiding Clippy 1.99's generated `double_must_use` error.

### Changed

- Upgrade Desperado and its RTL-SDR/Airspy/HackRF drivers from the 0.4 series to 0.5.1.
- Use protocol-specific source configuration types, clearer parsing errors and explicit disabled-feature diagnostics. Unknown TOML source fields are rejected rather than silently ignored.
- Render TUI snapshots without holding the shared state lock during terminal I/O.
- Refresh dependencies, including dirs 7, tokio-tungstenite 0.30, ratatui, Redis, Tokio, Clap, serde and thiserror; update GitHub Actions dependencies.
- Update the transitive spin dependency to 0.9.9, replacing the yanked 0.9.8 package.

### Compatibility and known limitations

- `--interactive` and `--verbose` cannot be combined. `--log-file -` cannot be combined with either mode because stdout belongs to the TUI or JSON stream.
- Source TOML is validated more strictly. Use `retry = { strategy = "fixed", delay_seconds = 5 }` for configurable TCP/WebSocket retry delays.
- IQ file input remains raw CU8 at 288 kHz. Configurable capture metadata/format and WAV-IQ integration are separate follow-ups.
- MQTT remains Digitraffic-specific: the legacy `mqtt` string is passed as a client ID, not used to select a custom broker/topic ([#65](https://github.com/xoolive/ship162/issues/65)). MQTT still requires a source build with `--features mqtt`; prebuilt binaries do not include it.
- Some SDR URI selectors/query settings remain incomplete; prefer explicit TOML device/settings configuration until the shared-source migration.
- Builds and file/mock-based tests cover the supported targets, but physical USB unplug/replug and hardware current-draw checks were not performed for these changes.

## v0.1.5 — 2026-06-12

Previous published release. Earlier release notes are available in the [GitHub release history](https://github.com/xoolive/ship162/releases).

[0.2.0]: https://github.com/xoolive/ship162/compare/v0.1.5...v0.2.0
