//! Looping WebP export. image-webp supplies the lossless image codec.
//! The container wraps each complete image in a no-blend animation frame.
use crate::{Frame, Mesh, renderer};
use anyhow::{Context, Result, ensure};
use font8x8::{BASIC_FONTS, UnicodeFonts};
use image_webp::{ColorType, WebPEncoder};
use std::{
    f32::consts::TAU,
    fs::File,
    io::{BufWriter, Seek, SeekFrom, Write},
    path::Path,
};

#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub ink: u8,
    pub spacing: u8,
}
impl Paint {
    fn cell(self) -> usize {
        8 + 2 * usize::from(self.spacing)
    }
}
fn pixels(frame: &Frame, paint: Paint) -> Vec<u8> {
    let cell = paint.cell();
    let pad = usize::from(paint.spacing);
    let ink = paint.ink;
    let stride = frame.width * cell;
    let mut rgba = vec![0; stride * frame.height * cell * 2 * 4];
    for (i, &byte) in frame.cells.iter().enumerate() {
        if byte == b' ' {
            continue;
        }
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
                    rgba[p..p + 4].copy_from_slice(&[ink, ink, ink, 255]);
                }
            }
        }
    }
    rgba
}

fn u24(n: u32) -> [u8; 3] {
    let [a, b, c, _] = n.to_le_bytes();
    [a, b, c]
}

fn animation(
    out: impl Write + Seek,
    meshes: &[Mesh],
    cols: usize,
    fps: u16,
    speed: f32,
    paint: Paint,
    style: renderer::Style,
) -> Result<()> {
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
    let steps = (2.5 * fps as f32 / speed).round() as u32;
    let count = steps * turns;
    let ms = |i: u32| (1000 * i + u32::from(fps) / 2) / u32::from(fps);
    let frames = (0..count).map(|i| {
        let frame = renderer::sequence(
            meshes,
            TAU * 0.5 * i as f32 / steps as f32,
            cols,
            rows,
            style,
        );
        (0, frame, ms(i + 1) - ms(i))
    });
    strip(out, cols, rows, paint, frames)
}

/// Encode a sequence of horizontal updates as a single, synchronized loop.
/// The first frame fills the canvas. Later updates replace a region at the
/// given column, including transparent pixels, for the supplied duration in ms.
pub fn strip(
    mut out: impl Write + Seek,
    cols: usize,
    rows: usize,
    paint: Paint,
    frames: impl IntoIterator<Item = (usize, Frame, u32)>,
) -> Result<()> {
    ensure!(
        (1..=2048).contains(&cols) && (1..=1024).contains(&rows),
        "invalid canvas size"
    );
    let cell = paint.cell() as u32;
    let (w, h) = (cols as u32 * cell, rows as u32 * 2 * cell);
    ensure!(w <= 16383 && h <= 16383, "WebP dimensions too large");
    // Extended WebP with alpha and animation, transparent background, infinite loop.
    out.write_all(b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x12\0\0\0")?;
    out.write_all(&u24(w - 1))?;
    out.write_all(&u24(h - 1))?;
    out.write_all(b"ANIM\x06\0\0\0\0\0\0\0\0\0")?;
    let mut encoded = Vec::new();
    let mut first = true;
    for (col, frame, delay) in frames {
        ensure!(
            frame.width > 0
                && frame.width <= cols
                && col <= cols - frame.width
                && frame.height == rows
                && frame.cells.len() == frame.width * rows
                && frame.cells.is_ascii(),
            "invalid frame"
        );
        ensure!(
            !first || frame.width == cols,
            "first frame must fill canvas"
        );
        first = false;
        ensure!((1..=0xff_ffff).contains(&delay), "invalid frame delay");
        let w = frame.width as u32 * cell;
        encoded.clear();
        WebPEncoder::new(&mut encoded).encode(&pixels(&frame, paint), w, h, ColorType::Rgba8)?;
        ensure!(
            encoded.get(12..16) == Some(b"VP8L"),
            "expected a lossless WebP image"
        );
        let chunk = &encoded[12..];
        out.write_all(b"ANMF")?;
        out.write_all(&(16 + chunk.len() as u32).to_le_bytes())?;
        // WebP frame offsets are in pairs of pixels.
        out.write_all(&u24(col as u32 * (cell / 2)))?;
        out.write_all(&[0; 3])?;
        out.write_all(&u24(w - 1))?;
        out.write_all(&u24(h - 1))?;
        out.write_all(&u24(delay))?;
        out.write_all(&[2])?;
        out.write_all(chunk)?;
    }
    ensure!(!first, "empty animation");
    let len = u32::try_from(out.stream_position()? - 8)?;
    out.seek(SeekFrom::Start(4))?;
    out.write_all(&len.to_le_bytes())?;
    out.flush()?;
    Ok(())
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

fn destination_dir(path: &Path) -> Result<&Path> {
    let bytes = path.as_os_str().as_encoded_bytes();
    let ends_with_dir_marker = matches!(bytes.last(), None | Some(b'/'))
        || bytes.ends_with(b"/.")
        || (cfg!(windows) && (bytes.last() == Some(&b'\\') || bytes.ends_with(b"\\.")));
    if ends_with_dir_marker || path.file_name().is_none() {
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
    let mut temp = tempfile::Builder::new()
        .prefix(".ascii-emoji-")
        .suffix(".tmp")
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
    ensure!(
        (12..=240).contains(&width) && (4..=60).contains(&fps) && (0.25..=4.).contains(&speed),
        "invalid export dimensions or timing"
    );
    export_with(path, |out| {
        animation(out, meshes, width, fps, speed, paint, style)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn decode_animation() -> Result<()> {
        let mesh = crate::prepare("\u{1f525}", 0.45)?;
        let mut buf = Cursor::new(Vec::new());
        animation(
            &mut buf,
            &[mesh],
            20,
            4,
            2.,
            Paint {
                ink: 255,
                spacing: 0,
            },
            renderer::Style::default(),
        )?;
        buf.set_position(0);
        let mut decoder = image_webp::WebPDecoder::new(buf)?;
        assert_eq!(decoder.num_frames(), 10);
        assert_eq!(decoder.dimensions(), (160, 160));
        let mut rgba = vec![0; 160 * 160 * 4];
        for _ in 0..10 {
            assert_eq!(decoder.read_frame(&mut rgba)?, 250);
            assert!(rgba.as_chunks::<4>().0.contains(&[255; 4]));
            assert!(rgba.as_chunks::<4>().0.contains(&[0; 4]));
        }
        Ok(())
    }
}
