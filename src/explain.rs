//! Words for what is happening: one message at a time on the message clock,
//! otherwise the state of the plants and what holds them back.

use crate::brain::ALARMS;
use crate::plant::{LIMITS, Phase};
use crate::sim::{SKIP, Sim, Stage, Status, Who};
use crate::wire;

pub struct Row {
    /// Name of the signal span that carries this row; it lights up once sent.
    pub span: Option<&'static str>,
    pub label: String,
    pub raw: String,
    pub text: String,
    pub hot: bool,
}

pub struct Detail {
    pub title: String,
    pub time: String,
    pub who: Who,
    pub bad: bool,
    pub why: String,
    pub rows: Vec<Row>,
}

impl Detail {
    fn new(who: Who, title: impl Into<String>, why: impl Into<String>) -> Self {
        Self { title: title.into(), time: String::new(), who, bad: false, why: why.into(), rows: vec![] }
    }
    fn row(mut self, label: impl Into<String>, raw: impl Into<String>, text: impl Into<String>) -> Self {
        self.rows.push(Row { span: None, label: label.into(), raw: raw.into(), text: text.into(), hot: false });
        self
    }
    fn hot(mut self, on: bool) -> Self {
        if let Some(r) = self.rows.last_mut() {
            r.hot = on;
        }
        self
    }
    fn bad(mut self) -> Self {
        self.bad = true;
        self
    }
}

pub fn detail(sim: &Sim) -> Detail {
    if sim.detailed() { stage(sim) } else { state(sim) }
}

fn state(sim: &Sim) -> Detail {
    let c = &sim.world.crop;
    let b = &sim.brain;
    let totals = |d: Detail| {
        d.row("harvested", format!("{:.0} g", sim.picked), format!("in {} harvest{}", sim.harvests, if sim.harvests == 1 { "" } else { "s" }))
            .row("water", format!("{:.0} L", sim.world.used_water), "pumped")
            .row("power", format!("{:.0} kWh", sim.world.used_kwh), "lamp, heat, cooling, fan")
    };
    match sim.status {
        Status::Harvested => {
            return totals(Detail::new(Who::Devices, "Harvested", format!("Done after {} days. Press Enter to sow again, or Esc for another plant.", sim.day())));
        }
        Status::Dead => {
            return totals(Detail::new(Who::Devices, format!("The plants died of {}", c.killer), "The log shows what went wrong. Press Enter to sow again, or Esc to choose something else.")).bad();
        }
        Status::Growing => {}
    }
    let pumping = sim.world.pumping() > 0.3;
    let why = if let Some(a) = sim.worst() {
        format!("{}: {}.", ALARMS[a].1, ALARMS[a].2)
    } else if !b.active {
        "Automation is off. The brain still reads its sensors, but no device moves. Press a to hand control back.".into()
    } else if pumping && b.dose_left > 0.0 {
        let (way, note) = if b.cmd.spray { ("sprayed over the plants", "It cools, dampens the air and wets the leaves.") } else { ("injected into the soil", "Leaves stay dry and little evaporates.") };
        format!("{:.1} of {:.1} L still to be {way}. {note}", b.dose_left, b.dose)
    } else {
        match b.phase {
            Phase::Seed => "The seeds swell and send out roots. They need warm, moist soil and hardly any light.",
            Phase::Seedling => "The first leaves catch very little light, so growth starts slowly and doubles every few days.",
            Phase::Leaves => "Every new leaf catches more light. Growth speeds up until the leaves shade each other.",
            Phase::Flowers => "Flowers open. The air is kept a little drier so pollen stays loose.",
            Phase::Fruit => "Most new growth goes into the fruit now. It needs steady water and more fertilizer.",
            Phase::Ready if sim.plant().fruit.is_some() => "Ripe fruit is waiting. Press Enter to pick it; the plants keep producing.",
            Phase::Ready if sim.plant().regrows => "Full-grown. Press Enter to cut it; it grows back from the stems.",
            Phase::Ready => "Full-grown. Press Enter to harvest.",
        }
        .into()
    };
    let mut d = Detail::new(Who::Camera, b.phase.name(), why);
    d.bad = sim.worst().is_some();
    d.time = format!("day {}", sim.day());
    if !c.up() {
        d = d.row("sprouting", format!("{:.0} %", c.sprout * 100.0), format!("soil {:.1} °C", sim.world.soil_temp));
    } else {
        d = d
            .row("height", format!("{:.1} cm", c.height()), format!("of {:.0} cm full-grown", sim.plant().height))
            .row("growth", format!("{:.0} g/day", c.gain / 0.09), "fresh weight")
            .row("health", format!("{:.0} %", c.health * 100.0), if c.health > 0.95 { "nothing lost" } else if c.limits.iter().any(|l| *l < 0.5) { "in danger" } else { "recovering slowly" });
        let (i, worst) = c.limits.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).unwrap();
        d = if *worst > 0.95 {
            d.row("held back", "no", "only by light").hot(true)
        } else {
            d.row("held back", format!("-{:.0} %", (1.0 - worst) * 100.0), format!("by {}", LIMITS[i]))
        };
    }
    if let Some(f) = &sim.plant().fruit
        && c.flowering()
    {
        d = d.row(f.name, format!("{} ripe", c.ripe()), format!("{} green, {} flowers", c.unripe(), c.flowers()));
    }
    let g = c.harvest_grams();
    d.row("harvest now", format!("{g:.0} g"), if sim.harvests > 0 { format!("{:.0} g already taken", sim.picked) } else { String::new() })
        .row("used", format!("{:.0} L", sim.world.used_water), format!("{:.0} kWh", sim.world.used_kwh))
}

