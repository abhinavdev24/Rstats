# Data sources

All of these were used by the finished app on an M5 Mac, as a normal user.
[Results](07-risks-and-testing.md#checking-values) lists which values were compared with macOS's own tools.

```mermaid
flowchart LR
    always["<b>Read all the time</b><br/>Kernel: CPU, RAM, network<br/>I/O registry: GPU, battery<br/>SMC: temperatures"]
    tab["<b>Read for the open tab</b><br/>IOReport: clock, ANE, FPS<br/>Tools: processes, public IP<br/>Ping: latency, online state<br/>Details: cores, charger"]
    bar["<b>Menu bar process</b>"]
    window["<b>Window process</b>"]

    always --> bar
    bar -->|"shared history"| window
    tab --> window
```

## Totals

| Value | Source |
|---|---|
| CPU %, system, user, idle | `host_statistics`, `HOST_CPU_LOAD_INFO`: change in ticks |
| Load per core | `host_processor_info`: change in ticks |
| Core types | `cluster-type` of each CPU in the I/O registry |
| CPU frequency | IOReport group `CPU Stats`: time in each state × the state's frequency |
| State frequencies | `pmgr` in the I/O registry, `voltage-states1-sram` (Efficiency), `voltage-states5-sram` (Super) |
| Average load, uptime | `vm.loadavg`, `kern.boottime` |
| GPU % | `IOAccelerator` → `PerformanceStatistics` → `Device Utilization %` |
| GPU memory | same → `In use system memory` |
| ANE % | IOReport group `Energy Model`, channel `ANE`: energy ÷ time ÷ the chip's maximum |
| FPS | IOReport groups `DCP`, `DCPEXT0`…, subgroup `swap`: change in the sum of all channels |
| RAM breakdown | `host_statistics64` |
| RAM pressure | `kern.memorystatus_level`, `kern.memorystatus_vm_pressure_level` |
| Swap | `vm.swapusage` |
| Network bytes | `sysctl` `NET_RT_IFLIST2`, 64-bit counters, added up over `en0` to `en7` |
| Interface name, physical address | `SCNetworkInterface`; `getifaddrs` returns a hidden address |
| Primary interface | `SCDynamicStore`, `State:/Network/Global/IPv4` |
| Latency, jitter | ICMP echo to `1.1.1.1` over an unprivileged datagram socket |
| Public IP, country | `https://1.1.1.1/cdn-cgi/trace` through `curl` |
| Battery, charger, load | `AppleSmartBattery` in the I/O registry |
| Low Power Mode | `NSProcessInfo`, `isLowPowerModeEnabled`: the setting for the power source in use |

### Formulas

- CPU used = system + user. "Nice" time counts only toward the total, as in Stats.
- A core type's frequency is the average of its cores, weighted by time in each state and leaving out idle time.
  On this M5 there are 8 states for Efficiency cores and 19 for Super cores, matching the frequency tables.
- Memory from `host_processor_info` must be released after every call, or the process leaks.
- RAM used = active + inactive + speculative + wired + compressed − purgeable − external.
- RAM app = used − wired − compressed. Free = total − used.
- RAM pressure % = 100 − `kern.memorystatus_level`.
- ANE % is an estimate, because Apple does not publish the maximum. Stats assumes 8 W for the M5.
- Jitter moves 1/16 of the way to each new difference between two latencies.

## CPU and GPU temperature

The average of the SMC sensors that Stats marks for averaging. They differ by chip generation, so
the lists come from [`values.swift`](https://github.com/exelban/stats/blob/master/Modules/Sensors/values.swift).

| On this M5 | Keys listed | Keys that answered | Reading |
|---|---|---|---|
| CPU | 18 | 11 | 30–33° |
| GPU | 8 | 8 | 30.5° |

- The missing keys are normal: the list covers every M5 variant.
- At launch, each key for the chip is tried once. Only those that answer are kept, with their size.
- Readings below 10° or above 120° are ignored.
- An unknown chip shows `–`, never a guess.

## Top processes

| Tab | Source | Interval | Measured |
|---|---|---|---|
| CPU | `/bin/ps -Aceo pid,pcpu,comm -r` | 2 s | 0.04 s, 3 MB |
| GPU | `AppUsage` of each `IOAccelerator` client: change in `accumulatedGPUTime` | 2 s | 0.4 ms |
| RAM, own processes | `proc_pid_rusage`, physical footprint | 2 s | 1 ms |
| RAM, system processes | `/usr/bin/top -l 1 -o mem` | 10 s | 0.7 s, 5 MB |
| Network | `/usr/bin/nettop -P -L 1 -n`: change in bytes | 2 s | under 0.01 s, 3 MB |
| Battery | `/usr/bin/top -l 2 -o power` | 10 s | 1.8 s, 5 MB |

Names from `top` are cut at 16 characters ("Code Helper (Ren"). Rstats looks up the full name by
process ID, which fixes the cut-off names seen in Stats.

macOS refuses to start `ps` and `top` from a sandbox, and Rstats uses one to
[block the GPU driver](04-memory-and-cpu.md#kept-from-powerflow). Its rule therefore lets these two out.

### Why Apple's tools are needed

- **`ps`** runs as root, so it sees system processes. It is quick and already sorted by CPU use.
- **`top`** runs as root. A normal process was refused for 229 of 731 processes, including
  WindowServer, which is the largest one in the RAM tab.
- **`nettop`** has a private Apple entitlement. Calling the same framework directly found 15
  processes where `nettop` found 27. Only one of four system services checked was visible.
- **`curl`** provides HTTPS. Without crates the alternative is loading Apple's networking stack
  into the window process.

`top` is the expensive one, at about 0.65 s of CPU time per run. That is why it runs every 10
seconds, and only in the two tabs that need it.

## Privacy

Rstats sends no usage data. Only these requests leave the Mac,
and none are made while the window is closed:

| Request | When |
|---|---|
| Ping to `1.1.1.1` (Cloudflare) | every 2 s, only while the Network tab is open |
| Public IP lookup at `1.1.1.1` | when the Network tab opens, at most every 10 minutes, and on refresh |

Stats sends its lookup to its developer's own server, `ip.mac-stats.com`. Rstats should not depend on that.
