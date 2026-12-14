# Changelog

## Unreleased

### Added

- Spin one emoji or cycle through a sequence in 2D or 3D.
- Control playback in the terminal, print a still or export a transparent WebP loop.
- Adjust grid density, symbol count, contrast, depth and playback speed independently.
- Render offline with 4,009 bundled Twemoji designs.

### Changed

- Animated WebP export now enforces the 4 GiB minus 2 bytes RIFF file size limit before writing each encoded frame, returning an actionable error suggesting lower width, spacing or fps.

### Fixed

- WebP exports now preserve exact loop duration and even rotation across all frame-rate and speed combinations instead of rounding frame counts per half-turn.
- The profile strip and pipeline examples now create their output directory when it is missing.
- WebP exports now write to a temporary file in the destination directory before publishing without overwriting existing files, preventing partial outputs when an export fails or is interrupted.
