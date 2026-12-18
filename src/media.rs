use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use mp4::{AvcConfig, Bytes, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig};
use openh264::OpenH264API;
use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate};
use openh264::formats::{RgbSliceU8, YUVBuffer};
use ratatui::style::Color;

use crate::ascii::AsciiGrid;
use crate::cast::{apply_ansi_output, read_cast_file};
use crate::storage::SaveProgress;

pub const CELL_PX_WIDTH: u32 = 8;
pub const CELL_PX_HEIGHT: u32 = 16;
pub const MAX_MP4_LONG_EDGE: u32 = 1920;
pub const MAX_MP4_SHORT_EDGE: u32 = 1080;

const BG_RGB: [u8; 3] = [16, 16, 20];
const DEFAULT_FG_RGB: [u8; 3] = [235, 235, 235];

/// Computes even H.264-compatible `(width, height)` fitting within 1920x1080 (or 1080x1920).
pub fn mp4_target_dimensions(src_w: u32, src_h: u32) -> (u32, u32) {
    let (max_w, max_h) = if src_w >= src_h {
        (MAX_MP4_LONG_EDGE, MAX_MP4_SHORT_EDGE)
    } else {
        (MAX_MP4_SHORT_EDGE, MAX_MP4_LONG_EDGE)
    };
    if src_w <= max_w && src_h <= max_h {
        return ((src_w & !1).max(2), (src_h & !1).max(2));
    }
    let scale = (f64::from(max_w) / f64::from(src_w)).min(f64::from(max_h) / f64::from(src_h));
    let dst_w = (((f64::from(src_w) * scale).floor() as u32) & !1).clamp(2, max_w);
    let dst_h = (((f64::from(src_h) * scale).floor() as u32) & !1).clamp(2, max_h);
    (dst_w, dst_h)
}

/// Returns an 8x16 monospace bitmap glyph for characters used in ASCII rendering.
const fn glyph_8x16(ch: char) -> [u8; 16] {
    match ch {
        ' ' => [0; 16],
        '.' => [
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00,
            0x00, 0x00,
        ],
        ':' => [
            0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00,
            0x00, 0x00,
        ],
        '-' => [
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x7E, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00,
        ],
        '=' => [
            0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x7E, 0x00, 0x00, 0x7E, 0x7E, 0x00, 0x00, 0x00,
            0x00, 0x00,
        ],
        '+' => [
            0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x18, 0x7E, 0x7E, 0x18, 0x18, 0x18, 0x00, 0x00,
            0x00, 0x00,
        ],
        '*' => [
            0x00, 0x00, 0x00, 0x18, 0x5A, 0x3C, 0xFF, 0x3C, 0x5A, 0x18, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00,
        ],
        '#' => [
            0x00, 0x00, 0x24, 0x24, 0x24, 0x7E, 0x7E, 0x24, 0x24, 0x7E, 0x7E, 0x24, 0x24, 0x00,
            0x00, 0x00,
        ],
        '%' => [
            0x00, 0x00, 0x62, 0x94, 0x68, 0x08, 0x10, 0x10, 0x20, 0x2C, 0x52, 0x8C, 0x00, 0x00,
            0x00, 0x00,
        ],
        '@' => [
            0x00, 0x00, 0x3C, 0x42, 0x99, 0xA5, 0xAD, 0xAD, 0xAF, 0x90, 0x42, 0x3C, 0x00, 0x00,
            0x00, 0x00,
        ],
        _ => [
            0x00, 0x00, 0x3C, 0x3C, 0x3C, 0x3C, 0x3C, 0x3C, 0x3C, 0x3C, 0x3C, 0x3C, 0x00, 0x00,
            0x00, 0x00,
        ],
    }
}

