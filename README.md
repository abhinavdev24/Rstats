# rstats

A CPU, GPU, RAM, network and battery monitor for the macOS menu bar, in Rust. It has no crates,
no Swift and no `std`, and uses about 6.5 MB of memory.

```
 10K4M   C40%  31°   [78]      upload and download, CPU, CPU temperature, battery
 R49%    G20%  32°             RAM, GPU, GPU temperature
```

Click a value to open its tab, and again to close it. Right-click for **Start at Login** and **Quit**.

## Build and run

Needs Apple Silicon, macOS 14 or later, Rust, and Xcode's Command Line Tools.

```bash
cargo test
./bundle.sh
open rstats.app
```

Start the app, not the bare binary: its Info.plist carries the memory settings.

## Good to know

- It is read-only. It never changes a setting of your Mac.
- It goes online only while the Network tab is open: pings to `1.1.1.1`, and a public IP lookup there.
- It is developed on an M5. Sensor lists for M1 to M4 and M6 come from Stats and are untested.
- History and network totals are kept in `~/Library/Application Support/rstats/history.bin`.

[Documentation](docs/README.md) · [Licence](LICENSE) · [Third-party notices](LICENSES.md)
