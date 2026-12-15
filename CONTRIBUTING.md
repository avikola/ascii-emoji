# Contributing to ascii-emoji

I maintain this project independently and review contributions as time permits. The CLI is the supported interface. The Rust modules are shared by the CLI, examples, tests and benchmarks and may change between versions.

[Open an issue](https://github.com/avikola/ascii-emoji/issues/new/choose) with the exact command, emoji, operating system, terminal and expected result. For a rendering problem, include the output of `ascii-emoji --version` and a screenshot or exported frame. Copy the emoji as text too, since visually identical sequences can have different Unicode code points.

## Run the checks

Use stable Rust with rustfmt and Clippy. Run these from the repository root.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked -- --include-ignored
```

The full test run compiles all three examples and rasterizes all 4,009 bundled designs. For rendering changes, check a solid shape, a shape with holes and a multi-emoji sequence. Include before and after examples in the pull request, using the same settings for both.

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

## Changelog and releases

Summarize user-visible changes under `## Unreleased` in [the changelog](CHANGELOG.md). Group them under Added, Changed, Deprecated, Removed, Fixed or Security as needed. Skip routine maintenance that has no effect on users.

For a release, choose a [Semantic Versioning](https://semver.org/) version, update Cargo.toml and Cargo.lock, and move the entries under a dated heading such as `## [0.1.0] - YYYY-MM-DD`. Keep an empty Unreleased section above it. Preview the notes from the repository root with `python .github/scripts/release_notes.py v0.1.0` (Python 3.11+).

After merging the release changes, push the matching `vX.Y.Z` tag on the reviewed commit. [The release workflow](.github/workflows/release.yml) runs [the CI checks](.github/workflows/ci.yml) on that commit. Once they pass, the `github-release` job validates the tag and creates a GitHub release with the dated notes, platform archives and checksums. The `cargo-release` job then publishes the same commit to crates.io using [Trusted Publishing](https://crates.io/docs/trusted-publishing).

The crates.io publisher must match repository `avikola/ascii-emoji`, workflow filename `release.yml` and GitHub environment `crates-io`. The environment accepts only `v*` tags. No stored crates.io token is needed.

If only the registry job fails, check whether the version appeared on crates.io before retrying. If it is absent, correct the failure and re-run failed jobs on the original tag run. Leave the existing GitHub release and tag in place.
