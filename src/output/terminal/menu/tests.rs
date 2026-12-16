use super::*;
use KeyCode::{Backspace, Char, Down, Enter, Esc, Left, Right};

fn press(m: &mut Menu, code: KeyCode) -> Result<bool> {
    m.key(KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn edit_sequence_without_losing_a_valid_preview() -> Result<()> {
    let mut m = Menu::new()?;
    press(&mut m, Enter)?;
    m.input("👩🏾‍💻🇨🇦");
    press(&mut m, Backspace)?;
    assert_eq!(m.edit.as_deref(), Some("👩🏾‍💻"));
    m.input(" 💀");
    press(&mut m, Enter)?;
    assert_eq!(m.meshes.len(), 2);
    assert!(m.flat);
    for invalid in ["".to_string(), "invalid".to_string(), "🔥".repeat(65)] {
        press(&mut m, Enter)?;
        m.input(&invalid);
        assert!(press(&mut m, Enter).is_err());
        assert_eq!(m.meshes.len(), 2);
        assert!(!press(&mut m, Esc)?);
        assert_eq!(m.emoji, "👩🏾‍💻 💀");
    }
    Ok(())
}

#[test]
fn settings_and_fullscreen_share_the_preview() -> Result<()> {
    let mut m = Menu::new()?;
    for _ in 0..7 {
        press(&mut m, Down)?;
        press(&mut m, Right)?;
    }
    let a = m.animation();
    assert!(a.style.flat && a.style.color);
    assert_eq!(a.cols, 44);
    assert!(matches!(a.style.shading, Shading::Three));
    assert_eq!((a.style.contrast, a.speed, a.fps), (2.25, 1.25, 30));
    press(&mut m, Char('f'))?;
    press(&mut m, Left)?;
    assert!(m.page == Page::Fullscreen && m.paused && m.angle < 0.);
    assert!(!press(&mut m, Esc)?);
    assert!(m.page != Page::Fullscreen);
    m.reset();
    assert_eq!(m.animation().cols, 44);
    assert!(press(&mut m, Char('q'))?);
    Ok(())
}

#[test]
fn canceled_export_is_retryable() -> Result<()> {
    let mut m = Menu::new()?;
    press(&mut m, Char('e'))?;
    press(&mut m, Enter)?;
    m.input("my spin");
    press(&mut m, Enter)?;
    assert_eq!(m.filename, Path::new("my spin.webp"));
    press(&mut m, Down)?;
    press(&mut m, Right)?;
    press(&mut m, Down)?;
    press(&mut m, Right)?;
    let a = m.animation();
    assert!(m.format == ExportFormat::Mp4);
    assert_eq!((a.paint.ink, a.paint.spacing), (0, 0));
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(&m.filename);
    let err = a
        .save(&m.meshes, &path, |n, _| {
            ensure!(n < 2, "cancel");
            Ok(())
        })
        .unwrap_err();
    assert_eq!(err.to_string(), "cancel");
    assert_eq!(std::fs::read_dir(dir.path())?.count(), 0);
    let mut done = 0;
    a.save(&m.meshes, &path, |n, total| {
        done = n * 100 / total;
        Ok(())
    })?;
    assert_eq!(done, 100);
    assert!(path.exists());
    assert!(a.save(&m.meshes, &path, |_, _| Ok(())).is_err());
    assert!(!press(&mut m, Esc)?);
    assert!(m.page != Page::Export);
    Ok(())
}

#[test]
fn folder_uses_available_filename() -> Result<()> {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("ascii-emoji.webp"), b"original")?;
    let mut m = Menu::new()?;
    m.open_export();
    for suffix in ["", "/"] {
        press(&mut m, Enter)?;
        m.input(&format!("{}{suffix}", dir.path().display()));
        press(&mut m, Enter)?;
        assert_eq!(m.export_path()?, dir.path().join("ascii-emoji-2.webp"));
    }
    press(&mut m, Enter)?;
    m.input("renamed");
    press(&mut m, Enter)?;
    assert_eq!(m.export_path()?, dir.path().join("renamed.webp"));
    press(&mut m, Enter)?;
    m.input(&format!("{}/missing/", dir.path().display()));
    assert!(press(&mut m, Enter).is_err());
    Ok(())
}

#[test]
fn clear_dismisses_invalid_input_feedback() -> Result<()> {
    let mut m = Menu::new()?;
    press(&mut m, Enter)?;
    m.input("invalid");
    assert!(!m.dispatch(Enter.into()));
    assert!(!m.message.is_empty());
    assert!(!m.dispatch(KeyEvent::new(Char('u'), KeyModifiers::CONTROL)));
    assert!(m.message.is_empty());
    assert_eq!(m.edit.as_deref(), Some(""));
    Ok(())
}

#[test]
fn shortcuts_ignore_case_but_filename_preserves_it() -> Result<()> {
    let mut m = Menu::new()?;
    press(&mut m, Char('F'))?;
    assert!(m.page == Page::Fullscreen);
    press(&mut m, Char('F'))?;
    press(&mut m, Char('E'))?;
    assert!(m.page == Page::Export);
    press(&mut m, Enter)?;
    for c in "EFSQ".chars() {
        press(&mut m, Char(c))?;
    }
    press(&mut m, Enter)?;
    assert_eq!(m.filename, Path::new("EFSQ.webp"));
    let dir = tempfile::tempdir()?;
    m.filename = dir.path().join("existing.webp");
    std::fs::write(&m.filename, b"existing")?;
    assert!(press(&mut m, Char('S')).is_err());
    assert_eq!(std::fs::read(&m.filename)?, b"existing");
    press(&mut m, Esc)?;
    assert!(press(&mut m, Char('Q'))?);
    Ok(())
}

#[test]
fn escape_discards_filename_edits_and_keeps_export_open() -> Result<()> {
    let mut m = Menu::new()?;
    m.open_export();
    let original = m.filename.clone();
    for input in ["", "new file"] {
        press(&mut m, Enter)?;
        m.input(input);
        assert!(!press(&mut m, Esc)?);
        assert!(m.page == Page::Export && m.edit.is_none());
        assert_eq!(m.filename, original);
    }
    Ok(())
}

#[test]
fn invalid_paste_does_not_start_an_edit() -> Result<()> {
    let mut m = Menu::new()?;
    for invalid in ["🔥\n".to_owned(), "x".repeat(4097)] {
        m.input(&invalid);
        assert!(m.edit.is_none());
        assert!(!m.message.is_empty());
    }
    Ok(())
}
