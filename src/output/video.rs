//! Encode one silent H.264 cycle. No external programs or platform codecs.
use super::export::{Animation, pixels};
use crate::Frame;
use anyhow::{Context, Result, ensure};
use mp4::{AvcConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig};
use rusty_h264_common::{YuvFrame, nal::split_annex_b};
use rusty_h264_encoder::{Encoder, EncoderConfig};
use std::io::{Seek, Write};

pub(super) fn encode(
    out: impl Write + Seek,
    settings: &Animation,
    frames: impl Iterator<Item = Result<(Frame, u32)>>,
) -> Result<()> {
    let (width, height) = settings.dimensions();
    // Baseline uses one reference, no lookahead or B-frames, and needs
    // no High-profile extension in the MP4 AVC configuration record.
    let mut config = EncoderConfig::baseline(width, height);
    config.framerate = settings.fps.into();
    config.level_idc = level(width, height, settings.fps)?;
    config.qp = 18;
    let mut encoder =
        Encoder::new(config).map_err(|e| anyhow::anyhow!("Cannot start video encoder: {e:?}"))?;
    let mut image = YuvFrame::black(width, height);
    let mut writer = Mp4Writer::write_start(
        out,
        &Mp4Config {
            major_brand: "isom".parse()?,
            minor_version: 512,
            compatible_brands: vec!["isom".parse()?, "avc1".parse()?, "mp42".parse()?],
            timescale: 1000,
        },
    )?;
    let mut start_time = 0;
    for frame in frames {
        let (frame, duration) = frame?;
        // MP4 needs an opaque background, opposite to monochrome ink.
        let background = [255 - settings.paint.ink; 3];
        to_yuv(&pixels(&frame, settings.paint), background, &mut image);
        let bytes = encoder
            .encode_planes(&image.as_planes())
            .map_err(|e| anyhow::anyhow!("Video encoding failed: {e:?}"))?;
        let units = split_annex_b(&bytes);
        if start_time == 0 {
            let parameter = |kind: u8| {
                units
                    .iter()
                    .find(|n| n[0] & 31 == kind)
                    .map(|n| n.to_vec())
                    .context("Missing H.264 parameter set")
            };
            let track = TrackConfig::from(AvcConfig {
                width: width.try_into()?,
                height: height.try_into()?,
                seq_param_set: tag_bt709(&parameter(7)?)?,
                pic_param_set: parameter(8)?,
            });
            writer.add_track(&track)?;
        }
        let mut sample = Vec::new();
        let mut is_sync = false;
        for unit in units {
            match unit[0] & 31 {
                7 | 8 => continue,
                5 => is_sync = true,
                _ => {}
            }
            sample.extend_from_slice(&u32::try_from(unit.len())?.to_be_bytes());
            sample.extend_from_slice(unit);
        }
        ensure!(!sample.is_empty(), "Missing video frame");
        writer.write_sample(
            1,
            &Mp4Sample {
                start_time,
                duration,
                rendering_offset: 0,
                is_sync,
                bytes: sample.into(),
            },
        )?;
        start_time += u64::from(duration);
    }
    ensure!(
        encoder.flush().is_empty(),
        "Unexpected buffered video frames"
    );
    writer.write_end()?;
    Ok(())
}

