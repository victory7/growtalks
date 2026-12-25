//! How a crop grows: light caught by leaves becomes dry matter, held back by
//! temperature, water, food, acidity, stale air and mildew.

use crate::catalog::Plant;

/// Dry share of fresh leaves and fruit.
const DRY: f64 = 0.09;
/// Leaf area per dry gram, m².
const THIN: f64 = 0.040;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
pub enum Phase {
    Seed,
    Seedling,
    Leaves,
    Flowers,
    Fruit,
    Ready,
}

impl Phase {
    pub fn name(self) -> &'static str {
        ["Sprouting", "Seedling", "Growing leaves", "Flowering", "Growing fruit", "Ready to harvest"][self as usize]
    }
}

/// What the plants feel.
#[derive(Clone, Copy, Debug)]
pub struct Env {
    pub temp: f64,
    pub soil_temp: f64,
    pub humidity: f64,
    pub vpd: f64,
    pub co2: f64,
    pub light: f64,
    /// Share of the usable soil water: 0 wilting point, 1 all the soil can hold.
    pub water: f64,
    pub ec: f64,
    pub ph: f64,
    /// Water film on the leaves, 0..1.
    pub wet: f64,
}

pub const LIMITS: [&str; 6] = ["temperature", "water", "food", "acidity", "CO₂", "mildew"];

#[derive(Clone)]
pub struct Crop {
    pub plant: &'static Plant,
    /// 0..1 until the seeds come up.
    pub sprout: f64,
    /// Days since sprouting, counted at the best temperature.
    pub age: f64,
    /// Dry grams on the square metre.
    pub leaf: f64,
    pub stem: f64,
    pub root: f64,
    pub green_fruit: f64,
    pub ripe_fruit: f64,
    pub health: f64,
    /// Leaf colour: 1 deep green, 0 yellow.
    pub green: f64,
    /// 1 firm, 0 hanging.
    pub firm: f64,
    pub mildew: f64,
    pub alive: bool,
    pub killer: &'static str,
    /// Dry grams per day, averaged over the last day.
    pub gain: f64,
    /// Share of possible growth each limit allows, averaged over lit hours.
    pub limits: [f64; 6],
    light_memory: f64,
}

/// 0 outside the outer temperatures, 1 between the inner ones.
pub fn comfort(t: f64, [min, lo, hi, max]: [f64; 4]) -> f64 {
    ((t - min) / (lo - min)).min((max - t) / (max - hi)).clamp(0.0, 1.0)
}

impl Crop {
    pub fn new(plant: &'static Plant) -> Crop {
        Crop {
            plant,
            sprout: 0.0,
            age: 0.0,
            leaf: 0.0,
            stem: 0.0,
            root: 0.0,
            green_fruit: 0.0,
            ripe_fruit: 0.0,
            health: 1.0,
            green: 1.0,
            firm: 1.0,
            mildew: 0.0,
            alive: true,
            killer: "",
            gain: 0.0,
            limits: [1.0; 6],
            light_memory: plant.dli,
        }
    }

    /// A healthy crop for pictures, `size` 0..1.
    pub fn sample(plant: &'static Plant, size: f64) -> Crop {
        let mut c = Crop::new(plant);
        c.sprout = 1.0;
        c.leaf = size * size * plant.leaf_area / THIN;
        if plant.fruit.is_some() && size > 0.8 {
            c.age = plant.days.iter().sum();
            c.green_fruit = (size - 0.8) * 300.0;
            c.ripe_fruit = (size - 0.9).max(0.0) * 600.0;
        }
        c
    }

    pub fn up(&self) -> bool {
        self.sprout >= 1.0
    }
    pub fn leaf_area(&self) -> f64 {
        self.leaf * THIN
    }
    /// Share of the ground hidden by leaves.
    pub fn cover(&self) -> f64 {
        1.0 - (-0.75 * self.leaf_area()).exp()
    }
    /// 0..1, how large the plants are compared with full-grown ones.
    pub fn size(&self) -> f64 {
        (self.leaf_area() / self.plant.leaf_area).sqrt().min(1.0)
    }
    pub fn height(&self) -> f64 {
        if self.up() { (self.plant.height * self.size()).max(1.0) } else { 0.0 }
    }
    pub fn flowering(&self) -> bool {
        self.plant.fruit.is_some() && self.age > self.plant.days[1] + self.plant.days[2]
    }
    fn fruiting_from(&self) -> f64 {
        self.plant.days[1..4].iter().sum()
    }
    pub fn flowers(&self) -> usize {
        if !self.flowering() {
            return 0;
        }
        let bloom = ((self.age - self.plant.days[1] - self.plant.days[2]) / 5.0).min(1.0);
        (bloom * self.cover() * 40.0).ceil() as usize
    }
    fn count(&self, dry: f64) -> usize {
        self.plant.fruit.as_ref().map_or(0, |f| (dry / DRY / f.grams) as usize)
    }
    pub fn unripe(&self) -> usize {
        self.count(self.green_fruit)
    }
    pub fn ripe(&self) -> usize {
        self.count(self.ripe_fruit)
    }
    /// Fresh grams that a harvest would bring now.
    pub fn harvest_grams(&self) -> f64 {
        match self.plant.fruit {
            Some(_) => self.ripe_fruit / DRY,
            None => (self.leaf + self.stem * 0.6) * if self.plant.regrows { 0.75 } else { 1.0 } / DRY,
        }
    }

    pub fn harvest(&mut self) -> f64 {
        let grams = self.harvest_grams();
        if self.plant.fruit.is_some() {
            self.ripe_fruit = 0.0;
        } else {
            self.leaf *= 0.25;
            self.stem *= 0.55;
        }
        grams
    }

