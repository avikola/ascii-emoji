use super::*;
use crate::renderer;
use crossterm::{
    cursor::MoveTo,
    queue,
    style::{Attribute, Print, SetAttribute},
    terminal::{Clear, ClearType},
};
use std::io::Write;

// Reserve the final column to avoid auto-wrap. Clip on grapheme boundaries,
// budgeting two cells for non-ASCII clusters (including joined emoji).
fn clip(s: &str, width: usize, tail: bool) -> String {
    let clean: String = s.chars().filter(|c| !c.is_control()).collect();
    let mut left = width;
    let mut fits = |g: &&str| {
        let cells = if g.is_ascii() { 1 } else { 2 };
        if cells > left {
            return false;
        }
        left -= cells;
        true
    };
    if tail {
        clean
            .graphemes(true)
            .rev()
            .take_while(&mut fits)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    } else {
        clean.graphemes(true).take_while(&mut fits).collect()
    }
}

fn labeled_path(label: &str, path: &str, limit: usize) -> String {
    let space = limit.saturating_sub(label.len());
    let visible = clip(path, space, true);
    if visible == path {
        format!("{label}{visible}")
    } else {
        format!("{label}...{}", clip(path, space.saturating_sub(3), true))
    }
}
#[test]
fn path_clipping_retains_action_and_filename() {
    assert_eq!(
        labeled_path("Saved ", "long/path/test.mp4", 17),
        "Saved ...test.mp4"
    );
}
impl Menu {
    fn label(&self, row: Row, limit: usize) -> String {
        let (name, value) = match row {
            Emoji => ("Emoji", self.emoji.clone()),
            Rotation => ("Rotation", if self.flat { "2D" } else { "3D" }.into()),
            Colors => ("Color", if self.color { "Emoji" } else { "Mono" }.into()),
            Coverage => ("Density", format!("{:?}", self.density)),
            Symbols => ("Variation", self.symbols.to_string()),
            Contrast => ("Contrast", self.style().contrast.to_string()),
            Speed => ("Speed", format!("{}x", self.speed)),
            Fps => ("FPS", self.fps.to_string()),
            File => (
                "File",
                self.filename
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            ),
            // Emoji colour fixes the text, leaving only the MP4 background.
            Ink if self.color => (
                "Background",
                if self.black { "White" } else { "Black" }.into(),
            ),
            Ink => ("Text", if self.black { "Black" } else { "White" }.into()),
            Format => ("Format", self.format.label().into()),
            #[cfg(windows)]
            Browse => return "Browse...     B".into(),
            Preview => return "Fullscreen    F".into(),
            Export => return "Export        E".into(),
            Reset => return "Reset settings".into(),
            Quit => return "Quit          Q".into(),
            Save => return "Save          S".into(),
            Back => return "Back".into(),
        };
        if row.is_text() {
            let tail = row == File;
            let width = if tail { 6 } else { 11 };
            let space = limit.saturating_sub(width);
            let visible = clip(&value, space, tail);
            if visible == value {
                return format!("{name:<width$}{visible}");
            }
            let short = clip(&value, space.saturating_sub(3), tail);
            return if tail {
                format!("{name:<width$}...{short}")
            } else {
                format!("{name:<width$}{short}...")
            };
        }
        format!("{name:<11}< {value} >")
    }
    fn hint(&self) -> &'static str {
        if self.edit.is_some() {
            return if self.row() == Emoji {
                "Paste emoji"
            } else {
                "Name or path"
            };
        }
        if self.page == Page::Fullscreen {
            return "Esc back   Space pause/play   Left/Right step";
        }
        match self.row() {
            Emoji => "Enter to type or paste emoji",
            File => "Enter to change filename or folder",
            Ink if self.color && self.format == ExportFormat::Webp => {
                "WebP stays transparent. Background applies to MP4"
            }
            Ink if self.color => "Solid background behind colored text",
            Ink if self.format == ExportFormat::Mp4 && self.black => "Black text on white",
            Ink if self.format == ExportFormat::Mp4 => "White text on black",
            Ink if self.black => "Black letters for a light background",
            Ink => "White letters for a dark background",
            Format if self.format == ExportFormat::Mp4 => "MP4 video with a solid background",
            Format => "Looping WebP with a transparent background",
            #[cfg(windows)]
            Browse => "Choose a file and folder in Windows",
            Rotation => "2D flat   3D raised",
            Colors if self.color => "Characters take the emoji's colors",
            Colors => "Single-color characters",
            Coverage => "Fewer or more characters at the same size",
            Symbols => "Number of different ASCII characters",
            Contrast => "Higher values emphasize light and dark",
            Speed => "Rotation speed",
            Fps => "Frames per second",
            Reset => "Keep your emoji and restore defaults",
            _ => "Enter to select",
        }
    }
}