/// Convert straight-alpha RGBA over a solid background to limited-range
/// BT.709 4:2:0. Chroma is stored at half resolution, so each 2 × 2 block
/// takes its colour from the glyph pixels alone. Averaging in the background
/// would wash out one-pixel strokes. Luma still draws the exact shapes.
fn to_yuv(rgba: &[u8], background: [u8; 3], image: &mut YuvFrame) {
    let width = image.width;
    let rgb = |i: usize, glyph: bool| -> Option<[f32; 3]> {
        let p = &rgba[4 * i..4 * i + 4];
        match (p[3] != 0, glyph) {
            (true, _) => Some([p[0], p[1], p[2]]),
            (false, false) => Some(background),
            (false, true) => None,
        }
        .map(|c| c.map(|c| f32::from(c) / 255.))
    };
    let luma = |[r, g, b]: [f32; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    for (i, y) in image.y.iter_mut().enumerate() {
        *y = (16. + 219. * luma(rgb(i, false).unwrap_or_default())).round() as u8;
    }
    for (j, (u, v)) in image.u.iter_mut().zip(&mut image.v).enumerate() {
        let (cx, cy) = (j % (width / 2) * 2, j / (width / 2) * 2);
        let block = [0, 1, width, width + 1].map(|d| cy * width + cx + d);
        let glyph = block.iter().any(|&i| rgba[4 * i + 3] != 0);
        let mut sum = [0.; 2];
        let mut count = 0.;
        for c in block.into_iter().filter_map(|i| rgb(i, glyph)) {
            let y = luma(c);
            sum[0] += (c[2] - y) / 1.8556;
            sum[1] += (c[0] - y) / 1.5748;
            count += 1.;
        }
        *u = (128. + 224. * sum[0] / count).round() as u8;
        *v = (128. + 224. * sum[1] / count).round() as u8;
    }
}

/// Add VUI to the encoder's sequence parameter set, declaring limited-range
/// BT.709 so players convert colours the same way. The encoder writes the VUI
/// flag as the last bit before the RBSP stop bit.
fn tag_bt709(sps: &[u8]) -> Result<Vec<u8>> {
    let mut rbsp = Vec::with_capacity(sps.len());
    let mut zeros = 0;
    for &byte in &sps[1..] {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        rbsp.push(byte);
    }
    let mut bits: Vec<bool> = rbsp
        .iter()
        .flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 == 1))
        .collect();
    let stop = bits
        .iter()
        .rposition(|&b| b)
        .context("Malformed H.264 SPS")?;
    ensure!(stop > 0 && !bits[stop - 1], "Unexpected H.264 VUI");
    bits.truncate(stop - 1);
    let mut push = |value: u32, len: u32| bits.extend((0..len).rev().map(|i| value >> i & 1 == 1));
    push(1, 1); // vui_parameters_present_flag
    push(0, 2); // aspect ratio and overscan info absent
    push(1, 1); // video_signal_type_present_flag
    push(5, 3); // video_format: unspecified
    push(0, 1); // video_full_range_flag: limited
    push(1, 1); // colour_description_present_flag
    push(0x01_01_01, 24); // BT.709 primaries, transfer and matrix
    push(0, 7); // no chroma location, timing, HRD, pic_struct or restrictions
    push(1, 1); // rbsp_stop_one_bit
    bits.resize(bits.len().next_multiple_of(8), false);
    let mut out = vec![sps[0]];
    let mut zeros = 0;
    for byte in bits
        .chunks(8)
        .map(|c| c.iter().fold(0, |a, &b| a << 1 | u8::from(b)))
    {
        if zeros >= 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    Ok(out)
}

// H.264 Annex A, table A-1: level, macroblocks/frame, macroblocks/second.
fn level(width: usize, height: usize, fps: u16) -> Result<u8> {
    let blocks = width.div_ceil(16) * height.div_ceil(16);
    [
        (30, 1620, 40500),
        (31, 3600, 108000),
        (32, 5120, 216000),
        (40, 8192, 245760),
        (42, 8704, 522240),
        (50, 22080, 589824),
        (51, 36864, 983040),
        (52, 36864, 2073600),
        (60, 139264, 4177920),
    ]
    .into_iter()
    .find(|&(_, size, rate)| blocks <= size && blocks * usize::from(fps) <= rate)
    .map(|(level, _, _)| level)
    .context("Reduce video size or frame rate")
}
#[test]
fn level_accounts_for_frame_rate() {
    assert_eq!(level(640, 640, 24).unwrap(), 30);
    assert_eq!(level(640, 640, 60).unwrap(), 31);
    assert_eq!(level(3360, 3360, 60).unwrap(), 60);
}

#[test]
fn yuv_matches_bt709_reference_colours() {
    let mut image = YuvFrame::black(2, 2);
    let red = [255, 0, 0, 255].repeat(4);
    to_yuv(&red, [0; 3], &mut image);
    assert_eq!((image.y[0], image.u[0], image.v[0]), (63, 102, 240));
    to_yuv(&[0; 16], [255; 3], &mut image);
    assert_eq!((image.y[0], image.u[0], image.v[0]), (235, 128, 128));
}
#[test]
fn vui_follows_the_original_parameters() {
    // Baseline SPS from the encoder for 64 × 64, ending in a 0 VUI flag.
    let config = rusty_h264_encoder::EncoderConfig::baseline(64, 64);
    let mut encoder = Encoder::new(config).unwrap();
    let bytes = encoder
        .encode_planes(&YuvFrame::black(64, 64).as_planes())
        .unwrap();
    let units = split_annex_b(&bytes);
    let sps = units.iter().find(|n| n[0] & 31 == 7).unwrap();
    let tagged = tag_bt709(sps).unwrap();
    assert!(tagged.len() > sps.len() && tagged[..4] == sps[..4]);
}
