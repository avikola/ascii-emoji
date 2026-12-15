use super::*;
use anyhow::Context;
use crossterm_winapi::{Console, Handle, InputRecord};
use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
};
use windows_sys::Win32::UI::Controls::Dialogs::*;

// Read key-down records directly so Esc is never buffered by the console line
// editor. A key-up can arrive between the two UTF-16 units of a pasted emoji.
pub(super) fn edit(menu: &mut Menu, size: (u16, u16)) -> Result<bool> {
    let console = Console::from(Handle::current_in_handle()?);
    let mut high = None;
    loop {
        while console.number_of_console_input_events()? == 0 {
            std::thread::sleep(Duration::from_millis(16));
            if terminal::size()? != size && high.is_none() {
                return Ok(false);
            }
        }
        let record = match console.read_single_input_event()? {
            InputRecord::KeyEvent(k) if k.key_down => k,
            InputRecord::WindowBufferSizeEvent(_) if high.is_none() => return Ok(false),
            _ => continue,
        };
        let key = match (record.virtual_key_code, record.u_char) {
            (0x1b, _) | (_, 27) => KeyCode::Esc.into(),
            (13, _) | (_, 13) => KeyCode::Enter.into(),
            (8, _) | (_, 8) => KeyCode::Backspace.into(),
            (_, 3) => KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            (_, 21) => KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
            (_, 0) => continue,
            (_, u @ 0xd800..=0xdbff) => {
                high = Some(u);
                continue;
            }
            (_, u) => {
                let Some(c) = decode_unit(high, u) else {
                    high = None;
                    continue;
                };
                KeyCode::Char(c).into()
            }
        };
        let repeat = if matches!(key.code, KeyCode::Backspace | KeyCode::Char(_)) {
            record.repeat_count.max(1)
        } else {
            1
        };
        for _ in 0..repeat {
            if menu.dispatch(key) {
                return Ok(true);
            }
            if menu.edit.is_none() || !menu.message.is_empty() {
                break;
            }
        }
        return Ok(false);
    }
}

fn decode_unit(high: Option<u16>, u: u16) -> Option<char> {
    if (0xdc00..=0xdfff).contains(&u) {
        char::decode_utf16([high?, u]).next()?.ok()
    } else {
        char::from_u32(u.into())
    }
}
#[test]
fn recover_after_incomplete_surrogate() {
    assert_eq!(decode_unit(Some(0xd83d), 65), Some('A'));
    assert_eq!(decode_unit(Some(0xd83d), 0xdd25), Some('🔥'));
    assert_eq!(decode_unit(None, 0xdd25), None);
}
pub(super) fn browse(menu: &mut Menu) -> Result<()> {
    let mut buffer = vec![0u16; 32768];
    let path = menu.export_path()?;
    let name = path
        .file_name()
        .context("Missing filename")?
        .encode_wide()
        .collect::<Vec<_>>();
    let folder = path.parent().filter(|dir| dir.is_dir()).map(|dir| {
        dir.as_os_str()
            .encode_wide()
            .map(|u| if u == 47 { 92 } else { u })
            .chain([0])
            .collect::<Vec<_>>()
    });
    ensure!(name.len() < buffer.len(), "Path too long");
    buffer[..name.len()].copy_from_slice(&name);
    let ext = menu.extension();
    let filter = format!("{ext} (*.{ext})\0*.{ext}\0\0")
        .encode_utf16()
        .collect::<Vec<_>>();
    let suffix = format!("{ext}\0").encode_utf16().collect::<Vec<_>>();
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFile: buffer.as_mut_ptr(),
        lpstrInitialDir: folder.as_ref().map_or(std::ptr::null(), |dir| dir.as_ptr()),
        nMaxFile: buffer.len() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrDefExt: suffix.as_ptr(),
        Flags: OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_EXPLORER | OFN_NOREADONLYRETURN,
        ..Default::default()
    };
    // SAFETY: The dialog is synchronous. The zero-terminated strings and writable
    // buffer stay live throughout the call and nMaxFile counts UTF-16 units.
    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        // SAFETY: Reads the error code from the preceding dialog on this thread.
        let error = unsafe { CommDlgExtendedError() };
        ensure!(error == 0, "Cannot open Save As (Windows error {error})");
        return Ok(());
    }
    let end = buffer
        .iter()
        .position(|&c| c == 0)
        .context("Invalid path")?;
    let path = OsString::from_wide(&buffer[..end]);
    ensure!(
        Path::new(&path)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext)),
        "Choose a .{ext} file"
    );
    menu.filename = path.into();
    Ok(())
}
