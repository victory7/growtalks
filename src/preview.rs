//! Pictures of the greenhouse, drawn as coloured pixels: two per character
//! cell. One view from the front, one through the camera above the plants.

use std::f64::consts::PI;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::catalog::Shape;
use crate::plant::Crop;
use crate::world::{COOLER, DOSER, FAN, HEATER, LAMP, PUMP, TANK, World};

type Rgb = [f64; 3];

/// Device levels as drawn. They follow the simulation with a delay, so that
/// days racing past do not make the picture flash.
#[derive(Clone, Copy, Default)]
pub struct Shown {
    /// Light on the leaves, 0..1.
    pub light: f64,
    pub sun: f64,
    pub lamp: f64,
    pub fan: f64,
    pub heater: f64,
    pub cooler: f64,
    pub inject: f64,
    pub spray: f64,
    /// Turns of the fan and seconds of animation.
    pub spin: f64,
    pub flow: f64,
    /// The camera is taking a picture.
    pub looking: bool,
}

fn rgb(c: (u8, u8, u8)) -> Rgb {
    [c.0 as f64, c.1 as f64, c.2 as f64]
}
fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn scale(a: Rgb, k: f64) -> Rgb {
    a.map(|v| v * k)
}
/// The same "random" number 0..1 for the same input, so leaves stay put.
fn hash(n: usize) -> f64 {
    let mut x = (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((x ^ x >> 32) & 0xFFFF_FFFF) as f64 / 4_294_967_296.0
}

struct Pixels {
    w: i32,
    h: i32,
    data: Vec<Rgb>,
    /// Columns that may be drawn on.
    clip: (i32, i32),
}

impl Pixels {
    fn new(area: Rect) -> Pixels {
        let (w, h) = (area.width as i32, area.height as i32 * 2);
        Pixels { w, h, data: vec![[0.0; 3]; (w * h) as usize], clip: (0, w) }
    }
    fn blend(&mut self, x: i32, y: i32, c: Rgb, alpha: f64) {
        if (self.clip.0..self.clip.1).contains(&x) && (0..self.h).contains(&y) {
            let p = &mut self.data[(y * self.w + x) as usize];
            *p = mix(*p, c, alpha);
        }
    }
    fn set(&mut self, x: i32, y: i32, c: Rgb) {
        self.blend(x, y, c, 1.0);
    }
    fn dot(&mut self, x: f64, y: f64, c: Rgb) {
        self.set(x.round() as i32, y.round() as i32, c);
    }
    fn rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgb) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.set(x, y, c);
            }
        }
    }
    fn line(&mut self, a: (f64, f64), b: (f64, f64), c: Rgb) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0);
        for i in 0..=n as i32 {
            let t = i as f64 / n;
            self.dot(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, c);
        }
    }
    /// An ellipse that starts at `x`,`y` and points along `angle` (0 right, up positive).
    fn leaf(&mut self, x: f64, y: f64, len: f64, wide: f64, angle: f64, c: Rgb) {
        if len < 1.4 {
            self.dot(x + angle.cos() * len, y - angle.sin() * len, c);
            return;
        }
        let (ux, uy) = (angle.cos(), -angle.sin());
        let (mx, my) = (x + ux * len / 2.0, y + uy * len / 2.0);
        let (a, b) = (len / 2.0, (wide / 2.0).max(0.6));
        let r = a.max(b).ceil() as i32 + 1;
        for py in my as i32 - r..=my as i32 + r {
            for px in mx as i32 - r..=mx as i32 + r {
                let (dx, dy) = (px as f64 - mx, py as f64 - my);
                let (along, across) = (dx * ux + dy * uy, dx * uy - dy * ux);
                let d = (along / a).powi(2) + (across / b).powi(2);
                if d <= 1.0 {
                    // Brighter towards the tip, a darker rim below.
                    let shade = 0.88 + 0.2 * along / a - 0.18 * d * f64::from(dy > 0.0);
                    self.set(px, py, scale(c, shade));
                }
            }
        }
    }
    fn disc(&mut self, x: f64, y: f64, r: f64, c: Rgb) {
        let n = r.ceil() as i32;
        for dy in -n..=n {
            for dx in -n..=n {
                if (dx * dx + dy * dy) as f64 <= r * r + 0.3 {
                    let shine = if dx < 0 && dy < 0 { 1.15 } else { 1.0 };
                    self.set(x.round() as i32 + dx, y.round() as i32 + dy, scale(c, shine));
                }
            }
        }
    }
    fn show(&self, buf: &mut Buffer, area: Rect) {
        let color = |c: Rgb| Color::Rgb(c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8);
        for y in 0..area.height {
            for x in 0..area.width {
                let at = |row: u16| color(self.data[row as usize * self.w as usize + x as usize]);
                buf[(area.x + x, area.y + y)].set_char('▀').set_fg(at(y * 2)).set_bg(at(y * 2 + 1));
            }
        }
    }
}

