# Implementation

All eight milestones are built. Each has a pass condition, and what was measured against it. Boxes
without a tick were not done or could not be tested.

## 1. Menu bar item

Settle the largest unknown first: a menu bar process that redraws regularly.

- [x] Create the crate, `bundle.sh` and `Info.plist` from PowerFlow, with bundle ID `com.local.rstats`
- [x] Copy `sys/`, `slim.rs` and `draw/`
- [x] Draw the segments with made-up values that change every 2 seconds
- [x] CPU and GPU in one segment, `C40%` over `G20%`
- [x] Network and RAM in one segment, `10K4M` over `R49%`, with tests for the two-digit speeds
- [x] Find which segment was clicked, and which line of it
- [x] Compare `setImage:` with setting a layer's contents, for both memory and CPU

**Pass:** 9 MB or less after 1 hour, less than 1% CPU, icon appears with `open Rstats.app`.

**Result:** 6.5 MB. `setImage:` took about 20 ms per redraw, a layer about 5 ms with
sampling included, so the item uses a layer. Finding
that AppKit [mirrors the item](02-architecture.md#the-menu-bar-item-and-its-mirrors) was the largest saving of all.

## 2. Readers and history

- [x] CPU, GPU, RAM and network totals
- [x] SMC temperatures, with keys for M1 to M5
- [x] Battery status, updated by notification
- [x] Shared history file, with sequence counter and gaps

**Pass:** values match the [reference tools](07-risks-and-testing.md#checking-values), and memory stays within milestone 1's limit.

**Result:** passed. CPU was 12.8% against 12.4% in `top`, and a 64 MB download was counted to within 0.1%.

## 3. Window with the RAM tab

The simplest tab, used to build the parts that all tabs share.

- [x] Window process, header with temperatures, tab bar, light and dark appearance
- [x] Tab lifecycle: load, unload, purge after 0.5 seconds, footprint check
- [x] Area chart, ring, stacked bar and rows
- [x] Own processes through `proc_pid_rusage`
- [x] Tool runner, then system processes through `top`
- [x] Full names and icons for processes

**Pass:** window process at 10 MB or less, opening peak at 15 MB or less, looks like the screenshot.

**Result:** 6.2 MB, peak 7.6 MB.

## 4. Battery tab

- [x] Power flow with the new sizes, and tests for all four states
- [x] Caption, 60-bar history, details, capacity bar
- [x] Power adapter section, shown only while plugged in
- [x] Energy list through `top`
- [x] Tab-change test: switch 50 times and record the footprint after each purge

**Pass:** all four states shown correctly with test data, and the real state correct within 2
seconds of plugging in and unplugging. 10 MB or less, and no more than 0.5 MB of growth after 50
switches between RAM and Battery. From here on, every new tab has to pass this test too.

**Result:** 6.1 MB, no growth. All four states were checked with test data, and *on adapter* with real data. A
real plug and unplug still has to be tried by hand.

## 5. CPU tab

- [x] Ring, usage chart, one column per core
- [x] Details and average load
- [x] Core types and frequency tables, then frequency through IOReport, loaded only in this tab
- [x] Process list through `ps`

**Pass:** 10 MB or less. Load matches Activity Monitor within 3 points. Leaving the tab stops IOReport.

**Result:** 6.1 MB.

## 6. GPU tab

- [x] Ring and two charts
- [x] GPU time per process
- [x] ANE and FPS through IOReport, reusing the CPU tab's code and loaded only in this tab

**Pass:** 10 MB or less. Leaving the tab stops IOReport.

**Result:** 6.2 MB.

## 7. Network tab

- [x] Two-way chart
- [x] Ping, connectivity grid, latency and jitter, running only while this tab is open
- [x] Totals with reset, interface, addresses
- [x] Public IP through `curl`
- [x] Process list through `nettop`

**Pass:** 10 MB or less. Leaving the tab stops the pings. Works offline, on Wi-Fi and with a VPN, and after switching between networks.

**Result:** 5.9–6.3 MB. Tested on Wi-Fi only. Offline, VPN and changing networks still have to be tried by hand.

## 8. Finish

- [x] Start at login through `SMAppService`
- [x] VoiceOver labels, Reduce motion
- [x] App icon, README, licence notices
- [ ] 24-hour run: memory, CPU, leaks, sleep and wake

**Pass:** every [limit](04-memory-and-cpu.md#results) met after 24 hours.

**Result:** a 1-hour run passed. A 24-hour run has not been done.
