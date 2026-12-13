use anyhow::{Result, ensure};
use ascii_emoji::{
    output::{terminal, webp},
    prepare, renderer,
};
use clap::{Parser, ValueEnum};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
};

#[derive(Clone, Copy, ValueEnum)]
enum Theme {
    Dark,
    Light,
}

#[derive(Parser)]
#[command(
    version,
    about = "Spin a single emoji in monochrome ASCII. Press q to quit."
)]
struct Args {
    /// One emoji, including compound sequences
    emoji: String,
    /// Maximum width in character cells
    #[arg(short, long, default_value_t=80, value_parser=clap::value_parser!(u16).range(12..=240))]
    width: u16,
    /// Rotation rate multiplier (0.25 to 4, one turn in 5 seconds at 1)
    #[arg(long, default_value_t = 1.)]
    speed: f32,
    /// Relief depth (0.05 to 1)
    #[arg(long, default_value_t = 0.45)]
    depth: f32,
    /// Frames per second
    #[arg(long,default_value_t=24,value_parser=clap::value_parser!(u16).range(4..=60))]
    fps: u16,
    /// Write a looping transparent WebP to a new file
    #[arg(short, long, value_name = "FILE.webp")]
    export: Option<PathBuf>,
    /// Background of the destination page (export only)
    #[arg(long, value_enum, requires = "export")]
    theme: Option<Theme>,
    /// Print one frame without terminal controls
    #[arg(long = "static", conflicts_with = "export")]
    still: bool,
}
fn main() -> Result<()> {
    let a = Args::parse();
    ensure!(
        (0.25..=4.).contains(&a.speed),
        "speed must be between 0.25 and 4"
    );
    let mesh = prepare(&a.emoji, a.depth)?;
    let width = usize::from(a.width);
    if let Some(path) = a.export {
        ensure!(
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("webp")),
            "choose a .webp file"
        );
        let ink = match a.theme.unwrap_or(Theme::Dark) {
            Theme::Dark => 255,
            Theme::Light => 0,
        };
        webp::export(&mesh, &path, width, a.fps, a.speed, ink)?;
    } else if a.still || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        use std::io::Write;
        let mut out = io::stdout().lock();
        for line in renderer::render(&mesh, 0., width, width.div_ceil(2)).lines() {
            writeln!(out, "{}", line.trim_end())?;
        }
    } else {
        terminal::play(&mesh, a.width, a.fps, a.speed)?;
    }
    Ok(())
}
