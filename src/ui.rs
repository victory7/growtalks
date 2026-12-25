//! Rendering. Before sowing: lists to choose from. Afterwards: the greenhouse,
//! the messages between sensors, brain and devices, what is happening and why,
//! and how the measurements follow the wishes.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::canvas::{Canvas, Line as Stroke};
use ratatui::widgets::{Block, BorderType, Clear, List, ListItem, ListState, Padding, Paragraph, Wrap};

use crate::brain::ALARMS;
use crate::catalog::{MEDIA, PLANTS, SCENES};
use crate::explain;
use crate::plant::{Crop, Phase};
use crate::preview::{self, Shown};
use crate::sim::{Clock, LogKind, SAMPLE, Sample, Sim, Stage, Status, Who};
use crate::world::{COOLER, DAY, DEVICES, DOSER, FAN, HEATER, LAMP, LAMP_LIGHT, PUMP, World};

const LEAF: Color = Color::Rgb(110, 224, 130);
const BRAIN: Color = Color::Rgb(84, 200, 255);
const LIGHT: Color = Color::Rgb(255, 214, 90);
const EARTH: Color = Color::Rgb(226, 158, 98);
const WATER: Color = Color::Rgb(96, 158, 255);
const EYE: Color = Color::Rgb(222, 130, 255);
const HOT: Color = Color::Rgb(255, 150, 66);
const BAD: Color = Color::Rgb(255, 92, 92);
const TEXT: Color = Color::Rgb(222, 226, 234);
const MUTED: Color = Color::Rgb(136, 144, 160);
const FAINT: Color = Color::Rgb(66, 72, 88);
const INK: Color = Color::Rgb(16, 18, 24);

pub struct App {
    pub sim: Sim,
    pub help: bool,
    pub log_scroll: usize,
    /// Show the picture of the camera instead of the front view.
    pub camera: bool,
    on_scenes: bool,
    medium: usize,
    plants: ListState,
    scenes: ListState,
    shown: Shown,
    /// Greenhouse on the start screen, with its crop.
    demo: World,
    toast: Option<(String, f64)>,
}

impl App {
    pub fn new() -> Self {
        Self {
            sim: Sim::new(),
            help: false,
            log_scroll: 0,
            camera: false,
            on_scenes: false,
            medium: 0,
            plants: ListState::default().with_selected(Some(0)),
            scenes: ListState::default().with_selected(Some(0)),
            shown: Shown::default(),
            demo: World::new(&PLANTS[0], &MEDIA[0], 0, 1),
            toast: None,
        }
    }

    pub fn tick(&mut self, dt: f64) {
        self.sim.tick(dt);
        if let Some(text) = self.sim.notice.take() {
            self.toast = Some((text, 8.0));
        }
        if let Some((_, left)) = &mut self.toast {
            *left -= dt;
            if *left <= 0.0 {
                self.toast = None;
            }
        }
        let s = &mut self.shown;
        if !self.sim.running {
            s.flow += dt;
            // Grows from seedling to harvest, over and over.
            let size = ((s.flow / 9.0).fract() * 1.35).clamp(0.12, 1.0);
            self.demo = World::new(&PLANTS[self.plants.selected().unwrap_or(0)], &MEDIA[self.medium], SCENES[self.scenes.selected().unwrap_or(0)].weather, 1);
            self.demo.crop = Crop::sample(self.demo.crop.plant, size);
            (s.light, s.sun, s.lamp, s.fan) = (0.9, 0.8, 0.8, 0.3);
            (s.heater, s.cooler, s.inject, s.spray, s.looking) = (0.0, 0.0, 0.0, 0.0, false);
            s.spin += dt * 0.8;
            return;
        }
        if self.sim.paused || self.sim.status == Status::Harvested {
            return;
        }
        s.flow += dt;
        // Racing days blend into an even light instead of flickering.
        let speed = if self.sim.clock == Clock::Growth { self.sim.speed() } else { 0.0 };
        let tau = if speed > DAY / 5.0 { 2.5 } else if speed > 3600.0 { 0.35 } else { 0.12 };
        let ease = 1.0 - (-dt / tau).exp();
        let w = &self.sim.world;
        let pump = w.pumping();
        let sunny = w.weather.sun.max(1.0);
        for (shown, now) in [
            (&mut s.light, (w.light() / 380.0).min(1.0)),
            (&mut s.sun, (w.outside().2 / sunny).max(w.sun() * 0.4)),
            (&mut s.lamp, w.lamp()),
            (&mut s.fan, w.fan().sqrt()),
            (&mut s.heater, w.heater()),
            (&mut s.cooler, w.cooler()),
            (&mut s.inject, if w.drive.spray { 0.0 } else { pump }),
            (&mut s.spray, if w.drive.spray { pump.sqrt() } else { 0.0 }),
        ] {
            *shown += (now - *shown) * ease;
        }
        s.spin += dt * s.fan * 1.6;
        s.looking = self.sim.detailed() && self.sim.stage == Stage::Camera && !self.sim.silent;
    }

    pub fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), 2.5));
    }
    pub fn switch_list(&mut self) {
        self.on_scenes = !self.on_scenes;
    }
    pub fn move_cursor(&mut self, by: isize) {
        let (state, len) =
            if self.on_scenes { (&mut self.scenes, SCENES.len()) } else { (&mut self.plants, PLANTS.len()) };
        let at = state.selected().unwrap_or(0) as isize;
        state.select(Some((at + by).rem_euclid(len as isize) as usize));
    }
    pub fn next_medium(&mut self) {
        self.medium = (self.medium + 1) % MEDIA.len();
    }
    pub fn sow(&mut self) {
        self.sim.sow(self.plants.selected().unwrap_or(0), self.medium, self.scenes.selected().unwrap_or(0));
        (self.log_scroll, self.toast) = (0, None);
    }
    /// To the lists, or back to a crop that is still growing.
    pub fn leave(&mut self) {
        self.sim.running = !self.sim.running && self.has_crop();
    }
    fn has_crop(&self) -> bool {
        !self.sim.log.is_empty()
    }
    pub fn scroll_log(&mut self, by: isize) {
        self.log_scroll = self.log_scroll.saturating_add_signed(by).min(self.sim.log.len().saturating_sub(1));
    }
}

