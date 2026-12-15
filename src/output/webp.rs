//! Looping WebP export. image-webp supplies the lossless image codec.
//! The container wraps each complete image in a no-blend animation frame.
mod video;
use crate::{Frame, Mesh, renderer};
use anyhow::{Context, Result, ensure};
use font8x8::{BASIC_FONTS, UnicodeFonts};
use image_webp::{ColorType, WebPEncoder};
use std::{
    f64::consts::PI,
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

fn encode_animation(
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
        Ok((0, frame, ms(i + 1) - ms(i)))
    });
    if format == ExportFormat::Mp4 {
        video::encode(out, settings, frames)?;
    } else {
        encode_frames(out, cols, rows, paint, frames, MAX_RIFF_FILE_BYTES)?;
    }
    progress(count, count)
}

// WebP RIFF files hold a 32-bit size starting at byte 8 (max 2^32 - 10),
// so total file size cannot exceed 4 GiB minus 2 bytes.
const MAX_RIFF_FILE_BYTES: u64 = (1 << 32) - 2;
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

fn encode_frames(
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

#[cfg(test)]
mod tests {
    use super::*;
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
