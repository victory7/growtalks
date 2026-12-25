//! The box itself: air, soil, tank and devices on one square metre, and the
//! weather around it. Slow quantities are solved exactly per step, so the
//! model stays stable when time runs fast.

use crate::catalog::{Medium, Plant, WEATHERS, Weather};
use crate::plant::{Crop, Env};

pub const DEVICES: [&str; 6] = ["Pump", "Doser", "Lamp", "Heater", "Cooler", "Fan"];
pub const PUMP: usize = 0;
pub const DOSER: usize = 1;
pub const LAMP: usize = 2;
pub const HEATER: usize = 3;
pub const COOLER: usize = 4;
pub const FAN: usize = 5;

pub const DAY: f64 = 86_400.0;
/// Light the lamp gives at full power, µmol/m²/s.
pub const LAMP_LIGHT: f64 = 480.0;
const LAMP_WATT: f64 = 180.0;
const HEATER_WATT: f64 = 400.0;
const COOLER_WATT: f64 = 450.0;
pub const TANK: f64 = 40.0;
/// Litres of growing medium: 1 m² and 15 cm deep.
pub const BED: f64 = 150.0;
/// Pump flow in litres per minute through each way.
pub const SOIL_FLOW: f64 = 1.0;
pub const SPRAY_FLOW: f64 = 0.5;
/// Tap water.
pub const TAP_EC: f64 = 0.3;
pub const TAP_PH: f64 = 7.6;
const VOLUME: f64 = 1.2;
const OUTSIDE_CO2: f64 = 420.0;

/// Saturated vapour pressure, kPa.
pub fn saturation(t: f64) -> f64 {
    0.6108 * (17.27 * t / (t + 237.3)).exp()
}
/// Grams of water per m³ of air.
pub fn vapour(t: f64, humidity: f64) -> f64 {
    2167.0 * saturation(t) * humidity / 100.0 / (t + 273.15)
}

/// What the driver board applies to the devices, each 0..1 unless noted.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Drive {
    pub pump: f64,
    /// Spray nozzles instead of soil injectors.
    pub spray: bool,
    /// Strength (mS/cm) and acidity the doser mixes the water to.
    pub feed_ec: f64,
    pub feed_ph: f64,
    pub lamp: f64,
    pub heater: f64,
    pub cooler: f64,
    pub fan: f64,
    pub refill: bool,
}

#[derive(Clone)]
pub struct World {
    pub time: f64,
    pub medium: &'static Medium,
    pub crop: Crop,
    pub weather: Weather,
    pub temp: f64,
    /// Water in the air, g/m³.
    pub damp: f64,
    pub co2: f64,
    pub soil_temp: f64,
    /// Litres in the bed.
    pub water: f64,
    /// Dissolved food in the bed, mS/cm times litres.
    pub salt: f64,
    pub ph: f64,
    /// Litres standing on the leaves.
    pub film: f64,
    pub tank: f64,
    pub mains: bool,
    pub drive: Drive,
    pub broken: [bool; 6],
    pub cloud: f64,
    pub used_water: f64,
    pub used_kwh: f64,
    pub drained: f64,
    seed: u64,
}

impl World {
    pub fn new(plant: &'static Plant, medium: &'static Medium, weather: usize, seed: u64) -> World {
        let weather = WEATHERS[weather];
        let water = BED * (medium.empty + 0.6 * (medium.full - medium.empty));
        let mut w = World {
            time: 6.0 * 3600.0,
            medium,
            crop: Crop::new(plant),
            weather,
            temp: 0.0,
            damp: 0.0,
            co2: OUTSIDE_CO2,
            soil_temp: 0.0,
            water,
            salt: medium.ec * water,
            ph: medium.ph,
            film: 0.0,
            tank: TANK * 0.9,
            mains: true,
            drive: Drive::default(),
            broken: [false; 6],
            cloud: 0.2,
            used_water: 0.0,
            used_kwh: 0.0,
            drained: 0.0,
            seed: seed | 1,
        };
        let (t, rh, _) = w.outside();
        (w.temp, w.soil_temp, w.damp) = (t, t, vapour(t, rh));
        w
    }

