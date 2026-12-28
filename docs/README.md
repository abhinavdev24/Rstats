# rstats documentation

rstats is a planned macOS menu bar monitor for **CPU, GPU, RAM, Network and Battery**, written in Rust
with no crates. It takes its features from [Stats](../../../gitclones/stats) and its memory
strategy from [PowerFlow](../../battery/docs/memory.md). Nothing is built yet: these documents are the plan.

## The goal in numbers

Physical footprint, measured on this Mac (M5, 24 GB, macOS 27.3.1) on 2026-12-28.

| | Footprint | Notes |
|---|---|---|
| Stats, as currently configured | 207 MB | includes modules rstats will not have |
| PowerFlow (Rust), window closed | 7 MB | battery only, no timer |
| **rstats target, window closed** | **9 MB or less** | |
| **rstats target, window open** | **19 MB or less** | both processes together |

## Read in this order

1. [Scope and interface](01-scope-and-ui.md): what each tab shows, and what is left out
2. [Architecture](02-architecture.md): processes, shared history, files
3. [Data sources](03-data-sources.md): where every number comes from, and what was tested
4. [Memory and CPU](04-memory-and-cpu.md): budgets, rules and measurements
5. [Power flow](05-power-flow.md): the animated diagram in the Battery tab
6. [Implementation plan](06-implementation-plan.md): milestones, each with a pass condition
7. [Risks and testing](07-risks-and-testing.md): what could go wrong, and how to check the result

## Decisions

| Decision | Reason |
|---|---|
| One wide menu bar item, not one per module | five items used 14–15 MB in a test, one used 10 MB |
| One window with five tabs, in its own process | closing it returns all of its memory to macOS |
| CPU and GPU temperature in the window's header | visible in every tab, as requested |
| Pings only while the Network tab is open | no background network requests |
| No Wi-Fi name | avoids Location permission and extra memory |
| Leaving a tab unloads it and returns its memory | only what is on screen uses RAM |
| `no_std`, no crates, no Swift | same as PowerFlow, whose binary is 90 KB |
| `ps`, `top`, `nettop` and `curl` run briefly for a few readings | [macOS gives no unprivileged alternative](03-data-sources.md#why-apples-tools-are-needed) |

"Purely Rust" means all of rstats' own code. It still calls Apple's frameworks (AppKit,
CoreGraphics, IOKit) and those four tools, which come with macOS.
