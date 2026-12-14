//! Generate a synchronized profile strip with only one turning tile at a time.
use anyhow::Result;
use ascii_emoji::{Frame, output::webp, prepare, renderer::render};
use std::{f32::consts::TAU, fs::File, io::BufWriter};

const ICONS: [&str; 5] = ["🔥", "💀", "💯", "😭", "👀"];
const WIDTH: usize = 44;
const GAP: usize = 6;
const HEIGHT: usize = WIDTH / 2;
const STEPS: usize = 60;
fn main() -> Result<()> {
    std::fs::create_dir_all("assets/previews")?;
    let tiles = ICONS
        .iter()
        .map(|s| prepare(s, 0.38))
        .collect::<Result<Vec<_>>>()?;
    let cols = (WIDTH + GAP) * tiles.len() - GAP;
    let mut start = Frame {
        width: cols,
        height: HEIGHT,
        cells: vec![b' '; cols * HEIGHT],
    };
    for (index, mesh) in tiles.iter().enumerate() {
        let tile = render(mesh, 0., WIDTH, HEIGHT);
        for (row, line) in tile.cells.chunks(WIDTH).enumerate() {
            let x = row * cols + index * (WIDTH + GAP);
            start.cells[x..x + WIDTH].copy_from_slice(line);
        }
    }
    for (theme, ink) in [("dark", 255), ("light", 0)] {
        let turns = tiles.iter().enumerate().flat_map(|(index, mesh)| {
            (1..=STEPS).map(move |i| {
                let t = i as f32 / STEPS as f32;
                let angle = TAU * t - 0.42 * (TAU * t).sin();
                let tile = render(mesh, if i == STEPS { 0. } else { angle }, WIDTH, HEIGHT);
                (index * (WIDTH + GAP), tile, 40)
            })
        });
        let frames = std::iter::once((0, start.clone(), 320)).chain(turns);
        let out = BufWriter::new(File::create(format!(
            "assets/previews/profile-{theme}.webp"
        ))?);
        webp::strip(out, cols, HEIGHT, webp::Paint { ink, spacing: 0 }, frames)?;
    }
    Ok(())
}
