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

fn pixels(frame: &Frame, ink: u8) -> Vec<u8> {
    let stride = frame.width * 8;
    let mut rgba = vec![0; stride * frame.height * 16 * 4];
    for (i, &byte) in frame.cells.iter().enumerate() {
        if byte == b' ' {
            continue;
        }
        let x = (i % frame.width) * 8;
        let y = (i / frame.width) * 16;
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
    mesh: &Mesh,
    cols: usize,
    fps: u16,
    speed: f32,
    ink: u8,
) -> Result<()> {
    let rows = cols.div_ceil(2);

    let count = (5. * fps as f32 / speed).round() as u32;
    let ms = |i: u32| (1000 * i + u32::from(fps) / 2) / u32::from(fps);
    let frames = (0..count).map(|i| {
        let frame = renderer::render(mesh, TAU * i as f32 / count as f32, cols, rows);
        (0, frame, ms(i + 1) - ms(i))
    });
    strip(out, cols, rows, ink, frames)
}

/// Encode a sequence of horizontal updates as a single, synchronized loop.
/// The first frame fills the canvas. Later updates replace a region at the
/// given column, including transparent pixels, for the supplied duration in ms.
pub fn strip(
    mut out: impl Write + Seek,
    cols: usize,
    rows: usize,
    ink: u8,
    frames: impl IntoIterator<Item = (usize, Frame, u32)>,
) -> Result<()> {
    ensure!(
        (1..=2048).contains(&cols) && (1..=1024).contains(&rows),
        "invalid canvas size"
    );
    let (w, h) = ((cols * 8) as u32, (rows * 16) as u32);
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
        let w = frame.width as u32 * 8;
        encoded.clear();
        WebPEncoder::new(&mut encoded).encode(&pixels(&frame, ink), w, h, ColorType::Rgba8)?;
        ensure!(
            encoded.get(12..16) == Some(b"VP8L"),
            "expected a lossless WebP image"
        );
        let chunk = &encoded[12..];
        out.write_all(b"ANMF")?;
        out.write_all(&(16 + chunk.len() as u32).to_le_bytes())?;
        // WebP frame offsets are in pairs of pixels.
        out.write_all(&u24(col as u32 * 4))?;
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

pub fn export(mesh: &Mesh, path: &Path, width: usize, fps: u16, speed: f32, ink: u8) -> Result<()> {
    ensure!(
        (12..=240).contains(&width) && (4..=60).contains(&fps) && (0.25..=4.).contains(&speed),
        "invalid export dimensions or timing"
    );
    let file =
        File::create_new(path).with_context(|| format!("cannot create {}", path.display()))?;
    animation(BufWriter::new(file), mesh, width, fps, speed, ink)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn decode_animation() -> Result<()> {
        let mesh = crate::prepare("\u{1f525}", 0.45)?;
        let mut buf = Cursor::new(Vec::new());
        animation(&mut buf, &mesh, 20, 4, 2., 255)?;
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