fn fg(c: Color) -> Style {
    Style::new().fg(c)
}
fn bold(c: Color) -> Style {
    fg(c).add_modifier(Modifier::BOLD)
}
fn mix(a: Color, b: Color, t: f64) -> Color {
    let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (a, b) else { return a };
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t.clamp(0.0, 1.0)) as u8;
    Color::Rgb(m(r1, r2), m(g1, g2), m(b1, b2))
}
fn who_color(w: Who) -> Color {
    match w {
        Who::Air => HOT,
        Who::Soil => EARTH,
        Who::Light => LIGHT,
        Who::Tank => WATER,
        Who::Camera => EYE,
        Who::Brain => BRAIN,
        Who::Devices => LEAF,
    }
}
fn panel(title: impl Into<String>, color: Color) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(color))
        .title(Span::styled(format!(" {} ", title.into()), bold(if color == FAINT { MUTED } else { color })))
}
fn put(buf: &mut Buffer, area: Rect, x: i32, y: u16, text: &str, style: Style) {
    // Clipped per character so moving labels can slide past the edges.
    for (i, ch) in text.chars().enumerate() {
        let cx = x + i as i32;
        if cx >= 0 && cx < area.width as i32 && y < area.height {
            buf[(area.x + cx as u16, area.y + y)].set_char(ch).set_style(style);
        }
    }
}
fn clock_time(time: f64) -> String {
    let minutes = (time % DAY / 60.0) as u32;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    if area.width < 80 || area.height < 24 {
        let text = format!("growtalks needs at least 80×24\n(now {}×{})", area.width, area.height);
        f.render_widget(Paragraph::new(text).alignment(Alignment::Center), area);
        return;
    }
    let [body, footer] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    if app.sim.running {
        draw_growing(f, body, app);
    } else {
        draw_start(f, body, app);
    }
    draw_footer(f, footer, app);
    if app.help {
        draw_help(f, area);
    }
}

// ---- before sowing -------------------------------------------------------------

fn choices<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>, color: Color, focused: bool, title: &str) -> List<'a> {
    let items: Vec<ListItem> = entries
        .map(|(name, desc)| {
            ListItem::new(vec![Line::styled(format!(" {name}"), fg(TEXT)), Line::styled(format!("   {desc}"), fg(MUTED))])
        })
        .collect();
    let back = if focused { mix(INK, color, 0.28) } else { mix(INK, MUTED, 0.2) };
    List::new(items).block(panel(title, if focused { color } else { FAINT })).highlight_style(Style::new().bg(back))
}

fn draw_start(f: &mut Frame, area: Rect, app: &mut App) {
    let side = if area.width >= 116 { 37 } else { 26 };
    let [left, middle, right] =
        Layout::horizontal([Constraint::Length(side), Constraint::Fill(1), Constraint::Length(side.min(33))]).areas(area);
    let [list, media] = Layout::vertical([Constraint::Fill(1), Constraint::Length(MEDIA.len() as u16 + 2)]).areas(left);
    let plants = choices(PLANTS.iter().map(|p| (p.name, p.desc)), LEAF, !app.on_scenes, "Plants");
    f.render_stateful_widget(plants, list, &mut app.plants);
    let scenes = choices(SCENES.iter().map(|s| (s.name, s.desc)), HOT, app.on_scenes, "Places and problems");
    f.render_stateful_widget(scenes, right, &mut app.scenes);
    let lines: Vec<Line> = MEDIA
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let on = i == app.medium;
            Line::from(vec![
                Span::styled(if on { "◉ " } else { "○ " }, fg(if on { EARTH } else { FAINT })),
                Span::styled(m.name, fg(if on { TEXT } else { MUTED })),
                Span::styled(format!("  {}", m.desc), fg(FAINT)),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(panel("Soil (c)", FAINT)), media);

    let p = app.demo.crop.plant;
    let [picture, facts] = Layout::vertical([Constraint::Percentage(55), Constraint::Fill(1)]).areas(middle);
    let block = panel(p.name, LEAF);
    let inner = block.inner(picture);
    f.render_widget(block, picture);
    preview::front(f.buffer_mut(), inner, &app.demo, &app.shown);
    let fact = |k: &str, v: String| Line::from(vec![Span::styled(format!("{k:<12}"), fg(MUTED)), Span::styled(v, fg(TEXT))]);
    let days: f64 = p.days.iter().sum();
    let mut lines = vec![
        Line::styled("Pick a plant and a place, then press Enter to sow.", bold(TEXT)),
        Line::raw(""),
        fact("On 1 m²", format!("{} plants, up to {:.0} cm", p.count, p.height)),
        fact("Harvest", format!("after about {:.0} days{}", days * if p.fruit.is_some() { 1.03 } else { 0.9 }, if p.regrows { ", again and again" } else { ", once" })),
        fact("Warmth", format!("{:.0} to {:.0} °C, dies near {:.0} and {:.0}", p.temp[1], p.temp[2], p.temp[0], p.temp[3])),
        fact("Air", format!("{:.0} % humidity", p.humidity)),
        fact("Light", format!("{:.0} mol/m² a day over {:.0} hours", p.dli, p.hours)),
        fact("Water", format!("refill at {:.0} % of the usable water", p.water.0 * 100.0)),
        fact("Fertilizer", format!("{:.1} mS/cm at pH {:.1}", p.ec, p.ph)),
    ];
    if app.has_crop() && app.sim.status == Status::Growing {
        lines.insert(1, Line::styled(format!("Esc goes back to your {}, day {}.", app.sim.plant().name.to_lowercase(), app.sim.day()), fg(LEAF)));
    }
    if (facts.height as usize) < lines.len() + 2 {
        lines.retain(|l| l.width() > 0);
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }).block(panel("What it needs", FAINT).padding(Padding::horizontal(1))), facts);
}