/// Converts an xterm 256-color palette index into an RGB triplet.
pub fn ansi256_to_rgb(idx: u8) -> [u8; 3] {
    match idx {
        0 => [0, 0, 0],
        1 => [205, 49, 49],
        2 => [13, 188, 121],
        3 => [229, 229, 16],
        4 => [36, 114, 200],
        5 => [188, 63, 188],
        6 => [17, 168, 205],
        7 => [229, 229, 229],
        8 => [102, 102, 102],
        9 => [241, 76, 76],
        10 => [35, 209, 139],
        11 => [245, 245, 67],
        12 => [59, 142, 234],
        13 => [214, 112, 214],
        14 => [41, 184, 219],
        15 => [255, 255, 255],
        16..=231 => {
            const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let offset = idx - 16;
            let r = CUBE[usize::from(offset / 36)];
            let g = CUBE[usize::from((offset % 36) / 6)];
            let b = CUBE[usize::from(offset % 6)];
            [r, g, b]
        }
        232..=255 => {
            let gray = 8 + 10 * (idx - 232);
            [gray, gray, gray]
        }
    }
}

fn cell_fg_rgb(fg: Option<Color>) -> [u8; 3] {
    match fg {
        Some(Color::Rgb(r, g, b)) => [r, g, b],
        Some(Color::Indexed(idx)) => ansi256_to_rgb(idx),
        _ => DEFAULT_FG_RGB,
    }
}

/// Rasterizes an `AsciiGrid` into an RGB24 pixel buffer using the embedded 8x16 font.
pub fn rasterize_grid_rgb(grid: &AsciiGrid, out_rgb: &mut Vec<u8>) -> (u32, u32) {
    let px_w = u32::from(grid.width) * CELL_PX_WIDTH;
    let px_h = u32::from(grid.height) * CELL_PX_HEIGHT;
    let stride = (px_w as usize) * 3;
    let total_bytes = stride * (px_h as usize);

    out_rgb.resize(total_bytes, 0);
    for pixel in out_rgb.as_chunks_mut::<3>().0 {
        *pixel = BG_RGB;
    }

    for y in 0..grid.height {
        let base_y = (u32::from(y) * CELL_PX_HEIGHT) as usize;
        for x in 0..grid.width {
            let cell = grid.get(x, y);
            let glyph = glyph_8x16(cell.ch);
            let fg = cell_fg_rgb(cell.fg);
            let base_x = (u32::from(x) * CELL_PX_WIDTH) as usize;

            for (row_idx, &bits) in glyph.iter().enumerate() {
                if bits == 0 {
                    continue;
                }
                let py = base_y + row_idx;
                let row_offset = py * stride + base_x * 3;
                for col in 0..8usize {
                    if (bits & (0x80 >> col)) != 0 {
                        let idx = row_offset + col * 3;
                        out_rgb[idx] = fg[0];
                        out_rgb[idx + 1] = fg[1];
                        out_rgb[idx + 2] = fg[2];
                    }
                }
            }
        }
    }

    (px_w, px_h)
}

/// Renders an `AsciiGrid` as an RGB8 PNG image at `path`.
pub fn save_grid_as_png(grid: &AsciiGrid, path: &Path) -> Result<()> {
    if grid.is_empty() {
        bail!("Cannot export an empty frame to PNG");
    }

    let mut rgb_buf = Vec::new();
    let (px_w, px_h) = rasterize_grid_rgb(grid, &mut rgb_buf);

    let file = File::create(path).with_context(|| format!("Cannot create '{}'", path.display()))?;
    let mut writer = BufWriter::new(file);

    let mut encoder = png::Encoder::new(&mut writer, px_w, px_h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);

    let mut png_writer = encoder
        .write_header()
        .context("Failed to write PNG header")?;
    png_writer
        .write_image_data(&rgb_buf)
        .context("Failed to encode PNG image data")?;
    png_writer.finish().context("Failed to finalize PNG file")?;
    writer.flush()?;

    Ok(())
}

