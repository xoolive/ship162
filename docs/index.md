# ship162

**ship162** receives and decodes AIS, the radio messages that ships send on 162 MHz to tell where they are, where they go and who they are. It is the maritime counterpart of [jet1090](https://mode-s.org/jet1090/), which does the same for aircraft.

It takes its messages from your own antenna, with a software-defined radio, or from free feeds on the Internet. No hardware is needed to try it.

All the acronyms are in the [glossary](glossary.md).

![ship162 in a terminal: a table of vessels around Stockholm, with their name, position, speed and destination](images/ship162.png)

```sh
# The live view, with the ships around Finland: no receiver needed
ship162 --interactive mqtt://

# The same, with an RTL-SDR
ship162 --interactive rtlsdr://

# One JSON object per message, from the Norwegian coast
ship162 --verbose tcp://153.44.253.27:5631
```

It offers:

- **live reception** with an RTL-SDR, an Airspy or a HackRF, which are opened again when unplugged;
- **feeds**: NMEA over TCP or WebSocket, and Digitraffic (Finland);
- **recordings**: raw I/Q files, compressed or not;
- **several sources at once**, where a message received twice is shown once;
- **output** as JSON lines, on Redis, as NMEA for other applications such as OpenCPN, and in a terminal interface;
- a Rust library, for messages 1 to 27.

## User guide

- [Installation](install.md)
- [AIS explained](ais.md): start here if AIS is new to you
- [Sources of data](sources.md): receivers, feeds and recordings
- [Terminal interface](terminal.md)
- [Output](output.md): JSON format, signal quality, Redis, NMEA
- [Configuration](configuration.md)
- [Library](library.md)
- [Glossary](glossary.md): what the acronyms mean
- [Contribute to the project](contribute.md)

!!! warning "Not for navigation"

    Messages may be missing, late or wrong. Do not rely on ship162 for the safety of a vessel.

## Similar projects

- [AIS-catcher](https://github.com/jvde-github/AIS-catcher), in C++, supports many receivers
- [pyais](https://github.com/M0r13n/pyais/), a decoder in Python
- [ais](https://github.com/squidpickles/ais) and [nmea-parser](https://github.com/zaari/nmea-parser), decoders in Rust
