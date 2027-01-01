# AIS explained

AIS (Automatic Identification System) is a radio system by which ships tell the others, several times a minute, who they are and what they do. It was made to avoid collisions, and is also read by ports, coast guards, and anyone with an antenna: messages are not encrypted.

## Who sends

- **Class A**: large vessels. International rules require it on cargo ships from 300 gross tonnage on international voyages, and on passenger ships.
- **Class B**: smaller boats, such as pleasure craft, with less power and fewer messages.
- **Base stations** on the coast, which give the time and organise the channel.
- **Aids to navigation**: buoys and lighthouses, or _virtual_ ones, which exist only as messages.
- **Search and rescue** aircraft, and distress beacons.

## When

| Message          | Class A                                         | Class B                             |
| ---------------- | ----------------------------------------------- | ----------------------------------- |
| Position         | every 2 to 10 s under way, 3 min when at anchor | every 5 to 30 s under way, or 3 min |
| Name, type, size | every 6 min                                     | every 6 min                         |

So a vessel is first seen with its number only: its name comes after a few minutes. The faster it moves or turns, the more often it sends.

## The signal

Two channels are used in turn, 25 kHz wide:

| Channel | Frequency   |
| ------- | ----------- |
| A       | 161.975 MHz |
| B       | 162.025 MHz |

ship162 listens to both at once, centred on **162 MHz**, hence its name. Messages have 9600 bits per second (GMSK modulation) and last about 27 ms: each minute is shared in 2250 slots on each channel, and stations agree on who takes which. A checksum rejects the messages received with errors.

The range is that of VHF, a bit more than the line of sight. What matters most is a clear view and the height of the antenna: a few kilometres from a window in town, tens of kilometres from a hill by the sea.

## The identity: MMSI

Each station has a number of nine digits, the MMSI. Its form tells what it is, and three of its digits the country, from which ship162 finds the flag:

| MMSI        | Station                                       |
| ----------- | --------------------------------------------- |
| `227006760` | ship: here `227`, France                      |
| `00MIDxxxx` | coast station, `MID` being the country digits |
| `0MIDxxxxx` | group of ships                                |
| `111MIDxxx` | search and rescue aircraft                    |
| `99MIDxxxx` | aid to navigation                             |
| `97xxxxxxx` | distress beacon                               |

Large vessels also have an **IMO number**, which stays the same when they change flag.

## The messages

| Type       | Content                                                   |
| ---------- | --------------------------------------------------------- |
| 1, 2, 3    | position, speed, course and heading, class A              |
| 4, 11      | position and time of a base station                       |
| 5          | name, callsign, type, size, destination, arrival, class A |
| 6, 7, 8    | binary messages, such as data about inland vessels        |
| 9          | position of a search and rescue aircraft                  |
| 10         | request for the time                                      |
| 12, 13, 14 | safety texts                                              |
| 15, 16     | interrogation, and orders for the times of emission       |
| 17         | corrections for satellite navigation                      |
| 18, 19     | position, class B                                         |
| 20, 22, 23 | management of the channel                                 |
| 21         | aid to navigation                                         |
| 24         | name, type and size, class B                              |
| 25, 26     | short binary messages                                     |
| 27         | short position, to be received by satellites              |

!!! note "Typed by hand"

    Position and speed come from instruments. The destination, the draught, the arrival time and the navigation status are entered by the crew: they may be old, or wrong.

A value which the vessel does not know is sent as _not available_: it is `null` in the [output](output.md), and blank in the interface.
