use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ascii-emoji"))
}

#[test]
fn pipes_are_plain_ascii() {
    for emoji in ["🔥", "💀", "💯", "😭", "👀", "👩🏾‍💻", "🇨🇦", "🍕", "😂", "🪐"]
    {
        let out = cli().args([emoji, "--width", "45"]).output().unwrap();
        assert!(out.status.success(), "{emoji}");
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.is_ascii() && !text.contains('\x1b'));
        assert_eq!(text.lines().count(), 23);
        assert!(text.lines().all(|s| s.len() <= 45));
        assert!(text.trim().len() > 60);
    }
}
#[test]
fn invalid_input_fails_cleanly() {
    for args in [
        vec!["💀💀"],
        vec!["abc"],
        vec!["💀", "--fps", "0"],
        vec!["💀", "--speed", "NaN"],
        vec!["💀", "--depth", "2"],
        vec!["💀", "--export", "test.gif"],
    ] {
        let out = cli().args(args).output().unwrap();
        assert!(!out.status.success());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("panicked"));
    }
}
#[test]
fn export_does_not_overwrite_existing_files() {
    let path = std::env::temp_dir().join(format!("ascii-emoji-{}.webp", std::process::id()));
    let run = || {
        cli()
            .args([
                "🔥", "--width", "20", "--fps", "4", "--speed", "4", "--theme", "light", "--export",
            ])
            .arg(&path)
            .output()
            .unwrap()
    };
    assert!(run().status.success());
    let before = std::fs::read(&path).unwrap();
    assert!(before.starts_with(b"RIFF"));
    assert!(!run().status.success());
    assert_eq!(before, std::fs::read(&path).unwrap());
    std::fs::remove_file(path).unwrap();
}
