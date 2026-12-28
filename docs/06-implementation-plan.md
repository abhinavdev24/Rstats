# Implementation plan

Each milestone ends in something that runs and has a pass condition. Memory is measured at every
one, so a regression is found where it was introduced.

## 1. Menu bar item

Settle the largest unknown first: a menu bar process that redraws regularly.

- [ ] Create the crate, `bundle.sh` and `Info.plist` from PowerFlow, with bundle ID `com.local.rstats`
- [ ] Copy `sys/`, `slim.rs` and `draw/`
- [ ] Draw the segments with made-up values that change every 2 seconds
- [ ] CPU and GPU in one segment, `C40%` over `G20%`
- [ ] Network and RAM in one segment, `10K4M` over `R49%`, with tests for the two-digit speeds
- [ ] Find which segment was clicked, and which line of it
- [ ] Compare `setImage:` with setting a layer's contents, for both memory and CPU

**Pass:** 9 MB or less after 1 hour, less than 1% CPU, icon appears with `open rstats.app`.
**If it fails:** redraw every 5 seconds, then reduce segments. Do not continue until this is settled.

## 2. Readers and history

- [ ] CPU, GPU, RAM and network totals
- [ ] SMC temperatures, with keys for M1 to M5
- [ ] Battery status, updated by notification
- [ ] Shared history file, with sequence counter and gaps
- [ ] `rstats --dump`, which prints every reading once (debug builds only)

**Pass:** values match the [reference tools](07-risks-and-testing.md#checking-values), and memory stays within milestone 1's limit.

## 3. Window with the RAM tab

The simplest tab, used to build the parts that all tabs share.

- [ ] Window process, header with temperatures, tab bar, light and dark appearance
- [ ] Tab lifecycle: load, unload, purge after 0.5 seconds, footprint check
- [ ] Area chart, ring, stacked bar and rows
- [ ] Own processes through `proc_pid_rusage`
- [ ] Tool runner, then system processes through `top`
- [ ] Full names and icons for processes

**Pass:** window process at 10 MB or less, opening peak at 15 MB or less, looks like the screenshot.

## 4. Battery tab

- [ ] Power flow with the new sizes, and tests for all four states
- [ ] Caption, 60-bar history, details, capacity bar
- [ ] Power adapter section, shown only while plugged in
- [ ] Energy list through `top`
- [ ] Tab-change test: switch 50 times and record the footprint after each purge

**Pass:** all four states shown correctly with test data, and the real state correct within 2
seconds of plugging in and unplugging. 10 MB or less, and no more than 0.5 MB of growth after 50
switches between RAM and Battery. From here on, every new tab has to pass this test too.

## 5. CPU tab

- [ ] Ring, usage chart, one column per core
- [ ] Details and average load
- [ ] Core types and frequency tables, then frequency through IOReport, loaded only in this tab
- [ ] Process list through `ps`

**Pass:** 10 MB or less. Load matches Activity Monitor within 3 points. Leaving the tab stops IOReport.

## 6. GPU tab

- [ ] Ring and two charts
- [ ] GPU time per process
- [ ] ANE and FPS through IOReport, reusing the CPU tab's code and loaded only in this tab

**Pass:** 10 MB or less. Leaving the tab stops IOReport.

## 7. Network tab

- [ ] Two-way chart
- [ ] Ping, connectivity grid, latency and jitter, running only while this tab is open
- [ ] Totals with reset, interface, addresses
- [ ] Public IP through `curl`
- [ ] Process list through `nettop`

**Pass:** 10 MB or less. Leaving the tab stops the pings. Works offline, on Wi-Fi and with a VPN, and after switching between networks.

## 8. Finish

- [ ] Start at login through `SMAppService`
- [ ] VoiceOver labels, Reduce motion
- [ ] App icon, README, licence notices
- [ ] 24-hour run: memory, CPU, leaks, sleep and wake

**Pass:** every [budget](04-memory-and-cpu.md#budgets) met after 24 hours. The results replace the targets in that document.

## Order

Milestones 1 to 3 depend on each other. Milestones 4 to 7 are nearly independent and can be done in
any order. Battery comes first because most of its code exists. CPU comes before GPU because it introduces IOReport.
