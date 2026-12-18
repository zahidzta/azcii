use std::fmt;

use anyhow::Result;
use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use ratatui::style::Color;

use crate::app::ColorSupport;
use crate::camera::RawFrame;

pub const ASCII_RAMP: &[u8] = b" .:-=+*#%@";

const fn build_brightness_lut() -> [char; 256] {
    let mut lut = [' '; 256];
    let max_idx = ASCII_RAMP.len() - 1;
    let mut b = 0usize;
    while b < 256 {
        let idx = (b * max_idx + 127) / 255;
        lut[b] = ASCII_RAMP[idx] as char;
        b += 1;
    }
    lut
}

const BRIGHTNESS_LUT: [char; 256] = build_brightness_lut();

/// Maps an 8-bit brightness value to an ASCII character using the prebuilt lookup table.
#[inline]
pub fn brightness_to_char(brightness: u8) -> char {
    BRIGHTNESS_LUT[usize::from(brightness)]
}

/// Computes Rec. 709 perceived brightness from an RGB pixel.
#[inline]
pub fn rgb_luminance(r: u8, g: u8, b: u8) -> u8 {
    ((54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b) + 128) >> 8) as u8
}

/// Maps an RGB pixel to the nearest 256-color ANSI palette index.
#[inline]
pub fn rgb_to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    if r == g && g == b {
        if r < 8 {
            return 16;
        }
        if r > 248 {
            return 231;
        }
        return 232 + (((u16::from(r) - 8) * 24) / 247) as u8;
    }

    let ri = (u16::from(r) * 5 + 127) / 255;
    let gi = (u16::from(g) * 5 + 127) / 255;
    let bi = (u16::from(b) * 5 + 127) / 255;
    16 + (36 * ri + 6 * gi + bi) as u8
}

/// Computes target `(width, height)` in terminal cells while correcting for ~2:1 cell proportions.
pub fn target_dimensions(
    src_width: u32,
    src_height: u32,
    max_width: u16,
    max_height: u16,
) -> Option<(u16, u16)> {
    if src_width == 0 || src_height == 0 || max_width == 0 || max_height == 0 {
        return None;
    }

    let height_for_max_w =
        (f64::from(max_width) * f64::from(src_height)) / (f64::from(src_width) * 2.0);
    if height_for_max_w <= f64::from(max_height) {
        let target_h = (height_for_max_w.round() as u16).clamp(1, max_height);
        Some((max_width, target_h))
    } else {
        let width_for_max_h =
            (f64::from(max_height) * 2.0 * f64::from(src_width)) / f64::from(src_height);
        let target_w = (width_for_max_h.round() as u16).clamp(1, max_width);
        Some((target_w, max_height))
    }
}

/// Color mode used when converting resized pixels into ASCII cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderColorMode {
    Monochrome,
    Ansi256,
    TrueColor,
}

impl RenderColorMode {
    /// Derives the active render color mode from terminal support and the user toggle.
    pub fn from_app(color_support: ColorSupport, color_enabled: bool) -> Self {
        if !color_enabled {
            return Self::Monochrome;
        }
        match color_support {
            ColorSupport::TrueColor => Self::TrueColor,
            ColorSupport::Ansi256 => Self::Ansi256,
            ColorSupport::None => Self::Monochrome,
        }
    }
}

/// Single rendered cell in the ASCII frame grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AsciiCell {
    pub ch: char,
    pub fg: Option<Color>,
}

/// Reusable grid of ASCII characters and optional foreground colors.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AsciiGrid {
    pub width: u16,
    pub height: u16,
    pub cells: Vec<AsciiCell>,
}

impl AsciiGrid {
    /// Creates a blank grid of `width` x `height` filled with unstyled spaces.
    pub fn filled(width: u16, height: u16) -> Self {
        let len = usize::from(width) * usize::from(height);
        Self {
            width,
            height,
            cells: vec![AsciiCell { ch: ' ', fg: None }; len],
        }
    }

