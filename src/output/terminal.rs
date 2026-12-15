use crate::{Mesh, renderer};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute, queue,
    style::Print,
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    f32::consts::TAU,
    io::{self, Write},
    time::{Duration, Instant},
};

mod menu;
pub use menu::interactive;

fn interrupt(k: KeyEvent) -> bool {
    k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL)
}

const STEP_ANGLE: f32 = TAU / 36.;
fn advance(angle: f32, count: usize, speed: f32, elapsed: Duration) -> f32 {
    (angle + speed * TAU * elapsed.as_secs_f32() / 5.).rem_euclid(TAU * 0.5 * count.max(2) as f32)
}
struct Screen;
impl Screen {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let screen = Self;
        execute!(io::stdout(), EnterAlternateScreen, Hide)?;
        Ok(screen)
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

pub fn play(
    meshes: &[Mesh],
    width: u16,
    fps: u16,
    initial_speed: f32,
    style: renderer::Style,
) -> io::Result<()> {
    let _screen = Screen::enter()?;
    let mut out = io::stdout();
    let interval = Duration::from_secs_f32(1. / fps as f32);
    let mut last = Instant::now();
    let mut speed = initial_speed;
    let mut angle = 0.0;
    let mut paused = false;
    let mut dirty = true;
    let mut size = terminal::size()?;
    loop {
        let now = Instant::now();
        if !paused {
            angle = advance(angle, meshes.len(), speed, now.duration_since(last));
        }
        last = now;
        if dirty || !paused {
            let (cols, rows) = size;
            let w = width
                .min(cols.saturating_sub(1))
                .min(rows.saturating_mul(2));
            let h = w.div_ceil(2);
            if dirty {
                queue!(out, Clear(ClearType::All))?;
            }
            if w >= 4 {
                let frame = renderer::sequence(meshes, angle, w.into(), h.into(), style);
                for (i, line) in frame.lines().enumerate() {
                    queue!(
                        out,
                        MoveTo((cols - w) / 2, (rows - h) / 2 + i as u16),
                        Print(line)
                    )?;
                }
            }
            out.flush()?;
            dirty = false;
        }
        if !paused && !event::poll(interval.saturating_sub(now.elapsed()))? {
            continue;
        }
        match event::read()? {
            Event::Resize(w, h) => {
                size = (w, h);
                dirty = true;
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                match k.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    _ if interrupt(k) => break,
                    KeyCode::Char(' ') => paused = !paused,
                    KeyCode::Left | KeyCode::Right => {
                        paused = true;
                        angle += if k.code == KeyCode::Left {
                            -STEP_ANGLE
                        } else {
                            STEP_ANGLE
                        };
                        dirty = true;
                    }
                    KeyCode::Up => speed = (speed * 1.25).min(4.),
                    KeyCode::Down => speed = (speed / 1.25).max(0.25),
                    KeyCode::Char('r') => {
                        angle = 0.;
                        speed = initial_speed;
                        dirty = true;
                    }
                    _ => {}
                }
                last = Instant::now();
            }
            _ => {}
        }
    }
    Ok(())
}