/// Leaf colour from deep green over yellow to brown.
fn leaf_color(c: &Crop) -> Rgb {
    let fresh = mix([206.0, 190.0, 70.0], rgb(c.plant.leaf), c.green);
    mix([112.0, 82.0, 48.0], fresh, if c.alive { 0.35 + 0.65 * c.health } else { c.firm * 0.3 })
}

pub fn front(buf: &mut Buffer, area: Rect, w: &World, s: &Shown) {
    if area.width < 16 || area.height < 7 {
        return;
    }
    let mut p = Pixels::new(area);
    let (pw, ph) = (p.w, p.h);
    let outdoors = w.weather.sun > 100.0;
    let sky = if outdoors { mix([10.0, 13.0, 28.0], [70.0, 112.0, 156.0], s.sun) } else { mix([20.0, 19.0, 23.0], [40.0, 38.0, 42.0], s.sun) };
    let floor = ph - 2;
    let tank_w = if pw >= 40 { 10 } else { 0 };
    let (x0, x1) = (1, pw - 2 - tank_w);
    let bed = (ph / 6).max(3);
    let soil = floor - bed;
    let eaves = (ph / 8).max(2);
    let mid = (x0 + x1) as f64 / 2.0;
    for y in 0..ph {
        let c = if y > floor { [48.0, 44.0, 42.0] } else { mix(scale(sky, 0.75), sky, y as f64 / ph as f64) };
        (0..pw).for_each(|x| p.set(x, y, c));
    }
    if outdoors && eaves >= 3 {
        let c = mix([190.0, 196.0, 214.0], [255.0, 214.0, 90.0], s.sun * 4.0);
        p.disc(4.0, 1.5, 1.4, scale(c, 1.0 - 0.5 * w.cloud));
    }

    // Glass, filled with light that fades away from the lamp.
    let glass = mix([78.0, 96.0, 108.0], [156.0, 182.0, 192.0], s.light);
    let roof = |x: i32| (eaves as f64 * ((x as f64 - mid).abs() / (mid - x0 as f64))).round() as i32;
    let fog = ((w.humidity() - 78.0) / 22.0).clamp(0.0, 1.0) * 0.28;
    for x in x0..=x1 {
        for y in roof(x)..soil {
            let depth = (y - eaves) as f64 / (soil - eaves) as f64;
            let glow = s.light * (0.75 - 0.45 * depth) + 0.06;
            let c = mix([12.0, 16.0, 20.0], [112.0, 118.0, 96.0], glow);
            p.set(x, y, mix(c, [170.0, 182.0, 190.0], fog * (0.4 + 0.6 * s.light)));
        }
        p.set(x, roof(x), glass);
    }
    let lamp_y = eaves + 1;
    let bright = 0.42 + 0.58 * s.light;

    // Soil, darker where it is wet.
    let earth = rgb(w.medium.color);
    let wet = w.usable().clamp(0.0, 1.0);
    for y in soil..floor {
        let depth = (y - soil) as f64 / bed as f64;
        for x in x0..=x1 {
            let grain = 0.82 + 0.3 * hash((y * 977 + x) as usize);
            let dry = mix(earth, [190.0, 166.0, 130.0], 0.28);
            let c = mix(dry, scale(earth, 0.42), (wet * 0.85 + depth * 0.25 * wet).min(1.0));
            p.set(x, y, scale(c, grain * (0.62 + 0.38 * bright)));
        }
    }

    // Plants.
    let c = &w.crop;
    let n = ((c.plant.count as f64).sqrt().round() as usize + 1).min(((x1 - x0) / 7).max(1) as usize);
    let space = (x1 - x0 - 4) as f64 / n as f64;
    let room = (soil - lamp_y - 3) as f64;
    // Tall panels leave air above low plants instead of stretching them.
    let slim = match c.plant.shape {
        Shape::Rosette => 1.1,
        Shape::Tuft => 1.9,
        Shape::Bush => 2.3,
        Shape::Vine => 9.0,
    };
    let per_cm = (room / (c.plant.height * 1.12).max(26.0)).min(space * slim / c.plant.height);
    p.clip = (x0 + 1, x1);
    let spots = |i: usize| x0 as f64 + 2.5 + space * (i as f64 + 0.5);
    for i in 0..n {
        let x = spots(i);
        if !c.up() {
            p.dot(x, soil as f64 + 1.0, mix([226.0, 206.0, 150.0], [150.0, 214.0, 110.0], c.sprout));
            continue;
        }
        let root = (bed - 1) as f64 * c.size().max(0.25);
        for k in 0..3 {
            let lean = (k as f64 - 1.0) * root * (0.5 + 0.4 * hash(i * 7 + k));
            p.line((x, soil as f64), (x + lean, soil as f64 + root * (1.0 - 0.25 * (k as f64 - 1.0).abs())), scale([196.0, 176.0, 140.0], 0.75));
        }
        let vary = 0.92 + 0.16 * hash(i * 31 + 5);
        let sway = ((s.flow * 1.7 + i as f64 * 1.3).sin() * s.fan * 0.05) * if c.alive { 1.0 } else { 0.2 };
        plant(&mut p, c, i, x, soil as f64, c.height() * per_cm * vary, space, sway, bright);
    }

    p.clip = (0, pw);

    // Watering: emitters in the soil or nozzles under the lamp.
    let pipe = [92.0, 98.0, 108.0];
    let water = [92.0, 170.0, 255.0];
    let broken = [226.0, 60.0, 60.0];
    for x in x0..=x1 {
        p.blend(x, soil + 1, pipe, 0.55);
    }
    for i in 0..n {
        let x = spots(i).round() as i32;
        p.set(x, soil + 1, if s.inject > 0.05 { water } else { pipe });
        for k in 0..6 {
            let t = (s.flow * 0.6 + hash(i * 6 + k)).fract();
            let side = (hash(i * 11 + k + 40) - 0.5) * 7.0 * t;
            p.blend(x + side.round() as i32, soil + 1 + (t * bed as f64) as i32, water, s.inject * (1.0 - t * 0.6));
        }
    }
    let fall = (soil - lamp_y - 1) as f64;
    for k in 0..(x1 - x0) as usize * 2 {
        let t = (s.flow * 1.1 + hash(k + 300)).fract();
        let x = x0 as f64 + 2.0 + hash(k + 900) * (x1 - x0 - 4) as f64 + (hash(k) - 0.5) * 3.0 * t;
        p.blend(x as i32, lamp_y + 1 + (t * fall) as i32, [176.0, 214.0, 250.0], s.spray * 0.8);
    }

    // Lamp, fan, climate box, camera.
    let lamp = if w.broken[LAMP] { broken } else { mix([70.0, 72.0, 80.0], [255.0, 246.0, 214.0], s.lamp * 1.5) };
    let inset = (x1 - x0) / 6;
    p.rect(x0 + inset, lamp_y, x1 - inset, lamp_y, lamp);
    p.rect(x0 + inset, lamp_y - 1, x1 - inset, lamp_y - 1, [58.0, 60.0, 68.0]);
    if ph >= 24 {
        let (fx, fy) = (x1 - 3, eaves + 5);
        p.disc(fx as f64, fy as f64, 2.3, [36.0, 40.0, 46.0]);
        let blade = if w.broken[FAN] { broken } else { [176.0, 188.0, 200.0] };
        for k in 0..3 {
            let a = s.spin * 2.0 * PI + k as f64 * 2.0 * PI / 3.0;
            p.line((fx as f64, fy as f64), (fx as f64 + a.cos() * 2.0, fy as f64 + a.sin() * 2.0), blade);
        }
        for k in 0..8 {
            let t = (s.flow * 0.5 + hash(k + 70)).fract();
            let x = fx as f64 - 4.0 - t * (x1 - x0) as f64 * 0.55;
            p.blend(x as i32, fy + (hash(k + 20) * 9.0) as i32 - 3, [220.0, 232.0, 240.0], s.fan * (1.0 - t) * 0.5);
        }
        let (hx, hy) = (x0 + 1, soil - 6);
        for k in 0..4 {
            let hot = if w.broken[HEATER] { broken } else { mix([62.0, 58.0, 60.0], [255.0, 128.0, 36.0], s.heater * 1.4) };
            let cold = if w.broken[COOLER] { broken } else { mix([56.0, 62.0, 70.0], [84.0, 190.0, 255.0], s.cooler * 1.4) };
            p.rect(hx, hy + k, hx + 1, hy + k, if k % 2 == 0 { hot } else { cold });
        }
        for k in 0..6 {
            let t = (s.flow * 0.45 + hash(k + 130)).fract();
            let x = hx + 2 + (hash(k + 50) * 4.0) as i32;
            p.blend(x, hy - (t * 9.0) as i32, [255.0, 150.0, 70.0], s.heater * (1.0 - t) * 0.5);
            p.blend(x, hy + 2 + (t * 4.0) as i32, [130.0, 210.0, 255.0], s.cooler * (1.0 - t) * 0.6);
        }
        let cx = x0 + inset / 2 + 1;
        if s.looking {
            for y in lamp_y + 2..soil {
                let reach = (y - lamp_y) * 3 / 2;
                (cx..(cx + reach).min(x1)).for_each(|x| p.blend(x, y, [110.0, 224.0, 130.0], 0.14));
            }
        }
        p.rect(cx - 1, lamp_y, cx + 1, lamp_y + 1, [84.0, 88.0, 98.0]);
        p.set(cx + 1, lamp_y + 1, if s.looking { [110.0, 255.0, 130.0] } else { [30.0, 34.0, 60.0] });
    }
    for y in eaves..=floor {
        p.set(x0, y, glass);
        p.set(x1, y, glass);
    }
    p.rect(x0, floor, x1, floor, [70.0, 74.0, 82.0]);

    // Tank with pump and the two fertilizer bottles.
    if tank_w > 0 {
        let (a, b) = (x1 + 3, pw - 2);
        let top = floor - (ph * 2 / 5).max(6);
        for y in top..=floor {
            let part = (floor - y) as f64 / (floor - top) as f64;
            let ripple = if (s.flow * 1.5 + y as f64).sin() > 0.7 { 1.1 } else { 1.0 };
            let c = if part < w.tank / TANK { scale([42.0, 116.0, 196.0], ripple) } else { [30.0, 36.0, 44.0] };
            p.rect(a, y, b, y, c);
            p.set(a, y, [96.0, 104.0, 114.0]);
            p.set(b, y, [96.0, 104.0, 114.0]);
        }
        p.rect(a, floor, b, floor, [96.0, 104.0, 114.0]);
        for (k, c) in [(a + 1, [214.0, 150.0, 60.0]), (a + 4, [150.0, 110.0, 214.0])] {
            p.rect(k, top - 4, k + 1, top - 1, if w.broken[DOSER] { broken } else { c });
            p.set(k, top - 5, [120.0, 124.0, 132.0]);
        }
        let on = s.inject.max(s.spray);
        p.rect(x1 + 1, soil + 1, a - 1, soil + 1, mix(pipe, water, on));
        p.rect(x1 + 1, soil, x1 + 2, soil + 2, if w.broken[PUMP] { broken } else { mix([110.0, 116.0, 126.0], [110.0, 224.0, 130.0], on) });
    }
    p.show(buf, area);
}