    /// Returns whether the grid has no visible cells.
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0 || self.cells.is_empty()
    }

    /// Returns the cell at `(x, y)` in grid coordinates.
    pub fn get(&self, x: u16, y: u16) -> AsciiCell {
        self.cells[usize::from(y) * usize::from(self.width) + usize::from(x)]
    }

    /// Updates the cell at `(x, y)` if within grid bounds.
    pub fn set(&mut self, x: u16, y: u16, cell: AsciiCell) {
        if x < self.width && y < self.height {
            self.cells[usize::from(y) * usize::from(self.width) + usize::from(x)] = cell;
        }
    }

    /// Resets dimensions and clears cells without releasing backing capacity.
    pub fn clear(&mut self) {
        self.width = 0;
        self.height = 0;
        self.cells.clear();
    }
}

/// Converts raw RGB frames into `AsciiGrid` while reusing internal resize buffers.
pub struct AsciiRenderer {
    resizer: Resizer,
    resized_rgb: Vec<u8>,
}

impl fmt::Debug for AsciiRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AsciiRenderer")
            .field("resized_rgb_len", &self.resized_rgb.len())
            .finish()
    }
}

impl Default for AsciiRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl AsciiRenderer {
    /// Creates a new renderer with reusable buffers.
    pub fn new() -> Self {
        Self {
            resizer: Resizer::new(),
            resized_rgb: Vec::new(),
        }
    }