/// Splits an Annex-B H.264 byte stream into raw NAL unit payloads without start codes.
pub fn split_annex_b_nals(stream: &[u8]) -> Vec<&[u8]> {
    let mut starts: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    while i + 2 < stream.len() {
        if i + 3 < stream.len()
            && stream[i] == 0
            && stream[i + 1] == 0
            && stream[i + 2] == 0
            && stream[i + 3] == 1
        {
            starts.push((i, i + 4));
            i += 4;
        } else if stream[i] == 0 && stream[i + 1] == 0 && stream[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }

    let mut nals = Vec::with_capacity(starts.len());
    for (idx, &(_, payload_start)) in starts.iter().enumerate() {
        let mut payload_end = if idx + 1 < starts.len() {
            starts[idx + 1].0
        } else {
            stream.len()
        };
        while payload_end > payload_start && stream[payload_end - 1] == 0 {
            payload_end -= 1;
        }
        if payload_end > payload_start {
            nals.push(&stream[payload_start..payload_end]);
        }
    }
    nals
}

struct EncodedSample {
    start_ms: u64,
    duration_ms: u32,
    is_sync: bool,
    bytes: Vec<u8>,
}

/// Transcodes a `.cast` recording into an H.264/AVC MP4 file, reporting per-frame progress.
pub fn export_cast_to_mp4_with_progress(
    cast_path: &Path,
    mp4_path: &Path,
    extra_steps: usize,
    progress: Option<&SaveProgress>,
) -> Result<()> {
    let recording = read_cast_file(cast_path)?;
    if recording.events.is_empty() {
        bail!("Cannot export an empty recording to MP4");
    }

    if let Some(p) = progress {
        p.set_total(recording.events.len() + extra_steps + 1);
    }

    let mut grid = AsciiGrid::filled(recording.header.width, recording.header.height);
    let mut cursor = (0u16, 0u16);
    let mut fg: Option<Color> = None;
    let mut rgb_buf = Vec::new();
    let mut scaled_rgb = Vec::new();
    let mut resizer = Resizer::new();
    let resize_options =
        ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));

    let raw_w = u32::from(recording.header.width) * CELL_PX_WIDTH;
    let raw_h = u32::from(recording.header.height) * CELL_PX_HEIGHT;
    let (enc_w, enc_h) = mp4_target_dimensions(raw_w, raw_h);
    let needs_downscale = (enc_w, enc_h) != (raw_w, raw_h);

    let config = EncoderConfig::new()
        .bitrate(BitRate::from_bps(4_000_000))
        .max_frame_rate(FrameRate::from_hz(30.0))
        .skip_frames(false);
    let mut encoder = Encoder::with_api_config(OpenH264API::from_source(), config)
        .context("Failed to initialize H.264 encoder")?;

    let mut sps: Option<Vec<u8>> = None;
    let mut pps: Option<Vec<u8>> = None;
    let mut samples: Vec<EncodedSample> = Vec::with_capacity(recording.events.len());
    let video_dims = (enc_w, enc_h);

    for (idx, event) in recording.events.iter().enumerate() {
        apply_ansi_output(&mut grid, &mut cursor, &mut fg, &event.data);

        let (px_w, px_h) = rasterize_grid_rgb(&grid, &mut rgb_buf);
        let encode_buf: &[u8] = if needs_downscale {
            scaled_rgb.resize((enc_w as usize) * (enc_h as usize) * 3, 0);
            let src_img = ImageRef::new(px_w, px_h, &rgb_buf, PixelType::U8x3)?;
            let mut dst_img = Image::from_slice_u8(enc_w, enc_h, &mut scaled_rgb, PixelType::U8x3)?;
            resizer
                .resize(&src_img, &mut dst_img, &resize_options)
                .context("Failed to scale video frame for H.264")?;
            &scaled_rgb
        } else {
            &rgb_buf
        };

        let rgb_slice = RgbSliceU8::new(encode_buf, (enc_w as usize, enc_h as usize));
        let yuv = YUVBuffer::from_rgb_source(rgb_slice);
        let bitstream = encoder
            .encode(&yuv)
            .context("Failed to encode H.264 video frame")?;
        let raw = bitstream.to_vec();

        let mut avcc_sample = Vec::new();
        let mut is_sync = false;

        for nal in split_annex_b_nals(&raw) {
            let nal_type = nal[0] & 0x1F;
            match nal_type {
                7 => {
                    if sps.is_none() {
                        sps = Some(nal.to_vec());
                    }
                }
                8 => {
                    if pps.is_none() {
                        pps = Some(nal.to_vec());
                    }
                }
                _ => {
                    if nal_type == 5 {
                        is_sync = true;
                    }
                    let len = nal.len() as u32;
                    avcc_sample.extend_from_slice(&len.to_be_bytes());
                    avcc_sample.extend_from_slice(nal);
                }
            }
        }

        if !avcc_sample.is_empty() {
            let start_ms = (event.time.max(0.0) * 1000.0).round() as u64;
            let duration_ms = recording
                .events
                .get(idx + 1)
                .map(|next| ((next.time - event.time) * 1000.0).round().max(1.0) as u32)
                .unwrap_or(33);
            samples.push(EncodedSample {
                start_ms,
                duration_ms,
                is_sync,
                bytes: avcc_sample,
            });
        }

        if let Some(p) = progress {
            p.increment();
        }
    }

    let (Some(seq_param_set), Some(pic_param_set)) = (sps, pps) else {
        bail!("H.264 encoder did not emit SPS/PPS parameter sets");
    };
    if samples.is_empty() {
        bail!("H.264 encoder produced no video frames");
    }

    let mp4_config = Mp4Config {
        major_brand: "isom".parse().expect("valid fourcc"),
        minor_version: 512,
        compatible_brands: vec![
            "isom".parse().expect("valid fourcc"),
            "iso2".parse().expect("valid fourcc"),
            "avc1".parse().expect("valid fourcc"),
            "mp41".parse().expect("valid fourcc"),
        ],
        timescale: 1000,
    };

    let file = File::create(mp4_path)
        .with_context(|| format!("Cannot create '{}'", mp4_path.display()))?;
    let mut writer =
        Mp4Writer::write_start(BufWriter::new(file), &mp4_config).context("Failed to start MP4")?;

    let track_config = TrackConfig::from(AvcConfig {
        width: video_dims.0 as u16,
        height: video_dims.1 as u16,
        seq_param_set,
        pic_param_set,
    });
    writer
        .add_track(&track_config)
        .context("Failed to add H.264 video track")?;

    for sample in samples {
        writer
            .write_sample(
                1,
                &Mp4Sample {
                    start_time: sample.start_ms,
                    duration: sample.duration_ms,
                    rendering_offset: 0,
                    is_sync: sample.is_sync,
                    bytes: Bytes::from(sample.bytes),
                },
            )
            .context("Failed to write MP4 sample")?;
    }

    writer.write_end().context("Failed to finalize MP4 file")?;
    writer.into_writer().flush()?;

    if let Some(p) = progress {
        p.increment();
    }

    Ok(())
}

