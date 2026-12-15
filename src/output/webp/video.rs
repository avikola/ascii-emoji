//! Encode one silent H.264 cycle. No external programs or platform codecs.
use super::{Animation, pixels};
use crate::Frame;
use anyhow::{Context, Result, ensure};
use mp4::{AvcConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig};
use rusty_h264_common::{YuvFrame, nal::split_annex_b};
use rusty_h264_encoder::{Encoder, EncoderConfig};
use std::io::{Seek, Write};

pub(super) fn encode(
    out: impl Write + Seek,
    settings: &Animation,
    frames: impl Iterator<Item = Result<(usize, Frame, u32)>>,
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
        let (_, frame, duration) = frame?;
        // Limited-range luma with neutral chroma. MP4 needs an opaque background.
        let white = settings.paint.ink != 0;
        for (y, rgba) in image
            .y
            .iter_mut()
            .zip(pixels(&frame, settings.paint).as_chunks::<4>().0)
        {
            *y = if (rgba[3] != 0) == white { 235 } else { 16 };
        }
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
                seq_param_set: parameter(7)?,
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
