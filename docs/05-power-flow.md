# Power flow

The Battery tab opens with an animated diagram of where power comes from and where it goes. It
replaces the battery picture and percentage that Stats shows there.

```
on battery                           charging
┌────┬─────────────────────┬────┐    ┌────┬──────────────╮  ┌────┐
│    │░░░░░░▒▒▒▓▓▓███▓▓▒▒░░│    │    │    │░░▒▒▓ 12.0 W ▓▒╰──┤batt│
│batt│        4.0 W        │ mac│    │plug│▒▓▓██▓▒       ╭──┼────┤
│    │░░░░░░▒▒▒▓▓▓███▓▓▒▒░░│    │    │    │░░▒▒▓ 20.0 W ▓▒╰──┤ mac│
└────┴─────────────────────┴────┘    └────┴─────────────────┴────┘
          77% · On battery                    77% · Charging
```

A band of light moves in the direction of the flow.

## States

The logic is PowerFlow's [`flow.rs`](../../battery/rust/src/flow.rs), including its tests.

| State | Flow | Colour | Condition |
|---|---|---|---|
| On battery | battery → laptop | yellow | not plugged in |
| Charging | charger → battery and laptop | green | plugged in and charging |
| Battery assisting | charger and battery → laptop | orange | plugged in, battery giving more than 0.3 W |
| On adapter | charger → laptop | blue | plugged in, otherwise |

The plugged-in and charging flags decide the state, because they update at once. The wattages can lag.

## Values

| Label | Source |
|---|---|
| Battery | `Voltage` × `Amperage`, sign-extended |
| Charger input | `PowerTelemetryData.SystemPowerIn` |
| Laptop load | `PowerTelemetryData.SystemLoad` |

- If `Amperage` is 0 while plugged in, battery power is charger input minus load.
- Charger readings are ignored when unplugged, because they go stale.
- Below 1 V of charger voltage, the label says "Measuring…".

The **Power** row further down uses the same battery value, so both always agree.

## Size

PowerFlow's diagram is 288 × 180 pt. This one has to fit where Stats has a 120 pt dashboard.

| | PowerFlow | rstats |
|---|---|---|
| Width | 288 | 280 |
| Height | 180 | 120 |
| Total thickness of the flow | 120 | 100 |
| Gap between two stacked boxes | 26 | 16 |
| Smallest box | 46 | 40 |
| Box width | 46 | 46 |
| Caption below | – | 20 |

Two boxes plus the gap need 116 pt, so they fit. The two smallest boxes add up to 80, below the
total of 100, so sharing by power still works.

The percentage goes in the caption and not in the battery box, because **On adapter** has no battery box.

## Drawing

Taken from PowerFlow's [`ribbons.rs`](../../battery/rust/src/panel/ribbons.rs):

- Each ribbon is a gradient layer behind a ribbon-shaped mask, with a small label on top.
- The animation shifts the gradient's colour positions over 1.6 seconds, repeating at 15–30 frames per second.
- The window server runs it, so rstats does no work per frame.
- Boxes and icons are part of the gray bitmap.
- Colours need a check in light mode. White labels on yellow are hard to read there, so light mode
  uses dark labels.
- With **Reduce motion** turned on in System Settings, the gradient stays still.
