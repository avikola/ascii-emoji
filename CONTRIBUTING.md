# Contributing to ascii-emoji

I maintain this project independently and review contributions as time permits. The CLI is the supported interface. The Rust modules are shared by the CLI, examples, tests and benchmarks and may change between versions.

[Open an issue](https://github.com/avikola/ascii-emoji/issues/new/choose) with the exact command, emoji, operating system, terminal and expected result. For a rendering problem, include the output of `ascii-emoji --version` and a screenshot or exported frame. Copy the emoji as text too, since visually identical sequences can have different Unicode code points.

## Run the checks

Use stable Rust with rustfmt and Clippy. Run these from the repository root.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked -- --include-ignored
cargo build --release --locked --examples
```

The full test run rasterizes all 4,009 bundled designs. For rendering changes, check a solid shape, a shape with holes and a multi-emoji sequence. Include before and after examples in the pull request, using the same settings for both.

## Check terminal changes

Run `cargo run --release --locked -- '🔥💀'` in an interactive terminal. Pause with Space, step both ways, resize the window and resume. Check that ↑ and ↓ change the speed and that r returns to the first face at the initial speed. Quit with q, then repeat with Esc and Ctrl+C. Each exit should restore the cursor, original screen and normal keyboard input.

## Regenerate the README images

These commands overwrite their respective previews in `assets/previews/`. Run the one that matches your change and review the resulting diff.

```sh
cargo run --release --locked --example profile
cargo run --release --locked --example gallery
cargo run --release --locked --example pipeline
```

- [profile](examples/profile.rs) draws the five rotating tiles at the top.
- [gallery](examples/gallery.rs) renders the 2D, 3D and sequence animations plus the four stills in both themes.
- [pipeline](examples/pipeline.rs) renders the four stages of the flame illustration.

For catalog updates, see [the import instructions and artwork license](THIRD_PARTY_LICENSES.md). For performance changes, run `cargo bench --bench pipeline` before and after on the same machine and include the grid size and build environment in the pull request.