/// One plant of the front row; `h` and `space` in pixels.
#[allow(clippy::too_many_arguments)]
fn plant(p: &mut Pixels, c: &Crop, i: usize, x: f64, ground: f64, h: f64, space: f64, sway: f64, bright: f64) {
    let size = c.size().max(0.08);
    let droop = 1.0 - c.firm;
    let color = scale(leaf_color(c), bright);
    let stem = scale(mix(color, [130.0, 150.0, 80.0], 0.45), 0.8);
    let shade = |k: usize| scale(color, 0.78 + 0.42 * hash(i * 53 + k * 17));
    let h = h.max(1.0) * (1.0 - 0.18 * droop);
    let hang = droop * 1.5;
    let reach = space * 0.62 * size;
    // Fruit and flowers are placed along the stems below.
    let mut places = vec![];
    match c.plant.shape {
        Shape::Bush | Shape::Vine => {
            let vine = c.plant.shape == Shape::Vine;
            if vine {
                for y in (3..ground as i32).step_by(2) {
                    p.blend(x as i32, y, [170.0, 170.0, 160.0], if y as f64 > ground * 0.18 { 0.28 } else { 0.0 });
                }
            }
            let stems: &[f64] = if vine || h < 7.0 { &[0.0] } else { &[-0.34, 0.34, 0.0] };
            for (j, lean) in stems.iter().enumerate() {
                let tall = h * if *lean == 0.0 { 1.0 } else { 0.84 };
                let at = |t: f64| (x + (lean * space * 0.7 * size + sway * h) * t, ground - tall * t);
                p.line(at(0.0), at(1.0), stem);
                let step = if vine { 3.2 } else { 2.6 };
                let nodes = (tall / step).ceil().max(1.0) as usize;
                for k in 0..=nodes {
                    let t = (0.12 + 0.88 * k as f64 / nodes as f64).min(1.0);
                    let (lx, ly) = at(t);
                    let len = reach * if vine { 0.95 } else { 0.72 } * (1.0 - 0.62 * (t - 0.42).abs() / 0.58);
                    let up = 0.55 * t - hang - if vine { 0.25 } else { 0.0 };
                    for (side, turn) in [(0, up), (1, PI - up)] {
                        if vine && k % 2 == side {
                            continue;
                        }
                        p.leaf(lx, ly, len.max(1.0), len * 0.55, turn, shade(j * 40 + k * 2 + side));
                    }
                    if k > 0 && k % 2 == 1 {
                        places.push((lx + (hash(i * 13 + k + j) - 0.5) * reach * 0.9, ly + 1.5));
                    }
                }
                p.leaf(at(1.0).0, at(1.0).1, (reach * 0.4).max(1.0), reach * 0.3, PI / 2.0 - hang, shade(j + 90));
            }
        }
        Shape::Tuft => {
            let stems = 3 + (size * 8.0) as usize;
            for k in 0..stems {
                let f = k as f64 / (stems - 1) as f64 * 2.0 - 1.0;
                let tall = h * (1.0 - 0.38 * f * f) * (0.86 + 0.16 * hash(i * 19 + k));
                let tip = (x + f * reach * 1.1 + sway * h + f * hang * 2.0, ground - tall * (1.0 - 0.3 * droop));
                p.line((x + f * 0.8, ground), tip, stem);
                for (m, turn) in [PI * 0.15, PI * 0.85, PI * 0.5].into_iter().enumerate() {
                    p.leaf(tip.0, tip.1 + 1.0, (reach * 0.42).max(1.0), reach * 0.36, turn - hang * 0.5, shade(k * 3 + m));
                }
            }
        }
        Shape::Rosette => {
            let leaves = 3 + (size * 9.0) as usize;
            for k in 0..leaves {
                // Outer leaves first, the young ones in the middle last.
                let f = 1.0 - k as f64 / leaves as f64;
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let turn = PI / 2.0 + side * (f * 1.25 + hang * 0.5).min(1.75);
                let flat = (turn - PI / 2.0).abs() / (PI / 2.0);
                let len = (h * (1.0 - flat) + reach * flat).max(1.0) * (0.92 + 0.12 * hash(i * 23 + k));
                p.leaf(x + sway * h * 0.5, ground, len, len * 0.6, turn, scale(shade(k), 1.0 + 0.22 * (1.0 - f)));
                if k % 2 == 1 {
                    places.push((x + side * reach * (0.35 + 0.6 * f), ground - h * 0.3 * f));
                }
            }
        }
    }
    if c.mildew > 0.02 {
        for k in 0..(c.mildew * h * space * 0.3) as usize + 1 {
            p.dot(x + (hash(k * 5 + i) - 0.5) * reach * 1.8, ground - hash(k * 9 + i) * h, scale([226.0, 230.0, 226.0], bright));
        }
    }
    let Some(f) = &c.plant.fruit else { return };
    if places.is_empty() || !c.alive {
        return;
    }
    let (ripe, all) = (c.ripe(), c.ripe() + c.unripe());
    let show = |n: usize| (n as f64 / c.plant.count as f64).sqrt().ceil().min(places.len() as f64) as usize;
    let red = if all > 0 { ripe as f64 / all as f64 } else { 0.0 };
    let (fruits, blooms) = (show(all * 2), show(c.flowers()));
    for (k, (fx, fy)) in places.iter().enumerate() {
        if k < fruits {
            let ripeness = if k == 0 && ripe > i || hash(k * 3 + i * 7) < red { 1.0 } else { hash(k + i) * 0.25 };
            let tone = scale(mix([150.0, 186.0, 92.0], rgb(f.color), ripeness), 0.35 + 0.65 * bright);
            if f.long {
                p.line((*fx, *fy), (*fx, fy + 2.0), tone);
            } else {
                let (x, y) = (fx.round() as i32, fy.round() as i32);
                p.rect(x, y, x + 1, y + 1, tone);
                p.set(x, y, mix(tone, [255.0; 3], 0.3));
            }
        } else if k < fruits + blooms {
            p.dot(*fx, fy - 1.0, scale(rgb(f.flower), 0.4 + 0.6 * bright));
        }
    }
}