/// Each field with its bytes; `texts` pairs with the fields.
fn fields(mut d: Detail, sim: &Sim, names: &[(&'static str, usize)], texts: Vec<String>) -> Detail {
    let mut at = 0;
    for ((name, len), text) in names.iter().zip(texts) {
        let bytes = &sim.frame[at.min(sim.frame.len())..(at + len).min(sim.frame.len())];
        at += len;
        let raw = if bytes.len() > 4 { format!("{} bytes", bytes.len()) } else { bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ") };
        d.rows.push(Row { span: Some(name), label: (*name).into(), raw, text, hot: false });
    }
    d
}

/// The question a Modbus device answers.
fn asked(d: Detail, address: u8, count: u16) -> Detail {
    let q: Vec<String> = wire::ask(address, count).iter().map(|b| format!("{b:02X}")).collect();
    d.row("Question", format!("{} ..", q[..2].join(" ")), format!("device {address}, send {count} register{}", if count == 1 { "" } else { "s" }))
}

fn stage(sim: &Sim) -> Detail {
    let b = &sim.brain;
    let (g, c, w) = (&b.got, &b.cmd, &b.want);
    let who = sim.stage.who();
    if sim.silent {
        let why = "No answer. After several silent rounds the brain stops trusting the old value and falls back to an estimate.";
        let why = if matches!(sim.stage, Stage::Command | Stage::Confirm) { "The driver board does not answer. Without commands it switches everything off after 10 rounds, so nothing floods or overheats." } else { why };
        return Detail::new(who, format!("{} · no answer", sim.stage.name()), why).bad();
    }
    if sim.damaged {
        let mut d = Detail::new(who, format!("{} · damaged", sim.stage.name()), "A bit flipped on the way. The checksum does not match, so the receiver drops the message and it is sent again.").bad();
        let bytes: Vec<String> = sim.frame.iter().map(|b| format!("{b:02X}")).collect();
        for (i, part) in bytes.chunks(8).enumerate() {
            d = d.row(if i == 0 { "received" } else { "" }, part.join(" "), "");
        }
        return d;
    }
    let ok = || "✓ checksum".to_string();
    match sim.stage {
        Stage::Air => {
            let (t, rh) = g.air.unwrap_or_default();
            let d = Detail::new(who, "Air sensor → brain", "Temperature and humidity between the leaves. Each number carries its own checksum.");
            fields(d, sim, wire::AIR_FIELDS, vec!["sensor 0x44, read".into(), format!("{t:.1} °C"), ok(), format!("{rh:.0} % humidity"), ok()])
        }
        Stage::Co2 => {
            let d = Detail::new(who, "CO₂ sensor → brain", "Leaves build themselves from CO₂. In a closed box they use it up within minutes, so the fan has to bring fresh air.");
            fields(d, sim, wire::CO2_FIELDS, vec!["sensor 0x62, read".into(), format!("{:.0} ppm (outside 420)", g.co2.unwrap_or(0.0)), ok(), "not used".into()])
        }
        Stage::Soil => {
            let d = Detail::new(who, "Soil probe → brain", "Four steel pins among the roots measure water, warmth, dissolved fertilizer and acidity.");
            let t = g.soil.map_or(vec![], |s| {
                vec![
                    "device 1".into(),
                    "4 registers follow".into(),
                    format!("{:.1} %, {:.0} % of usable", s.share * 100.0, b.water * 100.0),
                    format!("{:.1} °C", s.temp),
                    format!("{:.2} mS/cm of food", s.ec),
                    format!("pH {:.2}", s.ph),
                    ok(),
                ]
            });
            fields(asked(d, wire::SOIL, 4), sim, wire::SOIL_FIELDS, t)
        }
        Stage::Light => {
            let d = Detail::new(who, "Light mast → brain", "Light at leaf height, and the weather outside. The brain adds the light up over the day.");
            let t = g.mast.map_or(vec![], |m| {
                vec!["device 2".into(), "3 registers follow".into(), format!("{:.0} µmol/m²/s, sun and lamp", m.light), format!("{:.1} °C", m.out_temp), format!("{:.0} % humidity", m.out_humidity), ok()]
            });
            fields(asked(d, wire::MAST, 3), sim, wire::MAST_FIELDS, t)
        }
        Stage::Tank => {
            let d = Detail::new(who, "Tank level → brain", "Also a check on the pump: if it runs and the level does not fall, the pump is broken.");
            fields(asked(d, wire::TANK, 1), sim, wire::TANK_FIELDS, vec!["device 3".into(), "1 register follows".into(), format!("{:.1} L", g.tank.unwrap_or(0.0)), ok()])
        }
        Stage::Camera => {
            let d = Detail::new(who, "Camera → brain", "The camera module measures its own picture and sends only the results. From them the brain tells how far the plants are.");
            let l = g.look.unwrap_or_default();
            let pct = |v: f64, s: &str| format!("{:.0} % {s}", v * 100.0);
            let t = vec![
                "12 bytes follow".into(),
                format!("{:.1} % of the picture is plant", l.cover * 100.0),
                format!("{:.1} cm tall", l.height),
                pct(l.green, "green"),
                pct(l.spots, "with white spots"),
                pct(l.droop, "hanging"),
                l.flowers.to_string(),
                l.unripe.to_string(),
                l.ripe.to_string(),
                ok(),
            ];
            fields(d, sim, wire::LOOK_FIELDS, t)
        }
        Stage::Decide => Detail::new(who, format!("Brain decides · {}", b.phase.name().to_lowercase()), "Every reading is compared with what this plant wants in this phase and at this hour.")
            .row("temperature", format!("{:.0}-{:.0} °C", w.temp.0, w.temp.1), b.why_climate)
            .hot(c.heater + c.cooler > 0.0)
            .row("humidity", format!("{:.0} %", w.humidity), b.why_humidity)
            .hot(b.why_humidity.starts_with("too"))
            .row("fresh air", "> 390 ppm", b.why_air)
            .hot(b.why_air.starts_with("fan"))
            .row("light", format!("{:.1} mol", w.dli), b.why_light)
            .hot(c.lamp > 0.0)
            .row("water", format!("> {:.0} %", w.water.0 * 100.0), b.why_water)
            .hot(c.pump > 0.0)
            .row("fertilizer", format!("{:.1} mS", w.ec), g.soil.map_or("unknown", |s| if s.ec < w.ec * 0.8 { "too little: stronger next time" } else if s.ec > w.ec * 1.3 { "plenty: weaker next time" } else { "just right" })),
        Stage::Command => {
            let d = Detail::new(who, "Brain → driver board", "Sets every device, every minute, so the board knows the brain is alive.");
            let pct = |v: f64| if v > 0.0 { format!("{:.0} %", v * 100.0) } else { "off".into() };
            let t = vec![
                "device 16".into(),
                "write 9 registers".into(),
                pct(c.pump),
                if c.spray { "spray nozzles".into() } else { "into the soil".into() },
                format!("mix to {:.1} mS/cm", c.feed_ec),
                format!("mix to pH {:.1}", c.feed_ph),
                pct(c.lamp),
                pct(c.heater),
                pct(c.cooler),
                pct(c.fan),
                if c.refill { "open, filling".into() } else { "closed".into() },
                ok(),
            ];
            fields(d, sim, wire::DRIVE_FIELDS, t)
        }
        Stage::Confirm => {
            let d = Detail::new(who, "Driver board → brain", "The board repeats the start of the command. Now the brain knows that it arrived.");
            fields(d, sim, wire::ACK_FIELDS, vec!["device 16".into(), "written".into(), "from register 0".into(), "9 registers".into(), ok()])
        }
        Stage::Grow => {
            let mut d = Detail::new(who, "Growing", format!("The devices work and the plants grow for {:.0} minutes. The rounds in between are not drawn.", SKIP / 60.0))
                .row("light", format!("{:.0} µmol", sim.world.light()), format!("{:.1} mol/m² so far today", b.dli))
                .row("pump", format!("{:.0} %", sim.world.pumping() * 100.0), b.why_water)
                .row("growth", format!("{:.0} g/day", sim.world.crop.gain / 0.09), "fresh weight")
                .row("height", format!("{:.1} cm", sim.world.crop.height()), b.phase.name().to_lowercase());
            d.time = "1 h".into();
            d
        }
    }
}