/// Transcodes a `.cast` recording into an H.264/AVC MP4 file without progress tracking.
#[cfg(test)]
pub fn export_cast_to_mp4(cast_path: &Path, mp4_path: &Path) -> Result<()> {
    export_cast_to_mp4_with_progress(cast_path, mp4_path, 0, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::AsciiCell;
    use crate::cast::CastRecorder;

    #[test]
    fn rasterize_and_save_png_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let png_path = dir.path().join("frame.png");
        let grid = AsciiGrid {
            width: 2,
            height: 1,
            cells: vec![
                AsciiCell {
                    ch: '@',
                    fg: Some(Color::Rgb(255, 0, 0)),
                },
                AsciiCell { ch: ' ', fg: None },
            ],
        };

        save_grid_as_png(&grid, &png_path).expect("save_grid_as_png should succeed");

        let decoder = png::Decoder::new(std::io::BufReader::new(File::open(&png_path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0u8; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(info.width, 16);
        assert_eq!(info.height, 16);

        let has_red = pixels.as_chunks::<3>().0.contains(&[255, 0, 0]);
        assert!(has_red);
    }

    #[test]
    fn split_annex_b_nals_handles_3_and_4_byte_start_codes() {
        let stream = [
            0, 0, 0, 1, 0x67, 0x42, 0x00, 0, 0, 1, 0x68, 0xCE, 0, 0, 0, 1, 0x65, 0xAA, 0xBB,
        ];
        let nals = split_annex_b_nals(&stream);
        assert_eq!(nals.len(), 3);
        assert_eq!(nals[0], &[0x67, 0x42]);
        assert_eq!(nals[1], &[0x68, 0xCE]);
        assert_eq!(nals[2], &[0x65, 0xAA, 0xBB]);
    }

    #[test]
    fn export_cast_to_mp4_produces_valid_avc1_mp4() {
        let dir = tempfile::tempdir().unwrap();
        let cast_path = dir.path().join("clip.cast");
        let mp4_path = dir.path().join("clip.mp4");

        let mut recorder = CastRecorder::start(4, 2).unwrap();
        let mut frame0 = AsciiGrid::filled(4, 2);
        frame0.set(
            0,
            0,
            AsciiCell {
                ch: '@',
                fg: Some(Color::Rgb(255, 80, 0)),
            },
        );
        let mut frame1 = frame0.clone();
        frame1.set(
            3,
            1,
            AsciiCell {
                ch: '#',
                fg: Some(Color::Rgb(0, 200, 255)),
            },
        );
        recorder.write_frame(&frame0).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        recorder.write_frame(&frame1).unwrap();
        recorder.finish().unwrap().persist(&cast_path).unwrap();

        export_cast_to_mp4(&cast_path, &mp4_path).expect("export_cast_to_mp4 should succeed");

        let file = File::open(&mp4_path).unwrap();
        let size = file.metadata().unwrap().len();
        let mp4 = mp4::Mp4Reader::read_header(std::io::BufReader::new(file), size).unwrap();
        assert_eq!(mp4.tracks().len(), 1);
        let track = mp4.tracks().values().next().unwrap();
        assert_eq!(track.track_type().unwrap(), mp4::TrackType::Video);
        assert!(track.sample_count() >= 2);
    }

    #[test]
    fn mp4_target_dimensions_clamps_zoomed_out_resolutions_to_even_1080p() {
        assert_eq!(mp4_target_dimensions(3200, 2400), (1440, 1080));
        assert_eq!(mp4_target_dimensions(4800, 3200), (1620, 1080));
        assert_eq!(mp4_target_dimensions(800, 3200), (480, 1920));
        assert_eq!(mp4_target_dimensions(960, 640), (960, 640));
    }

    #[test]
    fn export_cast_to_mp4_handles_zoomed_out_grid_above_4k() {
        let dir = tempfile::tempdir().unwrap();
        let cast_path = dir.path().join("zoomed_out.cast");
        let mp4_path = dir.path().join("zoomed_out.mp4");

        // 500x160 cells rasterize to 4000x2560 px, exceeding OpenH264's 3840x2160 limit.
        let mut recorder = CastRecorder::start(500, 160).unwrap();
        let mut frame0 = AsciiGrid::filled(500, 160);
        frame0.set(
            0,
            0,
            AsciiCell {
                ch: '@',
                fg: Some(Color::Rgb(255, 100, 50)),
            },
        );
        let mut frame1 = frame0.clone();
        frame1.set(
            499,
            159,
            AsciiCell {
                ch: '#',
                fg: Some(Color::Rgb(0, 220, 255)),
            },
        );
        recorder.write_frame(&frame0).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        recorder.write_frame(&frame1).unwrap();
        recorder.finish().unwrap().persist(&cast_path).unwrap();

        export_cast_to_mp4(&cast_path, &mp4_path)
            .expect("zoomed-out export_cast_to_mp4 should succeed");

        let file = File::open(&mp4_path).unwrap();
        let size = file.metadata().unwrap().len();
        let mp4 = mp4::Mp4Reader::read_header(std::io::BufReader::new(file), size).unwrap();
        assert_eq!(mp4.tracks().len(), 1);
        let track = mp4.tracks().values().next().unwrap();
        assert_eq!(track.track_type().unwrap(), mp4::TrackType::Video);
        assert!(track.width() <= 1920);
        assert!(track.height() <= 1080);
        assert!(track.sample_count() >= 2);
    }
}
