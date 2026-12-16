//! Shared implementation for the ascii-emoji CLI, examples, tests and benchmarks.
//! The CLI is the supported interface. Rust modules may change without notice.

pub mod color;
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
    /// Position in the source artwork, in texel units of [`Mesh::texture`].
    pub uv: glam::Vec2,
}

/// The source artwork kept for colour lookups: Oklab colour and alpha weight.
#[derive(Clone, Default, Debug)]
pub struct Texture {
    pub stride: usize,
    pub texels: Vec<glam::Vec4>,
}

impl Texture {
    /// Nearest texel, or a transparent one outside the artwork.
    pub fn sample(&self, uv: glam::Vec2) -> glam::Vec4 {
        let (x, y) = (uv.x.round(), uv.y.round());
        if x < 0. || y < 0. || x as usize >= self.stride {
            return glam::Vec4::ZERO;
        }
        let i = y as usize * self.stride + x as usize;
        self.texels.get(i).copied().unwrap_or(glam::Vec4::ZERO)
    }
}

#[derive(Default, Debug)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub triangles: Vec<[u32; 3]>,
    pub texture: Texture,
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<u8>,
    /// One sRGB colour per cell when the frame was rendered in emoji colour.
    pub colors: Option<Vec<[u8; 3]>>,
}

impl Frame {
    /// An empty frame with no colour.
    pub fn blank(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            cells: vec![b' '; width * height],
            colors: None,
        }
    }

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
