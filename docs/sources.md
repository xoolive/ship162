# Sources of data

A source is a receiver, a feed, or a recording. Give one or several on the command line:

```sh
ship162 --interactive rtlsdr://
ship162 --interactive rtlsdr:// tcp://153.44.253.27:5631
```

or in the [configuration file](configuration.md), where each has its `[[sources]]` section. Most settings, such as the gain, **only exist in the file**: `rtlsdr://?gain=20` ignores the gain without a word.

With several sources, a message received more than once [is shown once](output.md#deduplication).

| Source                                      | Command line       | In the file          |
| ------------------------------------------- | ------------------ | -------------------- |
| [RTL-SDR](#rtl-sdr)                         | `rtlsdr://`        | `rtlsdr = {…}`       |
| [Airspy](#airspy)                           | `airspy://`        | `airspy = {…}`       |
| [HackRF](#hackrf)                           | `hackrf://`        | `hackrf = {…}`       |
| [SoapySDR](#soapysdr)                       | `soapy://driver=…` | `soapy = "driver=…"` |
| [NMEA over TCP](#nmea-over-tcp)             | `tcp://host:port`  | `tcp = "host:port"`  |
| [NMEA over WebSocket](#nmea-over-websocket) | `ws://host:port`   | `ws = "ws://…"`      |
| [Digitraffic](#digitraffic)                 | `mqtt://`          | `[sources.mqtt]`     |
| [Recording](#recordings)                    | `file:///path`     | `iqfile = "/path"`   |

## Free feeds

| Feed                             | Source                     |                 |
| -------------------------------- | -------------------------- | --------------- |
| Norwegian Coastal Administration | `tcp://153.44.253.27:5631` | coast of Norway |
| Digitraffic                      | `mqtt://`                  | around Finland  |

!!! warning "Norwegian feed"

    In early January 2027, `153.44.253.27:5631` does not answer, although the Norwegian Coastal Administration [still lists it](https://www.kystverket.no/en/sea-transport-and-ports/ais/access-to-ais-data/). ship162 keeps trying to connect.

## Software-defined radio

ship162 tunes the receiver to 162 MHz, and resamples to what the decoder needs. All receivers have these settings:

| Setting       |                                                                       |
| ------------- | --------------------------------------------------------------------- |
| `gain`        | in dB, or `"auto"` where supported; each receiver has its own default |
| `sample_rate` | samples per second, as a number (`288000`) or a text (`"288 kHz"`)    |
| `bias_tee`    | `true` to [power an amplifier](#bias-tee)                             |

### RTL-SDR

```toml
[[sources]]
rtlsdr = { device = 0 }   # or { serial = "00000001" }
gain = 49.6               # default: the highest
sample_rate = 288000      # default
```

`manufacturer` and `product` also choose a device. An RTL-SDR is all that AIS needs.

### Airspy

```toml
[[sources]]
airspy = { device = 0 }   # or { serial = "0x0123456789ABCDEF" }
gain = 50                 # default, sensitivity from 0 to 100
sample_rate = 6000000     # default
```

`lna_gain`, `mixer_gain` and `vga_gain`, inside `airspy = {…}`, set each stage instead of `gain`.

On the command line, `airspy://1` is the second device, and `airspy://serial=0x…` chooses by serial number.

### HackRF

```toml
[[sources]]
hackrf = { device = 0, lna_gain = 40, vga_gain = 55, amp_enable = true }   # defaults
sample_rate = 288000                                                         # default
```

### SoapySDR

It gives access to other receivers, with a [feature](install.md#features) when building:

```toml
[[sources]]
soapy = "driver=airspy"
sample_rate = 3000000
gain = { LNA = 13, MIX = 3, VGA = 13 }   # by stage, or a number
```

### Sample rate

Any rate up to 12.288 MS/s is accepted. Those which cost the least are multiples of 96 kHz: 96, 192, 288, 384, 576, 768 kHz, 1.152, 1.536, 2.304, 3.072, 6.144 and 12.288 MS/s. Others are first resampled to the next one.

### Bias tee

An amplifier near the antenna (LNA) can be powered through the cable, by the _bias tee_ of the receiver:

```toml
[[sources]]
rtlsdr = { device = 0 }
bias_tee = true
```

On an RTL-SDR or an Airspy, it can also be switched while receiving, from the [terminal interface](terminal.md#bias-tee). It is turned off when ship162 ends.

!!! danger

    The bias tee puts a DC voltage on the antenna connector: turn it on only if what is connected there accepts it. It is off by default.

### Reconnection

A receiver which is missing or unplugged is opened again every 5 seconds, while the other sources go on. Only one program at a time can use a receiver.

### Adjust the reception

In the [terminal interface](terminal.md), ++s++ shows the noise of each channel, the signal-to-noise ratio and the clipped samples. The same figures, and others, [are published on Redis](output.md#statistics).

- **Clipped** samples: lower the gain.
- Many **frames** detected and few decoded: the signal is weak or disturbed. Try another place for the antenna first.

## Feeds

### NMEA over TCP

NMEA is the text format of AIS receivers, with lines beginning with `!AIVDM`:

```toml
[[sources]]
tcp = "153.44.253.27:5631"
retry = { strategy = "fixed", delay_seconds = 10 }   # optional, default: 5 s
```

### NMEA over WebSocket

```toml
[[sources]]
ws = "ws://remote-host:8080"
retry = { strategy = "fixed", delay_seconds = 10 }
```

### Through SSH

When the feed is only reachable from another machine, ship162 goes through it by itself, without `ssh`:

```toml
[[sources]]
tcp = { host = "remote-host", port = 5631, jump = "jumphost" }

[[sources]]
ws = { url = "ws://remote-host:8080", jump = "jumphost" }
```

### Digitraffic

[Digitraffic](https://www.digitraffic.fi/en/marine-traffic/) is the open data of Finland. It needs no account:

```sh
ship162 --interactive mqtt://
```

```toml
[[sources]]
[sources.mqtt]   # all optional
url = "wss://meri.digitraffic.fi/mqtt"
topic = "vessels-v2/#"
client_id = "ship162-myname"   # default: ship162- and a random suffix
```

`url` also accepts `ws://`, `mqtt://` and `tcp://`, for another broker with messages in the format of Digitraffic.

These messages are already decoded: they have no NMEA form, and are not sent by the [NMEA servers](output.md#nmea-for-other-applications).

### aisstream.io

This worldwide feed [closed on 31 December 2026](https://aisstream.io). Sources beginning with `aisstream://` do not work any more.

### Proxy

On a network which only reaches the Internet through an HTTP proxy, ship162 reads the same variables as curl:

| Variable      | Used for                            |
| ------------- | ----------------------------------- |
| `https_proxy` | Digitraffic (`wss://`)              |
| `http_proxy`  | `ws://` sources                     |
| `all_proxy`   | the sources above, when not set     |
| `no_proxy`    | hosts reached directly, with commas |

They also work in capital letters. Only `http://` proxies are supported, with a name and a password if needed: `http://user:password@proxy:3128`. TCP sources connect directly.

## Recordings

```toml
[[sources]]
iqfile = "/path/to/recording.iq"
sample_rate = "1.536 MHz"
format = "cs16"
```

Without these settings, the rate and the format are found in the names given by GQRX and rtl_sdr, such as `gqrx_20260603_083011_162000000_1536000_fc.raw`, compressed (`.zst`) or not. For other names, they are 288 kHz and `cu8`.

| Format | Also written    | Samples          |
| ------ | --------------- | ---------------- |
| `cu8`  | `U8`            | 8 bits, unsigned |
| `cs8`  | `S8`            | 8 bits, signed   |
| `cs16` | `S16`, `S16_LE` | 16 bits          |
| `cf32` | `fc`            | 32 bits, float   |

The recording must be centred on 162 MHz. WAV files are not supported. Messages are dated from the time of the replay, not of the recording.

ship162 stops when all its recordings are read, unless another source is live. A missing or truncated file gives an error at the end.
