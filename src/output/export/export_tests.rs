use super::*;
use anyhow::anyhow;
use std::{
    ffi::OsString,
    fs,
    io::{self, Cursor},
    sync::Barrier,
    thread,
};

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
fn export_failure_leaves_no_partial_or_temp_files_and_allows_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dest = dir.path().join("out.webp");

    let err = export_with(&dest, |out| {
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
    let dir = tempfile::tempdir()?;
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
    let dir = tempfile::tempdir()?;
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
    let err = export_with(&existing_dir, |_| {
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
        let err = export_with(&broken_link, |_| {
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

#[cfg(unix)]
#[test]
fn export_respects_normal_file_creation_permissions() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir()?;
    let reference = File::create_new(dir.path().join("reference"))?;
    let dest = dir.path().join("out.webp");
    export_with(&dest, |out| Ok(out.write_all(b"complete")?))?;
    assert_eq!(
        fs::metadata(dest)?.permissions().mode() & 0o777,
        reference.metadata()?.permissions().mode() & 0o777
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn publish_in_long_windows_directory() -> Result<()> {
    let root = tempfile::tempdir()?;
    let dir = root.path().join("a".repeat(140)).join("b".repeat(140));
    fs::create_dir_all(&dir)?;
    let dest = dir.join("out.webp");
    export_with(&dest, |out| Ok(out.write_all(b"complete")?))?;
    assert_eq!(fs::read(&dest)?, b"complete");
    assert_eq!(list_entries(&dir)?, vec![OsString::from("out.webp")]);
    Ok(())
}

#[test]
fn publish_race_preserves_winner_and_cleans_up_temp_file() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dest = dir.path().join("raced.webp");

    let err = export_with(&dest, |out| {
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
fn concurrent_exports_race_without_clobber_or_leaked_temps() -> Result<()> {
    let dir = tempfile::tempdir()?;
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

#[test]
fn glyphs_take_their_cell_colour() {
    let frame = crate::Frame {
        width: 2,
        height: 1,
        cells: b"#M".to_vec(),
        colors: Some(vec![[255, 0, 0], [0, 0, 255]]),
    };
    let rgba = super::pixels(&frame, test_paint());
    let lit: std::collections::BTreeSet<_> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] != 0)
        .copied()
        .collect();
    assert_eq!(lit, [[0, 0, 255, 255], [255, 0, 0, 255]].into());
}
