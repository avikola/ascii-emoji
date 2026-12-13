//! Draw the actual input, relief heights, tilted mesh and ASCII result for the README.
use ascii_emoji::{emoji, geometry, renderer};
use font8x8::{BASIC_FONTS, UnicodeFonts};
use glam::{Mat3, Vec3};
use image_webp::{ColorType, WebPEncoder};
use std::fs::File;

const N: usize = 256;
const W: usize = N * 4;
fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("assets/previews")?;
    let mut canvas = vec![0_u8; W * N * 4];
    let mut put = |x: usize, y: usize, rgba: [u8; 4]| {
        let i = (y * W + x) * 4;
        canvas[i..i + 4].copy_from_slice(&rgba);
    };
    let src = emoji::rasterize("🔥", N)?;
    for (i, &p) in src.pixels.iter().enumerate() {
        put(i % N, i / N, p);
    }
    let mesh = geometry::build(&src, 0.45);
    let mut points = mesh.vertices.iter().step_by(2);
    for (i, p) in src.pixels.iter().enumerate() {
        if p[3] >= 128 {
            let value = (points.next().unwrap().pos.z * 540.) as u8;
            put(N + i % N, i / N, [value, value, value, 255]);
        }
    }
    let coarse = geometry::build(&emoji::rasterize("🔥", 24)?, 0.45);
    let rot = Mat3::from_rotation_y(0.65);
    for tri in &coarse.triangles {
        let [a, b, c] = tri.map(|id| rot * coarse.vertices[id as usize].pos);
        if (b - a).cross(c - a).z <= 0. {
            continue;
        }
        for (p, q) in [(a, b), (b, c), (c, a)] {
            let steps = (p.distance(q) * 180.).ceil() as usize;
            for i in 0..steps {
                let Vec3 { x, y, .. } = p.lerp(q, i as f32 / steps as f32);
                put(
                    2 * N + (128. + 120. * x) as usize,
                    (128. - 120. * y) as usize,
                    [230, 236, 245, 255],
                );
            }
        }
    }
    let frame = renderer::render(&mesh, 0.0, 32, 16);
    for (i, &c) in frame.cells.iter().enumerate() {
        for (y, bits) in BASIC_FONTS.get(c as char).unwrap().into_iter().enumerate() {
            for x in 0..8 {
                if bits & (1 << x) != 0 {
                    for dy in 0..2 {
                        put(3 * N + i % 32 * 8 + x, i / 32 * 16 + y * 2 + dy, [255; 4]);
                    }
                }
            }
        }
    }
    for p in canvas.as_chunks_mut::<4>().0 {
        let alpha = u16::from(p[3]);
        for (v, bg) in p[..3].iter_mut().zip([13, 17, 23]) {
            *v = ((u16::from(*v) * alpha + bg * (255 - alpha)) / 255) as u8;
        }
        p[3] = 255;
    }
    WebPEncoder::new(File::create("assets/previews/pipeline.webp")?).encode(
        &canvas,
        W as u32,
        N as u32,
        ColorType::Rgba8,
    )?;
    Ok(())
}
