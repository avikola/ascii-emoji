//! Animation timing, glyph rasterization and safe publication for both codecs.
use super::{video, webp};
use crate::{Frame, Mesh, renderer};
use anyhow::{Context, Result, ensure};
use font8x8::{BASIC_FONTS, UnicodeFonts};

use std::{
    f64::consts::PI,
    fs::File,
    io::{BufWriter, Seek, Write},
    path::Path,
};

#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub ink: u8,
    pub spacing: u8,
}
impl Paint {
    pub(super) fn cell(self) -> usize {
        8 + 2 * usize::from(self.spacing)
    }
}
pub(super) fn pixels(frame: &Frame, paint: Paint) -> Vec<u8> {
    let cell = paint.cell();
    let pad = usize::from(paint.spacing);
    let ink = paint.ink;
    let stride = frame.width * cell;
    let mut rgba = vec![0; stride * frame.height * cell * 2 * 4];
    for (i, &byte) in frame.cells.iter().enumerate() {
        if byte == b' ' {
            continue;
        }
        let [r, g, b] = frame.colors.as_ref().map_or([ink; 3], |c| c[i]);
        let x = (i % frame.width) * cell + pad;
        let y = (i / frame.width) * cell * 2 + pad * 2;
        let glyph = BASIC_FONTS.get(byte as char).expect("ASCII glyph");
        for (j, bits) in glyph.into_iter().enumerate() {
            for k in 0..8 {
                if bits & (1 << k) == 0 {
                    continue;
                }
                for row in [2 * j, 2 * j + 1] {
                    let p = 4 * ((y + row) * stride + x + k);
                    rgba[p..p + 4].copy_from_slice(&[r, g, b, 255]);
                }
            }
        }
    }
    rgba
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExportFormat {
    Webp,
    Mp4,
}
impl ExportFormat {
    pub(super) fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?;
        [Self::Webp, Self::Mp4]
            .into_iter()
            .find(|format| ext.eq_ignore_ascii_case(format.extension()))
    }
    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Webp => "webp",
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4",
            Self::Webp => "WebP",
        }
    }
}
pub(super) struct Animation {
    pub cols: usize,
    pub fps: u16,
    pub speed: f32,
    pub paint: Paint,
    pub style: renderer::Style,
}

impl Animation {
    pub(super) fn dimensions(&self) -> (usize, usize) {
        let cell = self.paint.cell();
        (self.cols * cell, self.cols.div_ceil(2) * 2 * cell)
    }

    pub(super) fn save(
        &self,
        meshes: &[Mesh],
        path: &Path,
        progress: impl FnMut(u32, u32) -> Result<()>,
    ) -> Result<()> {
        ensure!(
            (12..=240).contains(&self.cols)
                && (4..=60).contains(&self.fps)
                && (0.25..=4.).contains(&self.speed),
            "invalid export dimensions or timing"
        );
        let format = ExportFormat::from_path(path).context("choose a .webp or .mp4 file")?;
        export_with(path, |out| {
            encode_animation(out, meshes, self, progress, format)
        })
    }
}

pub(super) fn encode_animation(
    out: impl Write + Seek,
    meshes: &[Mesh],
    settings: &Animation,
    mut progress: impl FnMut(u32, u32) -> Result<()>,
    format: ExportFormat,
) -> Result<()> {
    let Animation {
        cols,
        fps,
        speed,
        paint,
        style,
    } = *settings;
    let rows = cols.div_ceil(2);

    ensure!(
        !meshes.is_empty() && meshes.len() <= 64,
        "expected 1 to 64 emoji"
    );
    let turns = if meshes.len() == 1 {
        2
    } else {
        meshes.len() as u32
    };
    let duration = 2.5 * f64::from(turns) / f64::from(speed);
    let count = (duration * f64::from(fps)).round().max(1.0) as u32;
    let total_ms = duration * 1000.0;
    let total_angle = PI * f64::from(turns);
    let ms = |i: u32| (total_ms * f64::from(i) / f64::from(count)).round() as u32;
    let frames = (0..count).map(|i| {
        progress(i, count)?;
        let progress = f64::from(i) / f64::from(count);
        let frame = renderer::sequence(meshes, (total_angle * progress) as f32, cols, rows, style);
        Ok((frame, ms(i + 1) - ms(i)))
    });
    if format == ExportFormat::Mp4 {
        video::encode(out, settings, frames)?;
    } else {
        webp::encode_frames(
            out,
            cols,
            rows,
            paint,
            frames.map(|result| result.map(|(frame, delay)| (0, frame, delay))),
            webp::MAX_RIFF_FILE_BYTES,
        )?;
    }
    progress(count, count)
}

fn ensure_destination_absent(path: &Path) -> Result<()> {
    use std::io;
    match std::fs::symlink_metadata(path) {
        Ok(_) => Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
    .with_context(|| format!("cannot create {}", path.display()))
}

pub(super) fn names_file(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    let ends_with_dir_marker = matches!(bytes.last(), None | Some(b'/'))
        || bytes.ends_with(b"/.")
        || (cfg!(windows) && (bytes.last() == Some(&b'\\') || bytes.ends_with(b"\\.")));
    !ends_with_dir_marker && path.file_name().is_some()
}
fn destination_dir(path: &Path) -> Result<&Path> {
    if !names_file(path) {
        use std::io;
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "destination must name a file",
        ))
        .with_context(|| format!("cannot create {}", path.display()));
    }
    Ok(match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    })
}

fn export_with(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<&mut File>) -> Result<()>,
) -> Result<()> {
    ensure_destination_absent(path)?;
    let dir = destination_dir(path)?;
    // tempfile passes both names directly to Win32 during publication. Use
    // a verbatim parent even when only the longer temporary name needs it.
    #[cfg(windows)]
    let dir = dir
        .canonicalize()
        .with_context(|| format!("cannot resolve {}", dir.display()))?;
    #[cfg(windows)]
    let path = &dir.join(path.file_name().context("missing export filename")?);
    #[cfg(windows)]
    let dir = dir.as_path();
    let mut builder = tempfile::Builder::new();
    builder.prefix(".ascii-emoji-").suffix(".tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Match File::create_new and let the kernel apply the caller's umask.
        builder.permissions(std::fs::Permissions::from_mode(0o666));
    }
    let mut temp = builder
        .tempfile_in(dir)
        .with_context(|| format!("cannot create temporary file in {}", dir.display()))?;
    {
        let mut writer = BufWriter::new(temp.as_file_mut());
        write(&mut writer)?;
        writer
            .flush()
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    temp.as_file()
        .sync_all()
        .with_context(|| format!("cannot sync {}", path.display()))?;
    // The initial check avoids wasted encoding. Publication itself must also
    // refuse to replace a destination created while the encoder was running.
    temp.persist_noclobber(path)
        .map_err(|err| err.error)
        .with_context(|| format!("cannot create {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod export_tests;

pub fn export(
    meshes: &[Mesh],
    path: &Path,
    width: usize,
    fps: u16,
    speed: f32,
    paint: Paint,
    style: renderer::Style,
) -> Result<()> {
    Animation {
        cols: width,
        fps,
        speed,
        paint,
        style,
    }
    .save(meshes, path, |_, _| Ok(()))
}