    /// Litres per hour given off through the leaves.
    pub fn transpiration(&self, e: &Env) -> f64 {
        if !self.up() || !self.alive {
            return 0.0;
        }
        let open = 0.12 + 0.88 * e.light / (e.light + 150.0);
        0.26 * self.cover() * open * e.vpd.min(3.0) * (e.water / 0.3).clamp(0.0, 1.0)
    }

    /// Advances by `days`. Returns dry grams made, before losses.
    pub fn step(&mut self, e: &Env, days: f64) -> f64 {
        let p = self.plant;
        if !self.alive {
            self.firm *= 1.0 - (days * 2.0).min(1.0);
            self.green *= 1.0 - (days * 0.5).min(1.0);
            return 0.0;
        }
        if !self.up() {
            let moist = (e.water / 0.4).clamp(0.0, 1.0);
            self.sprout += days / p.days[0] * comfort(e.soil_temp, p.temp) * moist;
            if self.up() {
                // Seed reserves make the first leaves.
                self.leaf = 0.012 / THIN;
                self.root = 0.1;
            }
            return 0.0;
        }
        let ease = |tau: f64| 1.0 - (-days / tau).exp();
        self.age += days * comfort(e.temp, p.temp).max(0.05);

        let soggy = ((e.water - 1.12) / 0.4).clamp(0.0, 0.7);
        let salty = (e.ec / p.ec - 1.7).max(0.0);
        let hungry = (1.0 - e.ec / (p.ec * 0.5)).clamp(0.0, 1.0);
        let now = [
            comfort(e.temp, p.temp),
            (e.water / 0.35).clamp(0.0, 1.0) * (1.0 - soggy) * (1.0 - (e.vpd - 1.8).clamp(0.0, 1.5) * 0.3),
            (0.35 + 0.65 * self.green) * (1.0 - 0.35 * salty).max(0.1),
            (1.0 - ((e.ph - p.ph).abs() - 0.5).max(0.0) * 0.45).max(0.1),
            e.co2 / (e.co2 + 250.0) * (670.0 / 420.0),
            1.0 - 0.7 * self.mildew,
        ];
        let lit = e.light > 20.0;
        if lit {
            for (avg, x) in self.limits.iter_mut().zip(now) {
                *avg += (x - *avg) * ease(0.4);
            }
        }
        let mol_per_day = e.light * 0.0864;
        self.light_memory += (mol_per_day - self.light_memory) * ease(3.0);
        let bright = 1200.0 / (1200.0 + e.light);
        let made =
            mol_per_day * self.cover() * p.yield_per_mol * bright * now.iter().product::<f64>() * (0.3 + 0.7 * self.health);
        self.gain += (made - self.gain) * ease(1.0);

        // Share out the new dry matter.
        let made = made * days;
        let fruiting = p.fruit.is_some() && self.age > self.fruiting_from();
        let to_fruit = if fruiting { 0.62 } else { 0.0 };
        let room = 1.0 - (self.leaf_area() / p.leaf_area).powi(4).min(1.0);
        let rest = made * (1.0 - to_fruit);
        self.green_fruit += made * to_fruit;
        self.leaf += rest * (0.12 + 0.55 * room);
        self.stem += rest * 0.2;
        self.root += rest * 0.13;
        self.leaf *= 1.0 - days * (0.008 + 0.05 * (1.0 - self.health) + if self.light_memory < 0.1 * p.dli { 0.05 } else { 0.0 });
        if fruiting && self.age > self.fruiting_from() + p.days[4] {
            let ripening = self.green_fruit * ease(p.days[4] * 0.4) * comfort(e.temp, p.temp);
            self.green_fruit -= ripening;
            self.ripe_fruit += ripening;
        }

        // Slow signs a camera can see.
        self.green += (1.0 - hungry - self.green) * ease(4.0);
        let firm = (e.water / 0.22).clamp(0.0, 1.0) * (1.0 - (e.vpd - 2.4).clamp(0.0, 1.0) * 0.4);
        self.firm += (firm - self.firm) * ease(0.08);
        let damp = ((e.humidity - 84.0) / 10.0).clamp(0.0, 1.0).max(e.wet * 0.8 * ((e.humidity - 55.0) / 25.0).clamp(0.0, 1.0));
        let mild = comfort(e.temp, [8.0, 16.0, 27.0, 35.0]);
        self.mildew += days * (damp * mild * 0.5 * (self.mildew + 0.01) * self.cover() - (1.0 - damp) * 0.12 * self.mildew);
        self.mildew = self.mildew.clamp(0.0, 1.0);

        // Lasting harm, per day.
        let harm = [
            ("drought", 0.35 * ((0.14 - e.water) / 0.14).clamp(0.0, 1.0)),
            ("cold", 1.2 * ((p.temp[0] + 0.5 - e.temp) / 6.0).clamp(0.0, 1.0)),
            ("heat", 1.5 * ((e.temp - p.temp[3] + 0.5) / 6.0).clamp(0.0, 1.0)),
            ("too much salt", 0.12 * (salty - 0.3).clamp(0.0, 1.5)),
            ("hunger", 0.05 * (0.5 - self.green).max(0.0)),
            ("mildew", 0.10 * (self.mildew - 0.2).max(0.0)),
            ("darkness", 0.09 * (1.0 - self.light_memory / (0.12 * p.dli)).clamp(0.0, 1.0)),
            ("old age", if self.age > p.life { 0.04 } else { 0.0 }),
        ];
        let total: f64 = harm.iter().map(|h| h.1).sum();
        self.health += days * (0.05 * (1.0 - self.health) - total);
        self.health = self.health.min(1.0);
        if self.health <= 0.0 {
            self.health = 0.0;
            self.alive = false;
            self.killer = harm.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
        }
        made
    }
}
