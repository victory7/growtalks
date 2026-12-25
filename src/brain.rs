//! The brain board. It knows the plant's needs and what the messages report,
//! never the simulated truth, and decides once a minute what each device does.

use crate::catalog::{Medium, Plant};
use crate::plant::Phase;
use crate::wire::Look;
use crate::world::{BED, DAY, Drive, LAMP_LIGHT, SOIL_FLOW, SPRAY_FLOW, TANK, saturation, vapour};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    Auto,
    Soil,
    Spray,
}

impl Way {
    pub fn name(self) -> &'static str {
        ["automatic", "always into the soil", "always sprayed"][self as usize]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Soil {
    pub share: f64,
    pub temp: f64,
    pub ec: f64,
    pub ph: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Mast {
    pub light: f64,
    pub out_temp: f64,
    pub out_humidity: f64,
}

/// The latest readings. `None` once a device has been silent too long.
#[derive(Clone, Copy, Debug, Default)]
pub struct Got {
    pub air: Option<(f64, f64)>,
    pub co2: Option<f64>,
    pub soil: Option<Soil>,
    pub mast: Option<Mast>,
    pub tank: Option<f64>,
    pub look: Option<Look>,
}

/// What this plant needs in this phase at this hour.
#[derive(Clone, Copy, Debug, Default)]
pub struct Want {
    pub temp: (f64, f64),
    pub humidity: f64,
    pub water: (f64, f64),
    pub ec: f64,
    pub ph: f64,
    pub dli: f64,
    pub day: bool,
    /// Hours of light still to come today.
    pub left: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Alarm {
    Pump,
    Doser,
    Lamp,
    Cold,
    Hot,
    Probe,
    Camera,
    Cable,
    Tank,
    Mildew,
    Wilting,
}

pub const ALARMS: [(Alarm, &str, &str); 11] = [
    (Alarm::Pump, "Pump fault", "it runs, but the tank level does not fall"),
    (Alarm::Doser, "Doser fault", "watering adds no fertilizer"),
    (Alarm::Lamp, "Lamp fault", "it is on, but the mast sees no light"),
    (Alarm::Cold, "Too cold", "full heat does not help"),
    (Alarm::Hot, "Too hot", "full cooling does not help"),
    (Alarm::Probe, "Soil probe silent", "watering by estimated use"),
    (Alarm::Camera, "Camera silent", "growth judged by the calendar"),
    (Alarm::Cable, "RS-485 cable silent", "no soil, light, tank or devices"),
    (Alarm::Tank, "Tank empty", "no water left to give"),
    (Alarm::Mildew, "Mildew seen", "keeping leaves and air drier"),
    (Alarm::Wilting, "Leaves hang", "the plants lack water or the air is too dry"),
];

pub enum Note {
    WaterStart(f64, bool, f64),
    WaterEnd(f64),
    Lights(bool, f64),
    Phase(Phase),
    Raised(usize),
    Cleared(usize),
}

pub struct Brain {
    pub plant: &'static Plant,
    pub medium: &'static Medium,
    pub got: Got,
    pub want: Want,
    pub cmd: Drive,
    pub way: Way,
    /// Off: it watches and raises alarms, but commands nothing.
    pub active: bool,
    pub phase: Phase,
    /// Bit per entry of `ALARMS`.
    pub alarms: u16,
    /// Why each device does what it does.
    pub why_climate: &'static str,
    pub why_humidity: &'static str,
    pub why_water: &'static str,
    pub why_light: &'static str,
    pub why_air: &'static str,
    /// Light received today, mol/m².
    pub dli: f64,
    pub dose: f64,
    pub dose_left: f64,
    dose_spray: bool,
    rest: u32,
    /// Usable soil water, measured or estimated.
    pub water: f64,
    sum: f64,
    sown: f64,
    /// Minutes each fault has looked true.
    doubt: [u32; 5],
    last_tank: Option<f64>,
    ran: f64,
    fell: f64,
    fed: f64,
    silent: [u32; 6],
    lit: bool,
    today: u64,
}

impl Brain {
    pub fn new(plant: &'static Plant, medium: &'static Medium, time: f64) -> Brain {
        Brain {
            plant,
            medium,
            got: Got::default(),
            want: Want::default(),
            cmd: Drive::default(),
            way: Way::Auto,
            active: true,
            phase: Phase::Seed,
            alarms: 0,
            why_climate: "",
            why_humidity: "",
            why_water: "",
            why_light: "",
            why_air: "",
            dli: 0.0,
            dose: 0.0,
            dose_left: 0.0,
            dose_spray: false,
            rest: 0,
            water: 0.6,
            sum: 0.0,
            sown: time,
            doubt: [0; 5],
            last_tank: None,
            ran: 0.0,
            fell: 0.0,
            fed: 0.0,
            silent: [0; 6],
            lit: false,
            today: 0,
        }
    }

    pub fn alarm(&self, a: Alarm) -> bool {
        self.alarms >> a as usize & 1 == 1
    }

    /// Counts unanswered questions; a device that stays silent is not trusted any more.
    pub fn heard(&mut self, device: usize, answered: bool) {
        self.silent[device] = if answered { 0 } else { self.silent[device] + 1 };
        if self.silent[device] >= if device == 5 { 2 } else { 5 } {
            match device {
                0 => self.got.air = None,
                1 => self.got.co2 = None,
                2 => self.got.soil = None,
                3 => self.got.mast = None,
                4 => self.got.tank = None,
                _ => self.got.look = None,
            }
        }
    }

    fn judge_phase(&self, time: f64) -> Phase {
        let p = self.plant;
        let Some(l) = self.got.look else {
            // Blind: go by the days on the seed packet, but never backwards.
            let mut days = (time - self.sown) / DAY;
            let steps = [Phase::Seed, Phase::Seedling, Phase::Leaves, Phase::Flowers, Phase::Fruit];
            for (phase, len) in steps.into_iter().zip(p.days) {
                if days < len {
                    return if phase > self.phase { phase } else { self.phase };
                }
                days -= len;
            }
            return Phase::Ready;
        };
        let was = self.phase == Phase::Ready;
        if l.height < 0.5 {
            Phase::Seed
        } else if p.fruit.is_some() && (l.ripe >= 5 || was && l.ripe > 0) {
            Phase::Ready
        } else if p.fruit.is_some() && l.unripe > 0 {
            Phase::Fruit
        } else if l.flowers > 0 {
            Phase::Flowers
        } else if p.fruit.is_none() && l.height > p.height * if was { 0.6 } else { 0.86 } {
            Phase::Ready
        } else if l.cover < 0.2 {
            Phase::Seedling
        } else {
            Phase::Leaves
        }
    }

    fn recipe(&self, time: f64) -> Want {
        let p = self.plant;
        let hour = time % DAY / 3600.0;
        let day = hour >= 6.0 && hour < 6.0 + p.hours;
        let [min, lo, hi, _] = p.temp;
        let i = self.phase as usize;
        let mid = lo + (hi - lo) * 0.45;
        let temp = match (self.phase, day) {
            (Phase::Seed, _) => mid,
            (_, true) => mid,
            (_, false) => (lo - 1.5).max(min + 4.0),
        };
        let mut humidity = p.humidity + [14.0, 7.0, 0.0, -4.0, -3.0, 0.0][i];
        if self.alarm(Alarm::Mildew) {
            humidity -= 12.0;
        }
        let ec = p.ec * [0.4, 0.65, 1.0, 1.05, 1.15, 1.0][i];
        Want {
            temp: (temp - 1.0, temp + 1.0),
            humidity,
            water: if self.phase == Phase::Seed { (0.7, 0.95) } else { p.water },
            ec,
            ph: p.ph,
            dli: p.dli * [0.3, 0.65, 1.0, 1.0, 1.0, 1.0][i],
            day,
            left: if day { 6.0 + p.hours - hour } else { 0.0 },
        }
    }

    /// One decision per minute.
    pub fn decide(&mut self, time: f64, notes: &mut Vec<Note>) {
        let phase = self.judge_phase(time);
        if phase != self.phase {
            self.phase = phase;
            notes.push(Note::Phase(phase));
        }
        if (time / DAY) as u64 != self.today {
            self.today = (time / DAY) as u64;
            self.dli = 0.0;
        }
        self.want = self.recipe(time);
        let w = self.want;
        let last = self.cmd;
        self.learn_from(&last, w);
        let mut c = Drive { feed_ph: w.ph, feed_ec: 0.3, ..Drive::default() };
        self.climate(&mut c, w);
        self.light(&mut c, w);
        if self.active {
            self.watering(&mut c, w, notes);
        } else {
            c = Drive::default();
            self.dose_left = 0.0;
            for why in [&mut self.why_climate, &mut self.why_humidity, &mut self.why_water, &mut self.why_light, &mut self.why_air] {
                *why = "only watching";
            }
        }
        if let Some(level) = self.got.tank {
            c.refill = level < 0.25 * TANK || last.refill && level < 0.95 * TANK;
        }
        if (c.lamp > 0.0) != self.lit {
            self.lit = c.lamp > 0.0;
            notes.push(Note::Lights(self.lit, self.dli));
        }
        self.cmd = c;
        self.watch(w, notes);
    }

    /// Compares what the last command should have done with what was measured.
    fn learn_from(&mut self, last: &Drive, w: Want) {
        let flow = if last.spray { SPRAY_FLOW } else { SOIL_FLOW };
        let litres = last.pump * flow;
        if let (Some(before), Some(now)) = (self.last_tank, self.got.tank)
            && !last.refill
            && litres > 0.2
        {
            self.ran += litres;
            self.fell += before - now;
            if self.ran >= 1.5 {
                self.doubt[0] = if self.fell < self.ran * 0.4 { 1 } else { 0 };
                (self.ran, self.fell) = (0.0, 0.0);
            }
        }
        self.last_tank = self.got.tank;

        // Usable water: the probe if it answers, otherwise bookkeeping.
        let usable = BED * (self.medium.full - self.medium.empty);
        match self.got.soil {
            Some(s) => {
                self.water = (s.share - self.medium.empty) / (self.medium.full - self.medium.empty);
                if s.ec > w.ec * 0.55 {
                    self.fed = 0.0;
                } else if last.feed_ec > 1.0 {
                    self.fed += litres;
                }
            }
            None => {
                let (t, rh) = self.got.air.unwrap_or((22.0, 60.0));
                let vpd = saturation(t) * (1.0 - rh / 100.0);
                let light = self.got.mast.map_or(if w.day { 250.0 } else { 0.0 }, |m| m.light);
                let use_per_hour = vpd * (0.24 * self.cover() * (0.12 + 0.88 * light / (light + 150.0)) + 0.03);
                self.water = (self.water + (litres - use_per_hour / 60.0) / usable).clamp(0.0, 1.1);
            }
        }
        self.doubt[1] = if self.fed > 20.0 { 1 } else { 0 };
        let dark = self.got.mast.is_some_and(|m| m.light < last.lamp * LAMP_LIGHT * 0.5);
        self.doubt[2] = if last.lamp > 0.1 && dark { self.doubt[2] + 1 } else { 0 };
        let light = self.got.mast.map_or(last.lamp * LAMP_LIGHT, |m| m.light);
        self.dli += light * 60.0 / 1e6;
    }

    fn cover(&self) -> f64 {
        self.got.look.map_or(
            match self.phase {
                Phase::Seed => 0.0,
                Phase::Seedling => 0.15,
                _ => 0.8,
            },
            |l| l.cover,
        )
    }

    fn climate(&mut self, c: &mut Drive, w: Want) {
        let Some((t, rh)) = self.got.air else {
            self.why_climate = "no air reading: gentle airflow only";
            self.why_humidity = "unknown";
            c.fan = 0.15;
            return;
        };
        let miss = if t < w.temp.0 { w.temp.0 - t } else { (w.temp.1 - t).min(0.0) };
        self.sum = if miss == 0.0 { self.sum * 0.97 } else { (self.sum + miss * 0.02).clamp(-1.0, 1.0) };
        let push = if miss == 0.0 { self.sum } else { miss * 0.25 + self.sum };
        let outside = self.got.mast.map(|m| (m.out_temp, vapour(m.out_temp, m.out_humidity)));
        if push > 0.02 {
            c.heater = push.min(1.0);
            self.why_climate = "heating";
        } else if push < -0.02 {
            if outside.is_some_and(|o| o.0 < t - 2.0) {
                c.fan = (-push * 1.5).min(1.0);
                c.cooler = (-push * 1.5 - 1.0).clamp(0.0, 1.0);
                self.why_climate = "fan brings cooler air";
            } else {
                c.cooler = (-push).min(1.0);
                self.why_climate = "cooler on";
            }
        } else {
            self.why_climate = "just right";
        }
        self.doubt[3] = if c.heater > 0.95 && t < w.temp.0 - 3.0 { self.doubt[3] + 1 } else { 0 };
        self.doubt[4] = if c.cooler > 0.95 && t > w.temp.1 + 3.0 { self.doubt[4] + 1 } else { 0 };

        // Fresh air for photosynthesis, dry air against mildew.
        self.why_air = "enough";
        if let Some(ppm) = self.got.co2
            && ppm < 390.0
        {
            c.fan = c.fan.max(((400.0 - ppm) / 200.0).clamp(0.05, 0.5));
            self.why_air = "fan brings fresh air";
        }
        self.why_humidity = "just right";
        if self.dose_left > 0.0 && self.dose_spray {
            self.why_humidity = "damp while spraying";
            return;
        }
        let over = rh - w.humidity;
        let drier_outside = outside.is_some_and(|o| o.1 < vapour(t, rh) * 0.95);
        if over > 4.0 && drier_outside {
            // Do not blow out more heat than the heater can replace.
            let most = if c.heater > 0.7 { 0.15 } else { 1.0 };
            c.fan = c.fan.max(((over - 4.0) / 12.0).min(most));
            self.why_humidity = "too damp: airing";
        }
        if over > 10.0 {
            c.cooler = c.cooler.max(((over - 10.0) / 12.0).min(0.7));
            self.why_humidity = "too damp: cooler dries";
        }
        if over < -10.0 && !self.alarm(Alarm::Mildew) && self.water < 0.98 {
            c.pump = ((-10.0 - over) * 0.012).min(0.25);
            c.spray = true;
            self.why_humidity = "too dry: a little mist";
        }
    }

    fn light(&mut self, c: &mut Drive, w: Want) {
        let need = (w.dli - self.dli).max(0.0);
        if !w.day {
            self.why_light = "night, plants rest";
            return;
        }
        if need <= 0.0 {
            self.why_light = "enough for today";
            return;
        }
        let level = need * 1e6 / (w.left.max(0.25) * 3600.0);
        let sun = self.got.mast.map_or(0.0, |m| (m.light - self.cmd.lamp * LAMP_LIGHT).max(0.0));
        // A dead lamp would otherwise be mistaken for missing sun and back again.
        c.lamp = ((level - sun) / LAMP_LIGHT).clamp(0.0, 1.0);
        self.why_light = if c.lamp > 0.0 && sun > 20.0 { "lamp adds to the sun" } else if c.lamp > 0.0 { "lamp on" } else { "the sun is enough" };
        // Different thresholds for on and off, so passing clouds do not make it flicker.
        if c.lamp < if self.cmd.lamp > 0.0 { 0.03 } else { 0.12 } {
            c.lamp = 0.0;
        }
        if let Some((t, _)) = self.got.air
            && t > self.plant.temp[2] + 2.0
        {
            c.lamp *= (1.0 - (t - self.plant.temp[2] - 2.0) / 4.0).max(0.2);
            self.why_light = "dimmed, it is too hot";
        }
    }

    fn watering(&mut self, c: &mut Drive, w: Want, notes: &mut Vec<Note>) {
        let usable = BED * (self.medium.full - self.medium.empty);
        self.rest = self.rest.saturating_sub(1);
        let empty = self.got.tank.is_some_and(|l| l < 0.5);
        let salty = self.got.soil.is_some_and(|s| s.ec > w.ec * 1.9);
        // With a dead pump only a small test runs now and then.
        let doubtful = self.alarm(Alarm::Pump);
        if doubtful {
            self.dose_left = self.dose_left.min(3.0);
        }
        if self.dose_left <= 0.0 && self.rest == 0 && !empty && (self.water < w.water.0 || salty && self.water < 0.9) {
            // Too much salt is washed out with extra plain water.
            let fill = if salty { 1.25 } else { w.water.1 };
            self.dose = if doubtful { 3.0 } else { (fill - self.water) * usable };
            self.dose_left = self.dose;
            let damp = self.got.air.is_some_and(|a| a.1 > 78.0);
            self.dose_spray = match self.way {
                Way::Soil => false,
                Way::Spray => true,
                Way::Auto => self.phase == Phase::Seed || self.plant.spray && w.day && w.left > 3.0 && !damp && !self.alarm(Alarm::Mildew),
            };
            if !doubtful {
                notes.push(Note::WaterStart(self.dose, self.dose_spray, self.feed(w)));
            }
        }
        if self.dose_left > 0.0 {
            let flow = if self.dose_spray { SPRAY_FLOW } else { SOIL_FLOW };
            c.pump = (self.dose_left / flow).min(1.0);
            c.spray = self.dose_spray;
            c.feed_ec = self.feed(w);
            if let Some(s) = self.got.soil {
                c.feed_ph = (w.ph + (w.ph - s.ph) * 0.8).clamp(5.2, 7.6);
            }
            self.dose_left -= c.pump * flow;
            self.why_water = if self.dose_spray { "spraying" } else { "injecting into the soil" };
            if self.dose_left <= 1e-6 || empty {
                self.dose_left = 0.0;
                // Let it spread before judging again.
                self.rest = if doubtful { 120 } else { 45 };
                if !doubtful {
                    notes.push(Note::WaterEnd(self.dose));
                }
            }
        } else if empty {
            self.why_water = "tank empty";
        } else if doubtful {
            self.why_water = "pump fault, testing it again soon";
        } else if self.got.soil.is_none() {
            self.why_water = "estimated, probe is silent";
        } else if self.rest > 0 {
            self.why_water = "letting it spread";
        } else {
            self.why_water = "enough, waiting";
        }
    }

    /// Fertilizer strength for the next watering: more if the soil has too little.
    fn feed(&self, w: Want) -> f64 {
        let miss = self.got.soil.map_or(0.0, |s| w.ec - s.ec);
        (w.ec * 0.7 + miss * 1.5).clamp(0.3, 3.5)
    }

    fn watch(&mut self, w: Want, notes: &mut Vec<Note>) {
        let look = self.got.look;
        let cable = self.got.soil.is_none() && self.got.mast.is_none() && self.got.tank.is_none();
        let spots = look.map_or(0.0, |l| l.spots);
        let now = [
            self.doubt[0] > 0,
            self.doubt[1] > 0,
            self.doubt[2] > 10,
            self.doubt[3] > 60,
            self.doubt[4] > 60,
            self.got.soil.is_none() && !cable,
            self.got.look.is_none() && self.silent[5] > 0,
            cable,
            self.got.tank.is_some_and(|l| l < 0.5),
            spots > if self.alarm(Alarm::Mildew) { 0.01 } else { 0.04 },
            look.is_some_and(|l| l.droop > if self.alarm(Alarm::Wilting) { 0.2 } else { 0.4 } && w.dli > 0.0),
        ];
        for (i, on) in now.into_iter().enumerate() {
            let was = self.alarms >> i & 1 == 1;
            if on != was {
                self.alarms ^= 1 << i;
                notes.push(if on { Note::Raised(i) } else { Note::Cleared(i) });
            }
        }
    }
}
