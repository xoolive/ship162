# Contribute to the project

ship162 is an open-source project distributed under the MIT license.

Contributions in any form are welcome:

- for all contributions, open a pull request on [GitHub](https://github.com/xoolive/ship162);
- if you fix a bug, please describe the problem, and add a test which would have caught it;
- if you add or improve a functionality, briefly explain why.

Recordings with unusual messages are especially useful.

## Tests

```sh
cargo fmt --all --check
cargo clippy --release --workspace --all-targets --all-features -- -D warnings
cargo test --release --workspace --all-targets --all-features
cargo test --release --workspace --all-features --doc
```

`--all-features` needs the library of [SoapySDR](install.md#features).

Two files are used for tests, in `crates/rs162/data`: `ais_nmea.txt` (sentences) and `ais_96k.bin` (samples at 96 kHz, `cu8`).

## This documentation

It is in `docs/`, built with [Zensical](https://zensical.org). To see it while writing:

```sh
uvx zensical serve
```
