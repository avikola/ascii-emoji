//! Orthographic software rasterizer. Geometry and lights are independent of the
//! source artwork, so the same mesh can be reused for an entire animation.

use crate::{Frame, Mesh, Texture, color};
use glam::{Mat3, Vec2, Vec3, Vec4};

#[derive(Clone, Copy, Debug, PartialEq, clap::ValueEnum)]
pub enum Density {
    Sparse,
    Low,
    Medium,
    High,
}

impl Density {
    // A fixed ordered mask keeps the same cells across frames and density steps.
    fn visible(self, x: usize, y: usize) -> bool {
        const MASK: [[u8; 4]; 4] = [[0, 12, 4, 8], [9, 5, 13, 1], [6, 10, 2, 14], [15, 3, 11, 7]];
        let threshold = match self {
            Self::Sparse => 4,
            Self::Low => 8,
            Self::Medium => 12,
            Self::High => 16,
        };
        MASK[y % 4][x % 4] < threshold
    }
}

// Two columns and four rows of square samples per tall terminal cell.
const SX: usize = 2;
const SY: usize = 4;
#[derive(Clone, Copy, Debug, Default, PartialEq, clap::ValueEnum)]
pub enum Shading {
    #[value(name = "3", alias = "three")]
    Three,
    #[value(name = "5", alias = "five")]
    Five,
    #[default]
    #[value(name = "11", alias = "full")]
    Full,
    #[value(name = "25", alias = "textured")]
    Textured,
}
impl std::fmt::Display for Shading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use clap::ValueEnum;
        let value = self.to_possible_value().ok_or(std::fmt::Error)?;
        f.write_str(value.get_name())
    }
}
impl Shading {
    fn glyph(self, density: f32, x: usize, y: usize) -> u8 {
        if density < 0.5 / 11.0 {
            return b' ';
        }
        let ramp: &[u8] = match self {
            Self::Full => b".-:+x*XH@#M",
            Self::Five => b".+xH#",
            Self::Three => b".+#",
            Self::Textured => {
                // Every glyph in a group has exactly the same number of lit
                // pixels in the export font: 8, 14, 20, 26 and 34 respectively.
                const GROUPS: [&[u8]; 5] = [b":_\"", b"()+<>", b"%7aejorz", b"FGOVXk", b"#NW"];
                let group = GROUPS[((density * 5.) as usize).min(4)];
                // A fixed screen-space pattern avoids temporal noise.
                let seed =
                    (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
                return group[((seed ^ (seed >> 16)) as usize) % group.len()];
            }
        };
        let idx = match self {
            Self::Full => (density * 11.).round() as usize - 1,
            _ => (density * ramp.len() as f32) as usize,
        };
        ramp[idx.min(ramp.len() - 1)]
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub shading: Shading,
    pub density: Density,
    pub flat: bool,
    pub contrast: f32,
    /// Colour each character with the artwork beneath it.
    pub color: bool,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            shading: Shading::Full,
            density: Density::High,
            flat: false,
            contrast: 1.,
            color: false,
        }
    }
}
impl Style {
    fn tone(self, v: f32) -> f32 {
        // Adjust the foreground before coverage averaging. Leave transparent
        // samples untouched and retain a faint mark at the darkest extreme.
        if self.contrast == 1. {
            v.clamp(0., 1.)
        } else {
            ((v - 0.5) * self.contrast + 0.5).clamp(0.08, 1.)
        }
    }
}

#[derive(Clone, Copy)]
struct Projected {
    xy: Vec2,
    depth: f32,
    intensity: f32,
    uv: Vec2,
}

#[derive(Clone, Copy)]
struct Sample {
    depth: f32,
    intensity: f32,
}

impl Sample {
    const EMPTY: Self = Self {
        depth: f32::NEG_INFINITY,
        intensity: 0.0,
    };
    fn covered(&self) -> bool {
        self.depth > f32::NEG_INFINITY
    }
}

/// Blend the artwork under one cell's covered samples, weighted by opacity.
fn blend(texels: &[Vec4]) -> [u8; 3] {
    let (sum, weight) = texels.iter().fold((Vec3::ZERO, 0.), |(sum, weight), t| {
        (sum + t.truncate() * t.w, weight + t.w)
    });
    if weight > 0. {
        color::srgb(sum / weight)
    } else {
        [0; 3]
    }
}

/// Render a Y-axis rotation in radians, looking towards the origin from +Z.
/// Cells are twice as tall as they are wide. Space denotes an empty cell.
pub fn render(mesh: &Mesh, angle: f32, width: usize, height: usize) -> Frame {
    styled(mesh, angle, width, height, Style::default())
}
pub fn styled(mesh: &Mesh, angle: f32, width: usize, height: usize, style: Style) -> Frame {
    project(mesh, angle, width, height, style, 1.)
}

