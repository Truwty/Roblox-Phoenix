#![forbid(unsafe_code)]

//! Non-destructive processing of image files explicitly selected by the user.
//! Source files are never modified and the module has no Roblox client integration.

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::{
    fs,
    path::{Path, PathBuf},
};
use thiserror::Error;
use uuid::Uuid;

const MAX_INPUT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DIMENSION: u32 = 8192;
const MAX_PIXELS: u64 = 40_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotEffect {
    Grayscale,
    Sepia,
    Warm,
    Cool,
    HighContrast,
}

impl ScreenshotEffect {
    pub const ALL: [Self; 5] = [
        Self::Grayscale,
        Self::Sepia,
        Self::Warm,
        Self::Cool,
        Self::HighContrast,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Grayscale => "Grayscale",
            Self::Sepia => "Sepia",
            Self::Warm => "Warm",
            Self::Cool => "Cool",
            Self::HighContrast => "High contrast",
        }
    }
}

#[derive(Debug, Error)]
pub enum ScreenshotEffectError {
    #[error("selected source file could not be read")]
    Io(#[from] std::io::Error),
    #[error("selected file is not a supported image")]
    Decode(#[from] image::ImageError),
    #[error("image exceeds the 64 MiB, 8192px or 40-million-pixel processing limit")]
    TooLarge,
    #[error("source path must point to an image file")]
    InvalidSource,
}

/// Applies an effect to an in-memory image. Alpha values are always preserved.
pub fn apply_effect(image: &mut RgbaImage, effect: ScreenshotEffect) {
    for pixel in image.pixels_mut() {
        let [r, g, b, alpha] = pixel.0;
        let (red, green, blue) = match effect {
            ScreenshotEffect::Grayscale => {
                let y = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
                (y, y, y)
            }
            ScreenshotEffect::Sepia => (
                0.393 * f32::from(r) + 0.769 * f32::from(g) + 0.189 * f32::from(b),
                0.349 * f32::from(r) + 0.686 * f32::from(g) + 0.168 * f32::from(b),
                0.272 * f32::from(r) + 0.534 * f32::from(g) + 0.131 * f32::from(b),
            ),
            ScreenshotEffect::Warm => (
                f32::from(r) * 1.08,
                f32::from(g) * 1.02,
                f32::from(b) * 0.88,
            ),
            ScreenshotEffect::Cool => (
                f32::from(r) * 0.88,
                f32::from(g) * 1.01,
                f32::from(b) * 1.10,
            ),
            ScreenshotEffect::HighContrast => (
                (f32::from(r) - 128.0) * 1.22 + 128.0,
                (f32::from(g) - 128.0) * 1.22 + 128.0,
                (f32::from(b) - 128.0) * 1.22 + 128.0,
            ),
        };
        *pixel = Rgba([
            clamp_channel(red),
            clamp_channel(green),
            clamp_channel(blue),
            alpha,
        ]);
    }
}

/// Processes a selected image and writes a new PNG in a Phenoix-owned output directory.
pub fn process_copy(
    source: &Path,
    output_directory: &Path,
    effect: ScreenshotEffect,
) -> Result<PathBuf, ScreenshotEffectError> {
    let metadata = fs::metadata(source)?;
    if !metadata.is_file() || metadata.len() > MAX_INPUT_BYTES {
        return Err(ScreenshotEffectError::TooLarge);
    }
    let supported = matches!(
        source
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif"
    );
    if !supported {
        return Err(ScreenshotEffectError::InvalidSource);
    }

    // Inspect dimensions before decoding pixel data to avoid allocating oversized images.
    let reader = image::ImageReader::open(source)?;
    let (width, height) = reader.into_dimensions()?;
    validate_dimensions(width, height)?;
    let decoded = image::open(source)?;

    let mut image = decoded.to_rgba8();
    apply_effect(&mut image, effect);
    fs::create_dir_all(output_directory)?;

    let id = Uuid::now_v7();
    let temporary = output_directory.join(format!(".phenoix-{id}.tmp"));
    let destination = output_directory.join(format!("phenoix-{id}.png"));
    let result = DynamicImage::ImageRgba8(image).save_with_format(&temporary, ImageFormat::Png);
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(ScreenshotEffectError::Decode(error));
    }
    if let Err(error) = fs::rename(&temporary, &destination) {
        let _ = fs::remove_file(&temporary);
        return Err(ScreenshotEffectError::Io(error));
    }
    Ok(destination)
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), ScreenshotEffectError> {
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || pixels > MAX_PIXELS
    {
        return Err(ScreenshotEffectError::TooLarge);
    }
    Ok(())
}

fn clamp_channel(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_image_dimensions_are_rejected_before_decode() {
        assert!(matches!(
            validate_dimensions(9000, 9000),
            Err(ScreenshotEffectError::TooLarge)
        ));
        assert!(matches!(
            validate_dimensions(0, 20),
            Err(ScreenshotEffectError::TooLarge)
        ));
        assert!(validate_dimensions(1920, 1080).is_ok());
    }

    #[test]
    fn grayscale_equalises_rgb_and_preserves_alpha() {
        let mut image = RgbaImage::from_pixel(1, 1, Rgba([100, 50, 25, 117]));
        apply_effect(&mut image, ScreenshotEffect::Grayscale);
        let pixel = image.get_pixel(0, 0).0;
        assert_eq!(pixel[0], pixel[1]);
        assert_eq!(pixel[1], pixel[2]);
        assert_eq!(pixel[3], 117);
    }

    #[test]
    fn sepia_preserves_alpha_and_clamps_channels() {
        let mut image = RgbaImage::from_pixel(1, 1, Rgba([255, 255, 255, 80]));
        apply_effect(&mut image, ScreenshotEffect::Sepia);
        let pixel = image.get_pixel(0, 0).0;
        assert!(pixel[0] >= pixel[1]);
        assert!(pixel[1] >= pixel[2]);
        assert_eq!(pixel[3], 80);
    }

    #[test]
    fn cool_and_warm_presets_change_colour_channels() {
        let original = RgbaImage::from_pixel(1, 1, Rgba([100, 100, 100, 255]));
        let mut warm = original.clone();
        let mut cool = original;
        apply_effect(&mut warm, ScreenshotEffect::Warm);
        apply_effect(&mut cool, ScreenshotEffect::Cool);
        assert!(warm.get_pixel(0, 0)[0] > warm.get_pixel(0, 0)[2]);
        assert!(cool.get_pixel(0, 0)[2] > cool.get_pixel(0, 0)[0]);
    }
}
