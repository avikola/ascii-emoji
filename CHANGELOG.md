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

- The profile strip and pipeline examples now create their output directory when it is missing.
