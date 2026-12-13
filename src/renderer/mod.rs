//! Orthographic software rasterizer. Geometry and lights are independent of the
//! source artwork, so the same mesh can be reused for an entire animation.

use crate::{Frame, Mesh};
use glam::{Mat3, Vec2, Vec3};

// Two columns and four rows of square samples per tall terminal cell.
const SX: usize = 2;
const SY: usize = 4;
const RAMP: &[u8] = b" .-:+x*XH@#M";

#[derive(Clone, Copy)]
struct Projected {
    xy: Vec2,
    depth: f32,
    intensity: f32,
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
}

/// Render a Y-axis rotation in radians, looking towards the origin from +Z.
/// Cells are twice as tall as they are wide. Space denotes an empty cell.
pub fn render(mesh: &Mesh, angle: f32, width: usize, height: usize) -> Frame {
    let mut frame = Frame {
        width,
        height,
        cells: vec![b' '; width * height],
    };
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
            (p.x * p.x + p.z * p.z).max(p.y * p.y)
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
            let pos = rotation * v.pos;
            let normal = rotation * v.normal;
            // Gouraud interpolation of a diffuse and Blinn-Phong specular term.
            // Ambient light keeps dark silhouettes readable even in shadow.
            let diffuse = normal.dot(light).max(0.0);
            let highlight = normal.dot(halfway).max(0.0).powi(18);
            let intensity = (0.15 + 0.82 * v.albedo) * (0.53 + 0.47 * diffuse) + 0.16 * highlight;
            Projected {
                xy: origin + Vec2::new(pos.x, -pos.y) * scale,
                depth: pos.z,
                intensity: intensity.clamp(0.0, 1.0),
            }
        })
        .collect();

    let mut samples = vec![Sample::EMPTY; stride * rows];
    for tri in &mesh.triangles {
        rasterize(tri.map(|i| vertices[i as usize]), &mut samples, stride);
    }
    for (y, row) in frame.cells.chunks_exact_mut(width).enumerate() {
        for (x, cell) in row.iter_mut().enumerate() {
            let mut sum = 0.0;
            for dy in 0..SY {
                let start = (y * SY + dy) * stride + x * SX;
                for sample in &samples[start..start + SX] {
                    sum += sample.intensity;
                }
            }
            let density = sum / (SX * SY) as f32;
            *cell = RAMP[(density * (RAMP.len() - 1) as f32).round() as usize];
        }
    }
    frame
}

fn rasterize([a, b, c]: [Projected; 3], buffer: &mut [Sample], stride: usize) {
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
            let sample = &mut buffer[y * stride + x];
            if depth > sample.depth {
                sample.depth = depth;
                sample.intensity = u * a.intensity + v * b.intensity + w * c.intensity;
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
                })
                .to_vec(),
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        }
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
