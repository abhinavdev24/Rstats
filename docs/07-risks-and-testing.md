# Risks and testing

## Risks

| Risk | Effect | Response |
|---|---|---|
| Regular redraws keep the menu bar process above 9 MB | main goal missed | milestone 1 tests this before anything else |
| Frameworks keep memory after leaving a tab | window grows with use | footprint check replaces the process above 10 MB |
| Undocumented parts change: SMC keys, IOReport, `AppUsage`, allocator settings, sandbox rule | a value is missing, or memory rises | look functions up at run time; show `–` for that value and keep going |
| `ps`, `top` or `nettop` changes its output | empty process list | find columns by header name; keep the last good list |
| `top` uses too much CPU | over budget in two tabs | already limited to every 10 s; can go to 15 s |
| Frequency table and state count do not match on another chip | wrong CPU frequency | hide the Frequency section, as Stats does |
| New chip without known sensor keys | no temperature | show `–`; add the keys |
| Ping blocked by a network | shown as offline | treat as online if the interface is up and receiving data |
| Unchecked Objective-C calls | crash | compare each signature with Apple's headers; the window can crash without affecting the menu bar |

Only the M5 is available for testing. Support for M1 to M4 rests on the key lists from Stats.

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
| RAM | Activity Monitor, `vm_stat`, `memory_pressure` |
| GPU | `ioreg -rc IOAccelerator -d1 -w0` |
| Network speed | `netstat -ib` before and after a large download |
| Battery | `ioreg -rn AppleSmartBattery -w0`, `pmset -g batt` |
| Temperatures, ANE, FPS | Stats, running side by side |

## Test hooks

Debug builds only, following PowerFlow:

| Variable | Effect |
|---|---|
| `RS_DEMO` | made-up data, including each battery state |
| `RS_SWITCH=50` | changes tab 50 times and prints the footprint after each purge |
| `RS_STAY=1` | window stays open when clicking elsewhere |
| `RS_PNG=file.png` | saves a picture of the window, then exits |

## Checks by hand

- Always start with `open rstats.app`. Some problems never appear when started from a terminal.
- Light and dark mode, light and dark wallpaper, two displays, a full-screen app, a notch with a full menu bar.
- Sleep and wake, plugging in, changing networks, quitting while the window is open.
- Quit PowerFlow and Stats before measuring total CPU, and keep Stats for comparing values.

## Licences

Stats is MIT-licensed, copyright Serhiy Mytrovtsiy. The sensor key lists come from it, so its
licence notice must be included. PowerFlow is MIT-licensed too.
