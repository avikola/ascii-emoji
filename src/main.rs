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

#[derive(Clone, Copy, ValueEnum)]
enum Density {
    Sparse,
    Low,
    Medium,
    High,
}

impl Density {
    fn columns(self) -> u16 {
        match self {
            Self::Sparse => 24,
            Self::Low => 30,
            Self::Medium => 36,
            Self::High => 44,
        }
    }
}

#[derive(Parser)]
#[command(
    version,
    about = "Spin one or more emoji in monochrome ASCII. Press q to quit."
)]
struct Args {
    /// One or more emoji, together or space-separated
    #[arg(required=true,num_args=1..)]
    emoji: Vec<String>,
    /// Grid preset in columns (sparse 24, low 30, medium 36, high 44)
    #[arg(long, value_enum, conflicts_with = "width")]
    density: Option<Density>,
    /// Exact column limit instead of a preset (12–240, default 80)
    #[arg(short, long, value_parser=clap::value_parser!(u16).range(12..=240))]
    width: Option<u16>,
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
    /// Contrast applied before selecting characters (0.25 to 3)
    #[arg(long, default_value_t = 1.)]
    contrast: f32,
    /// Number of distinct printable symbols available to the renderer
    #[arg(long, visible_alias = "shades", value_enum, default_value = "11")]
    symbols: renderer::Shading,
    /// Single emoji default to 3d, sequences to 2d
    #[arg(long,value_parser=["2d","3d"])]
    mode: Option<String>,
    /// Extra padding around each exported glyph (0 to 3)
    #[arg(long,requires="export",default_value_t=0,value_parser=clap::value_parser!(u8).range(0..=3))]
    spacing: u8,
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
    use unicode_segmentation::UnicodeSegmentation;
    let symbols: Vec<_> = a
        .emoji
        .iter()
        .flat_map(|s| s.split_whitespace())
        .flat_map(|s| s.graphemes(true))
        .take(65)
        .collect();
    ensure!(
        (1..=64).contains(&symbols.len()),
        "enter between 1 and 64 emoji"
    );
    ensure!(
        (0.25..=3.).contains(&a.contrast),
        "contrast must be between 0.25 and 3"
    );
    let style = renderer::Style {
        contrast: a.contrast,
        shading: a.symbols,
        flat: a.mode.as_deref().map_or(symbols.len() > 1, |m| m == "2d"),
    };
    let meshes = symbols
        .into_iter()
        .map(|s| prepare(s, a.depth))
        .collect::<Result<Vec<_>>>()?;
    let columns = a.density.map(Density::columns).or(a.width).unwrap_or(80);
    let width = usize::from(columns);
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
        webp::export(
            &meshes,
            &path,
            width,
            a.fps,
            a.speed,
            webp::Paint {
                ink,
                spacing: a.spacing,
            },
            style,
        )?;
    } else if a.still || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        use std::io::Write;
        let mut out = io::stdout().lock();
        for line in renderer::sequence(&meshes, 0., width, width.div_ceil(2), style).lines() {
            writeln!(out, "{}", line.trim_end())?;
        }
    } else {
        terminal::play(&meshes, columns, a.fps, a.speed, style)?;
    }
    Ok(())
}
