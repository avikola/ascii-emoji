//! Interactive mode is entered only for a bare invocation on a terminal.
mod view;

use super::Screen;
use crate::{
    Mesh,
    output::webp,
    prepare_sequence,
    renderer::{Shading, Style},
};
use anyhow::{Result, ensure};
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    terminal,
};
use std::{
    f32::consts::PI,
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use unicode_segmentation::UnicodeSegmentation;

use crate::renderer::Density as Grid;
use clap::ValueEnum;
fn cycle<T: Copy + PartialEq>(options: &[T], current: T, delta: isize) -> T {
    let index = options
        .iter()
        .position(|&v| v == current)
        .expect("current preset");
    options[(index as isize + delta).rem_euclid(options.len() as isize) as usize]
}
const SPEEDS: [f32; 8] = [0.25, 0.5, 0.75, 1., 1.25, 1.5, 2., 4.];
const RATES: [u16; 7] = [4, 8, 12, 15, 24, 30, 60];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Emoji,
    Rotation,
    Density,
    Symbols,
    Contrast,
    Speed,
    Fps,
    Preview,
    Export,
    Reset,
    Quit,
    File,
    Ink,
    Spacing,
    Save,
    Back,
}
use Row::*;
impl Row {
    fn is_text(self) -> bool {
        matches!(self, Emoji | File)
    }
    fn is_action(self) -> bool {
        matches!(self, Preview | Export | Reset | Quit | Save | Back)
    }
}
const MAIN: &[Row] = &[
    Emoji, Rotation, Density, Symbols, Contrast, Speed, Fps, Preview, Export, Reset, Quit,
];
const SAVE: &[Row] = &[File, Ink, Spacing, Save, Back];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Export,
    Fullscreen,
}

struct Menu {
    emoji: String,
    meshes: Vec<Mesh>,
    flat: bool,
    density: Grid,
    symbols: Shading,
    contrast_quarters: u8,
    speed: f32,
    fps: u16,
    paused: bool,
    angle: f32,
    page: Page,
    selected: usize,
    edit: Option<String>,
    filename: String,
    black: bool,
    spacing: u8,
    message: String,
}

impl Menu {
    fn new() -> Result<Self> {
        Ok(Self::defaults("🔥".into(), prepare_sequence(["🔥"], 0.45)?))
    }

    fn defaults(emoji: String, meshes: Vec<Mesh>) -> Self {
        Self {
            flat: meshes.len() > 1,
            emoji,
            meshes,
            density: Grid::Medium,
            symbols: Shading::Textured,
            contrast_quarters: 8,
            speed: 1.,
            fps: 24,
            paused: false,
            angle: 0.,
            page: Page::Main,
            selected: 0,
            edit: None,
            filename: String::new(),
            black: false,
            spacing: 0,
            message: String::new(),
        }
    }

    fn reset(&mut self) {
        *self = Self::defaults(
            std::mem::take(&mut self.emoji),
            std::mem::take(&mut self.meshes),
        );
    }

