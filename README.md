# ascii-emoji

Spin an emoji in your terminal or export a transparent, looping WebP. The Rust renderer turns a single Twemoji SVG into a rounded 3D relief and shades it with ASCII characters. It runs offline on the CPU.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/previews/profile-dark.webp">
    <img alt="Fire, skull, hundred points, loudly crying face and eyes taking turns spinning in ASCII" src="assets/previews/profile-light.webp" width="100%">
  </picture>
</p>

## Try it

With a recent stable [Rust toolchain](https://rustup.rs/), run

```sh
cargo install --locked --git https://github.com/avikola/ascii-emoji
ascii-emoji '🔥'
```

Press **Space** to pause, **← / →** to step through a turn, **↑ / ↓** to change speed, **r** to reset, or **q** to quit. The animation fits the terminal as you resize it.

```sh
ascii-emoji '👩🏾‍💻' --width 96 --speed 1.5
ascii-emoji '🪐' --depth 0.25 --static
ascii-emoji '💀' --export skull.webp --theme dark --fps 24
```

Pass one emoji, including a flag, skin tone or joined sequence. The binary contains 4,009 designs from Twemoji 17.0.3. Redirecting output to a file or pipe prints one frame without terminal escape codes.

| Option | Default | Meaning |
| --- | --- | --- |
| `--width` | 80 | Maximum columns, 12–240 |
| `--speed` | 1 | Rotation multiplier, 0.25–4. One turn takes five seconds at 1× |
| `--depth` | 0.45 | Relief thickness, 0.05–1 |
| `--fps` | 24 | Frames per second, 4–60 |
| `--static` | off | Print the front face and exit |
| `--export` | off | Write a new animated WebP. Existing files are preserved |
| `--theme` | dark | Export white characters for a dark page or black for a light page |

## From SVG to ASCII

![Flame as original artwork, relief height, a coarse triangle mesh and final ASCII](assets/previews/pipeline.webp)

1. **Sample the artwork.** Look up the Unicode sequence in the embedded catalog, decompress its SVG and rasterize it onto a 96 × 96 grid.
2. **Shape the surface.** A two-pass distance transform measures how far each point sits inside the silhouette. Depth grows quickly near the rim and levels off toward the center. A warm grayscale filter helps separate similarly bright colors, such as blue tears on a yellow face.
3. **Close the mesh.** Clip triangles at the half-opacity contour, mirror the surface, then join both sides at the rim. The back is a reflection, so lettering reads backwards halfway around.
4. **Shade the frame.** Rotate around the vertical axis, project orthographically and keep the nearest fragment at each sample. Diffuse and specular lighting determine character density. Each terminal cell averages eight samples to account for its tall shape.

The [profile example](examples/profile.rs) builds the strip above. Each turn replaces just one tile in the WebP. The other four stay still, so the animation keeps its timing in a single file.

## Build and measure

```sh
cargo run --release --locked -- '👀'
cargo test --release --locked -- --include-ignored
cargo bench --bench pipeline
cargo run --release --example profile
cargo run --release --example pipeline
```

The benchmark measures mesh preparation, then renders 120 frames per emoji at 80 × 40 without terminal I/O. It reports mesh buffer capacity separately from total process memory. On one Windows x64 run the five designs took 0.55–0.67 ms per frame. Run it locally to compare.

## Credits

[MIT](LICENSE) covers the Rust code. The bundled [Twemoji](https://github.com/jdecked/twemoji) artwork by Twitter and contributors and the adapted ASCII previews are licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See [artwork credits and catalog instructions](THIRD_PARTY_LICENSES.md).
