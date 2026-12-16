//! Interactive mode is entered only for a bare invocation on a terminal.
mod view;

use super::{STEP_ANGLE, Screen, advance, interrupt};
use crate::output::export::ExportFormat;
use crate::{
    Mesh,
    output::export,
    prepare_sequence,
    renderer::{Shading, Style},
};
use anyhow::{Result, ensure};
use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    terminal,
};
use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use unicode_segmentation::UnicodeSegmentation;

use crate::renderer::Density;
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
    Colors,
    Coverage,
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
    Format,
    #[cfg(windows)]
    Browse,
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
    Emoji, Rotation, Colors, Coverage, Symbols, Contrast, Speed, Fps, Preview, Export, Reset, Quit,
];
const SAVE: &[Row] = &[
    File,
    Ink,
    Format,
    #[cfg(windows)]
    Browse,
    Save,
    Back,
];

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
    color: bool,
    density: Density,
    symbols: Shading,
    contrast_quarters: u8,
    speed: f32,
    fps: u16,
    paused: bool,
    angle: f32,
    page: Page,
    selected: usize,
    edit: Option<String>,
    filename: PathBuf,
    black: bool,
    format: ExportFormat,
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
            color: false,
            density: Density::Medium,
            symbols: Shading::Textured,
            contrast_quarters: 8,
            speed: 1.,
            fps: 24,
            paused: false,
            angle: 0.,
            page: Page::Main,
            selected: 0,
            edit: None,
            filename: PathBuf::new(),
            black: false,
            format: ExportFormat::Webp,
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
        match self.page {
            Page::Main | Page::Fullscreen => MAIN,
            Page::Export => SAVE,
        }
    }

    fn row(&self) -> Row {
        self.rows()[self.selected]
    }

    fn style(&self) -> Style {
        Style {
            flat: self.flat,
            shading: self.symbols,
            density: self.density,
            contrast: self.contrast_quarters as f32 / 4.,
            color: self.color,
        }
    }

    fn animation(&self) -> export::Animation {
        export::Animation {
            cols: 44,
            fps: self.fps,
            speed: self.speed,
            paint: export::Paint {
                ink: if self.black { 0 } else { 255 },
                spacing: 0,
            },
            style: self.style(),
        }
    }

    fn adjust(&mut self, delta: isize) {
        match self.row() {
            Rotation => self.flat = !self.flat,
            Colors => self.color = !self.color,
            Coverage => self.density = cycle(Density::value_variants(), self.density, delta),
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
            Format => {
                self.format = match self.format {
                    ExportFormat::Webp => ExportFormat::Mp4,
                    ExportFormat::Mp4 => ExportFormat::Webp,
                };
                self.filename.set_extension(self.format.extension());
            }
            _ => {}
        }
    }

    fn input(&mut self, text: &str) {
        if !self.row().is_text() || self.page == Page::Fullscreen {
            return;
        }
        let len = self.edit.as_ref().map_or(0, String::len);
        if len + text.len() > 4096 || text.chars().any(char::is_control) {
            self.message = "Paste a single line up to 4096 bytes".into();
            return;
        }
        self.edit.get_or_insert_with(String::new).push_str(text);
        self.message.clear();
    }

    fn apply(&mut self) -> Result<()> {
        let text = self.edit.as_deref().unwrap_or_default().trim();
        match self.row() {
            Emoji => {
                let meshes = prepare_sequence([text], 0.45)?;
                if (self.meshes.len() == 1) != (meshes.len() == 1) {
                    self.flat = meshes.len() > 1;
                }
                self.meshes = meshes;
                self.emoji = text.split_whitespace().collect::<Vec<_>>().join(" ");
                self.angle = 0.;
            }
            File => {
                ensure!(!text.is_empty(), "Enter a filename");
                let typed = Path::new(text);
                let path = if typed.components().count() == 1
                    && typed.file_name().is_some()
                    && export::names_file(typed)
                {
                    self.filename.with_file_name(typed)
                } else {
                    typed.to_owned()
                };
                self.filename = if path.is_dir() {
                    self.available_filename(&path)?
                } else if !export::names_file(&path) {
                    anyhow::bail!("Choose an existing folder")
                } else if let Some(format) = ExportFormat::from_path(&path) {
                    self.format = format;
                    path
                } else {
                    let mut path = path;
                    path.as_mut_os_string()
                        .push(format!(".{}", self.format.extension()));
                    path
                };
            }
            _ => anyhow::bail!("Select a text field"),
        }
        self.edit = None;
        self.message.clear();
        Ok(())
    }

    fn available_filename(&self, folder: &Path) -> Result<PathBuf> {
        for n in 1..=9999 {
            let name = if n == 1 {
                format!("ascii-emoji.{}", self.format.extension())
            } else {
                format!("ascii-emoji-{n}.{}", self.format.extension())
            };
            let candidate = folder.join(name);
            match candidate.symlink_metadata() {
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Ok(candidate);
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
        self.filename = self.available_filename(Path::new("")).unwrap_or_else(|e| {
            self.message = e.to_string();
            format!("ascii-emoji.{}", self.format.extension()).into()
        });
    }
    fn back(&mut self) {
        self.page = Page::Main;
        self.selected = 0;
    }

    fn save(&mut self) -> Result<()> {
        let path = self.export_path()?;
        self.animation()
            .save(&self.meshes, &path, view::export_progress())?;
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
                        -STEP_ANGLE
                    } else {
                        STEP_ANGLE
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
            #[cfg(windows)]
            Char('b') if self.page == Page::Export => windows::browse(self)?,
            Char('s') if self.page == Page::Export => self.save()?,
            Enter => match self.row() {
                row if row.is_text() => self.edit = Some(String::new()),
                Preview => self.page = Page::Fullscreen,
                Export => self.open_export(),
                Back => self.back(),
                #[cfg(windows)]
                Browse => windows::browse(self)?,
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

#[cfg(unix)]
struct PasteGuard;
#[cfg(unix)]
impl Drop for PasteGuard {
    fn drop(&mut self) {
        let _ = crossterm::execute!(io::stdout(), event::DisableBracketedPaste);
    }
}

#[cfg(windows)]
mod windows;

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
            menu.angle = advance(
                menu.angle,
                menu.meshes.len(),
                menu.speed,
                now.duration_since(last),
            );
        }
        last = now;
        if dirty || moving {
            view::draw(&menu, size, dirty)?;
        }
        #[cfg(windows)]
        if menu.edit.is_some() {
            if windows::edit(&mut menu, size)? {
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
