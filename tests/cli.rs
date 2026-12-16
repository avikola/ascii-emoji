use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ascii-emoji"))
}

#[test]
fn pipes_are_plain_ascii() {
    for emoji in ["🔥", "💀", "💯", "😭", "👀", "👩🏾‍💻", "🇨🇦", "🍕", "😂", "🪐"]
    {
        // Requesting colour must not put escape codes into a pipe.
        let out = cli()
            .args([emoji, "--width", "45", "--color"])
            .output()
            .unwrap();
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
        vec!["💀x"],
        vec!["abc"],
        vec!["🔥", "--density", "extreme"],
        vec!["🔥", "--symbols", "12"],
        vec!["🔥", "--symbols", "25", "--shades", "five"],
        vec!["🔥", "--contrast", "NaN"],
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

#[test]
fn handoff_is_edge_on_and_wraps_in_both_directions() {
    use ascii_emoji::{
        prepare,
        renderer::{Shading, Style, sequence, styled},
    };
    use std::f32::consts::PI;
    let meshes = ["🔥", "💯", "👀"].map(|s| prepare(s, 0.45).unwrap());
    for flat in [true, false] {
        let style = Style {
            flat,
            shading: Shading::Textured,
            contrast: 1.35,
            ..Style::default()
        };
        for i in -3_i32..=3 {
            let at = |step: f32| sequence(&meshes, PI * step, 44, 22, style).cells;
            let face = styled(&meshes[i.rem_euclid(3) as usize], 0., 44, 22, style);
            assert_eq!(at(i as f32), face.cells);
            assert!(at(i as f32 + 0.5).iter().all(|&b| b == b' '));
            for delta in [0.45, 0.55] {
                assert!(at(i as f32 + delta).iter().any(|&b| b != b' '));
            }
        }
    }
}

#[test]
fn multi_emoji_export_keeps_joined_characters_and_spacing() {
    use image_webp::WebPDecoder;
    let path =
        std::env::temp_dir().join(format!("ascii-emoji-sequence-{}.webp", std::process::id()));
    let output = cli()
        .args([
            "🔥👩🏾‍💻",
            "🇨🇦",
            "--width",
            "24",
            "--fps",
            "8",
            "--spacing",
            "1",
            "--shades",
            "textured",
            "--export",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(output.status.success());
    let data = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let mut decoder = WebPDecoder::new(std::io::Cursor::new(data)).unwrap();
    assert_eq!(decoder.num_frames(), 60);
    assert_eq!(decoder.dimensions(), (240, 240));
    let mut buf = vec![0; 240 * 240 * 4];
    for i in 0..60 {
        assert_eq!(decoder.read_frame(&mut buf).unwrap(), 125);
        assert_eq!(buf.iter().all(|&b| b == 0), i % 20 == 10);
    }
}

#[test]
fn grid_and_palette_are_independent() {
    let frame = |args: &[&str]| {
        let output = cli().args(["🔥", "--static"]).args(args).output().unwrap();
        assert!(output.status.success(), "{args:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    for (variation, alias) in [
        ("3", "three"),
        ("5", "five"),
        ("11", "full"),
        ("25", "textured"),
    ] {
        let mut previous = 0;
        for density in ["sparse", "low", "medium", "high"] {
            let actual = frame(&["--density", density, "--variation", variation]);
            assert_eq!(actual.lines().count(), 40);
            let count = actual.bytes().filter(|b| !b.is_ascii_whitespace()).count();
            assert!(count > previous);
            previous = count;
            assert_eq!(
                actual,
                frame(&["--density", density, "--width", "80", "--shades", alias])
            );
        }
    }
    assert_eq!(frame(&[]), frame(&["--width", "80", "--symbols", "11"]));
}

#[test]
fn export_supports_relative_paths_and_leaves_no_temp_files() {
    use image_webp::WebPDecoder;
    use std::{ffi::OsString, fs};
    let root = tempfile::tempdir().unwrap();
    let nested = root.path().join("nested");
    fs::create_dir_all(&nested).unwrap();

    let run = |export_arg: &str| {
        cli()
            .current_dir(root.path())
            .args([
                "🔥", "--width", "20", "--fps", "4", "--speed", "4", "--export", export_arg,
            ])
            .output()
            .unwrap()
    };

    let entries = |dir: &std::path::Path| {
        let mut names: Vec<OsString> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        names
    };

    assert!(run("out.webp").status.success());
    let bare_bytes = fs::read(root.path().join("out.webp")).unwrap();
    let decoder = WebPDecoder::new(std::io::Cursor::new(&bare_bytes)).unwrap();
    assert_eq!(decoder.dimensions(), (160, 160));
    assert!(!run("out.webp").status.success());
    assert_eq!(fs::read(root.path().join("out.webp")).unwrap(), bare_bytes);
    assert_eq!(
        entries(root.path()),
        vec![OsString::from("nested"), OsString::from("out.webp")]
    );

    assert!(run("nested/loop.webp").status.success());
    let nested_bytes = fs::read(nested.join("loop.webp")).unwrap();
    let decoder = WebPDecoder::new(std::io::Cursor::new(&nested_bytes)).unwrap();
    assert_eq!(decoder.dimensions(), (160, 160));
    assert_eq!(entries(&nested), vec![OsString::from("loop.webp")]);
}

#[test]
fn bare_command_with_pipes_does_not_open_the_menu() {
    let output = cli().output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.contains(&0x1b));
}

#[test]
fn mp4_preserves_sequence_timing_and_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("loop.mp4");
    let export = || {
        cli()
            .args([
                "🔥💀💯",
                "--width",
                "13",
                "--fps",
                "4",
                "--speed",
                "4",
                "--export",
            ])
            .arg(&path)
            .output()
            .unwrap()
    };
    let out = export();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = std::fs::read(&path).unwrap();
    let file =
        mp4::Mp4Reader::read_header(std::io::Cursor::new(&bytes), bytes.len() as u64).unwrap();
    let track = &file.tracks()[&1];
    assert_eq!((track.width(), track.height()), (104, 112));
    assert_eq!(track.sequence_parameter_set().unwrap()[1], 66);
    assert_eq!(track.sample_count(), 8);
    assert_eq!(track.duration().as_millis(), 1875);
    assert!(!export().status.success());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn colour_follows_the_artwork_and_survives_export() {
    use ascii_emoji::{
        prepare,
        renderer::{Style, styled},
    };
    let fire = prepare("🔥", 0.45).unwrap();
    let mono = styled(&fire, 0., 44, 22, Style::default());
    assert!(mono.colors.is_none());
    let style = Style {
        color: true,
        ..Style::default()
    };
    let frame = styled(&fire, 0., 44, 22, style);
    assert_eq!(
        frame.cells, mono.cells,
        "colour leaves the characters alone"
    );
    let colors = frame.colors.as_ref().unwrap();
    // Twemoji's flame is orange outside and yellow inside, with no blue.
    let lit: Vec<_> = frame
        .cells
        .iter()
        .zip(colors)
        .filter(|(c, _)| **c != b' ')
        .map(|(_, &c)| c)
        .collect();
    assert!(lit.iter().all(|&[r, g, b]| r > 200 && g > 100 && b < 120));
    assert!(lit.iter().any(|&[_, g, _]| g < 160) && lit.iter().any(|&[_, g, _]| g > 190));

    let path = std::env::temp_dir().join(format!("ascii-emoji-color-{}.mp4", std::process::id()));
    let out = cli()
        .args([
            "🔥", "--color", "--width", "20", "--fps", "4", "--speed", "4", "--export",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(std::fs::read(&path).unwrap().len() > 1000);
    std::fs::remove_file(path).unwrap();
    let out = cli().args(["🔥", "--colour", "--static"]).output().unwrap();
    assert!(out.status.success(), "the British spelling is accepted");
}
