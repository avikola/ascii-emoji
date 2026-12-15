//! Encode one silent H.264 cycle. No external programs or platform codecs.
use super::{Animation, pixels};
use crate::Frame;
use anyhow::{Context, Result, ensure};
use mp4::{AvcConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig};
use rusty_h264_common::{YuvFrame, nal::split_annex_b};
use rusty_h264_encoder::{Encoder, EncoderConfig, Preset};
use std::io::{Seek, Write};

pub(super) fn encode(
    out: impl Write + Seek,
    settings: &Animation,
    frames: impl Iterator<Item = Result<(usize, Frame, u32)>>,
) -> Result<()> {
    let (width, height) = settings.dimensions();
    let mut config = EncoderConfig::new(width, height);
    config.preset = Preset::Fast;
    config.framerate = settings.fps.into();
    // Keep each sample in display order, with no buffered frames on cancellation.
    config.bframes = 0;
    config.lookahead = 0;
    config.mbtree = false;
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
