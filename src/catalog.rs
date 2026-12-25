//! Plants, growing media and situations. Add your own here.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    /// Upright stems with pairs of leaves.
    Bush,
    /// Many thin stems from the base, each with a tuft.
    Tuft,
    /// Leaves in a ring close to the soil.
    Rosette,
    /// Tied to a string, with fruit on trusses.
    Vine,
}

pub struct Fruit {
    pub name: &'static str,
    /// Fresh weight of one fruit, g.
    pub grams: f64,
    pub color: (u8, u8, u8),
    pub flower: (u8, u8, u8),
    /// Hanging and longer than wide.
    pub long: bool,
}

pub struct Plant {
    pub name: &'static str,
    pub desc: &'static str,
    pub shape: Shape,
    pub leaf: (u8, u8, u8),
    /// Plants on the square metre.
    pub count: usize,
    /// Air temperature: growth stops, best from, best to, growth stops. °C
    pub temp: [f64; 4],
    pub humidity: f64,
    /// Water when this share of the usable soil water is left, and fill up to that share.
    pub water: (f64, f64),
    /// Fertilizer strength around the roots, mS/cm.
    pub ec: f64,
    pub ph: f64,
    /// Light per day, mol/m², and the hours to spread it over.
    pub dli: f64,
    pub hours: f64,
    /// Days at the best temperature: sprouting, seedling, leaves, flowers, fruit.
    pub days: [f64; 5],
    pub height: f64,
    /// Leaf area per ground area when full-grown.
    pub leaf_area: f64,
    /// Dry grams made per mol of light caught.
    pub yield_per_mol: f64,
    /// Leaves tolerate being watered from above.
    pub spray: bool,
    pub fruit: Option<Fruit>,
    /// Grows back after cutting or picking.
    pub regrows: bool,
    /// Days until it dies of old age.
    pub life: f64,
}

const LEAFY: [f64; 5] = [6.0, 12.0, 25.0, 0.0, 0.0];

pub const PLANTS: &[Plant] = &[
    Plant { name: "Basil", desc: "warm, bright, cut and regrow", shape: Shape::Bush, leaf: (74, 176, 62), count: 16, temp: [9.0, 21.0, 28.0, 38.0], humidity: 62.0, water: (0.55, 0.85), ec: 1.6, ph: 6.2, dli: 17.0, hours: 16.0, days: LEAFY, height: 45.0, leaf_area: 3.2, yield_per_mol: 1.15, spray: false, fruit: None, regrows: true, life: 140.0 },
    Plant { name: "Mint", desc: "thirsty, likes to be sprayed", shape: Shape::Bush, leaf: (52, 158, 88), count: 12, temp: [4.0, 17.0, 25.0, 35.0], humidity: 68.0, water: (0.68, 0.95), ec: 1.8, ph: 6.4, dli: 14.0, hours: 15.0, days: [10.0, 14.0, 26.0, 0.0, 0.0], height: 40.0, leaf_area: 3.5, yield_per_mol: 1.15, spray: true, fruit: None, regrows: true, life: 220.0 },
    Plant { name: "Cherry tomato", desc: "bright, hungry, fruit on a vine", shape: Shape::Vine, leaf: (58, 142, 58), count: 3, temp: [9.0, 20.0, 27.0, 37.0], humidity: 65.0, water: (0.55, 0.88), ec: 2.6, ph: 6.1, dli: 24.0, hours: 16.0, days: [6.0, 14.0, 22.0, 10.0, 28.0], height: 120.0, leaf_area: 3.6, yield_per_mol: 1.15, spray: false, fruit: Some(Fruit { name: "tomatoes", grams: 14.0, color: (232, 52, 40), flower: (250, 220, 60), long: false }), regrows: true, life: 170.0 },
    Plant { name: "Lettuce", desc: "cool, quick, one harvest", shape: Shape::Rosette, leaf: (128, 204, 76), count: 16, temp: [3.0, 15.0, 22.0, 31.0], humidity: 60.0, water: (0.62, 0.9), ec: 1.3, ph: 6.0, dli: 14.0, hours: 15.0, days: [4.0, 10.0, 24.0, 0.0, 0.0], height: 22.0, leaf_area: 3.4, yield_per_mol: 1.2, spray: true, fruit: None, regrows: false, life: 75.0 },
    Plant { name: "Strawberry", desc: "cool nights, berries near the soil", shape: Shape::Rosette, leaf: (56, 138, 60), count: 8, temp: [4.0, 16.0, 24.0, 33.0], humidity: 64.0, water: (0.6, 0.88), ec: 1.4, ph: 5.9, dli: 18.0, hours: 14.0, days: [14.0, 18.0, 22.0, 10.0, 20.0], height: 24.0, leaf_area: 2.8, yield_per_mol: 1.05, spray: false, fruit: Some(Fruit { name: "strawberries", grams: 16.0, color: (226, 40, 60), flower: (250, 250, 250), long: false }), regrows: true, life: 200.0 },
    Plant { name: "Chili pepper", desc: "hot, patient, saves water", shape: Shape::Bush, leaf: (46, 130, 52), count: 5, temp: [11.0, 21.0, 30.0, 39.0], humidity: 60.0, water: (0.45, 0.82), ec: 2.1, ph: 6.2, dli: 22.0, hours: 15.0, days: [10.0, 18.0, 26.0, 12.0, 32.0], height: 65.0, leaf_area: 3.0, yield_per_mol: 1.1, spray: false, fruit: Some(Fruit { name: "chilies", grams: 9.0, color: (224, 44, 30), flower: (245, 245, 235), long: true }), regrows: true, life: 200.0 },
    Plant { name: "Parsley", desc: "slow to sprout, then easy", shape: Shape::Tuft, leaf: (60, 160, 58), count: 16, temp: [3.0, 16.0, 24.0, 33.0], humidity: 60.0, water: (0.58, 0.88), ec: 1.6, ph: 6.2, dli: 14.0, hours: 14.0, days: [16.0, 15.0, 30.0, 0.0, 0.0], height: 32.0, leaf_area: 3.2, yield_per_mol: 1.05, spray: true, fruit: None, regrows: true, life: 220.0 },
    Plant { name: "Coriander", desc: "fast, dislikes heat", shape: Shape::Tuft, leaf: (96, 184, 74), count: 20, temp: [3.0, 15.0, 23.0, 31.0], humidity: 58.0, water: (0.58, 0.86), ec: 1.4, ph: 6.4, dli: 14.0, hours: 13.0, days: [8.0, 11.0, 24.0, 0.0, 0.0], height: 35.0, leaf_area: 2.8, yield_per_mol: 1.15, spray: true, fruit: None, regrows: true, life: 95.0 },
    Plant { name: "Spinach", desc: "cool and dim, one harvest", shape: Shape::Rosette, leaf: (40, 128, 56), count: 25, temp: [1.0, 13.0, 21.0, 29.0], humidity: 60.0, water: (0.62, 0.9), ec: 1.8, ph: 6.6, dli: 13.0, hours: 12.0, days: [6.0, 10.0, 22.0, 0.0, 0.0], height: 24.0, leaf_area: 3.0, yield_per_mol: 1.2, spray: true, fruit: None, regrows: false, life: 70.0 },
];