// ---- growing -------------------------------------------------------------------

fn draw_growing(f: &mut Frame, area: Rect, app: &App) {
    let sim = &app.sim;
    let [steps, rest] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    draw_stepper(f, steps, sim);
    if area.width >= 130 {
        let [left, right] = Layout::horizontal([Constraint::Length((area.width * 37 / 100).clamp(46, 84)), Constraint::Fill(1)]).areas(rest);
        let [picture, growth] = Layout::vertical([Constraint::Fill(1), Constraint::Length(8)]).areas(left);
        draw_picture(f, picture, app);
        draw_growth(f, growth, sim);
        let wave = if area.height >= 38 && sim.detailed() { 4 } else { 0 };
        let [wiring, middle, wire, charts] =
            Layout::vertical([Constraint::Length(15), Constraint::Fill(1), Constraint::Length(wave), Constraint::Length(8)]).areas(right);
        draw_wiring(f, wiring, app);
        let [detail, log] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).areas(middle);
        draw_detail(f, detail, sim);
        draw_log(f, log, app);
        if wave > 0 {
            draw_wave(f, wire, sim);
        }
        draw_charts(f, charts, sim, 3);
        return;
    }
    // Smaller screens get panels in order of how much they explain.
    let extra = rest.height.saturating_sub(22);
    let charts = if extra >= 6 { 7 } else { 0 };
    let log = if extra >= 11 { 5 + (extra - 11) / 3 } else { 0 };
    let [top, detail, charts, log] =
        Layout::vertical([Constraint::Length(12 + extra.saturating_sub(12) / 3), Constraint::Fill(1), Constraint::Length(charts), Constraint::Length(log)]).areas(rest);
    let [picture, devices, brain] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(17), Constraint::Length(29)]).areas(top);
    draw_picture(f, picture, app);
    draw_device_list(f, devices, sim);
    draw_brain(f, brain, sim, true);
    draw_detail(f, detail, sim);
    if charts.height > 0 {
        draw_charts(f, charts, sim, 3);
    }
    if log.height > 0 {
        draw_log(f, log, app);
    }
}

fn draw_stepper(f: &mut Frame, area: Rect, sim: &Sim) {
    let mut spans = vec![];
    if sim.detailed() {
        let now = sim.stage as usize;
        for (i, stage) in Stage::ALL.into_iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(if area.width >= 100 { " ─ " } else { " " }, fg(FAINT)));
            }
            let style = if i == now { bold(INK).bg(if sim.damaged || sim.silent { BAD } else { LEAF }) } else if i < now { fg(LEAF) } else { fg(FAINT) };
            spans.push(Span::styled(if i == now { format!(" {} ", stage.name()) } else { stage.name().into() }, style));
        }
    } else {
        // The life of the plant; fruit phases only for plants that have them.
        let phases = [Phase::Seed, Phase::Seedling, Phase::Leaves, Phase::Flowers, Phase::Fruit, Phase::Ready];
        let shown = phases.into_iter().filter(|p| sim.plant().fruit.is_some() || !matches!(p, Phase::Flowers | Phase::Fruit));
        for (i, p) in shown.enumerate() {
            if i > 0 {
                spans.push(Span::styled(" ─ ", fg(FAINT)));
            }
            let now = sim.brain.phase;
            let color = if sim.status == Status::Dead { BAD } else { LEAF };
            let style = if p == now { bold(INK).bg(color) } else if p < now { fg(color) } else { fg(FAINT) };
            spans.push(Span::styled(if p == now { format!(" {} ", p.name()) } else { p.name().into() }, style));
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)).alignment(Alignment::Center), area);
}

fn draw_picture(f: &mut Frame, area: Rect, app: &App) {
    let sim = &app.sim;
    let w = &sim.world;
    let title = if app.camera { "Camera".to_string() } else { sim.plant().name.to_string() };
    let color = if sim.status == Status::Dead { BAD } else if app.camera { EYE } else { LEAF };
    let (t, rh, _) = w.outside();
    let block = panel(title, color)
        .title_top(Line::styled(format!(" day {}  {} ", sim.day(), clock_time(w.time)), bold(TEXT)).right_aligned())
        .title_bottom(Line::styled(format!(" {}: {t:.0} °C {rh:.0} % ", w.weather.name), fg(MUTED)).right_aligned());
    let inner = block.inner(area);
    f.render_widget(block, area);
    if app.camera {
        if !sim.camera_ok {
            put(f.buffer_mut(), inner, 1, inner.height / 2, "no picture: camera disconnected (o)", fg(BAD));
            return;
        }
        preview::above(f.buffer_mut(), inner, w, &app.shown);
        if let Some(l) = sim.brain.got.look {
            let text = format!(" {:.0} % covered  {:.0} cm tall ", l.cover * 100.0, l.height);
            put(f.buffer_mut(), inner, 2, inner.height.saturating_sub(2), &text, bold(LEAF).bg(INK));
        }
    } else {
        preview::front(f.buffer_mut(), inner, w, &app.shown);
    }
}

// ---- sensors, brain, devices -------------------------------------------------------

