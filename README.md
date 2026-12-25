# growtalks

**Raise a crop in a fully automatic one square metre greenhouse, in your terminal.** Pick a plant, and a brain board
takes over: it reads its sensors, looks through a camera, and runs pump, fertilizer, lamp, heating, cooling and fan.
Speed up time and watch a season pass in under a minute.

![Cherry tomatoes from seed to first harvest in 81 days, at up to 5 days per second](docs/season.gif)

## Quick start

You need a recent stable [Rust toolchain](https://rustup.rs) (edition 2024).

```sh
cargo run --release
```

1. Pick a plant on the left with `↑` `↓`, the soil with `c`, and a place or problem on the right (`→`).
2. Press `Enter` to sow, then `+` to speed up, to 5 days per second.
3. Press `Enter` again when the plants are ready to harvest.

The terminal must be at least 80×24. About 150×45 with truecolor looks best.

![Start screen with plants, places and what the plant needs](docs/start.png)

## The plants

Nine crops, each with its own needs for warmth, humidity, water, fertilizer, pH and light. All were raised by the brain in
potting mix in the living room, and are shown a few days after becoming ready.

![Basil, mint, cherry tomato, lettuce, strawberry, chili pepper, parsley, coriander and spinach, ready to harvest](docs/plants.png)

## What you see

| Area | Shows |
|---|---|
| Top line | The life of the plant, or the steps of one round of messages |
| Picture | The greenhouse: lamp, fan, climate box, camera, roots, wet and dry soil, tank, pump and fertilizer bottles. `Tab` shows the camera's view |
| Wiring | Sensors on the left, devices on the right, messages moving between them |
| Brain | What this plant wants now, and what the sensors say |
| Message panel | What is happening and why, and what holds growth back |
| Conversation | Log with day and time. `A` air, `S` soil, `L` light, `T` tank, `C` camera, `B` brain, `D` devices |
| Charts | Height and harvest over the whole life; air, water and light over the last days |

The camera's view (`Tab`), from which the brain gets height, cover and colour:

![Basil seen from above, growing until the leaves close](docs/camera.gif)

## How the brain decides

Once per simulated minute it asks every sensor (the camera once an hour), decides, and commands the driver board.
It knows only what the messages report.

| Measured | Compared with | Devices |
|---|---|---|
| Air temperature | Day and night range of the plant | Heater; fan if it is cooler outside, otherwise cooler |
| Humidity | Wish for the phase, lower once mildew is seen | Fan, cooler as a dryer, a little mist |
| CO₂ | 390 ppm | Fan |
| Soil water | Refill level of the plant | Pump, **sprayed** from above or **injected** into the soil |
| Fertilizer and pH in the soil | Wish for the phase | Doser, mixes the next watering stronger, weaker or more acidic |
| Light so far today | Daily need | Lamp, only as much as the sun leaves missing |
| Height, cover, colour, spots, fruit | Growth phases | Changes all wishes above |

Spraying is used for sprouting and for plants that like it, by day. It cools and dampens the air, but wet leaves can get
mildew. Injection keeps leaves dry. `w` forces one or the other.

![Mint watered by spray on the left and through the soil on the right](docs/watering.gif)

## Things to try

### Read the messages

Press `t`. One round is shown step by step, with fields lighting up as their bits are sent. `Space` pauses, `n` goes
one step further, `e` damages a message so its checksum fails.

![One round: every sensor answers, the brain decides and commands the devices](docs/messages.gif)

### Break something

`1` to `6` break and repair devices. The brain is not told; it has to notice. A pump that runs while the tank level
stays the same must be broken.

Here the pump breaks on day 34. The brain notices at the next watering, the leaves hang by day 44, and the basil recovers
after the repair.

![The pump breaks, the soil dries out, the leaves hang, then the pump is repaired](docs/pump.gif)

Without the soil probe (`s`) it estimates the water use. Without the camera (`o`) it goes by the calendar. Without the
cable (`u`) the driver board switches everything off.

### Do without automation

Press `a`, or pick *No automation*, and see how far the plants get.

## Keys

| Key | Action |
|---|---|
| `Enter` | Sow / harvest / sow again |
| `+` `-` | Faster / slower |
| `t` | Clock: growth or single messages |
| `Space` / `n` | Pause / one step |
| `Tab` | Front view or camera picture |
| `w` | Watering: automatic, soil, spray |
| `1`-`6` | Break or repair pump, doser, lamp, heater, cooler, fan |
| `s` `o` `u` | Soil probe, camera, RS-485 cable off / on |
| `e` | Damage the next message |
| `r` | Tap water off / on |
| `a` | Automation off / on |
| `v` | Move the greenhouse elsewhere |
| `PgUp` `PgDn` `End` | Scroll the conversation / jump to latest |
| `Esc` | Choose another plant / go back to this one |
| `?` / `q` | Help / quit |

## Two clocks

- **Growth** (default): from real time to 5 days per second. It slows to 1 hour per second when plants become ready or die.
- **Messages**: one round is shown at a readable pace, then an hour passes without drawing the messages.

## What is simulated

- **Plants:** sprouting, light caught by the leaves, growth, flowers, fruit, wilting, yellowing, mildew, death, regrowth after cutting
- **Air:** heat, humidity, condensation and CO₂ in a small box, with weather and sun outside
- **Soil:** water, dissolved fertilizer, pH, drainage, three growing media
- **Frames:** SHT4x and SCD4x answers over I²C with CRC-8, Modbus RTU over RS-485 with CRC-16, camera measurements over UART
- **Faults:** devices, sensors, cable, tap water and flipped bits

### Limits

This is a learning tool, not growing advice. It has not been checked against real crops or hardware; plant needs are
typical values and the growth model is simplified. The camera frame format is made up, and its measurements come from the
model, not from analysing a picture. Pests, pollination and day-length effects on flowering are not simulated.

## Code

| File | Contents |
|---|---|
| `src/catalog.rs` | Plants, soils, places and problems. Add your own here |
| `src/plant.rs` | Growth model |
| `src/world.rs` | Air, soil, tank, devices, weather |
| `src/brain.rs` | Decisions and alarms |
| `src/wire.rs` | Message formats |
| `src/sim.rs` | Rounds, clocks, events |
| `src/explain.rs` | The texts |
| `src/preview.rs` | The pictures |
| `src/ui.rs` | Drawing |
| `src/main.rs` | Keys |

`cargo test` grows every plant in every soil and place to harvest, checks that faults are noticed from measurements alone
and that every flipped bit is caught, and draws the screen at several sizes.
