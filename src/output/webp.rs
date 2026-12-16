//! Looping WebP export. image-webp supplies the lossless image codec.
//! The container wraps each complete image in a no-blend animation frame.
use super::export::pixels;
pub use super::export::{Paint, export};
use crate::Frame;
use anyhow::{Context, Result, ensure};
use image_webp::{ColorType, WebPEncoder};
use std::io::{Seek, SeekFrom, Write};
fn u24(n: u32) -> [u8; 3] {
    let [a, b, c, _] = n.to_le_bytes();
    [a, b, c]
}

// WebP RIFF files hold a 32-bit size starting at byte 8 (max 2^32 - 10),
// so total file size cannot exceed 4 GiB minus 2 bytes.
pub(super) const MAX_RIFF_FILE_BYTES: u64 = (1 << 32) - 2;
const RIFF_HEADER_BYTES: u64 = 12;
const VP8X_CHUNK_BYTES: u64 = 18;
const ANIM_CHUNK_BYTES: u64 = 14;
const WEBP_HEADER_BYTES: u64 = RIFF_HEADER_BYTES + VP8X_CHUNK_BYTES + ANIM_CHUNK_BYTES;
const ANMF_HEADER_BYTES: u64 = 8;
const ANMF_FRAME_BYTES: u64 = 16;
const RIFF_SIZE_LIMIT_ERROR: &str = "WebP output exceeds maximum RIFF file size (4 GiB - 2 bytes); try reducing width, spacing, or fps";

fn anmf_chunk_sizes(chunk_len: u64) -> Option<(u32, u64)> {
    let payload_len = ANMF_FRAME_BYTES.checked_add(chunk_len)?;
    let payload_u32 = u32::try_from(payload_len).ok()?;
    let pad = payload_len & 1;
    let total_chunk_bytes = ANMF_HEADER_BYTES
        .checked_add(payload_len)?
        .checked_add(pad)?;
    Some((payload_u32, total_chunk_bytes))
}

fn checked_frame_write_size(
    current_total_bytes: u64,
    chunk_len: u64,
    max_file_bytes: u64,
) -> Result<(u32, u64)> {
    anmf_chunk_sizes(chunk_len)
        .and_then(|(payload, chunk_total)| {
            let total = current_total_bytes.checked_add(chunk_total)?;
            (total <= max_file_bytes).then_some((payload, total))
        })
        .context(RIFF_SIZE_LIMIT_ERROR)
}

/// Encode a sequence of horizontal updates as a single, synchronized loop.
/// The first frame fills the canvas. Later updates replace a region at the
/// given column, including transparent pixels, for the supplied duration in ms.
pub fn strip(
    out: impl Write + Seek,
    cols: usize,
    rows: usize,
    paint: Paint,
    frames: impl IntoIterator<Item = (usize, Frame, u32)>,
) -> Result<()> {
    strip_with_limit(out, cols, rows, paint, frames, MAX_RIFF_FILE_BYTES)
}

fn strip_with_limit(
    out: impl Write + Seek,
    cols: usize,
    rows: usize,
    paint: Paint,
    frames: impl IntoIterator<Item = (usize, Frame, u32)>,
    max_file_bytes: u64,
) -> Result<()> {
    encode_frames(
        out,
        cols,
        rows,
        paint,
        frames.into_iter().map(Ok),
        max_file_bytes,
    )
}