fn bar(level: f64, width: usize, color: Color) -> [Span<'static>; 2] {
    let full = ((level.clamp(0.0, 1.0) * width as f64).round() as usize).max(usize::from(level > 0.01)).min(width);
    [Span::styled("█".repeat(full), fg(color)), Span::styled("░".repeat(width - full), fg(FAINT))]
}

fn card(f: &mut Frame, area: Rect, title: &str, on: bool, color: Color, content: Line) {
    let border = if on { color } else { mix(INK, color, 0.45) };
    let block = Block::bordered().border_type(BorderType::Rounded).border_style(fg(border)).title(Span::styled(format!(" {title} "), bold(color)));
    f.render_widget(Paragraph::new(content).block(block), area);
}

/// What sensors last told the brain, one line each.
fn sensors(sim: &Sim) -> [(&'static str, &'static str, Stage, Color, Option<String>); 5] {
    let g = &sim.brain.got;
    [
        ("Air", "I²C", Stage::Air, HOT, g.air.map(|a| format!("{:.1}° {:.0}% {:.0}ppm", a.0, a.1, g.co2.unwrap_or(0.0)))),
        ("Soil probe", "RS-485", Stage::Soil, EARTH, g.soil.map(|s| format!("{:.0}% {:.1}mS pH{:.1}", s.share * 100.0, s.ec, s.ph))),
        ("Light mast", "RS-485", Stage::Light, LIGHT, g.mast.map(|m| format!("{:.0}µmol out {:.0}°", m.light, m.out_temp))),
        ("Tank", "RS-485", Stage::Tank, WATER, g.tank.map(|t| format!("{t:.1} L"))),
        ("Camera", "UART", Stage::Camera, EYE, g.look.map(|l| format!("{:.0} cm  {:.0}% green", l.height, l.cover * 100.0))),
    ]
}

/// Name, color, devices behind it, level, and words for each output of the board.
fn outputs(sim: &Sim) -> [(String, Color, Vec<usize>, f64, String); 5] {
    let d = &sim.world.drive;
    let pct = |v: f64| format!("{:.0}%", v * 100.0);
    let climate = if d.heater > 0.0 && d.cooler > 0.0 {
        ("dry", HOT, d.heater.max(d.cooler))
    } else if d.cooler > 0.0 {
        ("cool", WATER, d.cooler)
    } else {
        ("heat", HOT, d.heater)
    };
    let way = if d.pump == 0.0 { "" } else if d.spray { "spray" } else { "soil" };
    let feeding = d.pump > 0.0 && d.feed_ec > 0.35;
    [
        ("1 Pump".into(), WATER, vec![PUMP], d.pump, if way.is_empty() { "off".into() } else { format!("{way} {}", pct(d.pump)) }),
        ("2 Doser".into(), EARTH, vec![DOSER], if feeding { d.feed_ec / 3.5 } else { 0.0 }, if feeding { format!("{:.1} mS", d.feed_ec) } else { "off".into() }),
        ("3 Lamp".into(), LIGHT, vec![LAMP], d.lamp, pct(d.lamp)),
        ("4 Heat 5 Cool".into(), climate.1, vec![HEATER, COOLER], climate.2, if climate.2 > 0.0 { format!("{} {}", climate.0, pct(climate.2)) } else { "off".into() }),
        ("6 Fan".into(), TEXT, vec![FAN], d.fan, pct(d.fan)),
    ]
}

fn broken_name(sim: &Sim, devices: &[usize]) -> Option<&'static str> {
    devices.iter().find(|d| sim.world.broken[**d]).map(|d| DEVICES[*d])
}

/// Dots run along the wire, or a label slides over it.
fn draw_wire(buf: &mut Buffer, area: Rect, color: Color, right: bool, dots: Option<f64>, pill: Option<(&str, f64)>) {
    let w = area.width as i32;
    put(buf, area, 0, 0, &"─".repeat(area.width as usize), fg(mix(INK, color, 0.45)));
    if let Some(t) = dots {
        for k in 0..3 {
            let at = (t * 0.7 + k as f64 / 3.0).fract();
            let at = if right { at } else { 1.0 - at };
            put(buf, area, (at * w as f64) as i32, 0, "●", fg(color));
        }
    }
    if let Some((text, progress)) = pill {
        let text = if right { format!(" {text} ▶") } else { format!("◀ {text} ") };
        let n = text.chars().count() as i32;
        let at = (progress * (w + n) as f64) as i32 - n;
        put(buf, area, if right { at } else { w - n - at }, 0, &text, bold(INK).bg(color));
    }
}