pub(super) fn draw(m: &Menu, (cols, rows): (u16, u16), dirty: bool) -> io::Result<()> {
    let w = cols.saturating_sub(1);
    let mut buf = Vec::new();
    if dirty {
        queue!(buf, Clear(ClearType::All))?
    }
    if w < 24 || rows < 9 {
        if dirty && rows > 0 {
            queue!(
                buf,
                MoveTo(0, 0),
                Print(clip("Enlarge window", w.into(), false))
            )?;
        }
        return flush(&buf);
    }
    let (side, banner, footer, desired, heading) = match m.page {
        Page::Fullscreen => (false, 0, 1, 240, None),
        Page::Main | Page::Export => (
            w >= 64,
            2,
            3,
            m.animation().cols as u16,
            Some(if m.page == Page::Main {
                "ascii-emoji"
            } else {
                "Export"
            }),
        ),
    };
    let available = rows - banner - footer;
    let list = m.rows();
    let list_height = if m.page == Page::Fullscreen {
        0
    } else if side {
        available
    } else {
        (available / 2).max(3).min(list.len() as u16)
    };
    let area_w = if side { w - 29 } else { w };
    let area_h = if side {
        available
    } else {
        available - list_height
    };
    let frame_w = desired.min(area_w).min(area_h.saturating_mul(2)) & !1;
    let frame_h = frame_w / 2;
    if frame_h >= 2 {
        let frame = renderer::sequence(
            &m.meshes,
            m.angle,
            frame_w.into(),
            frame_h.into(),
            m.style(),
        );
        if m.page == Page::Export {
            use crossterm::style::{Color, SetBackgroundColor, SetForegroundColor};
            let (text, background) = if m.black {
                (Color::Black, Color::White)
            } else {
                (Color::White, Color::Black)
            };
            queue!(
                buf,
                SetForegroundColor(text),
                SetBackgroundColor(background)
            )?;
        }
        super::super::queue_frame(
            &mut buf,
            &frame,
            Some(((area_w - frame_w) / 2, banner + (area_h - frame_h) / 2)),
        )?;
        if m.page == Page::Export {
            queue!(buf, crossterm::style::ResetColor)?;
        }
    }
    if dirty {
        if let Some(heading) = heading {
            let state = if m.edit.is_some() {
                "Editing"
            } else if m.paused {
                "Paused"
            } else {
                "Live"
            };
            let info = if m.page == Page::Export {
                let (width, height) = m.animation().dimensions();
                format!("{width} x {height} px")
            } else {
                format!("{state}   {frame_w} x {frame_h}")
            };
            queue!(
                buf,
                MoveTo(1, 0),
                SetAttribute(Attribute::Bold),
                Print(heading),
                SetAttribute(Attribute::Reset)
            )?;
            if w as usize > heading.len() + info.len() + 3 {
                queue!(buf, MoveTo(w - info.len() as u16 - 1, 0), Print(info))?;
            }
            let x = if side {
                area_w + 1
            } else {
                (w.saturating_sub(28)) / 2
            };
            let gap = u16::from(side && list_height > list.len() as u16);
            let top = if side {
                banner + list_height.saturating_sub(list.len() as u16 + gap) / 2
            } else {
                banner + area_h
            };
            let start = m
                .selected
                .saturating_sub(list_height as usize / 2)
                .min(list.len().saturating_sub(list_height as usize));
            for (i, &row) in list
                .iter()
                .enumerate()
                .skip(start)
                .take(list_height as usize)
            {
                let active = i == m.selected;
                let mark = if active { "> " } else { "  " };
                let label = m.label(row, usize::from(w - x - 2));
                let extra = if row.is_action() { gap } else { 0 };
                queue!(buf, MoveTo(x, top + (i - start) as u16 + extra))?;
                if active {
                    queue!(buf, SetAttribute(Attribute::Reverse))?
                }
                queue!(
                    buf,
                    Print(mark),
                    Print(label),
                    SetAttribute(Attribute::Reset)
                )?;
            }
            let limit = usize::from(w - 1);
            if let Some(text) = &m.edit {
                queue!(
                    buf,
                    MoveTo(1, rows - 3),
                    Print("> "),
                    Print(clip(text, limit - 3, true)),
                    Print("_")
                )?;
            } else if m.page == Page::Export {
                let path = m.export_path()?;
                let folder = path.parent().unwrap_or(&path);
                queue!(
                    buf,
                    MoveTo(1, rows - 3),
                    Print(labeled_path("Folder  ", &folder.to_string_lossy(), limit))
                )?;
            }
            let hint = if m.message.is_empty() {
                m.hint()
            } else {
                &m.message
            };
            queue!(
                buf,
                MoveTo(1, rows - 2),
                Print(if let Some(path) = hint.strip_prefix("Saved ") {
                    labeled_path("Saved ", path, limit)
                } else {
                    clip(hint, limit, false)
                })
            )?;
        }
        let keys = if m.page == Page::Fullscreen {
            m.hint()
        } else if m.edit.is_some() {
            "Esc cancel   Enter apply   Ctrl+U clear"
        } else if m.page == Page::Export {
            "S save   Esc back   Arrows adjust"
        } else if w >= 75 {
            "Up/Down move   Left/Right adjust   Space pause   F fullscreen   E export"
        } else if w >= 64 {
            "Arrows adjust   Space pause   F fullscreen   E export   Q quit"
        } else {
            "E export  F view  Q quit"
        };
        queue!(
            buf,
            MoveTo(1, rows - 1),
            Print(clip(keys, usize::from(w - 1), false))
        )?;
    }
    flush(&buf)
}

fn flush(buf: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(buf)?;
    out.flush()
}

pub(super) fn progress(percent: u32) -> io::Result<()> {
    let (cols, rows) = terminal::size()?;
    let mut buf = Vec::new();
    let text = format!("Saving {percent:3}%   Esc cancel");
    queue!(
        buf,
        MoveTo(0, rows.saturating_sub(1)),
        Clear(ClearType::CurrentLine),
        Print(clip(&text, cols.saturating_sub(1).into(), false))
    )?;
    flush(&buf)
}

pub(super) fn export_progress() -> impl FnMut(u32, u32) -> Result<()> {
    let mut last = None;
    move |done, total| {
        let percent = done * 100 / total;
        if last != Some(percent) {
            progress(percent)?;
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
    }
}
