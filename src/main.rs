use anyhow::{Result, ensure};
use ascii_emoji::{
    output::{export, terminal},
    prepare_sequence,
    renderer::{self, Density},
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
    after_help = "Run without arguments in a terminal to open the interactive preview.",
    about = "Spin one or more emoji in ASCII. Press q to quit."
)]
struct Args {
    /// One or more emoji, together or space-separated
    #[arg(required=true,num_args=1..)]
    emoji: Vec<String>,
    /// Character coverage at the chosen width (sparse, low, medium, high)
    #[arg(long, value_enum)]
    density: Option<Density>,
    /// Column limit (12–240, default 80)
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
    /// Write a looping transparent WebP or one MP4 cycle to a new file
    #[arg(short, long, value_name = "FILE")]
    export: Option<PathBuf>,
    /// Background of the destination page (export only)
    #[arg(long, value_enum, requires = "export")]
    theme: Option<Theme>,
    /// Contrast applied before selecting characters (0.25 to 3)
    #[arg(long, default_value_t = 1.)]
    contrast: f32,
    /// Number of distinct printable symbols available to the renderer
    #[arg(long="variation", visible_aliases = ["symbols","shades"], value_enum, default_value = "11")]
    symbols: renderer::Shading,
    /// Color each character with the emoji beneath it
    #[arg(long, visible_alias = "colour")]
    color: bool,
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
    if std::env::args_os().len() == 1 && io::stdin().is_terminal() && io::stdout().is_terminal() {
        return terminal::interactive();
    }
    let a = Args::parse();
    ensure!(
        (0.25..=4.).contains(&a.speed),
        "speed must be between 0.25 and 4"
    );
    let meshes = prepare_sequence(a.emoji.iter().map(String::as_str), a.depth)?;
    ensure!(
        (0.25..=3.).contains(&a.contrast),
        "contrast must be between 0.25 and 3"
    );
    let style = renderer::Style {
        contrast: a.contrast,
        shading: a.symbols,
        density: a.density.unwrap_or(Density::High),
        flat: a.mode.as_deref().map_or(meshes.len() > 1, |m| m == "2d"),
        // Colour codes only reach a terminal. Pipes and files stay plain text.
        color: a.color && (a.export.is_some() || io::stdout().is_terminal()),
    };
    let columns = a.width.unwrap_or(80);
    let width = usize::from(columns);
    if let Some(path) = a.export {
        let ink = match a.theme.unwrap_or(Theme::Dark) {
            Theme::Dark => 255,
            Theme::Light => 0,
        };
        export::export(
            &meshes,
            &path,
            width,
            a.fps,
            a.speed,
            export::Paint {
                ink,
                spacing: a.spacing,
            },
            style,
        )?;
    } else if a.still || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        use std::io::Write;
        let mut out = io::stdout().lock();
        let frame = renderer::sequence(&meshes, 0., width, width.div_ceil(2), style);
        terminal::queue_frame(&mut out, &frame, None)?;
        out.flush()?;
    } else {
        terminal::play(&meshes, columns, a.fps, a.speed, style)?;
    }
    Ok(())
}