fn draw_wiring(f: &mut Frame, area: Rect, app: &App) {
    let sim = &app.sim;
    let slow = sim.detailed();
    let live = !slow && sim.status == Status::Growing;
    let roomy = area.width >= 92;
    let [left, in_wires, middle, out_wires, right] = Layout::horizontal([
        Constraint::Length(23),
        Constraint::Fill(1),
        Constraint::Length(if roomy { 31 } else { 27 }),
        Constraint::Fill(1),
        Constraint::Length(if roomy { 22 } else { 19 }),
    ])
    .areas(area);
    let row = |r: Rect, i: u16| Rect { y: r.y + i * 3, height: 3, ..r };
    let line = |r: Rect, i: u16, dy: u16| Rect { y: r.y + i * 3 + dy, height: 1, ..r };
    for (i, (name, bus, stage, color, text)) in sensors(sim).into_iter().enumerate() {
        let i = i as u16;
        let on = sim.stage == stage || stage == Stage::Air && sim.stage == Stage::Co2;
        let content = match &text {
            Some(t) => Line::styled(format!(" {t}"), fg(TEXT)),
            None => Line::styled(if sim.messages == 0 { " waiting" } else { " silent" }, bold(if sim.messages == 0 { MUTED } else { BAD })),
        };
        card(f, row(left, i), name, slow && on || live, if text.is_some() || sim.messages == 0 { color } else { BAD }, content);
        put(f.buffer_mut(), line(in_wires, i, 0), 1, 0, bus, fg(MUTED));
        let pill = (slow && on && !sim.silent).then_some((if sim.damaged { "✗" } else { sim.stage.name() }, sim.progress));
        let dots = (live && text.is_some()).then_some(app.shown.flow + i as f64 * 0.13);
        draw_wire(f.buffer_mut(), line(in_wires, i, 1), if sim.damaged && on && slow { BAD } else { color }, true, dots, pill);
    }
    draw_brain(f, middle, sim, !slow || matches!(sim.stage, Stage::Decide | Stage::Command));
    for (i, (name, color, devices, level, text)) in outputs(sim).into_iter().enumerate() {
        let i = i as u16;
        let width = if roomy { 8 } else { 6 };
        let content = match broken_name(sim, &devices) {
            Some(n) => Line::styled(format!(" {} broken", n.to_uppercase()), bold(BAD)),
            None => {
                let [a, b] = bar(level, width, color);
                Line::from(vec![a, b, Span::styled(format!(" {text}"), fg(if level > 0.0 { TEXT } else { MUTED }))])
            }
        };
        let hurt = broken_name(sim, &devices).is_some();
        let talking = slow && matches!(sim.stage, Stage::Command | Stage::Confirm);
        card(f, row(right, i), &name, level > 0.0 || talking, if hurt { BAD } else { color }, content);
        let pill = (talking && i == 2 && !sim.silent).then_some((sim.stage.name(), sim.progress));
        let dots = (live && level > 0.0 && sim.cable_ok).then_some(app.shown.flow);
        if i == 0 {
            put(f.buffer_mut(), line(out_wires, i, 0), 1, 0, "RS-485", fg(MUTED));
        }
        let color = if sim.damaged && talking { BAD } else if sim.stage == Stage::Confirm && slow { LEAF } else { color };
        draw_wire(f.buffer_mut(), line(out_wires, i, 1), color, sim.stage != Stage::Confirm, dots, pill);
    }
}

/// Devices for small screens, without wires.
fn draw_device_list(f: &mut Frame, area: Rect, sim: &Sim) {
    let mut lines = vec![];
    for (name, color, devices, level, text) in outputs(sim) {
        let hurt = broken_name(sim, &devices);
        lines.push(Line::styled(name, fg(if hurt.is_some() { BAD } else { color })));
        lines.push(match hurt {
            Some(n) => Line::styled(format!(" {n} broken"), bold(BAD)),
            None => {
                let [a, b] = bar(level, 4, color);
                Line::from(vec![Span::raw(" "), a, b, Span::styled(format!(" {text}"), fg(TEXT))])
            }
        });
    }
    f.render_widget(Paragraph::new(lines).block(panel("Devices", FAINT)), area);
}

fn draw_brain(f: &mut Frame, area: Rect, sim: &Sim, on: bool) {
    let b = &sim.brain;
    let (g, w) = (&b.got, &b.want);
    let color = if on { BRAIN } else { mix(INK, BRAIN, 0.45) };
    let title = if b.active { " Brain " } else { " Brain · watching only " };
    let block = Block::bordered().border_type(BorderType::Thick).border_style(fg(color)).title(Span::styled(title, bold(if b.active { BRAIN } else { BAD }))).padding(Padding::horizontal(1));
    // `miss`: 0 as wished, 1 far off.
    let row = |name: &str, want: String, is: Option<String>, miss: f64| {
        let is_style = if is.is_some() { bold(mix(LEAF, BAD, miss)) } else { bold(BAD) };
        Line::from(vec![
            Span::styled(format!("{name:<9}"), fg(MUTED)),
            Span::styled(format!("{want:>7}"), fg(BRAIN)),
            Span::styled(format!("{:>8}", is.unwrap_or("?".into())), is_style),
        ])
    };
    let off = |x: f64, lo: f64, hi: f64, far: f64| (lo - x).max(x - hi).max(0.0) / far;
    let mut lines = vec![
        Line::styled(b.phase.name(), bold(TEXT)),
        Line::from(vec![Span::raw(" ".repeat(9)), Span::styled(format!("{:>7}", "want"), fg(BRAIN)), Span::styled(format!("{:>8}", "is"), fg(LEAF))]),
        row("temp °C", format!("{:.0}-{:.0}", w.temp.0, w.temp.1), g.air.map(|a| format!("{:.1}", a.0)), g.air.map_or(0.0, |a| off(a.0, w.temp.0 - 0.5, w.temp.1 + 0.5, 8.0))),
        row("humid %", format!("{:.0}", w.humidity), g.air.map(|a| format!("{:.0}", a.1)), g.air.map_or(0.0, |a| off(a.1, w.humidity - 12.0, w.humidity + 10.0, 20.0))),
        row("CO₂ ppm", ">390".into(), g.co2.map(|c| format!("{c:.0}")), g.co2.map_or(0.0, |c| off(c, 360.0, 9e9, 200.0))),
        row("water %", format!(">{:.0}", w.water.0 * 100.0), Some(format!("{}{:.0}", if g.soil.is_none() { "~" } else { "" }, b.water * 100.0)), off(b.water, w.water.0 - 0.05, 1.3, 0.4)),
        row("food mS", format!("{:.1}", w.ec), g.soil.map(|s| format!("{:.1}", s.ec)), g.soil.map_or(0.0, |s| off(s.ec, w.ec * 0.6, w.ec * 1.7, w.ec))),
        row("acid pH", format!("{:.1}", w.ph), g.soil.map(|s| format!("{:.1}", s.ph)), g.soil.map_or(0.0, |s| off(s.ph, w.ph - 0.6, w.ph + 0.6, 1.5))),
        row("light mol", format!("{:.0}", w.dli), Some(format!("{:.1}", b.dli)), 0.0),
    ];
    if area.height >= 14 {
        lines.push(Line::raw(""));
        lines.push(Line::styled(format!("water: {}", b.way.name()), fg(FAINT)));
    }
    lines.push(match sim.worst() {
        Some(a) => Line::styled(format!("! {}", ALARMS[a].1), bold(BAD)),
        None => Line::styled("no alarms", fg(FAINT)),
    });
    f.render_widget(Paragraph::new(lines).block(block), area);
}

