# Glossary

## Ships and messages

|            | Stands for                                 | Meaning                                                               |
| ---------- | ------------------------------------------ | --------------------------------------------------------------------- |
| AIS        | Automatic Identification System            | [radio messages](ais.md) by which ships tell who and where they are   |
| MMSI       | Maritime Mobile Service Identity           | nine-digit [number](ais.md#the-identity-mmsi) of a station            |
| MID        | Maritime Identification Digits             | the three digits of an MMSI which give the country                    |
| IMO        | International Maritime Organization        | writes the rules; the IMO number identifies a ship for its whole life |
| ETA        | estimated time of arrival                  | entered by the crew, without the year                                 |
| AtoN       | aid to navigation                          | buoy, lighthouse…                                                     |
| SAR        | search and rescue                          | aircraft with an AIS transmitter                                      |
| SART       | search and rescue transmitter              | beacon of a survival craft                                            |
| MOB        | man overboard                              | beacon worn by a person                                               |
| EPIRB      | emergency position-indicating radio beacon | distress beacon of a ship                                             |
| Class A, B |                                            | AIS of large ships, and of smaller boats                              |
| course     | course over ground                         | direction of the movement                                             |
| heading    |                                            | direction of the bow; current and wind make it differ from the course |
| draught    |                                            | depth of the ship under water                                         |
| knot       |                                            | one nautical mile per hour, 1.852 km/h                                |

## Fields of the output

|              | Stands for                                | Meaning                                                |
| ------------ | ----------------------------------------- | ------------------------------------------------------ |
| `turn`       | rate of turn                              | degrees per minute, positive to the right              |
| `raim`       | receiver autonomous integrity monitoring  | whether the satellite receiver checks its own position |
| `epfd`       | electronic position fixing device         | origin of the position: GPS, GLONASS…                  |
| `dte`        | data terminal equipment                   | whether the ship has a screen to read messages         |
| `dac`, `fid` | designated area code, function identifier | together, the format of a binary message               |

## Reception

|          | Stands for                      | Meaning                                                                     |
| -------- | ------------------------------- | --------------------------------------------------------------------------- |
| SDR      | software-defined radio          | receiver whose signal is processed by a computer: RTL-SDR, Airspy, HackRF…  |
| I/Q      | in-phase, quadrature            | the two numbers of each sample of such a receiver                           |
| VHF      | very high frequency             | radio from 30 to 300 MHz                                                    |
| LNA      | low-noise amplifier             | amplifier near the antenna                                                  |
| bias tee |                                 | power sent to an amplifier [through the antenna cable](sources.md#bias-tee) |
| dBFS     | decibels relative to full scale | level compared with the highest the receiver can measure, so negative       |
| SNR      | signal-to-noise ratio           | how far a message is above the noise, in dB                                 |
| GMSK     | Gaussian minimum-shift keying   | the modulation of AIS                                                       |

## Exchange of data

|       | Stands for                              | Meaning                                                           |
| ----- | --------------------------------------- | ----------------------------------------------------------------- |
| NMEA  | National Marine Electronics Association | text format of marine equipment; AIS messages begin with `!AIVDM` |
| MQTT  |                                         | protocol to publish and receive messages, used by Digitraffic     |
| JSON  | JavaScript Object Notation              | text format of the [output](output.md)                            |
| Redis |                                         | server which passes messages between programs                     |
