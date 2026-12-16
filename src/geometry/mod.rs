//! Inflate an alpha mask into a closed relief. Only the covered pixels carry colour.
use crate::{Mesh, Raster, Texture, Vertex, color};
use glam::Vec3;
use glam::{Vec2, Vec4};
use std::{collections::HashMap, f32::consts::SQRT_2};

/// Raster-space distance to the nearest transparent pixel, in two chamfer passes.
/// The empty one-pixel border also handles artwork touching the canvas edges.
fn distances(alpha: &[u8], stride: usize) -> Vec<f32> {
    let mut d: Vec<_> = alpha
        .iter()
        .map(|&a| if a >= 128 { f32::INFINITY } else { 0.0 })
        .collect();
    for i in stride + 1..d.len() - stride - 1 {
        d[i] = d[i]
            .min(1.0 + d[i - 1].min(d[i - stride]))
            .min(SQRT_2 + d[i - stride - 1].min(d[i - stride + 1]));
    }
    for i in (stride + 1..d.len() - stride - 1).rev() {
        d[i] = d[i]
            .min(1.0 + d[i + 1].min(d[i + stride]))
            .min(SQRT_2 + d[i + stride - 1].min(d[i + stride + 1]));
    }
    d
}

/// Pad the image and stretch contrast using only the opaque foreground.
fn channels(raster: &Raster) -> Option<(Vec<u8>, Vec<f32>)> {
    let n = raster.size;
    let stride = n + 2;
    let mut alpha = vec![0; stride * stride];
    let mut tone = vec![0.0; alpha.len()];
    let mut low = 1.0_f32;
    let mut high = 0.0_f32;
    for (i, &[r, g, b, a]) in raster.pixels.iter().enumerate() {
        let p = (i / n + 1) * stride + i % n + 1;
        alpha[p] = a;
        if a >= 128 {
            // A warm filter separates cool and warm regions of similar brightness.
            let cool = (b as f32 - r as f32).max(0.0);
            let luma =
                (0.30 * r as f32 + 0.62 * g as f32 + 0.08 * b as f32 - 0.56 * cool).max(0.) / 255.0;
            tone[p] = luma;
            low = low.min(luma);
            high = high.max(luma);
        }
    }
    if low > high {
        return None;
    }
    // Expand narrow tonal ranges, retaining a useful midtone even for one-colour art.
    for t in &mut tone {
        let contrast = (*t - (high + low) * 0.5) / (high - low).max(0.15);
        // Preserve detail on monochromatic glyphs with no internal contrasts.
        *t = if high - low < 0.025 {
            0.82
        } else {
            0.49 + 0.16 * *t + 0.68 * contrast
        };
    }
    Some((alpha, tone))
}

fn uv(i: usize, stride: usize) -> Vec2 {
    Vec2::new((i % stride) as f32, (i / stride) as f32)
}

/// Keep the artwork in Oklab, padded like the alpha mask so vertex and texel
/// indices agree. Converting once here keeps per-frame lookups cheap.
fn texture(raster: &Raster) -> Texture {
    let n = raster.size;
    let stride = n + 2;
    let mut texels = vec![Vec4::ZERO; stride * stride];
    for (i, &[r, g, b, a]) in raster.pixels.iter().enumerate() {
        if a == 0 {
            continue;
        }
        texels[(i / n + 1) * stride + i % n + 1] =
            color::oklab([r, g, b]).extend(f32::from(a) / 255.);
    }
    Texture { stride, texels }
}

/// Build a mirrored relief facing +Z, with the longest visible side spanning two
/// world units. Depth controls the maximum height on each side of the equator.
pub fn build(raster: &Raster, depth: f32) -> Mesh {
    let Some((alpha, tone)) = channels(raster) else {
        return Mesh::default();
    };
    let stride = raster.size + 2;
    let d = distances(&alpha, stride);
    let mut mesh = Mesh {
        texture: texture(raster),
        ..Mesh::default()
    };
    let mut indices = vec![[0; 2]; alpha.len()];
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    let point = |i: usize| Vec3::new((i % stride) as f32, -((i / stride) as f32), 0.0);
    for i in 0..alpha.len() {
        if alpha[i] < 128 {
            continue;
        }
        let pos = point(i);
        min = min.min(pos);
        max = max.max(pos);
        let id = mesh.vertices.len() as u32;
        indices[i] = [id, id + 1];
        for _ in 0..2 {
            mesh.vertices.push(Vertex {
                pos,
                normal: Vec3::ZERO,
                albedo: tone[i],
                uv: uv(i, stride),
            });
        }
    }
    let scale = 2.0 / (1.0 + (max - min).max_element());
    let center = (max + min) * 0.5;
    for (i, &[front, back]) in indices.iter().enumerate() {
        if front == back {
            continue;
        }
        let mut sum = 0.0;
        let mut count = 0.0;
        for j in [i - stride, i, i + stride] {
            for k in j - 1..=j + 1 {
                if alpha[k] >= 128 {
                    sum += tone[k];
                    count += 1.0;
                }
            }
        }
        // A square-root profile rounds over at the rim. Smooth the tonal relief
        // separately so sharp albedo boundaries don't become vertical cliffs.
        let radius = (d[i] - 0.5) * scale;
        let z = depth * (1.0 - (-4.0 * radius).exp()).sqrt() * (0.84 + 0.16 * sum / count);
        let pos = (point(i) - center) * scale;
        mesh.vertices[front as usize].pos = pos.with_z(z);
        mesh.vertices[back as usize].pos = pos.with_z(-z);
    }
    stitch(&mut mesh, &indices, &alpha, stride, |i| {
        (point(i) - center) * scale
    });
    compute_normals(&mut mesh);
    mesh
}

