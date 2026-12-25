//! Runs greenhouse and brain together. Once per simulated minute the brain asks
//! every sensor, decides and commands the devices. Time-lapse shows the growth;
//! the message clock shows one such round step by step.

use std::collections::VecDeque;

use crate::brain::{ALARMS, Alarm, Brain, Mast, Note, Soil, Way};
use crate::catalog::{MEDIA, PLANTS, Plant, SCENES, Scene, Twist, WEATHERS};
use crate::plant::Phase;
use crate::wire::{self, Look, Signal};
use crate::world::{DAY, DEVICES, World};

const ROUND: f64 = 60.0;
/// Time grown between two rounds that are shown in detail.
pub const SKIP: f64 = 3600.0;
const STEP: f64 = 10.0;
const TRIES: u32 = 3;
/// Seconds between points of the charts.
pub const SAMPLE: f64 = 1800.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Air,
    Co2,
    Soil,
    Light,
    Tank,
    Camera,
    Decide,
    Command,
    Confirm,
    Grow,
}

impl Stage {
    pub const ALL: [Stage; 10] = [
        Stage::Air, Stage::Co2, Stage::Soil, Stage::Light, Stage::Tank,
        Stage::Camera, Stage::Decide, Stage::Command, Stage::Confirm, Stage::Grow,
    ];
    pub fn name(self) -> &'static str {
        ["Air", "CO₂", "Soil", "Light", "Tank", "Camera", "Decide", "Command", "Confirm", "Grow"][self as usize]
    }
    fn show_seconds(self) -> f64 {
        match self {
            Stage::Decide | Stage::Grow => 4.0,
            Stage::Command | Stage::Camera => 3.2,
            Stage::Confirm => 1.4,
            _ => 2.2,
        }
    }
    fn on_cable(self) -> bool {
        matches!(self, Stage::Soil | Stage::Light | Stage::Tank | Stage::Command | Stage::Confirm)
    }
    pub fn who(self) -> Who {
        match self {
            Stage::Air | Stage::Co2 => Who::Air,
            Stage::Soil => Who::Soil,
            Stage::Light => Who::Light,
            Stage::Tank => Who::Tank,
            Stage::Camera => Who::Camera,
            Stage::Decide | Stage::Command => Who::Brain,
            Stage::Confirm | Stage::Grow => Who::Devices,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    Air,
    Soil,
    Light,
    Tank,
    Camera,
    Brain,
    Devices,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LogKind {
    Message(Who, Who),
    Event,
    Good,
    Error,
}

pub struct LogLine {
    pub time: f64,
    pub kind: LogKind,
    pub name: String,
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clock {
    Growth,
    Messages,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Growing,
    Harvested,
    Dead,
}

#[derive(Clone, Copy)]
pub struct Sample {
    pub temp: f64,
    pub want_temp: f64,
    pub humidity: f64,
    pub water: f64,
    pub want_water: f64,
    pub light: f64,
    pub height: f64,
    pub grams: f64,
}

#[derive(PartialEq)]
enum Reply {
    Good,
    Damaged,
    Silent,
}

/// Simulated seconds per second, and how to say it.
pub const SPEEDS: [(f64, &str); 10] = [
    (1.0, "real time"),
    (60.0, "1 min/s"),
    (600.0, "10 min/s"),
    (3600.0, "1 h/s"),
    (3.0 * 3600.0, "3 h/s"),
    (6.0 * 3600.0, "6 h/s"),
    (12.0 * 3600.0, "12 h/s"),
    (DAY, "1 day/s"),
    (2.0 * DAY, "2 days/s"),
    (5.0 * DAY, "5 days/s"),
];
const HOUR_PER_SECOND: usize = 3;
const PACES: [f64; 8] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0];

pub struct Sim {
    pub plant: usize,
    pub medium: usize,
    pub scene: usize,
    pub weather: usize,
    pub running: bool,
    pub status: Status,
    pub paused: bool,
    pub clock: Clock,
    speed: usize,
    pace: usize,

    pub world: World,
    pub brain: Brain,
    pub probe_ok: bool,
    pub camera_ok: bool,
    pub cable_ok: bool,
    /// Messages still to be damaged.
    pub noise: u32,
    /// Minutes without a command; the driver board then switches everything off.
    orphan: u32,

    pub stage: Stage,
    pub progress: f64,
    pub signal: Option<Signal>,
    /// The bytes of the message being shown.
    pub frame: Vec<u8>,
    pub damaged: bool,
    pub silent: bool,
    tries: u32,
    command: Vec<u8>,

    since_round: f64,
    next_sample: f64,
    twist_at: Option<f64>,
    pub messages: u64,
    pub errors: u64,
    pub picked: f64,
    pub harvests: u32,
    pub ready_on: Option<f64>,
    /// Something the user should see right away.
    pub notice: Option<String>,
    pub history: Vec<Sample>,
    pub log: VecDeque<LogLine>,
    seed: u64,
}

impl Sim {
    pub fn new() -> Sim {
        let world = World::new(&PLANTS[0], &MEDIA[0], 0, 1);
        let brain = Brain::new(&PLANTS[0], &MEDIA[0], world.time);
        Sim {
            plant: 0,
            medium: 0,
            scene: 0,
            weather: 0,
            running: false,
            status: Status::Growing,
            paused: false,
            clock: Clock::Growth,
            speed: 5,
            pace: 2,
            world,
            brain,
            probe_ok: true,
            camera_ok: true,
            cable_ok: true,
            noise: 0,
            orphan: 0,
            stage: Stage::Grow,
            progress: 0.0,
            signal: None,
            frame: vec![],
            damaged: false,
            silent: false,
            tries: 0,
            command: vec![],
            since_round: 0.0,
            next_sample: 0.0,
            twist_at: None,
            messages: 0,
            errors: 0,
            picked: 0.0,
            harvests: 0,
            ready_on: None,
            notice: None,
            history: vec![],
            log: VecDeque::new(),
            seed: 0x2545_F491_4F6C_DD1D,
        }
    }

    pub fn plant(&self) -> &'static Plant {
        &PLANTS[self.plant]
    }
    pub fn scene(&self) -> &'static Scene {
        &SCENES[self.scene]
    }
    /// Days since sowing.
    pub fn days(&self) -> f64 {
        (self.world.time - 6.0 * 3600.0) / DAY
    }
    /// The same as a whole number, as shown everywhere.
    pub fn day(&self) -> u32 {
        self.days() as u32
    }
    pub fn detailed(&self) -> bool {
        self.running && self.clock == Clock::Messages && self.status == Status::Growing
    }
    pub fn speed(&self) -> f64 {
        SPEEDS[self.speed].0
    }
    pub fn speed_name(&self) -> String {
        match self.clock {
            Clock::Growth => SPEEDS[self.speed].1.into(),
            Clock::Messages => format!("messages {}×", PACES[self.pace]),
        }
    }

    /// Sows a new crop.
    pub fn sow(&mut self, plant: usize, medium: usize, scene: usize) {
        let seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let keep = (self.paused, self.clock, self.speed, self.pace, self.brain.way);
        *self = Sim::new();
        (self.paused, self.clock, self.speed, self.pace, self.brain.way) = keep;
        (self.seed, self.plant, self.medium, self.scene) = (seed, plant, medium, scene);
        self.weather = self.scene().weather;
        self.world = World::new(self.plant(), &MEDIA[medium], self.weather, seed);
        let way = self.brain.way;
        self.brain = Brain::new(self.plant(), &MEDIA[medium], self.world.time);
        self.brain.way = way;
        self.running = true;
        self.next_sample = self.world.time;
        match self.scene().twist {
            Twist::Breaks(_, d) | Twist::SoilProbeDies(d) | Twist::BusCut(d) => self.twist_at = Some(self.world.time + d * DAY),
            Twist::Manual => self.brain.active = false,
            Twist::None => {}
        }
        let detail = format!("{} in {}, {}", self.plant().name.to_lowercase(), MEDIA[medium].name.to_lowercase(), self.scene().name.to_lowercase());
        self.event(LogKind::Event, "Sown", detail);
        if self.clock == Clock::Messages {
            self.begin(Stage::Air);
        }
    }

    // ---- what the user can do --------------------------------------------------

    pub fn harvest(&mut self) -> Result<f64, &'static str> {
        if self.status != Status::Growing {
            return Err("Nothing left to harvest");
        }
        if self.brain.phase != Phase::Ready {
            return Err("Not ready to harvest yet");
        }
        let grams = self.world.crop.harvest();
        self.picked += grams;
        self.harvests += 1;
        self.event(LogKind::Good, "Harvest", format!("{grams:.0} g fresh"));
        if !self.plant().regrows {
            self.status = Status::Harvested;
            self.world.drive = Default::default();
        }
        Ok(grams)
    }
    pub fn toggle_device(&mut self, i: usize) {
        self.world.broken[i] ^= true;
        self.say_device(i);
    }
    fn say_device(&mut self, i: usize) {
        if self.world.broken[i] {
            self.event(LogKind::Error, DEVICES[i], "broken");
        } else {
            self.event(LogKind::Good, DEVICES[i], "repaired");
        }
    }
    fn say_link(&mut self, name: &str, ok: bool) {
        self.event(if ok { LogKind::Good } else { LogKind::Error }, name, if ok { "back" } else { "disconnected" });
    }
    pub fn toggle_probe(&mut self) {
        self.probe_ok ^= true;
        self.say_link("Soil probe", self.probe_ok);
    }
    pub fn toggle_camera(&mut self) {
        self.camera_ok ^= true;
        self.say_link("Camera", self.camera_ok);
    }
    pub fn toggle_cable(&mut self) {
        self.cable_ok ^= true;
        self.say_link("RS-485 cable", self.cable_ok);
    }
    pub fn toggle_mains(&mut self) {
        self.world.mains ^= true;
        self.say_link("Tap water", self.world.mains);
    }
    pub fn toggle_brain(&mut self) {
        self.brain.active ^= true;
        let on = self.brain.active;
        self.event(if on { LogKind::Good } else { LogKind::Error }, "Automation", if on { "on" } else { "off, the brain only watches" });
    }
    pub fn next_way(&mut self) -> Way {
        self.brain.way = match self.brain.way {
            Way::Auto => Way::Soil,
            Way::Soil => Way::Spray,
            Way::Spray => Way::Auto,
        };
        self.brain.way
    }
    pub fn next_weather(&mut self) {
        self.weather = (self.weather + 1) % WEATHERS.len();
        self.world.weather = WEATHERS[self.weather];
        self.event(LogKind::Event, "Moved to", WEATHERS[self.weather].name);
    }
    pub fn add_noise(&mut self) {
        self.noise = (self.noise + 1).min(TRIES);
    }
    pub fn change_speed(&mut self, up: bool) {
        let (at, len) = match self.clock {
            Clock::Growth => (&mut self.speed, SPEEDS.len()),
            Clock::Messages => (&mut self.pace, PACES.len()),
        };
        *at = if up { (*at + 1).min(len - 1) } else { at.saturating_sub(1) };
    }
    pub fn toggle_clock(&mut self) {
        match self.clock {
            Clock::Growth => {
                self.clock = Clock::Messages;
                if self.running {
                    self.begin(Stage::Air);
                }
            }
            Clock::Messages => {
                self.clock = Clock::Growth;
                (self.signal, self.damaged, self.silent) = (None, false, false);
                // A round that was cut short is done again as a whole.
                if self.running && self.stage != Stage::Grow {
                    self.since_round = ROUND;
                }
                self.stage = Stage::Grow;
            }
        }
    }

    // ---- time ------------------------------------------------------------------

    pub fn tick(&mut self, dt: f64) {
        if !self.running || self.paused || self.status == Status::Harvested {
            return;
        }
        match self.clock {
            Clock::Growth => self.grow(dt * self.speed()),
            Clock::Messages if self.status == Status::Dead => self.grow(dt * 3600.0),
            Clock::Messages => {
                let step = dt * PACES[self.pace] / self.stage.show_seconds();
                self.advance(step);
            }
        }
    }

    /// One step further: a message, or an hour.
    pub fn step_once(&mut self) {
        if !self.running || self.status == Status::Harvested {
            return;
        }
        match self.clock {
            Clock::Messages if self.status == Status::Growing => self.advance(1.0 - self.progress + 1e-9),
            _ => self.grow(3600.0),
        }
    }

    fn advance(&mut self, step: f64) {
        let step = step.min(1.0 - self.progress + 1e-9);
        self.progress += step;
        if self.stage == Stage::Grow {
            self.grow(SKIP * step);
            if self.status != Status::Growing {
                return;
            }
        }
        if self.progress < 1.0 {
            return;
        }
        if self.damaged && self.tries < TRIES {
            self.begin(self.stage);
            return;
        }
        self.tries = 0;
        let at = self.stage as usize;
        self.begin(Stage::ALL[(at + 1) % Stage::ALL.len()]);
    }

    fn begin(&mut self, stage: Stage) {
        if stage != self.stage {
            self.tries = 0;
        }
        (self.stage, self.progress, self.signal) = (stage, 0.0, None);
        if stage == Stage::Grow {
            (self.damaged, self.silent, self.since_round) = (false, false, 0.0);
            return;
        }
        self.tries += 1;
        let reply = self.run(stage);
        self.damaged = reply == Reply::Damaged;
        self.silent = reply == Reply::Silent;
        if reply != Reply::Damaged || self.tries >= TRIES {
            self.settle(stage, &reply);
        }
        if stage != Stage::Decide && !self.silent {
            self.signal = Some(self.draw_signal(stage));
            self.log_message(stage);
        }
    }

    fn grow(&mut self, mut left: f64) {
        while left > 1e-6 {
            if self.since_round >= ROUND - 1e-6 {
                self.since_round = 0.0;
                self.round();
            }
            let step = left.min(STEP).min(ROUND - self.since_round);
            self.world.step(step);
            self.since_round += step;
            left -= step;
            if self.world.time >= self.next_sample {
                self.next_sample += SAMPLE;
                self.sample();
            }
            if self.twist_at.is_some_and(|t| self.world.time >= t) {
                self.twist_at = None;
                match self.scene().twist {
                    Twist::Breaks(i, _) if !self.world.broken[i] => self.toggle_device(i),
                    Twist::SoilProbeDies(_) if self.probe_ok => self.toggle_probe(),
                    Twist::BusCut(_) if self.cable_ok => self.toggle_cable(),
                    _ => {}
                }
            }
            if self.status == Status::Growing && !self.world.crop.alive {
                self.status = Status::Dead;
                self.signal = None;
                let detail = format!("died of {} after {} days", self.world.crop.killer, self.day());
                self.notice = Some(format!("The plants {detail}"));
                self.event(LogKind::Error, "Plants", detail);
                self.calm_down();
            }
        }
    }

    /// Leaves time to react to something important.
    fn calm_down(&mut self) {
        self.speed = self.speed.min(HOUR_PER_SECOND);
    }

    fn round(&mut self) {
        if self.status != Status::Growing {
            return;
        }
        let minute = (self.world.time / ROUND).round() as u64;
        for stage in Stage::ALL {
            let due = match stage {
                Stage::Grow => false,
                Stage::Co2 => minute.is_multiple_of(5) || self.brain.got.co2.is_none(),
                Stage::Camera => minute.is_multiple_of(60) || self.brain.got.look.is_none() && self.camera_ok,
                _ => true,
            };
            if !due {
                continue;
            }
            for attempt in 1..=TRIES {
                let reply = self.run(stage);
                if reply != Reply::Damaged || attempt == TRIES {
                    self.settle(stage, &reply);
                    break;
                }
            }
        }
    }

    // ---- one step of a round -----------------------------------------------------

    fn run(&mut self, stage: Stage) -> Reply {
        if stage == Stage::Decide {
            self.frame.clear();
            let mut notes = vec![];
            self.brain.decide(self.world.time, &mut notes);
            notes.into_iter().for_each(|n| self.note(n));
            return Reply::Good;
        }
        let gone = match stage {
            Stage::Camera => !self.camera_ok,
            Stage::Soil if !self.probe_ok => true,
            s => s.on_cable() && !self.cable_ok,
        };
        if gone {
            self.frame.clear();
            return Reply::Silent;
        }
        self.frame = self.measure(stage);
        if self.noise > 0 {
            self.noise -= 1;
            let bit = (self.world.random() * (self.frame.len() * 8) as f64) as usize;
            self.frame[bit / 8] ^= 1 << (bit % 8);
        }
        self.messages += 1;
        if self.understand(stage) {
            Reply::Good
        } else {
            self.errors += 1;
            self.event(LogKind::Error, stage.name(), "checksum wrong, again");
            Reply::Damaged
        }
    }

    /// The device looks at the world and packs its answer.
    fn measure(&mut self, stage: Stage) -> Vec<u8> {
        let w = &mut self.world;
        let tenth = |v: f64| (v * 10.0).round() as i16 as u16;
        match stage {
            Stage::Air => wire::air_frame(w.temp + w.noise(0.1), w.humidity() + w.noise(0.8)),
            Stage::Co2 => wire::co2_frame(w.co2 + w.noise(12.0), w.temp + 0.6, w.humidity()),
            Stage::Soil => {
                let r = [
                    tenth((w.share() * 100.0 + w.noise(0.3)).max(0.0)),
                    tenth(w.soil_temp),
                    (w.ec() * 1000.0 + w.noise(20.0)).clamp(0.0, 20_000.0) as u16,
                    (w.ph * 100.0 + w.noise(4.0)).round() as u16,
                ];
                wire::answer(wire::SOIL, &r)
            }
            Stage::Light => {
                let (t, rh, _) = w.outside();
                wire::answer(wire::MAST, &[(w.light() * (1.0 + w.noise(0.02))).round() as u16, tenth(t), tenth(rh)])
            }
            Stage::Tank => wire::answer(wire::TANK, &[(w.tank * 100.0).round() as u16]),
            Stage::Camera => {
                let c = &w.crop;
                let up = c.up();
                let look = Look {
                    cover: if up { c.cover() } else { 0.0 },
                    height: c.height(),
                    green: c.green * (0.6 + 0.4 * c.health),
                    spots: c.mildew,
                    droop: 1.0 - c.firm,
                    flowers: c.flowers(),
                    unripe: c.unripe(),
                    ripe: c.ripe(),
                };
                let blur = 1.0 + w.noise(0.01);
                wire::look_frame(&Look { cover: look.cover * blur, height: look.height * blur, ..look })
            }
            Stage::Command => {
                self.command = wire::drive_frame(&self.brain.cmd);
                self.command.clone()
            }
            Stage::Confirm => wire::confirm(&self.command),
            Stage::Decide | Stage::Grow => vec![],
        }
    }

    /// The receiver checks and unpacks it. False if the checksum is wrong.
    fn understand(&mut self, stage: Stage) -> bool {
        let f = &self.frame;
        let got = &mut self.brain.got;
        let signed = |r: u16| r as i16 as f64 / 10.0;
        match stage {
            Stage::Air => wire::read_air(f).map(|a| got.air = Some(a)),
            Stage::Co2 => wire::read_co2(f).map(|c| got.co2 = Some(c)),
            Stage::Soil => wire::read_answer(wire::SOIL, f).map(|r| {
                got.soil = Some(Soil { share: r[0] as f64 / 1000.0, temp: signed(r[1]), ec: r[2] as f64 / 1000.0, ph: r[3] as f64 / 100.0 })
            }),
            Stage::Light => wire::read_answer(wire::MAST, f)
                .map(|r| got.mast = Some(Mast { light: r[0] as f64, out_temp: signed(r[1]), out_humidity: signed(r[2]) })),
            Stage::Tank => wire::read_answer(wire::TANK, f).map(|r| got.tank = Some(r[0] as f64 / 100.0)),
            Stage::Camera => wire::read_look(f).map(|l| got.look = Some(l)),
            Stage::Command => wire::read_drive(f).map(|d| {
                self.world.drive = d;
                self.orphan = 0;
            }),
            Stage::Confirm => wire::read_confirm(&self.command, f).then_some(()),
            Stage::Decide | Stage::Grow => Some(()),
        }
        .is_some()
    }

    fn settle(&mut self, stage: Stage, reply: &Reply) {
        let ok = *reply == Reply::Good;
        if (stage as usize) <= Stage::Camera as usize {
            self.brain.heard(stage as usize, ok);
        }
        if stage == Stage::Command && !ok {
            self.orphan += 1;
            if self.orphan == 10 {
                self.world.drive = Default::default();
                self.event(LogKind::Error, "Driver board", "no commands for 10 rounds, everything off");
            }
        }
    }

    // ---- telling ------------------------------------------------------------------

    fn draw_signal(&self, stage: Stage) -> Signal {
        let modbus = |fields| Signal::uart("RS-485", "9600 baud", &self.frame, fields);
        match stage {
            Stage::Air => Signal::i2c(&self.frame, wire::AIR_FIELDS),
            Stage::Co2 => Signal::i2c(&self.frame, wire::CO2_FIELDS),
            Stage::Soil => modbus(wire::SOIL_FIELDS),
            Stage::Light => modbus(wire::MAST_FIELDS),
            Stage::Tank => modbus(wire::TANK_FIELDS),
            Stage::Command => modbus(wire::DRIVE_FIELDS),
            Stage::Confirm => modbus(wire::ACK_FIELDS),
            _ => Signal::uart("UART", "115200 baud", &self.frame, wire::LOOK_FIELDS),
        }
    }

    fn log_message(&mut self, stage: Stage) {
        if self.damaged {
            return;
        }
        let g = &self.brain.got;
        let c = &self.brain.cmd;
        let detail = match stage {
            Stage::Air => g.air.map(|a| format!("{:.1} °C, {:.0} %", a.0, a.1)),
            Stage::Co2 => g.co2.map(|c| format!("{c:.0} ppm")),
            Stage::Soil => g.soil.map(|s| format!("{:.1} % water, {:.2} mS/cm, pH {:.1}", s.share * 100.0, s.ec, s.ph)),
            Stage::Light => g.mast.map(|m| format!("{:.0} µmol/m²/s, outside {:.1} °C", m.light, m.out_temp)),
            Stage::Tank => g.tank.map(|t| format!("{t:.1} L")),
            Stage::Camera => g.look.map(|l| format!("{:.1} cm tall, {:.0} % covered", l.height, l.cover * 100.0)),
            Stage::Command => Some(format!("pump {:.0} lamp {:.0} heat {:.0} cool {:.0} fan {:.0} %", c.pump * 100.0, c.lamp * 100.0, c.heater * 100.0, c.cooler * 100.0, c.fan * 100.0)),
            _ => Some("done".into()),
        };
        let kind = if stage == Stage::Command { LogKind::Message(Who::Brain, Who::Devices) } else { LogKind::Message(stage.who(), Who::Brain) };
        self.event(kind, stage.name(), detail.unwrap_or_default());
    }

    fn note(&mut self, n: Note) {
        const ORDER: LogKind = LogKind::Message(Who::Brain, Who::Devices);
        match n {
            Note::WaterStart(l, spray, ec) => self.event(ORDER, "Water", format!("{l:.1} L {} {ec:.1} mS", if spray { "sprayed" } else { "to roots" })),
            // At high speed these would push everything else out of sight.
            Note::WaterEnd(_) | Note::Lights(true, _) if self.clock == Clock::Growth && self.speed() > 3600.0 => {}
            Note::Lights(false, _) if self.clock == Clock::Growth && (self.speed() >= DAY || self.speed() > 3600.0 && self.brain.want.day) => {}
            Note::WaterEnd(l) => self.event(LogKind::Event, "Watering done", format!("{l:.1} L")),
            Note::Lights(true, _) => self.event(ORDER, "Lamp on", ""),
            Note::Lights(false, dli) => self.event(ORDER, "Lamp off", format!("{dli:.1} mol/m² today")),
            Note::Phase(p) => {
                let seen = match self.brain.got.look {
                    Some(l) => format!("{:.0} cm tall, {:.0} % covered", l.height, l.cover * 100.0),
                    None => "by the calendar".into(),
                };
                if p == Phase::Ready {
                    if self.ready_on.is_none() {
                        self.ready_on = Some(self.days());
                        self.calm_down();
                    }
                    self.notice = Some("Ready: press Enter to harvest".into());
                    self.event(LogKind::Good, p.name(), seen);
                } else {
                    self.event(LogKind::Message(Who::Camera, Who::Brain), p.name(), seen);
                }
            }
            Note::Raised(i) => self.event(LogKind::Error, ALARMS[i].1, ALARMS[i].2),
            Note::Cleared(i) => self.event(LogKind::Good, ALARMS[i].1, "over"),
        }
    }

    pub fn event(&mut self, kind: LogKind, name: impl Into<String>, detail: impl Into<String>) {
        if self.log.len() >= 600 {
            self.log.pop_front();
        }
        self.log.push_back(LogLine { time: self.world.time, kind, name: name.into(), detail: detail.into() });
    }

    /// The most pressing alarm.
    pub fn worst(&self) -> Option<usize> {
        [Alarm::Cable, Alarm::Pump, Alarm::Tank, Alarm::Lamp, Alarm::Cold, Alarm::Hot, Alarm::Doser, Alarm::Wilting, Alarm::Mildew, Alarm::Probe, Alarm::Camera]
            .into_iter()
            .find(|a| self.brain.alarm(*a))
            .map(|a| a as usize)
    }

    fn sample(&mut self) {
        let (w, b) = (&self.world, &self.brain);
        self.history.push(Sample {
            temp: w.temp,
            want_temp: (b.want.temp.0 + b.want.temp.1) / 2.0,
            humidity: w.humidity(),
            water: w.usable() * 100.0,
            want_water: b.want.water.0 * 100.0,
            light: w.light(),
            height: w.crop.height(),
            grams: self.picked + w.crop.harvest_grams(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{DOSER, HEATER, LAMP, PUMP};

    fn sown(plant: usize, medium: usize, scene: usize) -> Sim {
        let mut s = Sim::new();
        s.sow(plant, medium, scene);
        s
    }
    fn days(s: &mut Sim, n: f64) {
        s.grow(n * DAY);
    }
    fn until_ready(s: &mut Sim, most: f64) {
        while s.brain.phase != Phase::Ready && s.status == Status::Growing && s.days() < most {
            days(s, 1.0);
        }
    }
    fn scene(twist: impl Fn(Twist) -> bool) -> usize {
        SCENES.iter().position(|s| twist(s.twist)).unwrap()
    }

    /// Grows every plant in every medium; run with --nocapture to see the table.
    fn thrive(place: usize) {
        std::thread::scope(|threads| {
            for (medium, m) in MEDIA.iter().enumerate() {
                threads.spawn(move || {
                    for (plant, p) in PLANTS.iter().enumerate() {
                        let mut s = sown(plant, medium, place);
                        until_ready(&mut s, 180.0);
                        let (w, c) = (&s.world, &s.world.crop);
                        let line = format!(
                            "{:<14} {:<12} {:<14} day {:>5.1} health {:.2} {:>4.0} g {:>4.0} L {:>4.0} kWh limits {:.2?} alarms {:b}",
                            SCENES[place].name, m.name, p.name, s.days(), c.health, c.harvest_grams(), w.used_water, w.used_kwh, c.limits, s.brain.alarms
                        );
                        println!("{line}");
                        assert!(s.brain.phase == Phase::Ready && s.world.crop.health > 0.8 && s.harvest().is_ok(), "{line}");
                    }
                });
            }
        });
    }

    // One test per place so they run in parallel.
    #[test]
    fn plants_thrive_in_the_living_room() {
        thrive(0);
    }
    #[test]
    fn plants_thrive_in_spring() {
        thrive(1);
    }
    #[test]
    fn plants_thrive_in_summer() {
        thrive(2);
    }
    #[test]
    fn plants_thrive_in_the_garage() {
        thrive(3);
    }
    #[test]
    fn plants_thrive_in_the_desert() {
        thrive(4);
    }
    #[test]
    fn plants_thrive_in_the_tropics() {
        thrive(5);
    }

    #[test]
    fn climate_stays_near_the_wish() {
        let mut s = sown(0, 0, 0);
        days(&mut s, 25.0);
        let (mut miss, mut worst) = (0.0, 0.0f64);
        for _ in 0..24 * 60 {
            s.grow(60.0);
            let w = s.brain.want.temp;
            let m = (w.0 - s.world.temp).max(s.world.temp - w.1).max(0.0);
            miss += m / 1440.0;
            worst = worst.max(m);
        }
        assert!(miss < 0.6, "mean miss {miss}, worst {worst}");
    }

    #[test]
    fn without_automation_plants_fail() {
        let mut s = sown(0, 0, scene(|t| t == Twist::Manual));
        days(&mut s, 90.0);
        assert!(s.brain.phase < Phase::Ready);
        assert_eq!(s.world.used_water, 0.0);
    }

    #[test]
    fn broken_devices_are_noticed_from_measurements() {
        for (device, alarm, place, within) in
            [(PUMP, Alarm::Pump, 0, 8.0), (LAMP, Alarm::Lamp, 0, 1.0), (HEATER, Alarm::Cold, 3, 1.0), (DOSER, Alarm::Doser, 0, 60.0)]
        {
            let mut s = sown(0, 0, place);
            days(&mut s, 28.0);
            assert_eq!(s.brain.alarms, 0, "false alarm before {}", DEVICES[device]);
            s.toggle_device(device);
            let mut seen = false;
            for _ in 0..(within * 24.0) as usize {
                s.grow(3600.0);
                seen |= s.brain.alarm(alarm);
            }
            assert!(seen, "{} not noticed", DEVICES[device]);
        }
    }

    #[test]
    fn lost_pump_kills_and_repair_saves() {
        let mut s = sown(0, 0, 0);
        days(&mut s, 30.0);
        s.toggle_device(PUMP);
        let mut saved = Sim::new();
        saved.sow(0, 0, 0);
        days(&mut saved, 30.0);
        saved.toggle_device(PUMP);
        days(&mut s, 40.0);
        assert_eq!((s.status, s.world.crop.killer), (Status::Dead, "drought"));
        days(&mut saved, 8.0);
        saved.toggle_device(PUMP);
        days(&mut saved, 15.0);
        assert_eq!(saved.status, Status::Growing);
        assert!(saved.world.usable() > 0.4);
    }

    #[test]
    fn grows_on_without_probe_or_camera() {
        let mut s = sown(0, 0, 0);
        days(&mut s, 10.0);
        s.toggle_probe();
        s.toggle_camera();
        until_ready(&mut s, 90.0);
        assert!(s.world.crop.health > 0.6 && s.world.crop.cover() > 0.6, "health {} cover {}", s.world.crop.health, s.world.crop.cover());
        assert!(s.brain.alarm(Alarm::Probe) && s.brain.alarm(Alarm::Camera));
    }

    #[test]
    fn cut_cable_switches_devices_off() {
        let mut s = sown(0, 0, 0);
        s.grow(5.0 * 3600.0);
        assert!(s.world.drive.lamp > 0.0);
        s.toggle_cable();
        s.grow(900.0);
        assert_eq!(s.world.drive, Default::default());
        assert!(s.brain.alarm(Alarm::Cable));
        s.toggle_cable();
        s.grow(900.0);
        assert!(s.world.drive.lamp > 0.0 && !s.brain.alarm(Alarm::Cable));
    }

    #[test]
    fn damaged_messages_are_repeated() {
        let mut s = sown(0, 0, 0);
        s.grow(600.0);
        s.noise = 2;
        s.grow(120.0);
        assert_eq!((s.errors, s.noise), (2, 0));
        s.toggle_clock();
        s.noise = 1;
        s.step_once();
        assert!(s.damaged && s.stage == Stage::Co2);
        s.step_once();
        assert!(!s.damaged && s.stage == Stage::Co2);
        s.step_once();
        assert_eq!(s.stage, Stage::Soil);
    }

    #[test]
    fn both_clocks_grow_the_same() {
        let (mut a, mut b) = (sown(0, 0, 0), sown(0, 0, 0));
        b.toggle_clock();
        while b.days() < 20.0 {
            b.step_once();
        }
        days(&mut a, b.days());
        assert!((a.world.crop.height() - b.world.crop.height()).abs() < 1.0);
    }

    #[test]
    fn numbers_stay_sane_under_abuse() {
        for sc in 0..SCENES.len() {
            for way in [Way::Soil, Way::Spray] {
                let mut s = sown(sc % PLANTS.len(), sc % MEDIA.len(), sc);
                s.brain.way = way;
                for i in 0..60 * 6 {
                    s.grow(4.0 * 3600.0);
                    match i % 40 {
                        5 => s.toggle_device(i / 40 % 6),
                        12 => s.next_weather(),
                        20 => s.toggle_mains(),
                        30 => s.noise = 3,
                        _ => {}
                    }
                    let (w, c) = (&s.world, &s.world.crop);
                    assert!((-20.0..70.0).contains(&w.temp), "{} °C", w.temp);
                    assert!((0.0..=100.0).contains(&w.humidity()) && w.co2 < 5000.0 && w.co2.is_finite());
                    assert!((0.0..=1.6).contains(&(w.usable() + 0.2)), "water {}", w.usable());
                    assert!(w.ec().is_finite() && (4.5..9.0).contains(&w.ph) && w.tank >= 0.0);
                    assert!((0.0..=1.0).contains(&c.health) && c.leaf.is_finite() && c.leaf >= 0.0);
                }
            }
        }
    }
}
