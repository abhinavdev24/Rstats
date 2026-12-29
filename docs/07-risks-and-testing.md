# Risks and testing

## Risks

| Risk | Effect | Response |
|---|---|---|
| macOS renames the class of the item's mirrors | menu bar shows old values, memory rises by 1.6 MB | check after every major update; see [mirrors](02-architecture.md#the-menu-bar-item-and-its-mirrors) |
| Frameworks keep memory after leaving a tab | window grows with use | footprint check replaces the process above 10 MB |
| Undocumented parts change: SMC keys, IOReport, `AppUsage`, allocator settings, sandbox rule | a value is missing, or memory rises | look functions up at run time; show `–` for that value and keep going |
| `ps`, `top` or `nettop` changes its output | empty process list | find columns by header name; keep the last good list |
| `top` uses too much CPU | more than 1% while two of the tabs are open | already limited to every 10 s; can go to 15 s |
| Frequency table and state count do not match on another chip | wrong CPU frequency | hide the Frequency section, as Stats does |
| New chip without known sensor keys | no temperature | show `–`; add the keys |
| Ping blocked by a network | shown as offline | treat as online if the interface is up and receiving data |
| Unchecked Objective-C calls | crash | compare each signature with Apple's headers; the window can crash without affecting the menu bar |

Only the M5 is available for testing. Support for M1 to M4 rests on the key lists from Stats.

Not a public function: keeping the Mac awake with its **lid closed**. If macOS stops accepting it, the switch has no effect and the
Mac sleeps as usual. Tested on macOS 27.3.1: awake for 7 minutes with the lid closed, on battery and without a gap. The battery and
heat limits have only been tested with made-up values.

## Automated tests

`cargo test`, for logic without system calls:

- power flow states and geometry, with the new sizes
- history: wrap-around, gaps, half-finished writes, wrong version
- rates: counter resets, interface changes, sleep
- parsing of saved `ps`, `top`, `nettop` and `curl` output, including names with spaces and commas
- formatting of bytes, speeds and times
- sorting and merging of process lists
- late results from a tab that was left are ignored

## Checking values

| Value | Compare with |
|---|---|
| CPU | Activity Monitor, `top -l 2 -n 0` |
| CPU frequency | Stats; `sudo powermetrics -s cpu_power -n 1` |
| RAM | Activity Monitor, `vm_stat`, `memory_pressure`, `sysctl vm.swapusage` |
| GPU | `ioreg -rc IOAccelerator -d1 -w0` |
| Network speed | `netstat -ib` before and after a large download |
| Battery | `ioreg -rn AppleSmartBattery -w0`, `pmset -g batt` |
| Temperatures, ANE, FPS | Stats, running side by side |

Checked on 2026-12-28: CPU, compressed memory, swap, memory pressure, GPU, network totals and battery status
agreed. Temperatures, frequency, ANE, FPS and the process lists look plausible but were not compared.

## Test hooks

Debug builds only, following PowerFlow:

| Variable | Effect |
|---|---|
| `RS_DEMO=c`, `a`, `p`, `d` or `m` | made-up charging, assisting, on adapter, on battery or measuring; also in the menu bar |
| `RS_STAY=1` | window stays open when clicking elsewhere |
| `RS_LOOK=dark` or `light` | ignores the system's appearance |
| `RS_PNG=file.png` | saves a picture of the window after 5 seconds, or `RS_WAIT` seconds, then exits |
| `RS_FRAMES=24` | with `RS_PNG`: saves this many pictures of one round of the animation |
| `RS_PRIVATE=1` | shows example addresses, for screenshots |
| `RS_BAR_PNG=file.png` | saves a picture of the menu bar item |
| `RS_SWITCH=50` | changes tab 50 times and prints the footprint after each purge |
| `RS_CAFFEINE=10` | starts a caffeinate session of this many minutes, or without an end for 0 |
| `RS_CUP=1` | opens the caffeinate menu after 2 seconds |
| `RS_KEYS=3` | in that menu, presses the down arrow this many times and then return |
| `RS_PICK=1` | in the **Until…** dialog, clicks the quick pick with this number, from 0 |
| `RS_SCREEN=/bin/echo` | **Turn Screen Off** runs this instead of `pmset` |
| `RS_FLIP=1` | in that menu, uses the **Display** switch, or with `2` the **Lid Closed** switch |
| `RS_CLICK=1` | acts out a click on the menu bar item every 4 seconds |
| `RS_POINT=name` | after 3 seconds, points at the cross of the process with this name |
| `RS_KILL=1` | with `RS_POINT`: also clicks the cross, which really ends the process |
| `RS_MONITOR=1` | opens Activity Monitor |
| `RS_LOW=1` or `0` | shows Low Power Mode as on or off, also in the menu bar |
| `RS_LINK=1` | clicks the **Low Power Mode** switch, which opens System Settings |
| `RS_ROOM=800` | acts as if the screen were this high |
| `RS_LIMIT=1` | footprint in MB above which a new window takes over |
| `RS_PURGE=8` | redraws between purges in the menu bar process |
| `RS_AWAKE=1` | keeps sampling while the display is off |
| `RS_HISTORY=test.bin` | uses another history file |

```bash
./bundle.sh --debug && open --env RS_AWAKE=1 Rstats.app
RS_DEMO=c RS_STAY=1 RS_PNG=charging.png target/debug/rstats --panel 4 1100 1080 120 24
```

The number after `--panel` is the tab, from 0 (CPU) to 4 (Battery), followed by the icon's position.

## Checks by hand

- Always start with `open Rstats.app`. Some problems never appear when started from a terminal.
- Light and dark mode, light and dark wallpaper, two displays, a full-screen app, a notch with a full menu bar.
- Sleep and wake, plugging in, changing networks, quitting while the window is open.
- Quit PowerFlow and Stats before measuring total CPU, and keep Stats for comparing values.

## Licences

Stats is MIT-licensed, copyright Serhiy Mytrovtsiy. The sensor key lists come from it, so its
licence notice must be included. PowerFlow is MIT-licensed too.
