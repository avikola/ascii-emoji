//! Rebuild the README gallery from renderer output, without editing the images.
use anyhow::Result;
use ascii_emoji::{
    output::webp::{self, Paint},
    prepare,
    renderer::{self, Shading, Style},
};
use std::{fs, io::Cursor, path::Path};

fn main() -> Result<()> {
    let dir = Path::new("assets/previews");
    fs::create_dir_all(dir)?;
    let fire = [prepare("🔥", 0.45)?];
    let sky = [
        prepare("🌙", 0.45)?,
        prepare("⭐", 0.45)?,
        prepare("☀️", 0.45)?,
    ];
    for (theme, ink) in [("dark", 255), ("light", 0)] {
        let paint = Paint { ink, spacing: 0 };
        for (name, meshes, flat) in [
            ("flat", fire.as_slice(), true),
            ("relief", fire.as_slice(), false),
            ("cycle", sky.as_slice(), true),
        ] {
            let style = Style {
                flat,
                ..Style::default()
            };
            let mut out = Cursor::new(Vec::new());
            let frames = (0..meshes.len().max(2) * 40).map(|i| {
                let angle = std::f32::consts::PI * i as f32 / 40.;
                (0, renderer::sequence(meshes, angle, 32, 16, style), 50)
            });
            webp::strip(&mut out, 32, 16, paint, frames)?;
            fs::write(dir.join(format!("{name}-{theme}.webp")), out.into_inner())?;
        }
        if theme == "dark" {
            // Color ignores the ink, and the transparent loop suits both themes.
            let style = Style {
                color: true,
                ..Style::default()
            };
            let frames = (0..80).map(|i| {
                let angle = std::f32::consts::PI * i as f32 / 40.;
                (0, renderer::sequence(&fire, angle, 32, 16, style), 50)
            });
            let mut out = Cursor::new(Vec::new());
            webp::strip(&mut out, 32, 16, paint, frames)?;
            fs::write(dir.join("color.webp"), out.into_inner())?;
        }
        for (name, w, shading, contrast) in [
            ("sparse", 44, Shading::Full, 1.),
            ("base", 44, Shading::Full, 1.),
            ("symbols", 44, Shading::Three, 1.),
            ("contrast", 44, Shading::Full, 1.6),
        ] {
            let style = Style {
                density: if name == "sparse" {
                    ascii_emoji::renderer::Density::Sparse
                } else {
                    ascii_emoji::renderer::Density::Medium
                },
                shading,
                contrast,
                flat: false,
                color: false,
            };
            let frame = renderer::styled(&fire[0], 0., w, w / 2, style);
            let mut out = Cursor::new(Vec::new());
            webp::strip(&mut out, w, w / 2, paint, [(0, frame, 1000)])?;
            fs::write(dir.join(format!("{name}-{theme}.webp")), out.into_inner())?;
        }
    }
    Ok(())
}
