use ascii_emoji::{
    output::webp::{self, Paint},
    prepare,
    renderer::{self, Style},
};
use image_webp::WebPDecoder;
use std::{f64::consts::PI, io::Cursor, process::Command};

struct Decoded {
    delays: Vec<u32>,
    frames: Vec<Vec<u8>>,
}

fn export_and_decode(name: &str, args: &[&str]) -> Decoded {
    let path = std::env::temp_dir().join(format!(
        "ascii-emoji-timing-{name}-{}.webp",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let output = Command::new(env!("CARGO_BIN_EXE_ascii-emoji"))
        .args(args)
        .arg("--export")
        .arg(&path)
        .output()
        .unwrap();
    let data = std::fs::read(&path);
    let _ = std::fs::remove_file(&path);
    assert!(
        output.status.success(),
        "export failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let data = data.unwrap();
    let mut decoder = WebPDecoder::new(Cursor::new(data)).unwrap();
    let (w, h) = decoder.dimensions();
    let count = decoder.num_frames();
    let mut delays = Vec::with_capacity(count as usize);
    let mut frames = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let mut rgba = vec![0; (w * h * 4) as usize];
        delays.push(decoder.read_frame(&mut rgba).unwrap());
        frames.push(rgba);
    }
    Decoded { delays, frames }
}

fn render_expected_rgba(
    meshes: &[ascii_emoji::Mesh],
    angle: f32,
    cols: usize,
    paint: Paint,
    style: Style,
) -> Vec<u8> {
    let rows = cols.div_ceil(2);
    let frame = renderer::sequence(meshes, angle, cols, rows, style);
    let mut buf = Cursor::new(Vec::new());
    webp::strip(&mut buf, cols, rows, paint, [(0, frame, 1)]).unwrap();
    buf.set_position(0);
    let mut decoder = WebPDecoder::new(buf).unwrap();
    let (w, h) = decoder.dimensions();
    let mut rgba = vec![0; (w * h * 4) as usize];
    decoder.read_frame(&mut rgba).unwrap();
    rgba
}

#[test]
fn single_emoji_fast_low_fps_matches_exact_loop_duration_and_phase() {
    let decoded = export_and_decode(
        "single",
        &["🔥", "--width", "12", "--fps", "4", "--speed", "4"],
    );
    assert_eq!(decoded.delays, vec![250; 5]);
    assert_eq!(decoded.delays.iter().sum::<u32>(), 1250);

    let meshes = [prepare("🔥", 0.45).unwrap()];
    let paint = Paint {
        ink: 255,
        spacing: 0,
    };
    let style = Style::default();
    for (i, frame) in decoded.frames.iter().enumerate() {
        let angle = (2.0 * PI * i as f64 / 5.0) as f32;
        assert_eq!(
            *frame,
            render_expected_rgba(&meshes, angle, 12, paint, style),
            "frame {i} should match normalized progress"
        );
    }
}

#[test]
fn sequence_fractional_frame_count_tracks_exact_total_duration_and_even_phase() {
    let decoded = export_and_decode(
        "sequence-fractional",
        &["🔥💀💯", "--width", "12", "--fps", "4", "--speed", "4"],
    );
    // Exact duration: 2.5 * 3 / 4 = 1.875 s (1875 ms); 1.875 * 4 = 7.5 -> 8 frames.
    assert_eq!(decoded.delays.len(), 8);
    assert_eq!(decoded.delays, vec![234, 235, 234, 235, 234, 234, 235, 234]);
    assert_eq!(decoded.delays.iter().sum::<u32>(), 1875);

    let meshes = ["🔥", "💀", "💯"].map(|s| prepare(s, 0.45).unwrap());
    let paint = Paint {
        ink: 255,
        spacing: 0,
    };
    let style = Style {
        flat: true,
        ..Style::default()
    };
    for (i, frame) in decoded.frames.iter().enumerate() {
        let angle = (3.0 * PI * i as f64 / 8.0) as f32;
        assert_eq!(
            *frame,
            render_expected_rgba(&meshes, angle, 12, paint, style),
            "frame {i} should match normalized progress"
        );
    }
}

#[test]
fn sequence_fractional_per_turn_whole_loop_avoids_cumulative_rounding_error() {
    // 2.5 * 4 / 3 = 3.333... steps/half-turn, but 2.5 * 3 * 4 / 3 = 10 frames and 2500 ms exact.
    let decoded = export_and_decode(
        "sequence-fractional-per-turn",
        &["🔥💀💯", "--width", "12", "--fps", "4", "--speed", "3"],
    );
    assert_eq!(decoded.delays, vec![250; 10]);
    assert_eq!(decoded.delays.iter().sum::<u32>(), 2500);
}

#[test]
fn default_five_emoji_loop_preserves_300_frames_and_timing() {
    let decoded = export_and_decode("default-five", &["🔥💀💯😭👀", "--width", "12"]);
    assert_eq!(decoded.delays.len(), 300);
    assert_eq!(decoded.delays.iter().sum::<u32>(), 12_500);
    assert!(decoded.delays.iter().all(|&d| d == 41 || d == 42));
    for (i, frame) in decoded.frames.iter().enumerate() {
        assert_eq!(
            frame.iter().all(|&b| b == 0),
            i % 60 == 30,
            "unexpected edge-on handoff at frame {i}"
        );
    }
}
