# Installation

Releases and their notes are [on GitHub](https://github.com/xoolive/ship162/releases/).

!!! note "Documentation of the development version"

    What is not released yet is listed at the top of the [changelog](https://github.com/xoolive/ship162/blob/master/CHANGELOG.md). To have it now, [build from source](#build-from-source).

## Install prebuilt binaries

They receive from an RTL-SDR, an Airspy, a HackRF and all the [feeds](sources.md#feeds), and need no other library.

=== "Linux"

    ```sh
    curl --proto '=https' --tlsv1.2 -LsSf https://github.com/xoolive/ship162/releases/latest/download/ship162-installer.sh | sh
    ```

    Update to the next release with:

    ```sh
    ship162-update
    ```

    On Arch Linux, from the AUR:

    ```sh
    yay -S ship162-bin
    ```

    With a receiver, see also [the settings below](#linux-access-to-the-receiver).

=== "macOS"

    ```sh
    brew install xoolive/homebrew/ship162
    ```

    Update to the next release with:

    ```sh
    brew upgrade
    ```

    Or without Homebrew:

    ```sh
    curl --proto '=https' --tlsv1.2 -LsSf https://github.com/xoolive/ship162/releases/latest/download/ship162-installer.sh | sh
    ```

=== "Windows"

    ```sh
    powershell -ExecutionPolicy ByPass -c "irm https://github.com/xoolive/ship162/releases/latest/download/ship162-installer.ps1 | iex"
    ```

    Update to the next release with:

    ```sh
    ship162-update
    ```

    With a receiver, you will also need [Zadig](https://zadig.akeo.ie/) to install its WinUSB driver, with administrator rights.

Then try it, without any receiver:

```sh
ship162 --interactive mqtt://
```

## Linux: access to the receiver

Linux takes an RTL-SDR for a television receiver, and keeps it busy. Release it:

```sh
sudo modprobe -r dvb_usb_rtl28xxu rtl2832
```

To do so at every start:

```sh
echo 'blacklist dvb_usb_rtl28xxu' | sudo tee /etc/modprobe.d/rtlsdr.conf
```

If the device is still refused, your user may lack the permission to open it: install the udev rules of your receiver, usually in the package of its tools (`rtl-sdr`, `airspy`, `hackrf`).

## Build from source

With [Rust](https://rustup.rs):

```sh
cargo install ship162
```

The latest version, before it is released:

```sh
cargo install --git https://github.com/xoolive/ship162 ship162
```

### Features

| Feature     | Source                                                  |                               |
| ----------- | ------------------------------------------------------- | ----------------------------- |
| `rtlsdr`    | RTL-SDR                                                 | by default                    |
| `airspy`    | Airspy R2 and Mini                                      | by default                    |
| `hackrf`    | HackRF                                                  | by default                    |
| `aisstream` | [aisstream.io](sources.md#aisstreamio)                  | by default, but closed        |
| `mqtt`      | [Digitraffic](sources.md#digitraffic)                   | by default                    |
| `ssh`       | TCP and WebSocket [through SSH](sources.md#through-ssh) | by default                    |
| `soapy`     | devices supported by SoapySDR                           | needs its library (see below) |

TCP, WebSocket and recordings need no feature. A source whose feature is missing gives an error which names it.

To add SoapySDR, install its library, then build with `--features soapy`:

=== "Ubuntu"

    ```sh
    sudo apt install libsoapysdr-dev  # plus support for your device
    ```

=== "Arch Linux"

    ```sh
    pacman -S soapysdr
    ```

=== "Homebrew"

    ```sh
    brew install soapysdr  # plus support for your device
    ```