    fn rows(&self) -> &'static [Row] {
        if self.page == Page::Export {
            SAVE
        } else {
            MAIN
        }
    }

    fn row(&self) -> Row {
        self.rows()[self.selected]
    }

    fn style(&self) -> Style {
        Style {
            flat: self.flat,
            shading: self.symbols,
            contrast: self.contrast_quarters as f32 / 4.,
        }
    }

    fn animation(&self) -> webp::Animation {
        webp::Animation {
            cols: self.density.columns().into(),
            fps: self.fps,
            speed: self.speed,
            paint: webp::Paint {
                ink: if self.black { 0 } else { 255 },
                spacing: self.spacing,
            },
            style: self.style(),
        }
    }

    fn adjust(&mut self, delta: isize) {
        let step = |i: usize, n: usize| (i as isize + delta).rem_euclid(n as isize) as usize;
        match self.row() {
            Rotation => self.flat = !self.flat,
            Density => self.density = cycle(Grid::value_variants(), self.density, delta),
            Symbols => self.symbols = cycle(Shading::value_variants(), self.symbols, delta),
            Contrast => {
                self.contrast_quarters = self
                    .contrast_quarters
                    .saturating_add_signed(delta as i8)
                    .clamp(1, 12)
            }
            Speed => self.speed = cycle(&SPEEDS, self.speed, delta),
            Fps => self.fps = cycle(&RATES, self.fps, delta),
            Ink => self.black = !self.black,
            Spacing => self.spacing = step(self.spacing.into(), 4) as u8,
            _ => {}
        }
    }

    fn input(&mut self, text: &str) {
        if !self.row().is_text() || self.page == Page::Fullscreen {
            return;
        }
        let buf = self.edit.get_or_insert_with(String::new);
        if buf.len() + text.len() > 4096 || text.chars().any(char::is_control) {
            self.message = "Paste a single line under 4096 bytes".into();
            return;
        }
        buf.push_str(text);
        self.message.clear();
    }

    fn apply(&mut self) -> Result<()> {
        let text = self.edit.as_deref().unwrap_or_default().trim();
        if self.row() == Emoji {
            let meshes = prepare_sequence([text], 0.45)?;
            if (self.meshes.len() == 1) != (meshes.len() == 1) {
                self.flat = meshes.len() > 1;
            }
            self.meshes = meshes;
            self.emoji = text.split_whitespace().collect::<Vec<_>>().join(" ");
            self.angle = 0.;
        } else {
            ensure!(!text.is_empty(), "Enter a filename");
            let path = Path::new(text);
            self.filename = if path.is_dir() {
                Self::available_filename(path)?
            } else if text.ends_with(std::path::is_separator)
                || path.file_name().is_none()
                || text.ends_with("/.")
                || (cfg!(windows) && text.ends_with("\\."))
            {
                anyhow::bail!("Choose an existing folder")
            } else if text.to_ascii_lowercase().ends_with(".webp") {
                text.into()
            } else {
                format!("{text}.webp")
            };
        }
        self.edit = None;
        self.message.clear();
        Ok(())
    }

    fn available_filename(folder: &Path) -> Result<String> {
        for n in 1..=9999 {
            let name = if n == 1 {
                "ascii-emoji.webp".to_owned()
            } else {
                format!("ascii-emoji-{n}.webp")
            };
            let candidate = folder.join(name);
            match candidate.symlink_metadata() {
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Ok(candidate.to_string_lossy().into_owned());
                }
                Err(e) => return Err(e.into()),
            }
        }
        anyhow::bail!("Choose a different filename")
    }
    fn export_path(&self) -> io::Result<PathBuf> {
        Ok(std::env::current_dir()?.join(&self.filename))
    }
    fn open_export(&mut self) {
        self.page = Page::Export;
        self.selected = 0;
        self.filename = Self::available_filename(Path::new("")).unwrap_or_else(|e| {
            self.message = e.to_string();
            "ascii-emoji.webp".into()
        });
    }
    fn back(&mut self) {
        self.page = Page::Main;
        self.selected = 0;
    }

    fn save(&mut self) -> Result<()> {
        let path = self.export_path()?;
        let mut last = None;
        self.animation().save(&self.meshes, &path, |done, total| {
            let percent = done * 100 / total;
            if last != Some(percent) {
                view::progress(percent)?;
                last = Some(percent);
            }
            while event::poll(Duration::ZERO)? {
                if let Event::Key(k) = event::read()?
                    && k.kind != KeyEventKind::Release
                    && (k.code == KeyCode::Esc || interrupt(k))
                {
                    anyhow::bail!("Export canceled");
                }
            }
            Ok(())
        })?;
        self.back();
        self.message = format!("Saved {}", path.display());
        Ok(())
    }

    fn dispatch(&mut self, k: KeyEvent) -> bool {
        self.key(k).unwrap_or_else(|e| {
            self.message = format!("{e:#}");
            false
        })
    }
    fn key(&mut self, k: KeyEvent) -> Result<bool> {
        use KeyCode::*;
        if k.kind == KeyEventKind::Release {
            return Ok(false);
        }
        if interrupt(k) {
            return Ok(true);
        }
        self.message.clear();
        if let Some(buf) = &mut self.edit {
            match k.code {
                Esc => self.edit = None,
                Enter => self.apply()?,
                Backspace => {
                    if let Some((i, _)) = buf.grapheme_indices(true).next_back() {
                        buf.truncate(i)
                    }
                }
                Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => buf.clear(),
                Char(c) if !c.is_control() => self.input(&c.to_string()),
                _ => {}
            }
            return Ok(false);
        }
        let shortcut = match k.code {
            Char(c) => Char(c.to_ascii_lowercase()),
            code => code,
        };
        if shortcut == Char(' ') {
            self.paused = !self.paused;
            return Ok(false);
        }
        if self.page == Page::Fullscreen {
            match shortcut {
                Esc | Enter | Char('f') | Char('q') => self.page = Page::Main,
                Left | Right => {
                    self.paused = true;
                    self.angle += if shortcut == Left {
                        -PI / 18.
                    } else {
                        PI / 18.
                    };
                }
                _ => {}
            }
            return Ok(false);
        }
        let count = self.rows().len();
        match shortcut {
            Up | BackTab => self.selected = (self.selected + count - 1) % count,
            Down | Tab => self.selected = (self.selected + 1) % count,
            Left => self.adjust(-1),
            Right => self.adjust(1),
            Esc | Char('q') if self.page == Page::Export => self.back(),
            Esc | Char('q') => return Ok(true),
            Char('f') if self.page != Page::Export => self.page = Page::Fullscreen,
            Char('e') if self.page != Page::Export => self.open_export(),
            Char('s') if self.page == Page::Export => self.save()?,
            Enter => match self.row() {
                row if row.is_text() => self.edit = Some(String::new()),
                Preview => self.page = Page::Fullscreen,
                Export => self.open_export(),
                Back => self.back(),
                Save => self.save()?,
                Reset => {
                    self.reset();
                    self.message = "Settings reset".into()
                }
                Quit => return Ok(true),
                _ => self.adjust(1),
            },
            Char(c)
                if self.row() == Emoji
                    && (!c.is_ascii() || c.is_ascii_digit() || matches!(c, '#' | '*')) =>
            {
                self.input(&c.to_string())
            }
            _ => {}
        }
        Ok(false)
    }
}

