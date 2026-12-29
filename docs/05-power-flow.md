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
```

A band of light moves in the direction of the flow.

## States

The logic is PowerFlow's [`flow.rs`](https://github.com/abhinavdev24/PowerFlow/blob/main/rust/src/flow.rs), including its tests.

| State | Flow | Condition |
|---|---|---|
| On battery | battery → laptop | not plugged in |
| Charging | charger → battery and laptop | plugged in and charging |
| Battery assisting | charger and battery → laptop | plugged in, battery giving more than 0.3 W |
| On adapter | charger → laptop | plugged in, otherwise |

```mermaid
flowchart TD
    plugged{"Plugged in?"}
    plugged -->|no| on["<b>On battery</b><br/>battery → laptop"]
    plugged -->|yes| charging{"Charging?"}
    charging -->|yes| charge["<b>Charging</b><br/>charger → battery<br/>and laptop"]
    charging -->|no| gives{"Battery giving<br/>more than 0.3 W?"}
    gives -->|yes| assist["<b>Battery assisting</b><br/>charger and battery<br/>→ laptop"]
    gives -->|no| adapter["<b>On adapter</b><br/>charger → laptop"]
```

The colour does not depend on the state. The ribbons and the charge bar above them share the
[battery colours](01-scope-and-ui.md#battery-colours), where PowerFlow has a colour for each state.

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

The same as PowerFlow: a 34 pt charge bar, a 14 pt gap, and a diagram of 288 × 180 pt. The window
is 320 pt wide, like PowerFlow's, so that the diagram fits at full width.

## Drawing

Taken from PowerFlow's [`ribbons.rs`](https://github.com/abhinavdev24/PowerFlow/blob/main/rust/src/panel/ribbons.rs):

- Each ribbon is a gradient layer behind a ribbon-shaped mask, with a small label on top.
- The animation shifts the gradient's colour positions over 1.6 seconds, repeating at 15–30 frames per second.
- The window server runs it, so Rstats does no work per frame.
- Boxes and icons are part of the gray bitmap. Only a box's outer corners are round, so the ribbon joins it in a straight seam.
- The charger box shows its rating below the bolt.
- In the dark look, everything that does not move is identical to PowerFlow, pixel for pixel, apart from the colour.
- PowerFlow has no light look. On Rstats' white background, text and icons are dark and the boxes light gray.
- With **Reduce motion** turned on in System Settings, the gradient stays still.
