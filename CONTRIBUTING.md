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

Use a Conventional Commit title for your PR. The squash commit becomes the changelog entry, so describe the effect on users. Individual commits on your branch can use any format.

- `fix(webp): preserve frame timing` increments the patch version.
- `feat(cli): add a speed control` increments the minor version.
- `feat(cli)!: remove a flag` signals a breaking change. Before 1.0 this increments the minor version. After 1.0 it increments the major version.
- Use `docs:`, `ci:` or `chore:` for maintenance. These changes alone do not trigger a release.

To start a release, choose **Actions → Release preparation → Run workflow** on `main`. Release Please calculates the version from merged PRs since the last release. It opens a PR with the Cargo files, release manifest, changelog and README downloads if there are releasable changes.

While that PR is open, merges into `main` refresh it. Review the latest version and notes, and choose **Approve and run workflows** if GitHub requests approval for the bot's changes. All PRs must be current with `main` before merging. Let Release Please refresh the release branch so it can recalculate the version.

Merge the release PR to publish. [Release](.github/workflows/release.yml) creates a protected tag and draft at the merge commit and runs [CI](.github/workflows/ci.yml) on the tag. The `github-release` job verifies all three uploaded archives and the checksum file before publishing the immutable release. Then `cargo-release` publishes to crates.io using [Trusted Publishing](https://crates.io/docs/trusted-publishing).

Register repository `avikola/ascii-emoji`, workflow `release.yml` and environment `crates-io` on crates.io. The environment accepts only `v*` tags.

For recovery, rerun failed jobs first. If the dispatch failed or the artifacts expired, run `gh workflow run release.yml --ref vX.Y.Z` with the existing release tag. Recovery can replace assets in an unpublished draft. It leaves published downloads intact and skips versions already in the crates.io index.