fn interrupt(k: KeyEvent) -> bool {
    k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL)
}

#[cfg(unix)]
struct PasteGuard;
#[cfg(unix)]
impl Drop for PasteGuard {
    fn drop(&mut self) {
        let _ = crossterm::execute!(io::stdout(), event::DisableBracketedPaste);
    }
}

// ReadConsoleInput can split surrogate pairs into alternating key-down and
// key-up records on Windows. Rust's stdin uses ReadConsoleW and returns UTF-8.
#[cfg(windows)]
fn edit_windows(menu: &mut Menu) -> Result<bool> {
    use std::io::Read;
    let mut bytes = [0; 4096];
    let n = io::stdin().read(&mut bytes)?;
    if n == 0 {
        return Ok(true);
    }
    for c in std::str::from_utf8(&bytes[..n])?.chars() {
        let key = match c {
            '\x03' => KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            '\x15' => KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
            '\r' | '\n' => KeyCode::Enter.into(),
            '\x08' | '\x7f' => KeyCode::Backspace.into(),
            '\x1b' => KeyCode::Esc.into(),
            _ => KeyCode::Char(c).into(),
        };
        if menu.dispatch(key) {
            return Ok(true);
        }
        if menu.edit.is_none() {
            break;
        }
    }
    Ok(false)
}

pub fn interactive() -> Result<()> {
    let mut menu = Menu::new()?;
    let _screen = Screen::enter()?;
    #[cfg(unix)]
    let _paste = {
        crossterm::execute!(io::stdout(), event::EnableBracketedPaste)?;
        PasteGuard
    };
    let mut last = Instant::now();
    let mut dirty = true;
    let mut size = terminal::size()?;
    loop {
        let now = Instant::now();
        let moving = !menu.paused && menu.edit.is_none();
        if moving {
            let period = PI * menu.meshes.len().max(2) as f32;
            menu.angle = (menu.angle
                + now.duration_since(last).as_secs_f32() * menu.speed * 2. * PI / 5.)
                .rem_euclid(period);
        }
        last = now;
        if dirty || moving {
            view::draw(&menu, size, dirty)?;
        }
        #[cfg(windows)]
        if menu.edit.is_some() {
            if edit_windows(&mut menu)? {
                break;
            }
            size = terminal::size()?;
            dirty = true;
            last = Instant::now();
            continue;
        }
        dirty = false;
        let interval = Duration::from_secs_f32(1. / menu.fps as f32);
        // Some Windows console hosts resize without delivering a resize event.
        let wait = if moving {
            interval.saturating_sub(now.elapsed())
        } else {
            Duration::from_millis(200)
        };
        if !event::poll(wait)? {
            let current = terminal::size()?;
            dirty = size != current;
            size = current;
            continue;
        }
        match event::read()? {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                if menu.dispatch(k) {
                    break;
                }
                size = terminal::size()?;
            }
            Event::Paste(text) => menu.input(&text),
            Event::Resize(..) => size = terminal::size()?,
            _ => continue,
        }
        dirty = true;
        last = Instant::now();
    }
    Ok(())
}

#[cfg(test)]
mod tests;
