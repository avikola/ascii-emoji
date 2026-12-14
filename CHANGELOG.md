# Changelog

## Unreleased

### Added

- Spin one emoji or cycle through a sequence in 2D or 3D.
- Control playback in the terminal, print a still or export a transparent WebP loop.
- Adjust grid density, symbol count, contrast, depth and playback speed independently.
- Render offline with 4,009 bundled Twemoji designs.

### Fixed

- The profile strip and pipeline examples now create their output directory when it is missing.
- WebP exports now write to a temporary file in the destination directory before publishing without overwriting existing files, preventing partial outputs when an export fails or is interrupted.
