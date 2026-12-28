# Rstats documentation

Rstats is a macOS menu bar monitor for **CPU, GPU, RAM, Network and Battery**, written in Rust
with no crates. It takes its features from [Stats](https://github.com/exelban/stats) and its memory
strategy from [PowerFlow](https://github.com/abhinavdev24/PowerFlow/blob/main/docs/memory.md).

## Results

Physical footprint, measured on an M5 Mac with 24 GB and macOS 27.3.1 on 2026-12-28.

| | Target | Measured |
|---|---|---|
| Window closed | 9 MB | **6.5 MB**, [at times up to 8.8 MB](04-memory-and-cpu.md#the-figures-move-by-about-2-mb) |
| Window process, any tab | 10 MB | **6.0–6.5 MB** |
| Both, window open | 19 MB | **12.8 MB** |
| Stats, as configured on the same Mac | – | 207 MB, including modules Rstats does not have |

An app with an empty menu bar item needs 6.1 MB, and one with an empty window 5.2 MB. Rstats
adds less than 1 MB to each. See [Memory and CPU](04-memory-and-cpu.md).

## Read in this order

1. [Scope and interface](01-scope-and-ui.md): what each tab shows, and what is left out
2. [Architecture](02-architecture.md): processes, shared history, files
3. [Data sources](03-data-sources.md): where every number comes from, and what was tested
4. [Memory and CPU](04-memory-and-cpu.md): results, what helped, and rules
5. [Power flow](05-power-flow.md): the animated diagram in the Battery tab
6. [Implementation](06-implementation-plan.md): milestones, their pass conditions and results
7. [Risks and testing](07-risks-and-testing.md): what could go wrong, and how to check the result

## Decisions

| Decision | Reason |
|---|---|
| One wide menu bar item, not one per module | five items used 4–5 MB more in a test |
| One bitmap shared by all copies of the item | AppKit's own copies cost 1.6 MB and showed old values |
| One window with five tabs, in its own process | closing it returns all of its memory to macOS |
| CPU and GPU temperature in the window's header | visible in every tab, as requested |
| Pings only while the Network tab is open | no background network requests |
| No Wi-Fi name | avoids Location permission and extra memory |
| Leaving a tab unloads it and returns its memory | only what is on screen uses RAM |
| `no_std`, no crates, no Swift | same as PowerFlow, whose binary is 90 KB |
| `ps`, `top`, `nettop` and `curl` run briefly for a few readings | [a normal app may not take these itself](03-data-sources.md#why-apples-tools-are-needed) |

"Purely Rust" means all of Rstats' own code. It still calls Apple's frameworks (AppKit,
CoreGraphics, IOKit) and those four tools, which come with macOS.