/// A sequence advances by one item per half turn. At phase zero the first
/// face points at the viewer. The half-open interval avoids a repeated seam.
pub fn sequence(meshes: &[Mesh], angle: f32, width: usize, height: usize, style: Style) -> Frame {
    if meshes.is_empty() {
        return Frame::blank(width, height);
    }
    if meshes.len() == 1 {
        return styled(&meshes[0], angle, width, height, style);
    }
    let phase = angle / std::f32::consts::PI;
    let center = phase.round();
    let index = (center as isize).rem_euclid(meshes.len() as isize) as usize;
    let local = (phase - center) * std::f32::consts::PI;
    let cosine = local.cos().abs();
    if cosine < 1e-5 {
        return Frame::blank(width, height);
    }
    // Keep full thickness for most of the turn, then smoothly taper the rim.
    let t = (cosine / 0.5).min(1.);
    project(
        &meshes[index],
        local,
        width,
        height,
        style,
        t * t * (3. - 2. * t),
    )
}
fn project(
    mesh: &Mesh,
    angle: f32,
    width: usize,
    height: usize,
    style: Style,
    depth: f32,
) -> Frame {
    let mut frame = Frame::blank(width, height);
    if frame.cells.is_empty() || mesh.triangles.is_empty() {
        return frame;
    }

    let stride = width * SX;
    let rows = height * SY;
    let half = Vec2::new(stride as f32, rows as f32) * 0.5;
    // Fit the complete sweep, so turning a thin object edge-on never zooms in.
    let radius = mesh
        .vertices
        .iter()
        .map(|v| {
            let p = v.pos;
            (p.x * p.x + if style.flat { 0. } else { p.z * p.z }).max(p.y * p.y)
        })
        .fold(0.0_f32, f32::max)
        .sqrt();
    let scale = 0.96 * half.min_element() / radius.max(f32::EPSILON);
    let origin = half - Vec2::splat(0.5); // Integer coordinates are sample centers.
    let rotation = Mat3::from_rotation_y(angle);
    let light = Vec3::new(-0.50, 0.59, 0.77).normalize();
    let halfway = (light + Vec3::Z).normalize();
    let vertices: Vec<_> = mesh
        .vertices
        .iter()
        .map(|v| {
            let pos = rotation * v.pos.with_z(if style.flat { 0. } else { v.pos.z * depth });
            let normal = rotation * (v.normal * Vec3::new(depth, depth, 1.)).normalize_or_zero();
            // Gouraud interpolation of a diffuse and Blinn-Phong specular term.
            // Ambient light keeps dark silhouettes readable even in shadow.
            let diffuse = normal.dot(light).max(0.0);
            let highlight = normal.dot(halfway).max(0.0).powi(18);
            let intensity = (0.15 + 0.82 * v.albedo) * (0.53 + 0.47 * diffuse) + 0.16 * highlight;
            Projected {
                xy: origin + Vec2::new(pos.x, -pos.y) * scale,
                depth: pos.z,
                intensity: style.tone(if style.flat { v.albedo } else { intensity }),
                uv: v.uv,
            }
        })
        .collect();

    let mut samples = vec![Sample::EMPTY; stride * rows];
    // Artwork positions are only kept, and interpolated, in colour mode.
    let mut uvs = if style.color {
        vec![Vec2::ZERO; samples.len()]
    } else {
        Vec::new()
    };
    for tri in &mesh.triangles {
        let tri = tri.map(|i| vertices[i as usize]);
        if style.color {
            rasterize::<true>(tri, &mut samples, &mut uvs, stride);
        } else {
            rasterize::<false>(tri, &mut samples, &mut uvs, stride);
        }
    }
    if style.color {
        frame.colors = Some(colors(
            &samples,
            &uvs,
            &mesh.texture,
            (width, height),
            stride,
        ));
    }
    for (y, row) in frame.cells.chunks_exact_mut(width).enumerate() {
        for (x, cell) in row.iter_mut().enumerate() {
            if !style.density.visible(x, y) {
                continue;
            }
            let mut sum = 0.0;
            for dy in 0..SY {
                let start = (y * SY + dy) * stride + x * SX;
                for sample in &samples[start..start + SX] {
                    sum += sample.intensity;
                }
            }
            let density = sum / (SX * SY) as f32;
            *cell = style.shading.glyph(density, x, y);
        }
    }
    frame
}

fn colors(
    samples: &[Sample],
    uvs: &[Vec2],
    texture: &Texture,
    (width, height): (usize, usize),
    stride: usize,
) -> Vec<[u8; 3]> {
    let mut texels = Vec::with_capacity(SX * SY);
    let mut colors = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            texels.clear();
            for dy in 0..SY {
                let start = (y * SY + dy) * stride + x * SX;
                texels.extend(
                    (start..start + SX)
                        .filter(|&i| samples[i].covered())
                        .map(|i| texture.sample(uvs[i])),
                );
            }
            colors.push(blend(&texels));
        }
    }
    colors
}