pub(super) fn encode_frames(
    mut out: impl Write + Seek,
    cols: usize,
    rows: usize,
    paint: Paint,
    frames: impl IntoIterator<Item = Result<(usize, Frame, u32)>>,
    max_file_bytes: u64,
) -> Result<()> {
    ensure!(
        (1..=2048).contains(&cols) && (1..=1024).contains(&rows),
        "invalid canvas size"
    );
    let cell = paint.cell() as u32;
    let (w, h) = (cols as u32 * cell, rows as u32 * 2 * cell);
    ensure!(w <= 16383 && h <= 16383, "WebP dimensions too large");
    ensure!(WEBP_HEADER_BYTES <= max_file_bytes, RIFF_SIZE_LIMIT_ERROR);
    // Extended WebP with alpha and animation, transparent background, infinite loop.
    out.write_all(b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x12\0\0\0")?;
    out.write_all(&u24(w - 1))?;
    out.write_all(&u24(h - 1))?;
    out.write_all(b"ANIM\x06\0\0\0\0\0\0\0\0\0")?;
    let mut total_bytes = WEBP_HEADER_BYTES;
    let mut encoded = Vec::new();
    let mut first = true;
    for item in frames {
        let (col, frame, delay) = item?;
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
        let chunk_len = u64::try_from(chunk.len())?;
        let (anmf_payload_len, next_total_bytes) =
            checked_frame_write_size(total_bytes, chunk_len, max_file_bytes)?;
        out.write_all(b"ANMF")?;
        out.write_all(&anmf_payload_len.to_le_bytes())?;
        // WebP frame offsets are in pairs of pixels.
        out.write_all(&u24(col as u32 * (cell / 2)))?;
        out.write_all(&[0; 3])?;
        out.write_all(&u24(w - 1))?;
        out.write_all(&u24(h - 1))?;
        out.write_all(&u24(delay))?;
        out.write_all(&[2])?;
        out.write_all(chunk)?;
        if anmf_payload_len & 1 != 0 {
            out.write_all(&[0])?;
        }
        total_bytes = next_total_bytes;
    }
    ensure!(!first, "empty animation");
    let len = u32::try_from(total_bytes - 8)?;
    out.seek(SeekFrom::Start(4))?;
    out.write_all(&len.to_le_bytes())?;
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        output::export::{Animation, ExportFormat, encode_animation},
        renderer,
    };
    use std::io::Cursor;
    #[test]
    fn decode_animation() -> Result<()> {
        let mesh = crate::prepare("\u{1f525}", 0.45)?;
        let mut buf = Cursor::new(Vec::new());
        encode_animation(
            &mut buf,
            &[mesh],
            &Animation {
                cols: 20,
                fps: 4,
                speed: 2.,
                paint: Paint {
                    ink: 255,
                    spacing: 0,
                },
                style: renderer::Style::default(),
            },
            |_, _| Ok(()),
            ExportFormat::Webp,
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

    struct CountingCursor {
        inner: Cursor<Vec<u8>>,
        seeks: usize,
        flushes: usize,
    }

    impl CountingCursor {
        fn new() -> Self {
            Self {
                inner: Cursor::new(Vec::new()),
                seeks: 0,
                flushes: 0,
            }
        }
    }

    impl Write for CountingCursor {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.inner.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.flushes += 1;
            self.inner.flush()
        }
    }

    impl Seek for CountingCursor {
        fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
            self.seeks += 1;
            self.inner.seek(pos)
        }
    }

    fn sample_frame(cols: usize, rows: usize, fill: u8) -> Frame {
        Frame {
            width: cols,
            height: rows,
            cells: vec![fill; cols * rows],
            colors: None,
        }
    }

    fn assert_actionable_limit_error(err: &anyhow::Error) {
        let msg = err.to_string();
        assert!(msg.contains("width"), "missing width guidance: {msg}");
        assert!(msg.contains("spacing"), "missing spacing guidance: {msg}");
        assert!(msg.contains("fps"), "missing fps guidance: {msg}");
    }

    #[test]
    fn riff_size_limit_arithmetic_boundaries() -> Result<()> {
        assert_eq!(MAX_RIFF_FILE_BYTES, 4_294_967_294);
        assert_eq!(MAX_RIFF_FILE_BYTES - 8, (1u64 << 32) - 10);

        // Even chunk fitting at exact 4 GiB - 2 byte boundary.
        let (payload, total) =
            checked_frame_write_size(MAX_RIFF_FILE_BYTES - 124, 100, MAX_RIFF_FILE_BYTES)?;
        assert_eq!(payload, 116);
        assert_eq!(total, MAX_RIFF_FILE_BYTES);

        // Odd chunk including 1-byte RIFF padding fitting at exact boundary.
        let (payload, total) =
            checked_frame_write_size(MAX_RIFF_FILE_BYTES - 124, 99, MAX_RIFF_FILE_BYTES)?;
        assert_eq!(payload, 115);
        assert_eq!(total, MAX_RIFF_FILE_BYTES);

        // Exceeding 4 GiB - 2 bytes by 1 or 2 bytes fails even though (total - 8) fits in u32.
        for current in [MAX_RIFF_FILE_BYTES - 123, MAX_RIFF_FILE_BYTES - 122] {
            let err = checked_frame_write_size(current, 100, MAX_RIFF_FILE_BYTES).unwrap_err();
            assert_actionable_limit_error(&err);
        }

        // Odd chunk padding pushes unpadded 1123 bytes to 1124 bytes.
        let err = checked_frame_write_size(1000, 99, 1123).unwrap_err();
        assert_actionable_limit_error(&err);
        assert_eq!(checked_frame_write_size(1000, 99, 1124)?, (115, 1124));

        // u32 payload and u64 total overflows fail without panicking.
        for (current, chunk_len) in [
            (WEBP_HEADER_BYTES, u64::from(u32::MAX)),
            (WEBP_HEADER_BYTES, u64::MAX),
            (u64::MAX - 10, 20),
        ] {
            let err =
                checked_frame_write_size(current, chunk_len, MAX_RIFF_FILE_BYTES).unwrap_err();
            assert_actionable_limit_error(&err);
        }

        Ok(())
    }

    #[test]
    fn strip_enforces_riff_size_limit_before_writing_frame_without_per_frame_seeks() -> Result<()> {
        let paint = Paint {
            ink: 255,
            spacing: 0,
        };
        let make_frames = || {
            [
                (0, sample_frame(4, 2, b'#'), 100),
                (0, sample_frame(4, 2, b'@'), 100),
                (0, sample_frame(4, 2, b'*'), 100),
            ]
        };

        let mut one = CountingCursor::new();
        strip_with_limit(
            &mut one,
            4,
            2,
            paint,
            [make_frames()[0].clone()],
            MAX_RIFF_FILE_BYTES,
        )?;
        let one_frame_bytes = one.inner.get_ref().len() as u64;
        assert!(one_frame_bytes > WEBP_HEADER_BYTES);
        assert_eq!(one.seeks, 1);
        assert_eq!(one.flushes, 1);

        let mut three = CountingCursor::new();
        strip_with_limit(&mut three, 4, 2, paint, make_frames(), MAX_RIFF_FILE_BYTES)?;
        let three_frame_bytes = three.inner.get_ref().len() as u64;
        assert!(three_frame_bytes > one_frame_bytes);
        // Only the final RIFF header patch seeks and flushes, never per frame.
        assert_eq!(three.seeks, 1);
        assert_eq!(three.flushes, 1);
        let data = three.inner.into_inner();
        assert_eq!(
            u32::from_le_bytes(data[4..8].try_into().unwrap()),
            u32::try_from(three_frame_bytes - 8)?
        );

        // Exact simulated limit succeeds and decodes cleanly.
        let mut exact = CountingCursor::new();
        strip_with_limit(&mut exact, 4, 2, paint, make_frames(), three_frame_bytes)?;
        assert_eq!(exact.inner.get_ref().len() as u64, three_frame_bytes);
        exact.inner.set_position(0);
        let decoder = image_webp::WebPDecoder::new(exact.inner)?;
        assert_eq!(decoder.num_frames(), 3);

        // Limit just below frame 2 stops before writing frame 2, without seeking or flushing.
        let mut two_limit = CountingCursor::new();
        let err = strip_with_limit(&mut two_limit, 4, 2, paint, make_frames(), one_frame_bytes)
            .unwrap_err();
        assert_actionable_limit_error(&err);
        assert_eq!(two_limit.inner.get_ref().len() as u64, one_frame_bytes);
        assert_eq!(two_limit.seeks, 0);
        assert_eq!(two_limit.flushes, 0);

        // Limit below frame 1 stops before writing frame 1.
        let mut first_limit = CountingCursor::new();
        let err = strip_with_limit(
            &mut first_limit,
            4,
            2,
            paint,
            make_frames(),
            one_frame_bytes - 1,
        )
        .unwrap_err();
        assert_actionable_limit_error(&err);
        assert_eq!(first_limit.inner.get_ref().len() as u64, WEBP_HEADER_BYTES);
        assert_eq!(first_limit.seeks, 0);
        assert_eq!(first_limit.flushes, 0);

        // Limit below container header stops before writing any bytes.
        let mut header_limit = CountingCursor::new();
        let err = strip_with_limit(
            &mut header_limit,
            4,
            2,
            paint,
            make_frames(),
            WEBP_HEADER_BYTES - 1,
        )
        .unwrap_err();
        assert_actionable_limit_error(&err);
        assert!(header_limit.inner.get_ref().is_empty());
        assert_eq!(header_limit.seeks, 0);
        assert_eq!(header_limit.flushes, 0);

        Ok(())
    }
}
