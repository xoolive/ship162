# Output

```sh
ship162 --verbose rtlsdr://                                # on the standard output
ship162 --output ais.jsonl rtlsdr://                       # at the end of a file
ship162 --redis-url redis://localhost:6379 rtlsdr://       # on Redis
ship162 --serve-tcp 0.0.0.0:5631 rtlsdr://                 # as NMEA, for other applications
```

They can be combined, also with the [terminal interface](terminal.md), except `--verbose`.

## JSON format

There is one object per line for each message. Here, a boat on the Seine in Paris:

```json
{
  "timestamp": 1798733540.091632,
  "signal_level": -31.1,
  "msg_type": 1,
  "repeat": 0,
  "mmsi": 226007250,
  "status": "Under way using engine",
  "turn": null,
  "speed": 4.4,
  "accuracy": true,
  "longitude": 2.28589,
  "latitude": 48.855295,
  "course": 45.5,
  "heading": null,
  "second": { "Second": 38 },
  "maneuver": "N/A",
  "raim": true,
  "radio": 49222,
  "mmsi_type": "Ship",
  "country": "France",
  "flag": "🇫🇷",
  "iso-3166-1": "FR",
  "metadata": [
    {
      "source": "rtlsdr://Index(0)",
      "timestamp": 1798733540.091632,
      "signal_level": -31.1,
      "snr": 8.89,
      "frequency_offset": 188.0
    }
  ]
}
```

### All messages

| Field                                        | Meaning                                                |
| -------------------------------------------- | ------------------------------------------------------ |
| `timestamp`                                  | time of reception, in seconds since 1970 (UTC)         |
| `msg_type`                                   | [type of message](ais.md#the-messages), from 1 to 27   |
| `mmsi`                                       | [identity](ais.md#the-identity-mmsi) of the sender     |
| `mmsi_type`, `country`, `flag`, `iso-3166-1` | what the MMSI tells                                    |
| `repeat`                                     | how many times the message was relayed                 |
| `signal_level`                               | [level](#signal-quality), for receivers and recordings |
| `metadata`                                   | each reception of the message, with its source         |

### Positions

| Field                   | Unit                                                      |
| ----------------------- | --------------------------------------------------------- |
| `latitude`, `longitude` | degrees                                                   |
| `speed`                 | knots                                                     |
| `course`, `heading`     | degrees from the north                                    |
| `turn`                  | degrees per minute, positive to the right; 720 means more |
| `accuracy`              | `true` when better than 10 m                              |
| `second`                | second of the minute when the position was measured       |

### Static data (type 5)

| Field                                           | Meaning                                                                              |
| ----------------------------------------------- | ------------------------------------------------------------------------------------ |
| `shipname`, `callsign`, `imo`, `ship_type`      | identity                                                                             |
| `to_bow`, `to_stern`, `to_port`, `to_starboard` | metres from the antenna to each side: add them by pairs for the length and the width |
| `draught`                                       | metres                                                                               |
| `destination`                                   | text entered by the crew                                                             |
| `month`, `day`, `hour`, `minute`                | estimated time of arrival (UTC)                                                      |

`null` means that the vessel does not give the value.

With [`jq`](https://jqlang.org), to see only the names:

```sh
ship162 --verbose mqtt:// | jq -r 'select(.msg_type == 5) | "\(.mmsi) \(.shipname)"'
```

## Signal quality

Messages from a receiver or a recording tell how well they were received:

| Field              | Meaning                                                                                                |
| ------------------ | ------------------------------------------------------------------------------------------------------ |
| `signal_level`     | mean power of the message in its channel, in dB below full scale (dBFS)                                |
| `snr`              | level above the noise of the channel, in dB; absent during the first 0.1 s                             |
| `frequency_offset` | distance from the centre of the channel, in Hz: errors of the transmitter and of the receiver together |

Compare the `snr` rather than the levels between receivers: levels depend on the gain.

!!! note "Airspy"

    Levels read 6 dB higher since desperado 0.7 (December 2026), for the same signal. The `snr` is unchanged.

## Redis

Each message is published in JSON on the topic `ship162`, or the one given by `--redis-topic`. To see them:

```sh
redis-cli subscribe ship162
```

### Statistics

For each second of signal, receivers and recordings also publish statistics on the topic followed by `:sensors`, such as `ship162:sensors`:

```json
{"source": "rtlsdr://Index(0)", "demod": {"input_level": -28.45, "snr": 18.84, "messages": 1, ...}}
```

| Field of `demod`              | Meaning                                                                |
| ----------------------------- | ---------------------------------------------------------------------- |
| `timestamp`, `duration`       | end and duration of the period, in seconds                             |
| `sample_rate`                 | nominal sample rate                                                    |
| `input_level`                 | mean power over the whole captured band (dBFS)                         |
| `clipped`                     | share of the samples at the limit of the receiver, from 0 to 1         |
| `signal`                      | `p10`, `p50`, `p90` and `max` level of the messages (dBFS)             |
| `snr`                         | median signal-to-noise ratio of the messages (dB)                      |
| `strong_signals`              | messages above -3 dBFS: if many, the gain is probably too high         |
| `frames_detected`, `messages` | messages whose beginning was found, then those decoded without error   |
| `cpu_load`                    | computing time over signal time: above 1, the computer is too slow     |
| `sample_deficit`              | receivers only: samples missing since the start                        |
| `channel_a`, `channel_b`      | `noise_floor` (dBFS), `frames_detected` and `messages` of each channel |

## NMEA for other applications

ship162 can share what it receives with applications such as [OpenCPN](https://opencpn.org), as NMEA sentences:

| Option                     |                                                         |
| -------------------------- | ------------------------------------------------------- |
| `--serve-tcp 0.0.0.0:5631` | applications connect to this port                       |
| `--serve-ws 0.0.0.0:8080`  | same, over WebSocket                                    |
| `--serve-udp 0.0.0.0:5632` | applications send any packet to this port, then receive |
| `--udp-targets host:port`  | always send to this address                             |

With `0.0.0.0`, other computers can connect too. With `127.0.0.1`, only this one.

Each sentence comes with its time. Another ship162 can read them as a [TCP source](sources.md#nmea-over-tcp):

```text
\s:1,c:1798799153*0A\!AIVDM,1,1,,A,33GRG@gP1OP:NNdKu=JHTgw<23Wk,0*37
```

Messages of Digitraffic, which have no NMEA form, are not sent.

## Deduplication

With several sources, the same message often comes more than once: from two antennas, or from two feeds which relay the same station. It is then given once, with all its receptions in `metadata`, and the earliest time.

- **Exact**: messages from receivers and NMEA feeds are the same when their bits are, within 1 second (`--deduplication`, in milliseconds).
- **Soft**: those of Digitraffic have no bits. They are the same as others when the vessel and the position are (or the content, for other types), within 3 seconds (`--soft-deduplication`).

Two messages of the same source are never merged, and doubtful ones are kept apart.

!!! note

    With several sources, messages are held for the longest of these times before they are given. `--no-deduplication` gives them all at once. A single source is never delayed.