    pub fn random(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn noise(&mut self, size: f64) -> f64 {
        (self.random() + self.random() - 1.0) * size
    }

    pub fn hour(&self) -> f64 {
        self.time % DAY / 3600.0
    }
    /// Sun height, 0 at night and 1 at noon.
    pub fn sun(&self) -> f64 {
        ((self.hour() - 6.0) / 12.0 * std::f64::consts::PI).sin().max(0.0)
    }
    /// Temperature, humidity and sunlight at the plants' height outside the box.
    pub fn outside(&self) -> (f64, f64, f64) {
        let w = &self.weather;
        // Warmest at three in the afternoon.
        let wave = ((self.hour() - 9.0) / 12.0 * std::f64::consts::PI).sin();
        let t = w.temp + w.swing * wave - 2.0 * (self.cloud - 0.3) * w.swing / 6.0;
        // The same water in the air means drier air when it is warm.
        let rh = (w.humidity * saturation(w.temp) / saturation(t)).clamp(8.0, 96.0);
        (t, rh, w.sun * self.sun() * (1.0 - 0.75 * self.cloud))
    }
    pub fn humidity(&self) -> f64 {
        (self.damp / vapour(self.temp, 100.0) * 100.0).min(100.0)
    }
    pub fn works(&self, device: usize) -> bool {
        !self.broken[device]
    }
    fn on(&self, device: usize, level: f64) -> f64 {
        if self.broken[device] { 0.0 } else { level }
    }
    pub fn lamp(&self) -> f64 {
        self.on(LAMP, self.drive.lamp)
    }
    pub fn fan(&self) -> f64 {
        self.on(FAN, self.drive.fan)
    }
    pub fn heater(&self) -> f64 {
        self.on(HEATER, self.drive.heater)
    }
    pub fn cooler(&self) -> f64 {
        self.on(COOLER, self.drive.cooler)
    }
    pub fn pumping(&self) -> f64 {
        if self.tank > 0.05 { self.on(PUMP, self.drive.pump) } else { 0.0 }
    }
    pub fn light(&self) -> f64 {
        self.outside().2 + self.lamp() * LAMP_LIGHT
    }
    pub fn share(&self) -> f64 {
        self.water / BED
    }
    /// Usable soil water, 0..1.
    pub fn usable(&self) -> f64 {
        (self.share() - self.medium.empty) / (self.medium.full - self.medium.empty)
    }
    pub fn ec(&self) -> f64 {
        self.salt / self.water.max(1.0)
    }
    pub fn env(&self) -> Env {
        let humidity = self.humidity();
        Env {
            temp: self.temp,
            soil_temp: self.soil_temp,
            humidity,
            vpd: saturation(self.temp) * (1.0 - humidity / 100.0),
            co2: self.co2,
            light: self.light(),
            water: self.usable(),
            ec: self.ec(),
            ph: self.ph,
            wet: (self.film / 0.15).min(1.0),
        }
    }

    pub fn step(&mut self, s: f64) {
        let before = (self.time / DAY) as u64;
        self.time += s;
        if (self.time / DAY) as u64 != before {
            self.cloud = self.random() * self.random().sqrt();
        }
        let e = self.env();
        let (out_t, out_rh, sun) = self.outside();
        let hours = s / 3600.0;

        // Water: tank, pump, soil and leaves.
        if self.drive.refill && self.mains {
            self.tank = (self.tank + 4.0 * s / 60.0).min(TANK);
        }
        let flow = if self.drive.spray { SPRAY_FLOW } else { SOIL_FLOW };
        let litres = (self.pumping() * flow * s / 60.0).min(self.tank);
        self.tank -= litres;
        self.used_water += litres;
        let mut mist = 0.0;
        if litres > 0.0 {
            let mut to_soil = litres;
            if self.drive.spray {
                let space = (vapour(self.temp, 100.0) - self.damp).max(0.0) * VOLUME / 1000.0;
                mist = (litres * 0.3).min(space * 0.7);
                let caught = ((litres - mist) * 0.6 * self.crop.cover()).min((0.3 - self.film).max(0.0));
                self.film += caught;
                to_soil -= mist + caught;
            }
            let dosed = self.works(DOSER);
            let ec = if dosed { self.drive.feed_ec.max(TAP_EC) } else { TAP_EC };
            let ph = if dosed && self.drive.feed_ph > 0.0 { self.drive.feed_ph } else { TAP_PH };
            self.water += to_soil;
            self.salt += to_soil * ec;
            self.ph += (ph - self.ph) * (to_soil / 45.0).min(1.0);
        }
        let hold = BED * self.medium.full;
        if self.water > hold {
            let gone = (self.water - hold) * (1.0 - (-hours / 1.0).exp());
            self.salt -= self.ec() * gone;
            self.water -= gone;
            self.drained += gone;
        }
        let breathed = self.crop.transpiration(&e) * hours;
        let bare = 0.035 * e.vpd * (1.0 - self.crop.cover()) * e.water.clamp(0.0, 1.0) * hours;
        self.water = (self.water - breathed - bare).max(BED * self.medium.empty * 0.7);
        let dried = (self.film * (1.0 - (-hours * (0.4 + 3.0 * e.vpd)).exp())).max(0.0);
        self.film -= dried;

        // Air, in cubic metres exchanged per hour.
        let air = 0.8 + 110.0 * self.fan();
        let wall = 55.0;
        let coil = 40.0 * self.cooler();
        let wall_damp = vapour((self.temp + out_t) / 2.0, 100.0).min(self.damp);
        let coil_damp = vapour(6.0, 100.0).min(self.damp);
        let gain = (breathed + bare + dried + mist) * 1000.0 / hours; // g/h
        let k = air + wall + coil;
        let rest = (air * vapour(out_t, out_rh) + wall * wall_damp + coil * coil_damp + gain) / k;
        self.damp = rest + (self.damp - rest) * (-k * hours / VOLUME).exp();
        self.damp = self.damp.min(vapour(self.temp, 100.0));

        // Heat: evaporation takes 680 Wh per litre.
        let watts = sun * 0.5 + self.lamp() * LAMP_WATT + self.heater() * HEATER_WATT
            - self.cooler() * COOLER_WATT
            - gain / 1000.0 * 680.0 * 0.6;
        let k = 13.0 + air * 0.33 + 9.0;
        let rest = ((13.0 + air * 0.33) * out_t + 9.0 * self.soil_temp + watts) / k;
        self.temp = rest + (self.temp - rest) * (-k * s / 15_000.0).exp();
        self.soil_temp += (self.temp - self.soil_temp) * (1.0 - (-9.0 * s / 380_000.0).exp());
        self.used_kwh += hours / 1000.0
            * (self.lamp() * LAMP_WATT + self.heater() * HEATER_WATT + self.cooler() * COOLER_WATT / 3.0 + self.fan() * 12.0 + self.pumping() * 30.0 + 5.0);

        // Growth takes CO₂ out of the air and food out of the soil.
        let made = self.crop.step(&e, s / DAY);
        self.salt = (self.salt - made * 0.18).max(0.02 * self.water);
        self.ph += made * 0.0006; // roots leave the water slightly alkaline
        let eaten = made * 1.55 / hours; // g/h
        let breath = 0.0006 * (self.crop.leaf + self.crop.stem + self.crop.root) + 0.02;
        let rest = OUTSIDE_CO2 + (breath - eaten) / air / 0.0018;
        self.co2 = (rest + (self.co2 - rest) * (-air * hours / VOLUME).exp()).max(60.0);
    }
}
