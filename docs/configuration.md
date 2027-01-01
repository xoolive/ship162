# Configuration

Options and sources can be written once in a TOML file:

```toml
interactive = true
output = "~/ais.jsonl"

[[sources]]
rtlsdr = { device = 0 }
gain = 49.6

[[sources]]
tcp = "153.44.253.27:5631"
```

Then `ship162` needs no argument. Options of the command line replace those of the file; sources of the command line are **added** to those of the file.

A complete example is in [`config.toml.example`](https://github.com/xoolive/ship162/blob/master/config.toml.example).

## Where the file is

The first of:

1. the file named by the variable `SHIP162_CONFIG`, which must exist;
2. `ship162/config.toml` in the directory named by `XDG_CONFIG_HOME`;
3. when `XDG_CONFIG_HOME` is not set, `ship162/config.toml` in the usual directory of the system:

| System  | File                                                |
| ------- | --------------------------------------------------- |
| Linux   | `~/.config/ship162/config.toml`                     |
| macOS   | `~/Library/Application Support/ship162/config.toml` |
| Windows | `%APPDATA%\ship162\config.toml`                     |

## Options

They have the same name on the command line, with dashes: `log_file` is `--log-file`.

| Option                                |                                                                   |
| ------------------------------------- | ----------------------------------------------------------------- |
| `interactive`                         | [terminal interface](terminal.md)                                 |
| `verbose`                             | JSON on the standard output                                       |
| `output`                              | file where JSON lines are added                                   |
| `redis_url`, `redis_topic`            | publish [on Redis](output.md#redis)                               |
| `redis_retry_interval`                | seconds before trying again to publish, `0` not to (default: 5)   |
| `serve_tcp`, `serve_udp`, `serve_ws`  | [NMEA servers](output.md#nmea-for-other-applications)             |
| `udp_targets`                         | addresses where NMEA is always sent                               |
| `deduplication`, `soft_deduplication` | [times](output.md#deduplication) to merge the same message, in ms |
| `no_deduplication`                    | do not merge                                                      |
| `log_file`                            | log; `-` for the standard output                                  |
| `prevent_sleep`                       | keep the computer awake                                           |

`interactive` and `verbose` exclude each other, and `log_file = "-"`: all need the standard output.

## Sources

See [sources of data](sources.md). Each has its own `[[sources]]` section, with its settings in it.
