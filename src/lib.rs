//! Shared implementation for the ascii-emoji CLI, examples, tests and benchmarks.
//! The CLI is the supported interface. Rust modules may change without notice.

pub mod emoji;
pub mod geometry;
pub mod output;
pub mod renderer;

#[derive(Clone, Debug)]
pub struct Raster {
    pub size: usize,
    pub pixels: Vec<[u8; 4]>,
}

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub pos: glam::Vec3,
    pub normal: glam::Vec3,
    pub albedo: f32,
}

#[derive(Default, Debug)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<u8>,
}

impl Frame {
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.cells
            .chunks(self.width.max(1))
            .map(|row| std::str::from_utf8(row).expect("ASCII frame"))
    }
}

/// Rasterize once and reuse the mesh across all frames.
pub fn prepare(input: &str, depth: f32) -> anyhow::Result<Mesh> {
    anyhow::ensure!(
        depth.is_finite() && (0.05..=1.0).contains(&depth),
        "depth must be between 0.05 and 1"
    );
    Ok(geometry::build(&emoji::rasterize(input, 96)?, depth))
}

/// Split whitespace-separated or adjacent emoji without splitting joined sequences.
pub fn prepare_sequence<'a>(
    inputs: impl IntoIterator<Item = &'a str>,
    depth: f32,
) -> anyhow::Result<Vec<Mesh>> {
    use unicode_segmentation::UnicodeSegmentation;
    let symbols: Vec<_> = inputs
        .into_iter()
        .flat_map(|s| s.split_whitespace())
        .flat_map(|s| s.graphemes(true))
        .take(65)
        .collect();
    anyhow::ensure!(
        (1..=64).contains(&symbols.len()),
        "enter between 1 and 64 emoji"
    );
    symbols.into_iter().map(|s| prepare(s, depth)).collect()
}
