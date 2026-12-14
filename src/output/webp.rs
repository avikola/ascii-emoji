//! Looping WebP export. image-webp supplies the lossless image codec.
//! The container wraps each complete image in a no-blend animation frame.
use crate::{Frame, Mesh, renderer};
use anyhow::{Context, Result, ensure};
use font8x8::{BASIC_FONTS, UnicodeFonts};
use image_webp::{ColorType, WebPEncoder};
use std::{
    f32::consts::TAU,
    ffi::OsStr,
    fs::{self, File},
    hash::{BuildHasher, RandomState},
    io::{self, BufWriter, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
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

const MAX_TEMP_ATTEMPTS: usize = 64;

struct TempFile {
    path: PathBuf,
}

impl TempFile {
    fn publish(self, destination: &Path) -> Result<()> {
        fs::hard_link(&self.path, destination)
            .with_context(|| format!("cannot create {}", destination.display()))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn ensure_destination_absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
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

fn next_temp_name(attempt: usize) -> String {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let seq = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let nonce = RandomState::new().hash_one((std::process::id(), seq, attempt));
    format!(".ascii-emoji-{}-{seq}-{nonce:016x}.tmp", std::process::id())
}

fn matches_destination_name(destination_name: Option<&OsStr>, candidate_name: &str) -> bool {
    destination_name.is_some_and(|dst| {
        dst == OsStr::new(candidate_name)
            || dst
                .to_str()
                .is_some_and(|dst| dst.eq_ignore_ascii_case(candidate_name))
    })
}

fn create_temp_file_with<F>(
    dir: &Path,
    destination_name: Option<&OsStr>,
    attempts: usize,
    mut next_name: F,
) -> io::Result<(TempFile, File)>
where
    F: FnMut(usize) -> String,
{
    let mut last_collision = None;
    for attempt in 0..attempts {
        let name = next_name(attempt);
        if matches_destination_name(destination_name, &name) {
            continue;
        }
        let candidate = dir.join(name);
        match File::create_new(&candidate) {
            Ok(file) => return Ok((TempFile { path: candidate }, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                last_collision = Some(err);
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_collision.unwrap_or_else(|| {
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            "unable to allocate unique temporary file",
        )
    }))
}

fn export_with<W, N>(path: &Path, attempts: usize, next_name: N, write: W) -> Result<()>
where
    W: FnOnce(&mut BufWriter<File>) -> Result<()>,
    N: FnMut(usize) -> String,
{
    ensure_destination_absent(path)?;
    let dir = destination_dir(path)?;
    let (temp, file) = create_temp_file_with(dir, path.file_name(), attempts, next_name)
        .with_context(|| format!("cannot create {}", path.display()))?;
    {
        let mut writer = BufWriter::new(file);
        write(&mut writer)?;
        writer
            .flush()
            .with_context(|| format!("cannot write {}", path.display()))?;
        let file = writer
            .into_inner()
            .map_err(|err| err.into_error())
            .with_context(|| format!("cannot write {}", path.display()))?;
        file.sync_all()
            .with_context(|| format!("cannot sync {}", path.display()))?;
    }
    temp.publish(path)
}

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
    export_with(path, MAX_TEMP_ATTEMPTS, next_temp_name, |out| {
        animation(out, meshes, width, fps, speed, paint, style)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;
    use std::{
        ffi::OsString,
        io::Cursor,
        sync::{Barrier, atomic::AtomicUsize},
        thread,
    };

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Result<Self> {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nonce = RandomState::new().hash_one((std::process::id(), id, label));
            let path = std::env::temp_dir().join(format!(
                "ascii-emoji-{label}-{}-{id}-{nonce:016x}",
                std::process::id()
            ));
            fs::create_dir_all(&path)?;
            Ok(Self(path))
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn list_entries(dir: &Path) -> Result<Vec<OsString>> {
        let mut names = fs::read_dir(dir)?
            .map(|entry| entry.map(|e| e.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    }

    fn root_io_kind(err: &anyhow::Error) -> Option<io::ErrorKind> {
        err.root_cause()
            .downcast_ref::<io::Error>()
            .map(io::Error::kind)
    }

    fn test_paint() -> Paint {
        Paint {
            ink: 255,
            spacing: 0,
        }
    }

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
            test_paint(),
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

    #[test]
    fn destination_dir_handles_relative_and_invalid_paths() -> Result<()> {
        assert_eq!(destination_dir(Path::new("out.webp"))?, Path::new("."));
        assert_eq!(destination_dir(Path::new("./out.webp"))?, Path::new("."));
        assert_eq!(
            destination_dir(Path::new("nested/out.webp"))?,
            Path::new("nested")
        );
        assert_eq!(destination_dir(Path::new("../out.webp"))?, Path::new(".."));

        let mut invalid = vec!["", ".", "..", "nested/", "nested/.", "nested/.."];
        if cfg!(windows) {
            invalid.extend(["nested\\", "nested\\."]);
        }
        for path in invalid {
            let err = destination_dir(Path::new(path)).unwrap_err();
            assert_eq!(
                root_io_kind(&err),
                Some(io::ErrorKind::InvalidInput),
                "{path}"
            );
        }
        Ok(())
    }

    #[test]
    fn export_failure_leaves_no_partial_or_temp_files_and_allows_retry() -> Result<()> {
        let dir = TestDir::new("partial-failure")?;
        let dest = dir.path().join("out.webp");

        let err = export_with(&dest, MAX_TEMP_ATTEMPTS, next_temp_name, |out| {
            out.write_all(b"RIFF\0\0\0\0WEBPVP8X")?;
            out.flush()?;
            Err(anyhow!("simulated export failure"))
        })
        .unwrap_err();
        assert!(err.to_string().contains("simulated export failure"));
        assert!(!dest.exists());
        assert!(list_entries(dir.path())?.is_empty());

        let mesh = crate::prepare("\u{1f525}", 0.45)?;
        export(
            &[mesh],
            &dest,
            20,
            4,
            4.,
            test_paint(),
            renderer::Style::default(),
        )?;
        assert_eq!(list_entries(dir.path())?, vec![OsString::from("out.webp")]);
        let decoder = image_webp::WebPDecoder::new(Cursor::new(fs::read(&dest)?))?;
        assert_eq!(decoder.dimensions(), (160, 160));
        Ok(())
    }

    #[test]
    fn export_invalid_meshes_cleans_up_and_allows_retry() -> Result<()> {
        let dir = TestDir::new("invalid-meshes")?;
        let dest = dir.path().join("out.webp");

        let err = export(
            &[],
            &dest,
            20,
            4,
            4.,
            test_paint(),
            renderer::Style::default(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("expected 1 to 64 emoji"));
        assert!(!dest.exists());
        assert!(list_entries(dir.path())?.is_empty());

        let mesh = crate::prepare("\u{1f525}", 0.45)?;
        export(
            &[mesh],
            &dest,
            20,
            4,
            4.,
            test_paint(),
            renderer::Style::default(),
        )?;
        assert_eq!(list_entries(dir.path())?, vec![OsString::from("out.webp")]);
        let decoder = image_webp::WebPDecoder::new(Cursor::new(fs::read(&dest)?))?;
        assert_eq!(decoder.dimensions(), (160, 160));
        Ok(())
    }

    #[test]
    fn export_does_not_clobber_existing_destination_or_leave_temp_files() -> Result<()> {
        let dir = TestDir::new("existing-dest")?;
        let mesh = crate::prepare("\u{1f525}", 0.45)?;

        let existing_file = dir.path().join("existing.webp");
        fs::write(&existing_file, b"sentinel")?;
        let err = export(
            &[mesh],
            &existing_file,
            20,
            4,
            4.,
            test_paint(),
            renderer::Style::default(),
        )
        .unwrap_err();
        assert_eq!(root_io_kind(&err), Some(io::ErrorKind::AlreadyExists));
        assert_eq!(fs::read(&existing_file)?, b"sentinel");

        let existing_dir = dir.path().join("subdir.webp");
        fs::create_dir(&existing_dir)?;
        let err = export_with(&existing_dir, MAX_TEMP_ATTEMPTS, next_temp_name, |_| {
            panic!("writer must not run when destination exists")
        })
        .unwrap_err();
        assert_eq!(root_io_kind(&err), Some(io::ErrorKind::AlreadyExists));
        assert!(existing_dir.is_dir());

        #[cfg(unix)]
        {
            let broken_link = dir.path().join("dangling.webp");
            let missing_target = dir.path().join("missing-target.webp");
            std::os::unix::fs::symlink(&missing_target, &broken_link)?;
            let err = export_with(&broken_link, MAX_TEMP_ATTEMPTS, next_temp_name, |_| {
                panic!("writer must not run when destination symlink exists")
            })
            .unwrap_err();
            assert_eq!(root_io_kind(&err), Some(io::ErrorKind::AlreadyExists));
            assert!(!missing_target.exists());
            assert!(fs::symlink_metadata(&broken_link).is_ok());
            assert_eq!(
                list_entries(dir.path())?,
                vec![
                    OsString::from("dangling.webp"),
                    OsString::from("existing.webp"),
                    OsString::from("subdir.webp"),
                ]
            );
        }

        #[cfg(not(unix))]
        assert_eq!(
            list_entries(dir.path())?,
            vec![
                OsString::from("existing.webp"),
                OsString::from("subdir.webp"),
            ]
        );
        Ok(())
    }

    #[test]
    fn publish_race_preserves_winner_and_cleans_up_temp_file() -> Result<()> {
        let dir = TestDir::new("publish-race")?;
        let dest = dir.path().join("raced.webp");

        let err = export_with(&dest, MAX_TEMP_ATTEMPTS, next_temp_name, |out| {
            out.write_all(b"loser-payload")?;
            fs::write(&dest, b"winner-payload")?;
            Ok(())
        })
        .unwrap_err();
        assert_eq!(root_io_kind(&err), Some(io::ErrorKind::AlreadyExists));
        assert_eq!(fs::read(&dest)?, b"winner-payload");
        assert_eq!(
            list_entries(dir.path())?,
            vec![OsString::from("raced.webp")]
        );
        Ok(())
    }

    #[test]
    fn temp_file_creation_retries_on_collision_and_skips_destination_name() -> Result<()> {
        let dir = TestDir::new("temp-retry")?;
        let dest = dir.path().join("out.webp");
        let collide0 = dir.path().join("collide-0.tmp");
        let collide1 = dir.path().join("collide-1.tmp");
        fs::write(&collide0, b"keep-0")?;
        fs::write(&collide1, b"keep-1")?;

        let candidates = ["collide-0.tmp", "OUT.WEBP", "collide-1.tmp", "free.tmp"];
        let calls = AtomicUsize::new(0);
        export_with(
            &dest,
            candidates.len(),
            |attempt| {
                calls.fetch_add(1, Ordering::Relaxed);
                candidates[attempt].to_owned()
            },
            |out| {
                out.write_all(b"published")?;
                Ok(())
            },
        )?;

        assert_eq!(calls.load(Ordering::Relaxed), 4);
        assert_eq!(fs::read(&dest)?, b"published");
        assert_eq!(fs::read(&collide0)?, b"keep-0");
        assert_eq!(fs::read(&collide1)?, b"keep-1");
        assert_eq!(
            list_entries(dir.path())?,
            vec![
                OsString::from("collide-0.tmp"),
                OsString::from("collide-1.tmp"),
                OsString::from("out.webp"),
            ]
        );
        Ok(())
    }

    #[test]
    fn temp_file_creation_stops_on_exhaustion_or_non_collision_error() -> Result<()> {
        let dir = TestDir::new("temp-errors")?;
        let dest = dir.path().join("out.webp");
        let taken = dir.path().join("taken.tmp");
        fs::write(&taken, b"occupied")?;

        let attempts = AtomicUsize::new(0);
        let err = export_with(
            &dest,
            3,
            |_| {
                attempts.fetch_add(1, Ordering::Relaxed);
                "taken.tmp".to_owned()
            },
            |_| unreachable!(),
        )
        .unwrap_err();
        assert_eq!(attempts.load(Ordering::Relaxed), 3);
        assert_eq!(root_io_kind(&err), Some(io::ErrorKind::AlreadyExists));
        assert!(!dest.exists());
        assert_eq!(fs::read(&taken)?, b"occupied");

        let missing_dest = dir.path().join("missing").join("out.webp");
        let attempts = AtomicUsize::new(0);
        let err = export_with(
            &missing_dest,
            5,
            |attempt| {
                attempts.fetch_add(1, Ordering::Relaxed);
                format!("tmp-{attempt}.tmp")
            },
            |_| unreachable!(),
        )
        .unwrap_err();
        assert_eq!(attempts.load(Ordering::Relaxed), 1);
        assert_eq!(root_io_kind(&err), Some(io::ErrorKind::NotFound));
        Ok(())
    }

    #[test]
    fn concurrent_exports_race_without_clobber_or_leaked_temps() -> Result<()> {
        let dir = TestDir::new("concurrent-race")?;
        let dest = dir.path().join("shared.webp");
        let mesh = crate::prepare("\u{1f525}", 0.45)?;
        let workers = 4;
        let barrier = Barrier::new(workers);

        let results: Vec<Result<()>> = thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    let mesh = &mesh;
                    let dest = &dest;
                    let barrier = &barrier;
                    scope.spawn(move || {
                        barrier.wait();
                        export(
                            std::slice::from_ref(mesh),
                            dest,
                            20,
                            4,
                            4.,
                            test_paint(),
                            renderer::Style::default(),
                        )
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        let successes = results.iter().filter(|r| r.is_ok()).count();
        assert_eq!(successes, 1);
        for err in results.iter().filter_map(|r| r.as_ref().err()) {
            assert_eq!(root_io_kind(err), Some(io::ErrorKind::AlreadyExists));
        }

        assert_eq!(
            list_entries(dir.path())?,
            vec![OsString::from("shared.webp")]
        );
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(fs::read(&dest)?))?;
        assert_eq!(decoder.dimensions(), (160, 160));
        assert!(decoder.num_frames() > 0);
        let mut rgba = vec![0; 160 * 160 * 4];
        for _ in 0..decoder.num_frames() {
            assert!(decoder.read_frame(&mut rgba)? > 0);
        }
        Ok(())
    }
}
