# Architecture

## Processes

```
rstats                              menu bar process: always running
 │   samples totals every 2 s, writes history, owns the icon
 ├─ rstats --panel TAB X Y W H      the window: only while open
 │    ├─ top      RAM and Battery tabs, every 10 s, under 2 s each
 │    ├─ ps       CPU tab, every 2 s
 │    ├─ nettop   Network tab, every 2 s
 │    └─ curl     Network tab, once per opening and on refresh
 └─ rstats --menu X Y W H           the right-click menu: only while open
```

This is PowerFlow's design, plus two things it did not need: a sampling timer and shared history.

- **Why a second process.** AppKit keeps caches it cannot be made to free. Exiting frees all of them.
- **Why the menu bar process samples.** Charts must already have data when the window opens.
- **Changing tab** stays within the window process, which [unloads the old tab](#loading-and-unloading)
  first. Restarting the process each time would flicker.

## Loading and unloading

**Only what is on screen is loaded.** Each tab owns everything it needs, in one Rust value. Dropping
that value stops its work and frees its memory, so nothing can be forgotten.

| On screen | Loaded | Not loaded |
|---|---|---|
| Menu bar only | CPU, GPU, RAM and network totals, temperatures, battery status | everything else; no window process exists |
| Any tab | header temperatures and charts, from the shared history | the other four tabs |
| CPU | load per core, frequency tables, IOReport `CPU Stats`, `ps` | |
| GPU | GPU clients, IOReport `Energy Model` and `DCP` | |
| RAM | process memory, `top` | |
| Network | ping socket, interface details, `nettop`, `curl` | |
| Battery | full battery and charger details, battery temperature, `top`, animation | |

### Changing tab, for example from GPU to CPU

1. Stop the GPU timer. End any tool still running and close its pipe.
2. Release the GPU readers: IOReport subscriptions, samples and process counters.
3. Remove the GPU layers and free its bitmap and icons. This happens before the new ones are made, so two
   tabs are never in memory together.
4. Load and show the CPU tab.
5. After 0.5 seconds without another change, empty the system caches and return free memory to macOS.

Step 5 waits so that clicking quickly through the tabs purges once, not five times. A late result
from a tool that was ended is ignored.

Two small things are kept on purpose, under 4 KB in total: the last 8 process rows of each tab, as
text, and the public IP. The rows avoid an empty list for up to 2 seconds when returning to a tab.

### If memory is not returned

macOS frameworks may keep caches that cannot be emptied. So after step 5, the window process checks its own
footprint. Above 10 MB, it starts a replacement on the same tab and exits once that one is
visible. This is a safety net, and should not normally happen.

Closing the window always returns everything, because the process ends.

## Shared history

A single 16 KB file, `~/Library/Application Support/rstats/history.bin`, mapped by both processes.

| Data | Size |
|---|---|
| 180 samples of CPU %, GPU %, GPU memory, RAM %, upload, download (16 bytes each) | 2,880 bytes |
| 90 connectivity results | 90 bytes |
| 60 battery bars (level and state) | 120 bytes |
| Latest reading of everything, network totals, version, counters | under 200 bytes |

- Each field has one writer. The window writes the connectivity results and the reset request. The
  menu bar process writes everything else.
- Each writer has its own sequence counter.
- The counter is odd while writing, which lets a reader detect and retry a half-finished read.
- It is one memory page and is backed by a file, so it costs almost nothing. It also keeps
  history and network totals across restarts without a database.
- A file with another version or size is recreated. A gap longer than three intervals, such as
  sleep, is stored as a gap and not drawn as a line.
- **Reset** in the Network tab increments the request counter. The menu bar process then clears the totals.

## Timing

| Work | Window closed | Window open |
|---|---|---|
| CPU, GPU, RAM, network, temperature | 2 s | 2 s, read from shared history |
| Battery status | when macOS reports a change | the same |
| Battery and charger details | never | 2 s in the Battery tab |
| Connectivity ping | never | 2 s in the Network tab |
| Load per core, CPU frequency | never | 2 s in the CPU tab |
| ANE and FPS | never | 2 s in the GPU tab |
| Top processes | never | only the open tab's list, [by source](03-data-sources.md#top-processes) |

The 180-sample charts therefore cover 6 minutes, and a full connectivity grid covers 3 minutes of open time. Timers get a 0.5 s tolerance so macOS can group
wakeups. Sampling pauses while the display is asleep.

## Threads

Each process has only its main thread. Output from `top`, `ps`, `nettop` and `curl` arrives through a pipe
watched by the run loop, and is parsed line by line in a fixed 4 KB buffer. A tool that takes
longer than 5 seconds is ended, and the previous rows stay on screen.

## Source layout

*Copy* means taken from [PowerFlow](../../battery/rust/src), with small changes.

| Path in `src` | Purpose | Origin |
|---|---|---|
| `main.rs` | picks the role from the arguments | copy |
| `slim.rs` | process-wide memory reduction | copy |
| `sys/` | bindings, Objective-C helpers, formatting | copy, extended |
| `draw/` | shapes, text and icons on a bitmap | copy, plus light mode and new icons |
| `flow.rs` | power flow logic and geometry | copy, new sizes |
| `history.rs` | shared history file | new |
| `format.rs` | bytes, speeds, times | new |
| `read/cpu.rs`, `gpu.rs`, `ram.rs`, `net.rs`, `ping.rs` | system totals | new |
| `read/smc.rs`, `temp.rs` | SMC access, sensor keys per chip | copy, extended |
| `read/battery.rs` | battery and charger | copy, extended |
| `read/ioreport.rs` | CPU frequency, ANE power and FPS | new |
| `read/procs.rs`, `tool.rs` | process lists, running Apple's tools | new |
| `bar/` | menu bar item, segments, child process | copy, extended |
| `panel/window.rs` | window, layers, position | copy |
| `panel/tab.rs` | loading, unloading, purging, footprint check | new |
| `panel/header.rs`, `chart.rs`, `ring.rs`, `rows.rs` | shared parts of the tabs | new |
| `panel/tab_cpu.rs`, `tab_gpu.rs`, `tab_ram.rs`, `tab_net.rs`, `tab_battery.rs` | the tabs | new |
| `panel/ribbons.rs` | animated power flow | copy |

PowerFlow's [conventions](../../battery/docs/rust.md#conventions) for `msg!`, `fmt!`, static blocks and
ownership apply here too.