/// What the roots grow in. Water as a share of the volume.
pub struct Medium {
    pub name: &'static str,
    pub desc: &'static str,
    pub full: f64,
    pub empty: f64,
    pub ec: f64,
    pub ph: f64,
    pub color: (u8, u8, u8),
}

pub const MEDIA: &[Medium] = &[
    Medium { name: "Potting mix", desc: "forgiving", full: 0.42, empty: 0.12, ec: 1.0, ph: 6.4, color: (92, 62, 42) },
    Medium { name: "Coco coir", desc: "no food in it", full: 0.52, empty: 0.13, ec: 0.4, ph: 6.0, color: (120, 78, 48) },
    Medium { name: "Sandy soil", desc: "dries fast", full: 0.20, empty: 0.05, ec: 0.3, ph: 7.2, color: (166, 134, 92) },
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Twist {
    None,
    /// A device stops working on this day (index into `world::DEVICES`).
    Breaks(usize, f64),
    SoilProbeDies(f64),
    BusCut(f64),
    /// The brain only watches.
    Manual,
}

/// The air and sun around the greenhouse.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Weather {
    pub name: &'static str,
    pub temp: f64,
    /// Day is this much warmer than the mean, night this much colder.
    pub swing: f64,
    pub humidity: f64,
    /// Sunlight reaching the plants at noon on a clear day, µmol/m²/s.
    pub sun: f64,
}

pub const WEATHERS: [Weather; 6] = [
    Weather { name: "Living room", temp: 21.0, swing: 1.5, humidity: 42.0, sun: 60.0 },
    Weather { name: "Spring balcony", temp: 13.0, swing: 6.0, humidity: 65.0, sun: 380.0 },
    Weather { name: "Summer balcony", temp: 27.0, swing: 6.0, humidity: 50.0, sun: 560.0 },
    Weather { name: "Cold garage", temp: 6.0, swing: 2.0, humidity: 70.0, sun: 0.0 },
    Weather { name: "Desert", temp: 32.0, swing: 9.0, humidity: 18.0, sun: 620.0 },
    Weather { name: "Tropics", temp: 28.0, swing: 3.0, humidity: 84.0, sun: 450.0 },
];

pub struct Scene {
    pub name: &'static str,
    pub desc: &'static str,
    pub weather: usize,
    pub twist: Twist,
}

pub const SCENES: &[Scene] = &[
    Scene { name: "Living room", desc: "21 °C, light mostly by lamp", weather: 0, twist: Twist::None },
    Scene { name: "Spring balcony", desc: "7 to 19 °C, some sun", weather: 1, twist: Twist::None },
    Scene { name: "Summer balcony", desc: "21 to 33 °C, strong sun", weather: 2, twist: Twist::None },
    Scene { name: "Cold garage", desc: "6 °C and dark", weather: 3, twist: Twist::None },
    Scene { name: "Desert", desc: "23 to 41 °C, very dry", weather: 4, twist: Twist::None },
    Scene { name: "Tropics", desc: "28 °C, very humid", weather: 5, twist: Twist::None },
    Scene { name: "Pump fails", desc: "on day 20, room", weather: 0, twist: Twist::Breaks(0, 20.0) },
    Scene { name: "Heater fails", desc: "on day 20, garage", weather: 3, twist: Twist::Breaks(3, 20.0) },
    Scene { name: "Soil probe dies", desc: "on day 15, room", weather: 0, twist: Twist::SoilProbeDies(15.0) },
    Scene { name: "Cable cut", desc: "RS-485 lost on day 25", weather: 0, twist: Twist::BusCut(25.0) },
    Scene { name: "No automation", desc: "the brain only watches", weather: 1, twist: Twist::Manual },
];
