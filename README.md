<h1 align="center">ascii-emoji</h1>

<p align="center">Turn emoji into spinning 2D or 3D ASCII art in your terminal, or export a looping WebP or MP4 video.</p>

<p align="center">
  <a href="https://github.com/avikola/ascii-emoji/actions/workflows/ci.yml"><img src="https://github.com/avikola/ascii-emoji/actions/workflows/ci.yml/badge.svg?branch=main" alt="Build and test status"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-2024-444444?logo=rust" alt="Rust 2024 edition"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/code-MIT-444444" alt="Code license MIT"></a>
</p>

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="assets/previews/profile-dark.webp"><img src="assets/previews/profile-light.webp" width="100%" alt="Fire, skull, hundred points, crying face and eyes take turns rotating in monochrome ASCII"></picture>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> · <a href="#examples">Examples</a> · <a href="#usage">Usage</a> · <a href="#how-it-works">How it works</a> · <a href="#development">Development</a>
</p>

## Quick start

### Download and run

Choose your system to download [v0.2.0](https://github.com/avikola/ascii-emoji/releases/tag/v0.2.0). Each download includes 4,009 Twemoji designs and runs offline without Rust.

| Download | Command to run |
|---|---|
| [Windows x64 (ZIP)](https://github.com/avikola/ascii-emoji/releases/download/v0.2.0/ascii-emoji-v0.2.0-x86_64-pc-windows-msvc.zip) | `.\ascii-emoji.exe '🔥'` |
| [macOS Apple Silicon (tar.gz)](https://github.com/avikola/ascii-emoji/releases/download/v0.2.0/ascii-emoji-v0.2.0-aarch64-apple-darwin.tar.gz) | `./ascii-emoji '🔥'` |
| [Linux x64 with glibc (tar.gz)](https://github.com/avikola/ascii-emoji/releases/download/v0.2.0/ascii-emoji-v0.2.0-x86_64-unknown-linux-gnu.tar.gz) | `./ascii-emoji '🔥'` |

Extract the archive and run the command from that folder. [Release checksums](https://github.com/avikola/ascii-emoji/releases/latest)

### Install with Cargo

With [Rust 1.88 or newer](https://rustup.rs/), install the published release from [crates.io](https://crates.io/crates/ascii-emoji).

```sh
cargo install --locked ascii-emoji
ascii-emoji '🔥'
```

### Interactive preview (from source)

Run `cargo run --release --locked` or launch the built executable without arguments.

#### Main menu

| Key | Action |
| --- | --- |
| ↑ / ↓ | Select a row |
| ← / → | Change the selected setting |
| Enter | Edit the emoji or activate the selected row |
| Space | Pause or resume |
| F | Open fullscreen |
| E | Open export |
| Q / Esc | Quit |

#### Fullscreen

| Key | Action |
| --- | --- |
| ← / → | Pause and step 10° backward or forward |
| Space | Pause or resume |
| Esc / F / Enter / Q | Return to the main menu |

#### Export

| Key | Action |
| --- | --- |
| ↑ / ↓ | Select a row |
| ← / → | Change format, text color or MP4 background |
| Enter on **File** | Edit the filename or path |
| B | Open Save As (Windows) |
| S | Save WebP or MP4 without overwriting existing files |
| Esc | Cancel a save or return to the main menu |

#### Editing emoji or filenames

| Key | Action |
| --- | --- |
| Enter | Apply |
| Ctrl+U | Clear the field |
| Esc | Discard changes |

## Examples

| Flat spin | Rounded relief | Continuous sequence | Emoji color |
| :---: | :---: | :---: | :---: |
| <picture><source media="(prefers-color-scheme: dark)" srcset="assets/previews/flat-dark.webp"><img src="assets/previews/flat-light.webp" width="180" alt="A flat flame turns edge-on and disappears"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="assets/previews/relief-dark.webp"><img src="assets/previews/relief-light.webp" width="180" alt="The same flame stays visible from the side in 3D"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="assets/previews/cycle-dark.webp"><img src="assets/previews/cycle-light.webp" width="180" alt="A crescent moon, star and sun swap places at each half-turn"></picture> | <img src="assets/previews/color.webp" width="180" alt="The flame turns in 3D with orange and yellow characters"> |
| `--mode 2d` | `--mode 3d` | `'🌙⭐☀️'` | `--color` |

```sh
ascii-emoji '🔥' --mode 2d --width 32 --fps 20 --speed 1.25
ascii-emoji '🔥' --mode 3d --width 32 --fps 20 --speed 1.25
ascii-emoji '🌙⭐☀️' --width 32 --fps 20 --speed 1.25
ascii-emoji '🔥' --color --width 32 --fps 20 --speed 1.25
```

`--color` gives each character the average color of the emoji beneath it. The characters themselves still show light and shade.

A single emoji defaults to **3D**. A sequence defaults to **2D** and switches to the next emoji at each half-turn, when the image is edge-on. Use `--mode 3d` on a sequence to make the depth taper away just before each swap.

<details>
<summary><strong>Compare density, variation and contrast</strong></summary>

Each variation changes one setting from the starting point at the top left. The stills use the first frame of the 3D render.

| Starting point | Fewer cells |
| :---: | :---: |
| <picture><source media="(prefers-color-scheme: dark)" srcset="assets/previews/base-dark.webp"><img src="assets/previews/base-light.webp" width="190" alt="Flame on a 44 by 22 grid with 11 symbols"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="assets/previews/sparse-dark.webp"><img src="assets/previews/sparse-light.webp" width="190" alt="Flame on a 44 by 22 grid with fewer characters"></picture> |
| `--width 44 --density medium` | `--width 44 --density sparse` |
| **Less variation** | **Higher contrast** |
| <picture><source media="(prefers-color-scheme: dark)" srcset="assets/previews/symbols-dark.webp"><img src="assets/previews/symbols-light.webp" width="190" alt="Flame drawn with only dots, plus signs and hashes"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="assets/previews/contrast-dark.webp"><img src="assets/previews/contrast-light.webp" width="190" alt="Flame with stronger separation between light and dark areas"></picture> |
| `--variation 3` | `--contrast 1.6` |

```sh
ascii-emoji '🔥' --width 44 --density medium --static
ascii-emoji '🔥' --width 44 --density sparse --static
ascii-emoji '🔥' --width 44 --density medium --variation 3 --static
ascii-emoji '🔥' --width 44 --density medium --contrast 1.6 --static
```

**Density** changes how many cells are filled at a fixed size. **Variation** sets how many different characters can fill them. **Contrast** adjusts brightness before the renderer chooses a character. Terminal fonts vary, so the same symbols can look heavier or lighter.

</details>

## Usage

```text
ascii-emoji [OPTIONS] <EMOJI>...
```

Pass 1–64 emoji together or separated by spaces. Flags, skin tone variants and joined emoji such as 👩🏾‍💻 count as one each. In a terminal, the grid shrinks to fit the window. Piping or redirecting the output prints one frame without terminal controls.

### CLI playback controls

| Key | Action |
| --- | --- |
| Space | Pause or resume |
| ← / → | Pause and step 10° backward or forward |
| ↑ / ↓ | Speed up or slow down |
| r | Reset orientation and speed |
| q / Esc / Ctrl+C | Quit |

### Export WebP or MP4

Both versions below have transparent backgrounds. Choose the theme of the page where the animation will appear. Use a new filename for each export.

```sh
ascii-emoji '🌙⭐☀️' --theme dark --export sky-dark.webp
ascii-emoji '🌙⭐☀️' --theme light --export sky-light.webp
```

For video, use a `.mp4` filename. The built-in H.264 encoder needs no additional software. The video plays one cycle with white text on black by default. Use `--theme light` for black text on white. With `--color`, the theme picks a black or white background.

```sh
ascii-emoji '🔥💀💯😭👀' --width 44 --density medium --variation 25 --export spin.mp4
```

### Options

| Option | Default | Values and behavior |
| --- | --- | --- |
| `--mode` | auto | `2d` or `3d` |
| `--density` | high | sparse, low, medium and high retain roughly 25%, 50%, 75% and 100% of characters |
| `-w`, `--width` | 80 | 12–240 columns, independent of density |
| `--variation` | 11 | 3, 5, 11 or 25 characters. Also accepts `--symbols` and `--shades` |
| `--contrast` | 1 | 0.25–3 |
| `--color` | off | Color characters from the emoji. Also accepts `--colour`. Piped output stays plain text |
| `--depth` | 0.45 | 3D relief depth, 0.05–1 |
| `--speed` | 1 | 0.25–4×. At 1× a full turn takes 5 seconds |
| `--fps` | 24 | 4–60 frames per second |
| `--static` | off | Print the first face and exit. Incompatible with `--export` |
| `-e`, `--export` | off | Write a new `.webp` loop or `.mp4` video |
| `--theme` | dark | Export white characters for `dark` or black for `light`. With `--color`, sets the MP4 background |
| `--spacing` | 0 | CLI-only glyph padding, 0–3 pixels per side. Increases image dimensions |

## How it works

![A flame shown as Twemoji artwork, a height map, a triangle mesh and the final ASCII frame](assets/previews/pipeline.webp)

1. **Read the shape.** The renderer looks up a Twemoji SVG and samples it on a 96 × 96 grid.
2. **Build the surface.** Distance from the silhouette controls the rounded edges. Color differences add small changes in height. The back mirrors the front, so lettering reverses halfway through a single spin.
3. **Draw the visible triangles.** A depth buffer keeps the nearest surface. 3D mode adds diffuse light and highlights. Flat mode removes depth and uses the original tones.
4. **Choose the characters.** Each cell averages eight samples. A dot leaves more background visible than a hash, so one ink color can produce many shades. With color on, each character also takes the average color of the artwork under it.

[Read the rendering notes](docs/rendering.md) for the geometry, lighting equations and animation timing.

## Development

To install the latest development version from GitHub, run `cargo install --locked --git https://github.com/avikola/ascii-emoji`.

Run the CLI, full test suite and benchmark from the repository root.

```sh
cargo run --release --locked -- '👀'
cargo test --release --locked -- --include-ignored
cargo bench --bench pipeline
```

The benchmark measures mesh preparation and rendering at 80 × 40 cells, excluding terminal output. See [Contributing](CONTRIBUTING.md) for the checks and commands that regenerate the artwork.

Found a rendering problem? [Open an issue](https://github.com/avikola/ascii-emoji/issues/new/choose) with the exact emoji, command, operating system and terminal.

## Credits

The Rust code is [MIT licensed](LICENSE). [Twemoji v17.0.3](https://github.com/jdecked/twemoji/tree/v17.0.3/assets/svg) by Twitter and contributors is licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The previews adapt that artwork into ASCII and use the same artwork license. See [full credits and catalog instructions](THIRD_PARTY_LICENSES.md).
