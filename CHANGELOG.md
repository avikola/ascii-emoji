# Changelog

## [0.2.0](https://github.com/avikola/ascii-emoji/compare/v0.1.0...v0.2.0) (2026-12-17)


### Features

* **cli:** add interactive previews and built-in MP4 export ([#12](https://github.com/avikola/ascii-emoji/issues/12)) ([0aba6ea](https://github.com/avikola/ascii-emoji/commit/0aba6eaa3bbd5251e0474847ea973c53f399194d))
* **cli:** color characters with the emoji beneath them ([#14](https://github.com/avikola/ascii-emoji/issues/14)) ([9b8239c](https://github.com/avikola/ascii-emoji/commit/9b8239c67578cc4e84eb71a96956c07eb91137d4))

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
