<div align="center">
  <img src="docs/images/favicon.png" alt="ship162 Logo" width="200"/>
</div>

# ship162

**ship162** receives and decodes AIS, the radio messages that ships send on 162 MHz. It is the maritime counterpart of [jet1090](https://github.com/xoolive/jet1090/) for aircraft.

It takes messages from a software-defined radio, recordings, and feeds over TCP, WebSocket or MQTT, and shows them in a real-time terminal dashboard, or writes them as JSON.

![ship162 TUI displaying real-time AIS messages](./docs/images/ship162.png)

## Installation

On Linux and macOS:

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/xoolive/ship162/releases/latest/download/ship162-installer.sh | sh
```

With Homebrew, on macOS:

```sh
brew install xoolive/homebrew/ship162
```

With Cargo:

```sh
cargo install ship162
```

See [installation](docs/install.md) for Windows, Arch Linux, SoapySDR, and the driver to release on Linux.

## Usage

```sh
# The ships around Finland, without any receiver
ship162 --interactive mqtt://

# With an RTL-SDR
ship162 --interactive rtlsdr://

# JSON output from the Norwegian Coastal Administration free feed
ship162 --verbose tcp://153.44.253.27:5631

# Share what is received with other applications, such as OpenCPN
ship162 --serve-tcp 0.0.0.0:5631 rtlsdr://
```

Options and sources can be written in a [configuration file](docs/configuration.md); [`config.toml.example`](config.toml.example) shows them all.

## Library

[`rs162`](https://docs.rs/rs162) is the decoder, a Rust library for AIS messages 1 to 27, from NMEA sentences or I/Q samples.

## Documentation

- [AIS explained](docs/ais.md): who sends what, and when
- [Sources of data](docs/sources.md): receivers, feeds, recordings
- [Terminal interface](docs/terminal.md): columns, keys
- [Output](docs/output.md): JSON format, signal quality, Redis, NMEA
- [Configuration](docs/configuration.md)
- [Library](docs/library.md)
- [Glossary](docs/glossary.md): what the acronyms mean

## License

[MIT](license.md)
