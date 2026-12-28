# Memory and CPU

All figures are physical footprint, the number in Activity Monitor's Memory column.

## Budgets

| State | Target | Fail above |
|---|---|---|
| Menu bar process, after 1 hour | 8 MB | 9 MB |
| Window process, any tab | 9 MB | 10 MB |
| Window process, growth after 50 tab changes | 0.2 MB | 0.5 MB |
| Peak while the window opens | 12 MB | 15 MB |
| Average CPU, window closed | 0.5% | 1% |
| Average CPU, window open | 3% | 8% |

`top`, `ps` and `nettop` add up to 5 MB while they run, on top of these numbers.
The CPU target for an open window includes them. For comparison, Stats has averaged 6.6% over its
last 5 hours 51 minutes.

These are targets, not results. The nearest evidence is PowerFlow, at 7 MB idle and 7.1 MB for its window.

## Measured for this plan

A test app with PowerFlow's memory settings, started with `open`, measured after 24 seconds. Its
text was simple and the four variants ran at the same time, so treat the CPU figures as rough.

| Menu bar items | Redraw | Footprint | CPU time used |
|---|---|---|---|
| 1 wide | once | 10 MB | 0.16 s |
| 1 wide | every second | 10 MB | 0.70 s |
| 5 | once | 15 MB | 0.26 s |
| 5 | every second | 14 MB | 1.56 s |

- **One item saves about 4–5 MB.**
- **Redrawing is the main CPU cost**, at roughly 20 ms each time. Redrawing every second would use
  about 2% CPU, over budget. Reading the sensors is far cheaper.
- The test app used 3 MB more than PowerFlow. Closing that gap is the purpose of
  [milestone 1](06-implementation-plan.md).

| Other costs | Footprint | Time |
|---|---|---|
| IOReport `Energy Model` (ANE) | +0.03 MB | 59 ms once, then 1.5 ms |
| IOReport `DCP` (FPS) | +0.02 MB | 32 ms once, then 1.3 ms |
| IOReport `CPU Stats` (frequency) | +0.06 MB | 46 ms once, then 1.2 ms |
| 8 app icons drawn at 16 pt | +0.4 MB | 58 ms |

These were measured in a process with AppKit and the space-efficient allocator. With the default
allocator, the first IOReport group costs 1.4–1.7 MB and releasing it returns nothing. Starting
the app without its allocator settings would therefore undo this.

### Does unloading work?

A test switched between the CPU and GPU readers 20 times, releasing and purging after each one.

| | Before | Loaded | Released and purged |
|---|---|---|---|
| CPU readers, first time | 3.52 MB | 3.58 MB | 3.55 MB |
| GPU readers, first time | 3.55 MB | 3.61 MB | 3.55 MB |
| Both, 20th time | 3.55 MB | 3.56–3.58 MB | 3.55 MB |
| 8 app icons | 3.55 MB | 3.94 MB | 3.94 MB |

- **Readers return their memory**, and repeated switching does not grow.
- **App icons do not.** macOS keeps about 0.4 MB until the window closes. It is a one-time cost: loading the icons
  again did not add to it.
- Layers and bitmaps were not part of this test. Milestone 4 measures them.

## Kept from PowerFlow

| Technique | Saving there |
|---|---|
| Plain window instead of `NSPopover` | 10 MB, and about 60 MB while opening |
| Space-efficient allocator, set through `LSEnvironment` | 3.7 MB menu bar, 5.6–9.9 MB window |
| Own icons instead of SF Symbols | 1.9 MB |
| Sandbox rule that blocks the GPU driver | 0.6–0.8 MB per process |
| Emptying system caches after a burst of work | 0.3 MB |
| Window in its own process | all of its memory, on closing |

Blocking the driver does not affect GPU statistics. Those come from the I/O registry, which does
not open the driver.

PowerFlow also lists [what did not help](../../battery/docs/memory.md#what-did-not-help). Do not retry those.

## New rules for rstats

1. **Redraw the menu bar only when its text changes.** Compare the formatted text, not the raw
   values. The
   [two-digit speeds](01-scope-and-ui.md#network-speeds-in-the-menu-bar) help, because they change less often.
2. **Draw text and gray shapes in one gray bitmap.** The tallest tab, about 890 pt, needs 1 MB in
   gray and 4 MB in colour.
3. **Draw charts and rings as vector layers** (`CAShapeLayer`, `CAGradientLayer`), as PowerFlow does for its
   ribbons. They need no bitmap, and updating one means replacing its path.
4. **Put the 8 process icons in one 32 KB colour strip**, drawn after the window appears. Reuse it until
   the list of processes changes.
5. **Allocate nothing per sample.** Use fixed arrays: 180 samples, 1,024 processes, 4 KB of tool output.
   If there are more processes than fit, keep the largest.
6. **Wrap every timer callback in an autorelease pool**, and ask the I/O registry for single properties
   rather than whole dictionaries.
7. **Load only what is on screen, and unload it on leaving.** See
   [loading and unloading](02-architecture.md#loading-and-unloading).
8. **Never load** IOReport in the menu bar process, or CoreWLAN and CoreLocation in either process.

## How to measure

```bash
open rstats.app                          # never the bare binary: it misses the allocator settings
footprint -p $(pgrep -o -x rstats)       # menu bar process
footprint -p $(pgrep -n -x rstats)       # window process, while open
ps -o time=,etime= -p $(pgrep -o -x rstats)
leaks $(pgrep -o -x rstats)
```

Use the median of five launches. Growth matters more than the first reading, so compare 1 minute with 1 hour.
