# Scope and interface

The [interactive mockup](../reports/ui-proposal/ui-proposal.html) shows this design with made-up values. Open it in a browser.

## Menu bar

One item, drawn as a single image with these segments:

```
 10K4M   C40%  31°   [78]
 R49%    G20%  32°
network  CPU   temp  battery
RAM      GPU
```

| Segment | Top line | Bottom line |
|---|---|---|
| Network and RAM | upload, then download, with no space between | RAM used, with `R` |
| CPU and GPU | CPU, with `C` | GPU, with `G` |
| Temperature | CPU | GPU |
| Battery | percentage in a coloured battery like macOS's own, with a bolt while plugged in, on one line | |

- Each temperature sits to the right of the usage it belongs to.
- Clicking a line opens its tab. Clicking the battery opens Battery.
- Clicking again closes the window. Right-click shows a menu with **Start at Login** and **Quit**.
- Clicking the coffee cup opens the [caffeinate](#caffeinate) menu.
- Text is 10 pt, with 4 pt of space on each side of a segment. There are no dots, arrows or labels.
- A segment is only as wide as its text. It widens at once when the text gets longer, and narrows after
  10 seconds of shorter text, so its neighbours do not jump around.

### Network speeds in the menu bar

Per second, at most two digits and never a decimal. The window shows full units, such as `8 KB/s`.

| Actual speed | Shown |
|---|---|
| under 0.5 KB/s | `0K` |
| up to 99 KB/s | `1K` to `99K` |
| 100 to 499 KB/s | `99K`, meaning "99K or more" |
| 500 KB/s to 99 MB/s | `1M` to `99M` |
| 100 to 499 MB/s | `99M` |
| 500 MB/s and above | `1G` and up |

Speeds of 100 to 499 do not fit in two digits, so they stay at 99 until they round to the next unit.

**Trade-off:** the segments move as one block. They cannot be dragged apart in the menu bar.

## The window

320 pt wide with 304 pt of content, so that PowerFlow's diagram fits at its own size. It follows the system's light or dark appearance.

```
┌──────────────────────────────────┐
│ CPU 31°      Battery     GPU 31° │  header, the same in every tab
│ [CPU][GPU][RAM][Network][Battery]│  tab bar
│ ...                              │  content of the tab
└──────────────────────────────────┘
```

On a small screen the process list gets shorter, so that the window always fits.

In every process list:

- Pointing at a row shows a cross in place of its icon. Clicking the cross force quits that process at once, without asking. The row then says **Ended**.
- System processes show no cross, because macOS does not let a normal user end them.
- The list holds still while the pointer is on it, so that a click cannot hit a process that has just moved there.
- The bars button next to **Top processes** opens Activity Monitor on the matching page. It has no GPU page, so from the GPU tab it opens on the page used last.

The header replaces the Activity Monitor and settings buttons that Stats has there. Both
temperatures are averages over all core sensors, refreshed every 2 seconds.

## Tabs

Sections are listed from top to bottom, following the screenshots.

### CPU

The layout of Stats' CPU popup.

| Section | Content |
|---|---|
| Dashboard | ring split into system and user; temperature, frequency, uptime |
| Usage history | area chart, 180 samples; below it, one column per core |
| Details | system, user, idle, then the average of each core type |
| Frequency | all cores, then each core type |
| Average load | 1, 5 and 15 minutes |
| Top processes | 8 rows: icon, name, CPU % |

Core types depend on the chip. This M5 has 4 Super cores (orange) and 6 Efficiency cores (teal).
Performance cores (indigo) appear only on chips that have them.

### GPU

| Section | Content |
|---|---|
| Dashboard | usage ring; ANE utilization, memory usage, FPS |
| Usage history | area chart, 180 samples |
| Memory usage history | area chart, 180 samples, half height |
| Top processes | 8 rows: icon, name, GPU % |

### RAM

| Section | Content |
|---|---|
| Dashboard | ring split into app, wired, compressed; usage, memory pressure %, swap |
| Usage history | area chart, 180 samples |
| Details | used, stacked bar, app, wired, compressed, free, pressure level |
| Top processes | 8 rows: icon, name, memory |

### Network

| Section | Content |
|---|---|
| Dashboard | upload and download speed; online state, latency, jitter |
| Usage history | upload above the axis, download below, with the peak of each |
| Connectivity history | 30 × 3 grid: green online, red offline, gray for time the tab was closed |
| Details | total upload and download, with a reset button |
| Interface | interface, status, physical address |
| Address | local IP, public IPv4 and IPv6 with country code, with a refresh button |
| Top processes | 8 rows: icon, name, download, upload |

- Totals start at zero. The totals in Stats are not imported.
- Connectivity is checked only while this tab is open. Earlier results are kept, and one gray
  square marks each period in between.
- The Wi-Fi name is not shown, because macOS requires Location permission for it.

### Battery

| Section | Content |
|---|---|
| **Power flow** | [animated diagram](05-power-flow.md), replacing the battery picture and percentage |
| Charge bar | `77%` and an icon for the state, in the [battery's colour](#battery-colours) |
| Low Power Mode | a switch below the diagram, showing whether it is on |
| Usage history | 60 bars, 12 minutes each, so 12 hours, in the colour of their time |
| Details | source, time to charge or discharge |
| Battery | maximum and design capacity with bar, health, cycles, temperature, power, current, voltage |
| Power adapter | charger watts, volts and amps; only while plugged in |
| Top processes | 8 rows: icon, name, energy impact |

Clicking the **Low Power Mode** switch opens the Battery page of System Settings. It does not change the mode itself, because
that needs an administrator's password.

#### Battery colours

The battery in the menu bar, the charge bar, the power flow and the history bars share these. The first that applies counts:

| Colour | Meaning |
|---|---|
| Yellow | Low Power Mode is on, with or without a charger |
| Green | a charger is connected, even if the battery is not charging |
| Blue | running on battery |

## Left out

Disk, fan, clock and Bluetooth modules; the Wi-Fi name; the settings window; widget styles; notifications;
desktop widgets; remote monitoring; updates; translations; Intel Macs.

## Caffeinate

The coffee cup at the right end of the menu bar item keeps the Mac awake, like Raycast's Coffee.

| Cup | Meaning |
|---|---|
| Outline | off |
| Full and steaming | on, without an end |
| Full, with a time below | on, with this much left: `10m`, `1:59` from an hour on, or `2d` from a day on |

The menu, from top to bottom:

- **External caffeination:** how many `caffeinate` commands are running. Hidden if there are none.
- **Display:** a switch that keeps the display on. On by default. It also changes a running session, as soon as the menu closes.
- **Lid Closed:** a switch that keeps the Mac awake with its lid closed, while a session is on. Off by default, and only on
  laptops. See [below](#with-the-lid-closed).
- **Turn Screen Off:** turns only the screen off, after a second. Moving the mouse or pressing a key turns it on again.
- **Indefinitely**, or **10 Minutes** to **12 Hours**. The current one is checked and counts down.
- **Until…** asks for a date and time. Its quick picks start at once: tonight 11 PM, tomorrow 9 AM, and Monday 9 AM
  (Friday on Sundays and Mondays). For anything else there is a date field and a time field. The line below puts the choice
  into words, such as "Tomorrow at 9:00 AM, 14h 20m from now".
- **Stop Caffeinate**, while a session is on.

A session ends when Rstats quits. Unless **Lid Closed** is on, closing the lid still puts the Mac to sleep.

### With the lid closed

- The display turns off when the lid closes, unless another display is connected.
- The Mac goes to sleep after all if macOS reports a serious temperature, or at 20% charge without a charger. It then
  stays that way until the lid is opened, instead of waking up again once it has cooled down.
- Do not carry the Mac in a bag like this. It gets warm, and the checks only react once it is.
