//! growtalks: watch a fully automatic one square metre greenhouse raise a crop.

mod brain;
mod catalog;
mod explain;
mod plant;
mod preview;
mod sim;
mod ui;
mod wire;
mod world;

use std::io;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use sim::Status;
use ui::App;

const FRAME: Duration = Duration::from_millis(33);

fn main() -> io::Result<()> {
    if std::env::args().len() > 1 {
        println!("growtalks: automatic greenhouse simulator\n\nRun without arguments; press ? inside for the keys.");
        return Ok(());
    }
    ratatui::run(run)
}

fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut app = App::new();
    let mut last = Instant::now();
    loop {
        terminal.draw(|f| ui::draw(f, &mut app))?;
        while event::poll(FRAME.saturating_sub(last.elapsed()))? {
            if let Event::Key(key) = event::read()?
                && !on_key(&mut app, key)
            {
                return Ok(());
            }
        }
        // After a suspend, do not fast-forward through the lost time.
        let dt = last.elapsed().as_secs_f64().min(0.25);
        last = Instant::now();
        app.tick(dt);
    }
}

/// Returns false to quit.
fn on_key(app: &mut App, key: KeyEvent) -> bool {
    if key.kind == KeyEventKind::Release {
        return true;
    }
    let code = match key.code {
        KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
        c => c,
    };
    if code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        return false;
    }
    if app.help {
        app.help = false;
        return code != KeyCode::Char('q');
    }
    match code {
        KeyCode::Char('q') => return false,
        KeyCode::Char('?') => app.help = true,
        KeyCode::Char(' ') => app.sim.paused = !app.sim.paused,
        KeyCode::Char('n') => {
            app.sim.paused = true;
            app.sim.step_once();
        }
        KeyCode::Char('+' | '=') => app.sim.change_speed(true),
        KeyCode::Char('-' | '_') => app.sim.change_speed(false),
        KeyCode::Char('t') => app.sim.toggle_clock(),
        KeyCode::PageUp => app.scroll_log(5),
        KeyCode::PageDown => app.scroll_log(-5),
        KeyCode::End => app.log_scroll = 0,
        KeyCode::Esc => app.leave(),
        _ if !app.sim.running => match code {
            KeyCode::Enter => app.sow(),
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => app.switch_list(),
            KeyCode::Up | KeyCode::Char('k') => app.move_cursor(-1),
            KeyCode::Down | KeyCode::Char('j') => app.move_cursor(1),
            KeyCode::Char('c') => app.next_medium(),
            _ => {}
        },
        KeyCode::Enter if app.sim.status != Status::Growing => app.sow(),
        KeyCode::Enter => match app.sim.harvest() {
            Ok(grams) => app.toast(format!("Harvested {grams:.0} g")),
            Err(why) => app.toast(why),
        },
        KeyCode::Tab => app.camera = !app.camera,
        KeyCode::Char('w') => {
            let way = app.sim.next_way();
            app.toast(format!("Watering: {}", way.name()));
        }
        KeyCode::Char(c @ '1'..='6') => app.sim.toggle_device(c as usize - '1' as usize),
        KeyCode::Char('s') => app.sim.toggle_probe(),
        KeyCode::Char('o') => app.sim.toggle_camera(),
        KeyCode::Char('u') => app.sim.toggle_cable(),
        KeyCode::Char('r') => app.sim.toggle_mains(),
        KeyCode::Char('a') => app.sim.toggle_brain(),
        KeyCode::Char('v') => app.sim.next_weather(),
        KeyCode::Char('e') => {
            app.sim.add_noise();
            app.toast(format!("{} damaged message(s) coming", app.sim.noise));
        }
        _ => {}
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_safe_everywhere() {
        let mut app = App::new();
        for round in 0..4 {
            for c in ' '..='~' {
                let stays = on_key(&mut app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
                assert_eq!(stays, c.to_ascii_lowercase() != 'q');
                (app.help, app.sim.paused) = (false, false);
                app.tick(0.1);
            }
            let code = if round == 1 { KeyCode::Esc } else { KeyCode::Enter };
            on_key(&mut app, KeyEvent::new(code, KeyModifiers::NONE));
        }
    }
}