// ---- words, log, wire ------------------------------------------------------------

fn wrapped_lines(text: &str, width: usize) -> u16 {
    let (mut lines, mut used) = (1, 0);
    for word in text.split_whitespace().map(|w| w.chars().count()) {
        if used > 0 && used + 1 + word > width {
            lines += 1;
            used = word;
        } else {
            used += word + usize::from(used > 0);
        }
    }
    lines
}

fn draw_detail(f: &mut Frame, area: Rect, sim: &Sim) {
    let d = explain::detail(sim);
    let color = if d.bad { BAD } else { who_color(d.who) };
    let mut block = panel(d.title, color).padding(Padding::horizontal(1));
    if !d.time.is_empty() {
        block = block.title_top(Line::styled(format!(" {} ", d.time), fg(MUTED)).right_aligned());
    }
    let inner = block.inner(area);
    f.render_widget(block, area);
    // Small panels keep the numbers and cut the prose.
    let rows = d.rows.len() as u16;
    let need = wrapped_lines(&d.why, inner.width as usize);
    let text = need.min(inner.height.saturating_sub(rows).max(2));
    let gap = u16::from(inner.height > text + rows);
    let [top, _, table] =
        Layout::vertical([Constraint::Length(text), Constraint::Length(gap), Constraint::Fill(1)]).areas(inner);
    f.render_widget(Paragraph::new(Line::styled(d.why, fg(TEXT))).wrap(Wrap { trim: true }), top);

    // Fields light up as their bits cross the wire.
    let now = sim.signal.as_ref().map(|s| s.span_at(sim.progress));
    let place = |name: &str| sim.signal.as_ref().and_then(|s| s.spans.iter().position(|x| x.0 == name));
    let state = |r: &explain::Row| r.span.and_then(place).zip(now).map(|(at, now)| at.cmp(&now));
    let active = d.rows.iter().position(|r| state(r).is_some_and(|o| o.is_ge())).unwrap_or(0);
    let skip = (active + 2).saturating_sub(table.height as usize).min(d.rows.len().saturating_sub(table.height as usize));
    let width = |get: fn(&explain::Row) -> &String| d.rows.iter().map(|r| get(r).chars().count()).max().unwrap_or(0);
    let (label_w, raw_w) = (width(|r| &r.label), width(|r| &r.raw));
    let lines: Vec<Line> = d
        .rows
        .iter()
        .skip(skip)
        .map(|r| {
            let (label, raw, text) = match state(r) {
                Some(std::cmp::Ordering::Greater) => (fg(FAINT), fg(FAINT), fg(FAINT)),
                Some(std::cmp::Ordering::Equal) => (bold(INK).bg(color), bold(color), bold(TEXT)),
                _ if r.hot => (bold(LEAF), bold(LEAF), bold(LEAF)),
                _ => (fg(MUTED), fg(mix(INK, BRAIN, 0.8)), fg(TEXT)),
            };
            Line::from(vec![
                Span::styled(format!("{:<label_w$}", r.label), label),
                Span::raw("  "),
                Span::styled(format!("{:>raw_w$}", r.raw), raw),
                Span::raw("  "),
                Span::styled(r.text.clone(), text),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(lines), table);
}

fn draw_log(f: &mut Frame, area: Rect, app: &App) {
    let sim = &app.sim;
    let title = if app.log_scroll > 0 { "Conversation (End = latest)" } else { "Conversation" };
    let count = match sim.messages {
        n if n < 10_000 => format!(" {n} messages "),
        n => format!(" {}k messages ", n / 1000),
    };
    let block = panel(title, FAINT).title_top(Line::styled(count, fg(MUTED)).right_aligned());
    let inner = block.inner(area);
    f.render_widget(block, area);
    let end = sim.log.len().saturating_sub(app.log_scroll);
    let start = end.saturating_sub(inner.height as usize);
    let letter = |w: Who| match w {
        Who::Air => 'A',
        Who::Soil => 'S',
        Who::Light => 'L',
        Who::Tank => 'T',
        Who::Camera => 'C',
        Who::Brain => 'B',
        Who::Devices => 'D',
    };
    let lines: Vec<Line> = sim
        .log
        .range(start..end)
        .map(|l| {
            let (tag, name, detail) = match l.kind {
                LogKind::Message(a, b) => (Span::styled(format!("{}─▶{} ", letter(a), letter(b)), bold(who_color(a))), bold(who_color(a)), fg(TEXT)),
                LogKind::Event => (Span::styled("  ·  ", fg(MUTED)), fg(MUTED), fg(MUTED)),
                LogKind::Good => (Span::styled("  ✓  ", bold(LEAF)), bold(LEAF), fg(LEAF)),
                LogKind::Error => (Span::styled("  !  ", bold(BAD)), bold(BAD), fg(BAD)),
            };
            Line::from(vec![
                Span::styled(format!("{:>3} {} ", ((l.time - 6.0 * 3600.0) / DAY) as u32, clock_time(l.time)), fg(FAINT)),
                tag,
                Span::styled(format!("{} ", l.name), name),
                Span::styled(l.detail.as_str(), detail),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_wave(f: &mut Frame, area: Rect, sim: &Sim) {
    let color = if sim.damaged { BAD } else { who_color(sim.stage.who()) };
    let Some(s) = &sim.signal else {
        let block = panel("Signal", FAINT);
        let inner = block.inner(area);
        f.render_widget(block, area);
        put(f.buffer_mut(), inner, 1, 0, if sim.silent { "no answer" } else { "wires quiet" }, fg(MUTED));
        put(f.buffer_mut(), inner, 0, 1, &"─".repeat(inner.width as usize), fg(FAINT));
        return;
    };
    let now = s.span_at(sim.progress);
    let block = panel(format!("Signal · {} · {}", s.bus, s.spans[now].0), color).title_top(Line::styled(format!(" {} ", s.rate), fg(FAINT)).right_aligned());
    let inner = block.inner(area);
    f.render_widget(block, area);
    let buf = f.buffer_mut();
    // The newest level enters at the right edge, like a roll-mode scope.
    let head = (sim.progress * s.levels.len() as f64) as i64;
    let start = head - inner.width as i64;
    for x in 0..inner.width as i64 {
        let i = start + x;
        if i < 0 || i >= s.levels.len() as i64 {
            put(buf, inner, x as i32, 1, "─", fg(FAINT));
            continue;
        }
        let i = i as usize;
        let span = s.spans.iter().position(|p| i < p.1).unwrap_or(now);
        // Neighbouring fields alternate in brightness so their borders show.
        let c = if span == now { color } else { mix(INK, color, if span % 2 == 0 { 0.65 } else { 0.4 }) };
        let (top, low) = match (i > 0 && s.levels[i - 1], s.levels[i]) {
            (false, true) => ("┌", "┘"),
            (true, false) => ("┐", "└"),
            (true, true) => ("─", " "),
            (false, false) => (" ", "─"),
        };
        put(buf, inner, x as i32, 0, top, fg(c));
        put(buf, inner, x as i32, 1, low, fg(c));
    }
}

// ---- charts ----------------------------------------------------------------------

struct Curve {
    name: &'static str,
    color: Color,
    get: fn(&Sample) -> f64,
}

fn chart(f: &mut Frame, area: Rect, title: String, note: String, curves: &[Curve], samples: &[Sample], slots: usize, shift: usize, range: Option<(f64, f64)>) {
    let step = (samples.len() / (area.width as usize * 2).max(1)).max(1);
    let points = |c: &Curve| -> Vec<(f64, f64)> { samples.iter().enumerate().step_by(step).map(|(i, s)| ((i + shift) as f64, (c.get)(s))).collect() };
    let (lo, hi) = range.unwrap_or_else(|| {
        let all = curves.iter().flat_map(|c| samples.iter().map(c.get));
        let (lo, hi) = all.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        if lo > hi { (0.0, 1.0) } else { (lo - 1.0, hi + 1.0) }
    });
    let names: Vec<Span> = curves.iter().filter(|c| !c.name.is_empty()).map(|c| Span::styled(format!(" {}", c.name), fg(c.color))).chain([Span::raw(" ")]).collect();
    let mut block = panel(title, FAINT).title_bottom(Line::styled(format!(" {note} "), fg(FAINT)).right_aligned());
    if names.len() > 1 && area.width >= 30 {
        block = block.title_top(Line::from(names).right_aligned());
    }
    let canvas = Canvas::default().block(block).marker(Marker::Braille).x_bounds([0.0, slots.max(2) as f64 - 1.0]).y_bounds([lo, hi]).paint(|ctx| {
        for c in curves {
            for w in points(c).windows(2) {
                ctx.draw(&Stroke::new(w[0].0, w[0].1, w[1].0, w[1].1, c.color));
            }
            ctx.layer();
        }
    });
    f.render_widget(canvas, area);
}

/// Height and harvest over the whole life.
fn draw_growth(f: &mut Frame, area: Rect, sim: &Sim) {
    let [a, b] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)]).areas(area);
    let h = &sim.history;
    let last = h.last().map_or((0.0, 0.0), |s| (s.height, s.grams));
    let slots = h.len().max(10 * 48);
    let days = format!("{:.0} days", slots as f64 * SAMPLE / DAY);
    let top = |get: fn(&Sample) -> f64, least: f64| h.iter().map(get).fold(least, f64::max) * 1.05;
    chart(f, a, format!("Height {:.0} cm", last.0), days.clone(), &[Curve { name: "", color: LEAF, get: |s| s.height }], h, slots, 0, Some((0.0, top(|s| s.height, 5.0))));
    chart(f, b, format!("Harvest {:.0} g", last.1), days, &[Curve { name: "", color: HOT, get: |s| s.grams }], h, slots, 0, Some((0.0, top(|s| s.grams, 20.0))));
}

fn draw_charts(f: &mut Frame, area: Rect, sim: &Sim, most: usize) {
    // Fast clocks look back further.
    let days = if sim.clock == Clock::Growth && sim.speed() >= DAY { 14 } else { 3 };
    let slots = days * (DAY / SAMPLE) as usize;
    let samples = &sim.history[sim.history.len().saturating_sub(slots)..];
    let note = format!("{days} days");
    let n = (area.width as usize / 26).clamp(1, most);
    let columns = Layout::horizontal(vec![Constraint::Fill(1); n]).split(area);
    let w = &sim.world;
    let light = LAMP_LIGHT.max(w.weather.sun) * 1.1;
    let all: [(String, Vec<Curve>, Option<(f64, f64)>); 3] = [
        (format!("Air {:.1} °C", w.temp), vec![Curve { name: "wanted", color: BRAIN, get: |s| s.want_temp }, Curve { name: "real", color: HOT, get: |s| s.temp }], None),
        (format!("Water {:.0} %", w.usable() * 100.0), vec![Curve { name: "refill", color: BRAIN, get: |s| s.want_water }, Curve { name: "real", color: WATER, get: |s| s.water }], Some((0.0, 125.0))),
        (format!("Light {:.0}", w.light()), vec![Curve { name: "humidity", color: mix(INK, WATER, 0.6), get: |s| s.humidity * 5.0 }, Curve { name: "light", color: LIGHT, get: |s| s.light }], Some((0.0, light))),
    ];
    for ((title, curves, range), rect) in all.into_iter().zip(columns.iter()) {
        chart(f, *rect, title, note.clone(), &curves, samples, slots, slots - samples.len(), range);
    }
}

// ---- footer and help ---------------------------------------------------------------

fn draw_footer(f: &mut Frame, area: Rect, app: &App) {
    let sim = &app.sim;
    let state = if sim.paused { "❚❚" } else { "▶" };
    let ready = sim.brain.phase == Phase::Ready || sim.status != Status::Growing;
    let enter = match sim.status {
        Status::Growing if ready => "Enter harvest  ",
        Status::Growing => "",
        _ => "Enter sow again  ",
    };
    let keys = match (sim.running, area.width >= 140) {
        (false, _) => "Enter sow  ↑↓←→ choose  c soil  t clock  ? help  q quit".to_string(),
        (true, true) => format!("{enter}+/- speed  t messages  Tab camera view  w watering  1-6 break device  s probe  o camera  u cable  a brain  ? help  q quit"),
        (true, false) => format!("{enter}+/- speed  t messages  Tab camera  1-6 break  ? keys  q quit"),
    };
    let left = Line::from(vec![
        Span::styled(format!(" {state} {} ", sim.speed_name()), bold(INK).bg(if sim.paused { HOT } else { LEAF })),
        Span::raw(" "),
        match &app.toast {
            Some((t, _)) => Span::styled(t.as_str(), bold(HOT)),
            None => Span::styled(keys, fg(MUTED)),
        },
    ]);
    f.render_widget(Paragraph::new(left), area);
}

fn draw_help(f: &mut Frame, area: Rect) {
    const KEYS: &[(&str, &str)] = &[
        ("Enter", "sow / harvest when ready / sow again"),
        ("+ -", "faster, slower"),
        ("t", "clock: growth or single messages"),
        ("Space n", "pause  /  one step"),
        ("Tab", "front view or camera picture"),
        ("w", "watering: automatic, soil, spray"),
        ("1 2 3", "break or repair pump, doser, lamp"),
        ("4 5 6", "break or repair heater, cooler, fan"),
        ("s  o", "soil probe  /  camera off, on"),
        ("u", "RS-485 cable off, on"),
        ("e", "damage the next message"),
        ("r", "tap water off, on"),
        ("a", "automation off, on"),
        ("v", "move the greenhouse elsewhere"),
        ("PgUp PgDn", "scroll the conversation"),
        ("End", "latest message"),
        ("Esc", "choose another plant / go back"),
        ("q", "quit"),
    ];
    let lines: Vec<Line> = KEYS
        .iter()
        .map(|(k, d)| Line::from(vec![Span::styled(format!("{k:<11}"), bold(HOT)), Span::styled(*d, fg(TEXT))]))
        .collect();
    let (w, h) = (54.min(area.width), (lines.len() as u16 + 2).min(area.height));
    let rect = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(lines).block(panel("Keys · any key closes", HOT).padding(Padding::horizontal(1))), rect);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    fn exercise(w: u16, h: u16) {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        let mut app = App::new();
        t.draw(|f| draw(f, &mut app)).unwrap();
        for scene in 0..SCENES.len() {
            app.sim.running = false;
            app.plants.select(Some(scene % PLANTS.len()));
            app.scenes.select(Some(scene));
            app.tick(3.0);
            t.draw(|f| draw(f, &mut app)).unwrap();
            app.sow();
            for i in 0..160 {
                match i % 80 {
                    5 => (0..6).for_each(|_| app.sim.change_speed(true)),
                    20 => app.camera ^= true,
                    40 => app.sim.toggle_clock(),
                    45 => app.sim.add_noise(),
                    50 => app.sim.toggle_cable(),
                    55 => app.sim.toggle_cable(),
                    60 => app.sim.toggle_device(scene % 6),
                    70 => app.sim.toggle_clock(),
                    79 => drop(app.sim.harvest()),
                    _ => {}
                }
                app.help = i == 100;
                app.tick(0.25);
                t.draw(|f| draw(f, &mut app)).unwrap();
            }
        }
    }

    // One test per size so they run in parallel.
    #[test]
    fn renders_too_small() {
        exercise(20, 5);
    }
    #[test]
    fn renders_80x24() {
        exercise(80, 24);
    }
    #[test]
    fn renders_100x30() {
        exercise(100, 30);
    }
    #[test]
    fn renders_132x36() {
        exercise(132, 36);
    }
    #[test]
    fn renders_220x60() {
        exercise(220, 60);
    }

    #[test]
    fn racing_days_do_not_flash() {
        let mut app = App::new();
        app.sow();
        (0..10).for_each(|_| app.sim.change_speed(true));
        let (mut last, mut jump) = (0.0, 0.0f64);
        for i in 0..120 {
            app.tick(0.033);
            if i > 60 {
                jump = jump.max((app.shown.light - last).abs());
            }
            last = app.shown.light;
        }
        assert!(jump < 0.03, "light jumps by {jump} per frame");
    }
}
