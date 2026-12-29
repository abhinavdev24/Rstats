<div align="center">

<img src="docs/images/icon.png" width="112" alt="Rstats icon">

# Rstats

**A tiny macOS menu bar monitor for CPU, GPU, RAM, network and battery.**<br>
Pure Rust, no dependencies, under 10 MB of RAM.

![macOS 14+](https://img.shields.io/badge/macOS-14%2B-blue)
![Apple Silicon](https://img.shields.io/badge/chip-Apple%20Silicon-lightgrey)
![Rust](https://img.shields.io/badge/Rust-no__std-orange)
![Dependencies](https://img.shields.io/badge/dependencies-0-brightgreen)
![License](https://img.shields.io/badge/license-MIT-green)

<img src="docs/images/tabs.png" alt="The menu bar item and the five tabs: CPU, GPU, RAM, Network and Battery">

</div>

## Why

[Stats](https://github.com/exelban/stats) is a great monitor, but it used 207 MB on my Mac. Rstats shows
what I look at every day in a small fraction of that.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/chart-memory-dark.svg">
  <img src="docs/images/chart-memory-light.svg" alt="Memory use: Stats 207 MB, Rstats 12.8 MB with its window open and 6.5 MB with it closed">
</picture>

With the window closed, Rstats uses 6.5 to 8.8 MB, depending on what macOS is doing with the menu bar, and about
0.3% CPU.

## What it shows

<img src="docs/images/menu-bar.png" height="60" alt="The menu bar item">

Upload and download over RAM, CPU over GPU, their temperatures, the battery, and a coffee cup. Click a value to open
its tab.

| Tab | Contents |
|---|---|
| **CPU** | load per core, frequency, temperature, average load |
| **GPU** | load, memory, Neural Engine, frames per second |
| **RAM** | app, wired, compressed, swap, memory pressure |
| **Network** | speeds, totals, latency, connectivity, addresses |
| **Battery** | animated power flow, 12-hour history, health, charger, Low Power Mode |

Every tab also lists its top processes:

- **Force quit:** point at a process and click the cross. It ends at once, without asking.
- **Activity Monitor:** the bars button above the list opens it.

The window follows the system's light or dark appearance.

### Caffeinate

Click the coffee cup to keep your Mac awake: for 10 minutes to 12 hours, until a date and time you choose, or
indefinitely. The cup fills up while it is on and shows the time left.

- **Display** decides whether the screen stays on too.
- **Lid Closed** keeps your Mac working with the lid shut. It stops at 20% battery or if the Mac gets hot.
- **Turn Screen Off** turns only the screen off. With a session on, your work continues in the dark.
- The menu also shows how many `caffeinate` commands are running.

Without **Lid Closed**, shutting the lid still puts the Mac to sleep.

### Power flow

The Battery tab shows where power comes from and where it goes, as in [PowerFlow](https://github.com/abhinavdev24/PowerFlow).

| Charging | Battery assisting |
|:---:|:---:|
| <img src="docs/images/flow-charging.png" width="380" alt="Charger to battery and laptop, green"> | <img src="docs/images/flow-assisting.png" width="380" alt="Charger and battery to laptop, orange"> |
| **On adapter** | **On battery** |
| <img src="docs/images/flow-on-adapter.png" width="380" alt="Charger to laptop, blue"> | <img src="docs/images/flow-on-battery.png" width="380" alt="Battery to laptop, yellow"> |

## Install

You need an Apple Silicon Mac with macOS 14 or later, [Rust](https://rustup.rs), and Xcode's Command Line Tools
(`xcode-select --install`).

```bash
git clone https://github.com/abhinavdev24/Rstats.git
cd Rstats
./bundle.sh
open Rstats.app
```

Move `Rstats.app` to Applications if you want to keep it. Right-click the menu bar item for **Start at Login**
and **Quit**.

Always start the app, not the bare binary: its `Info.plist` carries the memory settings.

## How it stays small

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/chart-savings-dark.svg">
  <img src="docs/images/chart-savings-light.svg" alt="Megabytes saved by each optimization, from 10 MB for a plain window to 0.6 MB for keeping the GPU driver out">
</picture>

```mermaid
flowchart LR
    bar["<b>Menu bar process</b><br/>always running<br/>6.5 to 8.8 MB"]
    window["<b>Window process</b><br/>only while open<br/>6 to 6.5 MB"]
    tab["<b>One tab</b><br/>the other four<br/>are not loaded"]
    mac(["All its memory goes<br/>back to macOS"])

    bar -->|"click"| window
    window --> tab
    window -->|"close"| mac
```

- **The window is a separate process.** Closing it returns all of its memory to macOS.
- **Only the open tab is loaded.** Leaving a tab frees everything it used.
- **Colour is drawn as shapes.** Only text and grays need a bitmap, at one byte per pixel.
- **All spaces share one menu bar picture.** AppKit would otherwise keep a copy for each.

An app with an empty menu bar item already needs 6.1 MB, so there is little left to save:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/chart-floor-dark.svg">
  <img src="docs/images/chart-floor-light.svg" alt="The menu bar process went from 8.4 MB to 6.5 MB; an empty app needs 6.1 MB">
</picture>

All figures are from an M5 Mac with macOS 27.3.1. [Memory and CPU](docs/04-memory-and-cpu.md) has the details,
including what did not help.

## Good to know

- **Privacy:** it sends no usage data. It goes online only while the Network tab is open, to ping `1.1.1.1` and look
  up your public IP there.
- **Tested on an M5 only.** The temperature sensors for M1 to M4 and M6 come from Stats and are untested.
- **History** is kept in `~/Library/Application Support/rstats/history.bin`.

## Development

```bash
cargo test
cargo clippy
./bundle.sh --debug     # includes the test hooks
```

| Folder | Contents |
|---|---|
| [`src/bar`](src/bar) | the menu bar process: sampling and the item |
| [`src/panel`](src/panel) | the window process: one file per tab, and the parts they share |
| [`src/read`](src/read) | everything that is measured, one source per file |
| [`src/draw`](src/draw) | text, shapes and icons |
| [`src/sys`](src/sys) | bindings to macOS |

The [documentation](docs/README.md) covers the design, data sources and test hooks.

## Credits

Sensor lists and several formulas come from [Stats](https://github.com/exelban/stats) by Serhiy Mytrovtsiy. The power flow
diagram and much of the memory strategy come from [PowerFlow](https://github.com/abhinavdev24/PowerFlow).

[MIT licence](LICENSE) · [Third-party notices](LICENSES.md)
