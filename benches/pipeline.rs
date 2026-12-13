use ascii_emoji::{Vertex, prepare, renderer::render};
use std::{f32::consts::TAU, hint::black_box, mem::size_of, time::Instant};
fn main() {
    println!("emoji   prepare ms    frame ms    mesh KiB    triangles");
    for emoji in ["🔥", "💀", "💯", "😭", "👀"] {
        let mesh = prepare(emoji, 0.45).unwrap();
        let start = Instant::now();
        for _ in 0..40 {
            black_box(prepare(black_box(emoji), 0.45).unwrap());
        }
        let prep = start.elapsed().as_secs_f64() * 1000. / 40.;
        let start = Instant::now();
        for i in 0..120 {
            black_box(render(&mesh, TAU * i as f32 / 120., 80, 40));
        }
        let per_frame = start.elapsed().as_secs_f64() * 1000. / 120.;
        let bytes = mesh.vertices.capacity() * size_of::<Vertex>()
            + mesh.triangles.capacity() * size_of::<[u32; 3]>();
        println!(
            "{emoji} {prep:13.2} {per_frame:11.2} {:11} {:12}",
            bytes / 1024,
            mesh.triangles.len()
        );
    }
}
