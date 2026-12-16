use crate::{Frame, Mesh, renderer};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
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
/// Map an sRGB colour onto the xterm 256-colour cube or grey ramp.
fn xterm256([r, g, b]: [u8; 3]) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let level = |c: u8| (0..6).min_by_key(|&i| LEVELS[i].abs_diff(c)).unwrap_or(0);
    let distance = |[x, y, z]: [u8; 3]| {
        [(x, r), (y, g), (z, b)]
            .map(|(p, q)| u32::from(p.abs_diff(q)).pow(2))
            .iter()
            .sum::<u32>()
    };
    let (i, j, k) = (level(r), level(g), level(b));
    let cube = [LEVELS[i], LEVELS[j], LEVELS[k]];
    let grey = ((u32::from(r) + u32::from(g) + u32::from(b)) / 3).saturating_sub(3) / 10;
    let grey = grey.min(23) as u8;
    let shade = 8 + 10 * grey;
    if distance([shade; 3]) < distance(cube) {
        232 + grey
    } else {
        16 + 36 * i as u8 + 6 * j as u8 + k as u8
    }
}

/// 24-bit colour where the terminal advertises it, otherwise 256 colours.
/// Windows 10 and later consoles accept 24-bit sequences.
fn terminal_color(rgb: [u8; 3]) -> Color {
    static TRUECOLOR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let truecolor = *TRUECOLOR.get_or_init(|| {
        cfg!(windows)
            || std::env::var("COLORTERM").is_ok_and(|v| {
                v.eq_ignore_ascii_case("truecolor") || v.eq_ignore_ascii_case("24bit")
            })
    });
    let [r, g, b] = rgb;
    if truecolor {
        Color::Rgb { r, g, b }
    } else {
        Color::AnsiValue(xterm256(rgb))
    }
}

/// Queue a frame at a screen position, or as plain lines without trailing
/// spaces when `at` is `None`. A colour code is sent only when it changes.
pub fn queue_frame(out: &mut impl Write, frame: &Frame, at: Option<(u16, u16)>) -> io::Result<()> {
    let mut current = None;
    let width = frame.width.max(1);
    for (y, row) in frame.cells.chunks(width).enumerate() {
        let end = match at {
            Some((left, top)) => {
                queue!(out, MoveTo(left, top + y as u16))?;
                row.len()
            }
            None => row.iter().rposition(|&c| c != b' ').map_or(0, |i| i + 1),
        };
        let mut run = String::new();
        for (x, &cell) in row[..end].iter().enumerate() {
            if let Some(colors) = &frame.colors
                && cell != b' '
                && current != Some(colors[y * width + x])
            {
                let color = colors[y * width + x];
                queue!(out, Print(&run), SetForegroundColor(terminal_color(color)))?;
                run.clear();
                current = Some(color);
            }
            run.push(char::from(cell));
        }
        if at.is_none() {
            run.push('\n');
        }
        queue!(out, Print(run))?;
    }
    if current.is_some() {
        queue!(out, ResetColor)?;
    }
    Ok(())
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
                queue_frame(&mut out, &frame, Some(((cols - w) / 2, (rows - h) / 2)))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(cells: &[u8], colors: Option<Vec<[u8; 3]>>) -> Frame {
        Frame {
            width: cells.len(),
            height: 1,
            cells: cells.to_vec(),
            colors,
        }
    }

    #[test]
    fn plain_frames_have_no_escape_codes() {
        let mut out = Vec::new();
        queue_frame(&mut out, &frame(b" +# ", None), None).unwrap();
        assert_eq!(out, b" +#\n");
    }

    #[test]
    fn colour_codes_are_sent_only_on_change() {
        let red = [255, 0, 0];
        let blue = [0, 0, 255];
        let colors = vec![red, red, [9; 3], red, blue];
        let mut out = Vec::new();
        queue_frame(&mut out, &frame(b"## ##", Some(colors)), None).unwrap();
        let text = String::from_utf8(out).unwrap();
        // One code for the red run (the space keeps it), one for blue, one reset.
        assert_eq!(text.matches('\x1b').count(), 3, "{text:?}");
        assert!(text.ends_with("\x1b[0m"));
    }

    #[test]
    fn xterm_fallback_picks_the_nearest_entry() {
        assert_eq!(xterm256([255, 0, 0]), 196);
        assert_eq!(xterm256([0, 0, 0]), 16);
        assert_eq!(xterm256([128, 128, 128]), 244);
    }
}
