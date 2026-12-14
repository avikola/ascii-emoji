# Changelog

## Unreleased

## [0.1.0] - 2026-12-14

### Added

- Spin one emoji or cycle through a sequence in 2D or 3D.
- Control playback in the terminal, print a still or export a transparent WebP loop.
- Adjust grid density, symbol count, contrast, depth and playback speed independently.
- Render offline with 4,009 bundled Twemoji designs.

### Changed

- WebP export stops before a frame would exceed the 4 GiB minus 2 bytes file size limit and suggests reducing width, spacing or frame rate.

### Fixed

- WebP exports calculate frame timing over the full loop to avoid drift from rounding each half-turn separately.
- The profile strip and pipeline examples now create their output directory when it is missing.
- Failed or interrupted WebP exports no longer leave a partial file at the requested path. Existing files are never overwritten.
