//! Offline lookup and rasterization of the bundled Twemoji artwork.
use crate::Raster;
use anyhow::{Context, Result, ensure};
use flate2::read::ZlibDecoder;
use resvg::{tiny_skia, usvg};
use std::io::Read;
use unicode_segmentation::UnicodeSegmentation;

const CATALOG: &[u8] = include_bytes!("../../assets/twemoji.bin");
const KEY_BYTES: usize = 32;
const ENTRY_BYTES: usize = KEY_BYTES + 8;

// tools/import_twemoji.py writes a count, sorted (key, offset, length) records,
// and independent zlib streams. Only the selected SVG needs decompression.
fn catalog() -> (&'static [[u8; ENTRY_BYTES]], &'static [u8]) {
    let (count, rest) = CATALOG.split_at(4);
    let count = u32::from_le_bytes(count.try_into().unwrap()) as usize;
    let (entries, data) = rest.split_at(count * ENTRY_BYTES);
    (entries.as_chunks::<ENTRY_BYTES>().0, data)
}

fn lookup(input: &str) -> Result<&'static [u8]> {
    ensure!(
        input.graphemes(true).count() == 1 && !input.contains('\0'),
        "expected one emoji, e.g. 🔥"
    );
    // Presentation selectors differ between SVG filenames and emoji keyboards.
    let normalized = input.replace('\u{fe0f}', "");
    let mut key = [0; KEY_BYTES];
    ensure!(normalized.len() <= KEY_BYTES, "unsupported emoji sequence");
    key[..normalized.len()].copy_from_slice(normalized.as_bytes());
    let (index, data) = catalog();
    let i = index
        .binary_search_by(|entry| entry[..KEY_BYTES].cmp(&key))
        .ok()
        .context("no matching Twemoji artwork; try a single Unicode 17 emoji")?;
    let entry = &index[i];
    let offset = u32::from_le_bytes(entry[32..36].try_into().unwrap()) as usize;
    let len = u32::from_le_bytes(entry[36..].try_into().unwrap()) as usize;
    Ok(&data[offset..offset + len])
}

/// Render one emoji into a square raster of straight-alpha, sRGB pixels.
///
/// Accepts a single grapheme cluster and a side length of 1 to 4096 pixels.
pub fn rasterize(input: &str, size: usize) -> Result<Raster> {
    ensure!((1..=4096).contains(&size), "expected raster size 1..=4096");
    let mut svg = Vec::new();
    ZlibDecoder::new(lookup(input)?).read_to_end(&mut svg)?;
    let tree = usvg::Tree::from_data(&svg, &usvg::Options::default())?;
    let mut pixmap =
        tiny_skia::Pixmap::new(size as u32, size as u32).context("could not allocate raster")?;
    let scale = tiny_skia::Transform::from_scale(
        size as f32 / tree.size().width(),
        size as f32 / tree.size().height(),
    );
    resvg::render(&tree, scale, &mut pixmap.as_mut());
    let pixels = pixmap
        .pixels()
        .iter()
        .map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Ok(Raster { size, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_sequences_and_presentation_selectors() {
        for symbol in ["🔥", "💀", "💯", "😭", "👀", "🇨🇦", "👩🏾‍💻", "1️⃣", "👨‍👩‍👧‍👦"]
        {
            let raster = rasterize(symbol, 32).unwrap();
            assert_eq!(raster.pixels.len(), 1024);
            assert!(raster.pixels.iter().any(|p| p[3] == 255));
        }
        assert_eq!(lookup("❤").unwrap(), lookup("❤️").unwrap());
        assert_eq!(lookup("🏳‍🌈").unwrap(), lookup("🏳️‍🌈").unwrap());
    }

    #[test]
    fn rejects_unknown_or_multiple_inputs() {
        for input in ["", "x", "🔥🔥", " ", "🦊 ", "\0"] {
            assert!(lookup(input).is_err());
        }
        assert!(rasterize("🔥", 0).is_err());
    }

    #[test]
    #[ignore = "full catalog verification"]
    fn all_artwork_renders() {
        let (index, _) = catalog();
        assert_eq!(index.len(), 4009);
        for entry in index {
            let symbol = std::str::from_utf8(&entry[..KEY_BYTES])
                .unwrap()
                .trim_end_matches('\0');
            let raster = rasterize(symbol, 24).unwrap_or_else(|err| panic!("{symbol}: {err}"));
            assert!(raster.pixels.iter().any(|p| p[3] != 0), "{symbol}");
        }
    }
}