    /// Resizes `frame` for `(max_width, max_height)` and populates `out` with ASCII cells.
    pub fn render_into(
        &mut self,
        frame: &RawFrame,
        max_width: u16,
        max_height: u16,
        color_mode: RenderColorMode,
        out: &mut AsciiGrid,
    ) -> Result<()> {
        let Some((target_w, target_h)) =
            target_dimensions(frame.width, frame.height, max_width, max_height)
        else {
            out.clear();
            return Ok(());
        };

        let src_image = ImageRef::new(frame.width, frame.height, &frame.rgb, PixelType::U8x3)?;

        let pixel_count = usize::from(target_w) * usize::from(target_h);
        self.resized_rgb.resize(pixel_count * 3, 0);

        let mut dst_image = Image::from_slice_u8(
            u32::from(target_w),
            u32::from(target_h),
            &mut self.resized_rgb,
            PixelType::U8x3,
        )?;

        let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Box));
        self.resizer.resize(&src_image, &mut dst_image, &options)?;

        out.width = target_w;
        out.height = target_h;
        out.cells.clear();
        out.cells.reserve(pixel_count);

        let row_bytes = usize::from(target_w) * 3;
        for row in self.resized_rgb.chunks_exact(row_bytes) {
            for &[r, g, b] in row.as_chunks::<3>().0.iter().rev() {
                let ch = brightness_to_char(rgb_luminance(r, g, b));
                let fg = match color_mode {
                    RenderColorMode::Monochrome => None,
                    RenderColorMode::Ansi256 => Some(Color::Indexed(rgb_to_ansi256(r, g, b))),
                    RenderColorMode::TrueColor => Some(Color::Rgb(r, g, b)),
                };
                out.cells.push(AsciiCell { ch, fg });
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_frame(width: u32, height: u32, r: u8, g: u8, b: u8) -> RawFrame {
        let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
        for _ in 0..(width * height) {
            rgb.extend_from_slice(&[r, g, b]);
        }
        RawFrame { width, height, rgb }
    }

    #[test]
    fn target_dimensions_preserve_aspect_ratio_with_2_to_1_cell_correction() {
        assert_eq!(target_dimensions(640, 480, 100, 30), Some((80, 30)));
        assert_eq!(target_dimensions(640, 480, 40, 20), Some((40, 15)));
        assert_eq!(target_dimensions(100, 100, 40, 40), Some((40, 20)));
        assert_eq!(target_dimensions(0, 480, 80, 24), None);
        assert_eq!(target_dimensions(640, 480, 0, 24), None);
    }

    #[test]
    fn brightness_lut_is_monotonic_and_covers_ramp_ends() {
        assert_eq!(brightness_to_char(0), ' ');
        assert_eq!(brightness_to_char(255), '@');

        let ramp_pos = |c: char| {
            ASCII_RAMP
                .iter()
                .position(|&byte| byte as char == c)
                .expect("char must belong to ASCII_RAMP")
        };

        let mut prev = 0usize;
        for b in 0..=255u8 {
            let pos = ramp_pos(brightness_to_char(b));
            assert!(pos >= prev);
            prev = pos;
        }
    }

    #[test]
    fn monochrome_render_maps_dark_and_bright_without_colors() {
        let mut renderer = AsciiRenderer::new();
        let mut grid = AsciiGrid::default();

        let dark = solid_frame(8, 8, 0, 0, 0);
        renderer
            .render_into(&dark, 4, 4, RenderColorMode::Monochrome, &mut grid)
            .expect("dark render should succeed");
        assert_eq!((grid.width, grid.height), (4, 2));
        assert!(grid.cells.iter().all(|c| c.ch == ' ' && c.fg.is_none()));

        let bright = solid_frame(8, 8, 255, 255, 255);
        renderer
            .render_into(&bright, 4, 4, RenderColorMode::Monochrome, &mut grid)
            .expect("bright render should succeed");
        assert!(grid.cells.iter().all(|c| c.ch == '@' && c.fg.is_none()));
    }

    #[test]
    fn colored_renders_emit_truecolor_and_ansi256_values() {
        let mut renderer = AsciiRenderer::new();
        let mut grid = AsciiGrid::default();

        let red = solid_frame(8, 8, 255, 0, 0);
        renderer
            .render_into(&red, 4, 4, RenderColorMode::TrueColor, &mut grid)
            .expect("truecolor render should succeed");
        assert!(
            grid.cells
                .iter()
                .all(|c| c.fg == Some(Color::Rgb(255, 0, 0)))
        );

        renderer
            .render_into(&red, 4, 4, RenderColorMode::Ansi256, &mut grid)
            .expect("ansi256 red render should succeed");
        assert!(grid.cells.iter().all(|c| c.fg == Some(Color::Indexed(196))));

        let gray = solid_frame(8, 8, 128, 128, 128);
        renderer
            .render_into(&gray, 4, 4, RenderColorMode::Ansi256, &mut grid)
            .expect("ansi256 gray render should succeed");
        assert!(grid.cells.iter().all(|c| match c.fg {
            Some(Color::Indexed(idx)) => (232..=255).contains(&idx),
            _ => false,
        }));
    }

    #[test]
    fn render_into_reuses_grid_capacity_across_frames() {
        let mut renderer = AsciiRenderer::new();
        let mut grid = AsciiGrid::default();
        let frame = solid_frame(32, 24, 100, 150, 200);

        renderer
            .render_into(&frame, 20, 10, RenderColorMode::TrueColor, &mut grid)
            .expect("first render should succeed");
        let cap_after_first = grid.cells.capacity();

        renderer
            .render_into(&frame, 20, 10, RenderColorMode::Monochrome, &mut grid)
            .expect("second render should succeed");
        assert_eq!(grid.cells.capacity(), cap_after_first);
    }

    #[test]
    fn render_into_mirrors_image_horizontally() {
        let mut renderer = AsciiRenderer::new();
        let mut grid = AsciiGrid::default();

        // Left half black, right half white in raw camera frame -> mirrored to white on left, black on right.
        let width = 8u32;
        let height = 4u32;
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for _y in 0..height {
            for x in 0..width {
                if x < width / 2 {
                    rgb.extend_from_slice(&[0, 0, 0]);
                } else {
                    rgb.extend_from_slice(&[255, 255, 255]);
                }
            }
        }
        let frame = RawFrame { width, height, rgb };

        renderer
            .render_into(&frame, 8, 4, RenderColorMode::Monochrome, &mut grid)
            .expect("mirrored render should succeed");

        assert_eq!(grid.get(0, 0).ch, '@');
        assert_eq!(grid.get(grid.width - 1, 0).ch, ' ');
    }
}