/// What the camera sees from above.
pub fn above(buf: &mut Buffer, area: Rect, w: &World, s: &Shown) {
    if area.width < 8 || area.height < 4 {
        return;
    }
    let mut p = Pixels::new(area);
    let c = &w.crop;
    // The camera has its own small light for the night.
    let bright = 0.6 + 0.4 * s.light;
    let earth = mix(rgb(w.medium.color), scale(rgb(w.medium.color), 0.45), w.usable());
    for y in 0..p.h {
        for x in 0..p.w {
            p.set(x, y, scale(earth, bright * (0.75 + 0.35 * hash((y * 811 + x) as usize))));
        }
    }
    let count = c.plant.count;
    let columns = ((count as f64 * p.w as f64 / p.h as f64).sqrt().round() as usize).clamp(1, count);
    let rows = count.div_ceil(columns);
    let (cw, rh) = (p.w as f64 / columns as f64, p.h as f64 / rows as f64);
    let ground = (p.w * p.h) as f64;
    let radius = (c.cover() * ground / count as f64 / PI * 1.5).sqrt();
    let color = scale(leaf_color(c), bright);
    for i in 0..count {
        let in_row = if i / columns == rows - 1 { count - (rows - 1) * columns } else { columns };
        let shift = (columns - in_row) as f64 * cw / 2.0;
        let (x, y) = ((i % columns) as f64 * cw + cw / 2.0 + shift, (i / columns) as f64 * rh + rh / 2.0);
        if !c.up() {
            p.dot(x, y, [206.0, 188.0, 140.0]);
            continue;
        }
        let leaves = 4 + (c.size() * 9.0) as usize;
        for k in 0..leaves {
            let turn = k as f64 * 2.4 + i as f64;
            let len = radius * (1.0 - 0.55 * k as f64 / leaves as f64);
            p.leaf(x, y, len.max(0.8), len * 0.62, turn, scale(color, 0.72 + 0.5 * k as f64 / leaves as f64));
        }
        for k in 0..(c.mildew * radius * radius) as usize {
            p.dot(x + (hash(k + i * 9) - 0.5) * radius * 1.6, y + (hash(k * 3 + i) - 0.5) * radius * 1.6, [232.0, 234.0, 230.0]);
        }
        if let Some(f) = &c.plant.fruit {
            let some = |n: usize| (n as f64 / count as f64).sqrt().ceil() as usize;
            for (n, tone, salt) in [(c.flowers(), f.flower, 1), (c.unripe(), (150, 186, 92), 2), (c.ripe(), f.color, 3)] {
                for k in 0..some(n) {
                    let (a, r) = (hash(k * 7 + i * 3 + salt) * 2.0 * PI, radius * (0.3 + 0.6 * hash(k + i + salt * 50)));
                    p.disc(x + a.cos() * r, y + a.sin() * r, 0.5, scale(rgb(tone), bright));
                }
            }
        }
    }
    // View finder.
    let mark = if s.looking { [110.0, 255.0, 130.0] } else { [150.0, 160.0, 170.0] };
    let (r, b) = (p.w - 2, p.h - 2);
    for k in 0..4 {
        for (x, y) in [(1 + k, 1), (r - k, 1), (1 + k, b), (r - k, b), (1, 1 + k), (r, 1 + k), (1, b - k), (r, b - k)] {
            p.set(x, y, mark);
        }
    }
    p.show(buf, area);
}