fn rasterize<const COLOR: bool>(
    [a, b, c]: [Projected; 3],
    buffer: &mut [Sample],
    uvs: &mut [Vec2],
    stride: usize,
) {
    let ab = b.xy - a.xy;
    let ac = c.xy - a.xy;
    let area = ab.perp_dot(ac);
    if area.abs() < 1e-8 {
        return;
    }
    let min = a.xy.min(b.xy).min(c.xy).ceil().max(Vec2::ZERO);
    let max = a.xy.max(b.xy).max(c.xy).floor().min(Vec2::new(
        (stride - 1) as f32,
        (buffer.len() / stride - 1) as f32,
    ));
    if min.x > max.x || min.y > max.y {
        return;
    }

    // The projection is affine, so screen barycentrics also interpolate depth.
    let inv = area.recip();
    for y in min.y as usize..=max.y as usize {
        for x in min.x as usize..=max.x as usize {
            let offset = Vec2::new(x as f32, y as f32) - a.xy;
            let v = offset.perp_dot(ac) * inv;
            let w = ab.perp_dot(offset) * inv;
            let u = 1.0 - v - w;
            if u.min(v).min(w) < -1e-5 {
                continue;
            }
            let depth = u * a.depth + v * b.depth + w * c.depth;
            let index = y * stride + x;
            let sample = &mut buffer[index];
            if depth > sample.depth {
                sample.depth = depth;
                sample.intensity = u * a.intensity + v * b.intensity + w * c.intensity;
                if COLOR {
                    uvs[index] = u * a.uv + v * b.uv + w * c.uv;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Vertex;
    use std::f32::consts::FRAC_PI_2;

    fn square(z: f32, albedo: f32) -> Mesh {
        Mesh {
            vertices: [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
                .map(|(x, y)| Vertex {
                    pos: Vec3::new(x, y, z),
                    normal: Vec3::Z,
                    albedo,
                    uv: Vec2::ZERO,
                })
                .to_vec(),
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            texture: Texture::default(),
        }
    }

    #[test]
    fn contrast_separates_tones_before_character_selection() {
        let style = Style {
            contrast: 1.35,
            ..Style::default()
        };
        assert!(style.tone(0.25) < 0.25);
        assert_eq!(style.tone(0.5), 0.5);
        assert!(style.tone(0.75) > 0.75);
        assert!(style.tone(0.) > 0.);
        assert_eq!(style.tone(1.), 1.);
    }

    #[test]
    fn textured_uses_five_ink_weights() {
        use font8x8::{BASIC_FONTS, UnicodeFonts};
        let mut glyphs = std::collections::BTreeSet::new();
        for (i, weight) in [8, 14, 20, 26, 34].into_iter().enumerate() {
            for x in 0..512 {
                let glyph = Shading::Textured.glyph((i as f32 + 0.5) / 5., x, 1);
                glyphs.insert(glyph);
                let bitmap = BASIC_FONTS.get(glyph as char).unwrap();
                assert_eq!(
                    bitmap.iter().map(|row| row.count_ones()).sum::<u32>(),
                    weight
                );
            }
        }
        assert_eq!(glyphs.len(), 25);
    }

    #[test]
    fn nearest_surface_wins_in_either_order() {
        let mut both = square(0.2, 0.96);
        let expected = render(&both, 0., 40, 20).cells;
        both.vertices.extend(square(-0.2, 0.1).vertices);
        both.triangles.extend([[4, 5, 6], [4, 6, 7]]);
        for _ in 0..2 {
            assert_eq!(render(&both, 0., 40, 20).cells, expected);
            both.triangles.reverse();
        }
    }

    #[test]
    fn square_preserves_aspect_and_has_no_cracks() {
        let f = render(&square(0., 0.9), 0., 80, 20);
        for row in f.cells.as_chunks::<80>().0.iter().skip(1).take(18) {
            assert!(row[21..59].iter().all(|&c| c == row[40] && c != b' '));
            assert!(row[..20].iter().chain(&row[60..]).all(|&c| c == b' '));
        }
    }

    #[test]
    fn edge_on_plane_disappears() {
        let plane = square(0., 1.);
        assert!(
            render(&plane, FRAC_PI_2, 48, 24)
                .cells
                .iter()
                .all(|&c| c == b' ')
        );
        assert!(render(&plane, 0., 0, 24).cells.is_empty());
        assert_eq!(render(&Mesh::default(), 0., 1, 1).cells, b" ");
    }
}