fn stitch(
    mesh: &mut Mesh,
    indices: &[[u32; 2]],
    alpha: &[u8],
    stride: usize,
    point: impl Fn(usize) -> Vec3,
) {
    // Clip each triangle against the half-alpha contour. Adjacent triangles and
    // both faces share the exact same equator vertices, including around holes.
    let mut rim = HashMap::new();
    for y in 0..stride - 1 {
        for x in 0..stride - 1 {
            let p = y * stride + x;
            for tri in [[p, p + stride, p + stride + 1], [p, p + stride + 1, p + 1]] {
                let mut poly = [[0; 2]; 4];
                let mut len = 0;
                for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                    if alpha[a] >= 128 {
                        poly[len] = indices[a];
                        len += 1;
                    }
                    if (alpha[a] >= 128) != (alpha[b] >= 128) {
                        let (inside, outside) = if alpha[a] >= 128 { (a, b) } else { (b, a) };
                        let id = *rim.entry((inside, outside)).or_insert_with(|| {
                            let t = (alpha[inside] as f32 - 127.5)
                                / (alpha[inside] - alpha[outside]) as f32;
                            let pos = point(inside).lerp(point(outside), t.clamp(0.05, 0.95));
                            let id = mesh.vertices.len() as u32;
                            // Rim colour comes from the covered side of the contour.
                            let source = mesh.vertices[indices[inside][0] as usize];
                            mesh.vertices.push(Vertex {
                                pos,
                                normal: Vec3::ZERO,
                                albedo: source.albedo,
                                uv: source.uv,
                            });
                            id
                        });
                        poly[len] = [id, id];
                        len += 1;
                    }
                }
                for j in 2..len {
                    let [a, b, c] = [poly[0], poly[j - 1], poly[j]];
                    mesh.triangles.push([a[0], b[0], c[0]]);
                    mesh.triangles.push([a[1], c[1], b[1]]);
                }
            }
        }
    }
}

/// Accumulating raw cross products weights each contribution by face area.
fn compute_normals(mesh: &mut Mesh) {
    for &tri in &mesh.triangles {
        let [a, b, c] = tri.map(|i| mesh.vertices[i as usize].pos);
        let normal = (b - a).cross(c - a);
        for i in tri {
            mesh.vertices[i as usize].normal += normal;
        }
    }
    for v in &mut mesh.vertices {
        v.normal = v.normal.normalize_or_zero();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_mask_is_empty() {
        let image = Raster {
            size: 2,
            pixels: vec![[255, 0, 0, 0]; 4],
        };
        let mesh = build(&image, 0.45);
        assert!(mesh.vertices.is_empty() && mesh.triangles.is_empty());
    }

    #[test]
    fn relief_is_closed_even_around_holes_and_canvas_edges() {
        let mut image = Raster {
            size: 5,
            pixels: vec![[255; 4]; 25],
        };
        image.pixels[12] = [0; 4];
        let mesh = build(&image, 0.45);
        let mut edges = HashMap::new();
        for &[a, b, c] in &mesh.triangles {
            for edge in [(a, b), (b, c), (c, a)] {
                assert!(edges.insert(edge, ()).is_none());
            }
        }
        assert!(!edges.is_empty());
        assert!(edges.keys().all(|&(a, b)| edges.contains_key(&(b, a))));
        for v in &mesh.vertices {
            assert!(v.normal.is_normalized());
            assert!(v.pos.abs().max_element() <= 1.0);
            assert!(v.normal.z * v.pos.z >= 0.0);
        }
    }

    #[test]
    fn tonal_contrast_and_relief_survive_similar_colours() {
        let mut image = Raster {
            size: 9,
            pixels: vec![[244, 144, 12, 255]; 81],
        };
        for row in image.pixels.as_chunks_mut::<9>().0 {
            row[5..].fill([255, 204, 77, 255]);
        }
        let mesh = build(&image, 0.45);
        let left = mesh.vertices[2 * (4 * 9 + 2)];
        let right = mesh.vertices[2 * (4 * 9 + 6)];
        assert!(right.albedo - left.albedo > 0.5);
        assert!(right.pos.z > left.pos.z && left.pos.z > mesh.vertices[0].pos.z);
        assert_eq!(mesh.vertices[0].pos.z, -mesh.vertices[1].pos.z);
    }
}
