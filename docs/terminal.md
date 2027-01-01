# Terminal interface

```sh
ship162 --interactive rtlsdr://

# Also saving what is received
ship162 --interactive --output ais.jsonl rtlsdr://
```

![ship162 in a terminal: a table of vessels around Stockholm](images/ship162.png)

Vessels with the most messages come first. The interface needs the standard output: do not redirect it, nor add `--verbose`.

## Columns

| Column                  | Meaning                                                           |
| ----------------------- | ----------------------------------------------------------------- |
| `MMSI`, flag            | [identity](ais.md#the-identity-mmsi) and country                  |
| `type`                  | type of vessel, or of station                                     |
| `callsign`, `ship name` | blank until [the vessel sends them](ais.md#when), up to 6 minutes |
| `status`                | under way, at anchor, moored…, as entered by the crew             |
| `speed`                 | over the ground, in knots                                         |
| `course`                | direction of the movement, in degrees                             |
| `heading`               | direction of the bow, in degrees                                  |
| `dim.`                  | length and width, in metres                                       |
| `destination`           | as entered by the crew                                            |
| `count`                 | messages received                                                 |
| `last`                  | time since the last message, blank up to 15 s                     |

## Keys

| Key                                      |                                         |
| ---------------------------------------- | --------------------------------------- |
| ++arrow-up++ ++k++, ++arrow-down++ ++j++ | scroll, like the mouse wheel            |
| ++home++ ++g++                           | back to the top                         |
| ++s++                                    | show or hide the [sources](#sources)    |
| ++b++                                    | switch the [bias tee](#bias-tee)        |
| ++e++                                    | show or hide the [errors](#errors)      |
| ++q++ ++esc++                            | quit; ++esc++ first closes what is open |

## Sources

The bottom border counts the sources in each state:

| Symbol | State                      |
| ------ | -------------------------- |
| `●`    | connected                  |
| `○`    | connecting                 |
| `↻`    | disconnected, trying again |
| `✕`    | failed                     |
| `✓`    | recording read to the end  |
| `■`    | stopped                    |
| `⚠`    | errors not read yet        |

++s++ gives the details of each. For a receiver or a recording, they include the last second of signal:

```text
rtlsdr://Index(0): connected  bias tee off  noise A -47 B -46 dBFS · SNR 19 dB · 12/14 frames
```

- **noise** in channels A and B, in dB below the full scale of the receiver;
- **SNR**, signal-to-noise ratio: how far the messages are above the noise;
- **frames**: messages decoded, out of those whose beginning was found;
- **clipped**, only when there are some: samples at the limit of the receiver. Lower the gain.

## Bias tee

With an RTL-SDR or an Airspy, ++b++ asks which receiver to switch, then its number turns the [bias tee](sources.md#bias-tee) on or off, without interrupting the reception. ++esc++ cancels.

The state is shown with the sources. It is kept when the receiver is unplugged and comes back, but not written in the configuration file.

!!! danger

    The bias tee puts a DC voltage on the antenna connector: turn it on only if what is connected there accepts it.

## Errors

++e++ lists the last 100 warnings and errors, the newest first. They are also written in the terminal after quitting. For a complete log, use `--log-file ship162.log`, with the level in `RUST_LOG`:

```sh
RUST_LOG=info ship162 --interactive --log-file ship162.log rtlsdr://
```
