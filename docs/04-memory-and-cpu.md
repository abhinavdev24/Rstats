# Memory and CPU

All figures are physical footprint, the number in Activity Monitor's Memory column, on an M5 Mac
with macOS 27.3.1. Other Macs will differ, for example with the number of spaces and displays.

## Results

| State | Limit | Measured |
|---|---|---|
| Menu bar process | 9 MB | 6.5 MB, [at times up to 8.8 MB](#the-figures-move-by-about-2-mb) |
| Menu bar process, after 1 hour | 9 MB | 6.5 MB, after 65 minutes |
| Window process, any tab | 10 MB | 6.0–6.5 MB, highest in Battery |
| Window process, 50 tab changes | 0.5 MB of growth | none: 6.7 MB at first, 6.5 MB at the end |
| Peak while the window opens | 15 MB | 7.3–7.6 MB |
| Average CPU, window closed | 1% | 0.3% |

`ps`, `top` and `nettop` add up to 5 MB while they run. The window server also holds about 3 to 6 MB
for an open window, which does not show in the app's own figure.

### The figures move by about 2 MB

The menu bar process stayed at 6.5 MB for an hour in one test. In later tests it was at 8.3 to 8.8 MB, and a
running copy rose from 6.8 to 8.7 MB when other items were added to the menu bar. The heap holds just as much, but
macOS does not take back its free pages. Purging more often did not change this.

So **only compare versions that run at the same moment**. Measured that way in the high state, the version before
[shared mirrors](02-architecture.md#the-menu-bar-item-and-its-mirrors) used 10 MB, and the current one 8.4 MB.

## How close to the minimum

Test apps that only create an empty menu bar item or an empty window, with the same settings:

| | Empty app | rstats | Added |
|---|---|---|---|
| Menu bar item | 6.1 MB | 6.5 MB | 0.4 MB |
| Window | 5.2 MB | 6.1–6.3 MB | 0.9–1.1 MB |

What is left belongs to AppKit. Going lower would mean not using AppKit, and macOS offers no other
way to add a menu bar item.

## What helped in rstats

| Change | Saved | Where |
|---|---|---|
| One bitmap for all [mirrors of the item](02-architecture.md#the-menu-bar-item-and-its-mirrors) | 1.0 MB | `bar/mirrors.rs` |
| Stopping AppKit from taking pictures for them | 0.6 MB | `bar/mirrors.rs` |
| Drawing the item into a layer, not as a new `NSImage` | two thirds of the CPU time | `bar/mod.rs` |
| Charts, rings and coloured text as vector shapes | no bitmaps at all | `panel/page.rs`, `panel/charts.rs` |
| Text and grays at one byte per pixel | 3 MB per window | `panel/page.rs` |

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

## What did not help

Differences below about 0.1 MB are within the variation between launches.

| Idea | Result |
|---|---|
| Other allocator switches (`MallocProbGuard`, `MallocLargeCache`, `MallocNanoZone`) | no saving |
| Turning system logging off (`OS_ACTIVITY_MODE`) | no saving |
| Purging after every redraw, or never | no difference once mirrors were shared |
| Purging regularly while the window is open | no saving |
| One icon surface instead of two | no measurable saving, but simpler, so it stayed |
| Leaving out app icons in process lists | 0.1–0.2 MB, not worth it |

PowerFlow has [its own list](https://github.com/abhinavdev24/PowerFlow/blob/main/docs/memory.md#what-did-not-help). Do not retry those either.

## Does unloading a tab work?

A test switched between the CPU and GPU readers 20 times, releasing and purging after each one.

| | Before | Loaded | Released and purged |
|---|---|---|---|
| CPU readers, first time | 3.52 MB | 3.58 MB | 3.55 MB |
| GPU readers, first time | 3.55 MB | 3.61 MB | 3.55 MB |
| Both, 20th time | 3.55 MB | 3.56–3.58 MB | 3.55 MB |
| 8 app icons | 3.55 MB | 3.94 MB | 3.94 MB |

Readers return their memory. App icons keep up to 0.4 MB until the window closes, once.

This depends on the allocator settings. With the default allocator, the first IOReport group costs
1.4–1.7 MB and releasing it returns nothing.

## Rules

1. **Redraw the menu bar only when its text changes.** The
   [two-digit speeds](01-scope-and-ui.md#network-speeds-in-the-menu-bar) help, because they change less often.
2. **Text and grays go into the page's one gray bitmap, everything coloured is a shape.**
3. **Load only what is on screen, and unload it on leaving.** See
   [loading and unloading](02-architecture.md#loading-and-unloading).
4. **Allocate nothing per sample.** Use fixed arrays, and stream the tools' output line by line.
5. **Ask the I/O registry for single properties**, never for all of them.
6. **Never load** IOReport in the menu bar process, or CoreWLAN and CoreLocation in either process.

## How to measure

```bash
open rstats.app                          # never the bare binary: it misses the allocator settings
footprint -p $(pgrep -o -x rstats)       # menu bar process
footprint -p $(pgrep -n -x rstats)       # window process, while open
vmmap --summary <pid>                    # includes the peak
ps -o time=,etime= -p $(pgrep -o -x rstats)
```

Use the median of three or more launches.
