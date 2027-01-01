# Library

[`rs162`](https://docs.rs/rs162) decodes AIS, from NMEA sentences or from I/Q samples:

```sh
cargo add rs162
```

```rust
use rs162::prelude::Message;

let sentence = "!AIVDM,1,1,,B,15M67FC000G?ufbE`FepT@3n00Sa,0*5C";
let message = Message::from_nmea(&[sentence]).unwrap();

if let Message::PositionReport1(report) = &message {
    println!("{}: {:?} {:?}", report.mmsi, report.latitude, report.longitude);
}
```

Messages are converted to JSON with `serde_json`, with the fields of the [output](output.md#json-format).

| Module         |                                                                     |
| -------------- | ------------------------------------------------------------------- |
| `decode::ais`  | messages 1 to 27                                                    |
| `decode::nmea` | NMEA sentences; `MessageAssembler` puts long messages back together |
| `decode::mmsi` | what an MMSI tells: type of station, country                        |
| `dsp`          | demodulation, signal quality                                        |
| `sources`      | receivers, recordings and feeds                                     |

Receivers and feeds are [features](install.md#features), none of which is on by default here.

Examples are [in the repository](https://github.com/xoolive/ship162/tree/master/crates/rs162/examples):

```sh
git clone https://github.com/xoolive/ship162
cd ship162
cargo run --release -p rs162 --example nmea_file   # sentences
cargo run --release -p rs162 --example iqfile      # samples
```
