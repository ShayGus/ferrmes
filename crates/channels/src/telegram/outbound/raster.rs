//! Large Telegram photos are flattened onto white and resized before JPEG
//! encoding. Retain Pillow's per-pass rounding so the encoded bytes match.

use std::{
    f64::consts::PI,
    fs,
    io::{self, Cursor},
    panic::catch_unwind,
    path::Path,
};

use image::{ImageFormat, ImageReader, RgbImage};
use mozjpeg::{ColorSpace, Compress};
use tokio::task::spawn_blocking;
use tracing::warn;

const LIMIT: u32 = 1600;
const MIN_BYTES: usize = 1_048_576;
const PRECISION: u32 = 22;

fn raster(data: &[u8]) -> Option<ImageFormat> {
    match data {
        [137, b'P', b'N', b'G', 13, 10, 26, 10, ..] => Some(ImageFormat::Png),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some(ImageFormat::WebP),
        [b'B', b'M', ..] => Some(ImageFormat::Bmp),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => Some(ImageFormat::Tiff),
        _ => None,
    }
}

fn sinc(value: f64) -> f64 {
    if value == 0.0 {
        1.0
    } else {
        let angle = value * PI;
        angle.sin() / angle
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "The source image dimensions and scaled filter weights fit i32. Pillow truncates these coordinates toward zero."
)]
fn trunc(value: f64) -> i32 {
    value as i32
}

/// A shrinking image widens each Lanczos lobe. Clip the footprint at
/// either edge before normalizing the coefficients there.
fn weights(index: u32, source: u32, destination: u32) -> Option<(u32, Vec<i32>)> {
    let scale = f64::from(source) / f64::from(destination);
    let center = (f64::from(index) + 0.5) * scale;
    let radius = 3.0 * scale;
    let begin = u32::try_from(trunc(center - radius + 0.5).max(0)).ok()?;
    let end = u32::try_from(trunc(center + radius + 0.5))
        .ok()?
        .min(source);
    let reciprocal = scale.recip();
    let taps: Vec<_> = (begin..end)
        .map(|x| {
            let dist = (f64::from(x) - center + 0.5) * reciprocal;
            if (-3.0..3.0).contains(&dist) {
                sinc(dist) * sinc(dist / 3.0)
            } else {
                0.0
            }
        })
        .collect();
    let total: f64 = taps.iter().sum();
    if total == 0.0 {
        return None;
    }
    let taps = taps
        .into_iter()
        .map(|weight| trunc((weight / total * f64::from(1 << PRECISION)).round()))
        .collect();
    Some((begin, taps))
}

#[derive(Clone, Copy)]
enum Axis {
    Horizontal,
    Vertical,
}

fn pass(source: RgbImage, axis: Axis, destination: u32) -> Option<RgbImage> {
    let (width, height) = source.dimensions();
    let (length, other) = match axis {
        Axis::Horizontal => (width, height),
        Axis::Vertical => (height, width),
    };
    if length == destination {
        return Some(source);
    }
    let position = |index, offset| match axis {
        Axis::Horizontal => (index, offset),
        Axis::Vertical => (offset, index),
    };
    let (w, h) = position(destination, other);
    let mut result = RgbImage::new(w, h);
    for index in 0..destination {
        let (begin, filter) = weights(index, length, destination)?;
        for offset in 0..other {
            let mut sum = [1_i64 << (PRECISION - 1); 3];
            for (tap, &weight) in (begin..).zip(&filter) {
                let (x, y) = position(tap, offset);
                let pixel = source.get_pixel(x, y);
                for (total, value) in sum.iter_mut().zip(pixel.0) {
                    *total += i64::from(value) * i64::from(weight);
                }
            }
            let (x, y) = position(index, offset);
            let pixel = result.get_pixel_mut(x, y);
            for (value, total) in pixel.0.iter_mut().zip(sum) {
                *value = u8::try_from((total >> PRECISION).clamp(0, 255)).ok()?;
            }
        }
    }
    Some(result)
}

fn pixels(path: &Path, data: &[u8]) -> Option<RgbImage> {
    if data.len() < MIN_BYTES
        || path
            .extension()
            .and_then(|v| v.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg"))
    {
        return None;
    }
    let format = raster(data)?;
    let image = ImageReader::with_format(Cursor::new(data), format)
        .decode()
        .ok()?;
    let rgb = if image.color().has_alpha() {
        let rgba = image.into_rgba8();
        let mut flattened = RgbImage::new(rgba.width(), rgba.height());
        for (dest, src) in flattened.pixels_mut().zip(rgba.pixels()) {
            let alpha = u16::from(src[3]);
            for (out, color) in dest.0.iter_mut().zip(src.0) {
                let blend = u16::from(color) * alpha + 255 * (255 - alpha);
                *out = u8::try_from((blend + 127) / 255).ok()?;
            }
        }
        flattened
    } else {
        image.into_rgb8()
    };
    let (width, height) = rgb.dimensions();
    let largest = width.max(height);
    if largest <= LIMIT {
        return Some(rgb);
    }
    let scale = f64::from(LIMIT) / f64::from(largest);
    let scaled = |n| {
        u32::try_from(trunc(f64::from(n) * scale))
            .ok()
            .filter(|v| *v > 0)
    };
    let (w, h) = (scaled(width)?, scaled(height)?);
    // The two passes round independently. Pillow gives the vertical pass
    // priority only when it removes more than twice as many source lines.
    if height - h > (width - w).saturating_mul(2) {
        pass(pass(rgb, Axis::Vertical, h)?, Axis::Horizontal, w)
    } else {
        pass(pass(rgb, Axis::Horizontal, w)?, Axis::Vertical, h)
    }
}

fn jpeg(rgb: &RgbImage) -> io::Result<Vec<u8>> {
    // mozjpeg signals errors by unwinding. A codec failure must leave
    // the caller free to upload the untouched source file.
    catch_unwind(|| {
        let mut encoder = Compress::new(ColorSpace::JCS_RGB);
        encoder.set_fastest_defaults();
        encoder.set_size(rgb.width() as usize, rgb.height() as usize);
        encoder.set_quality(85.);
        encoder.set_optimize_coding(true);
        encoder.set_progressive_mode();
        let mut output = encoder.start_compress(Vec::new())?;
        output.write_scanlines(rgb.as_raw())?;
        output.finish()
    })
    .map_err(|_| io::Error::other("JPEG encoder failed"))?
}

pub(super) async fn read(path: &str) -> io::Result<(Vec<u8>, bool)> {
    let path = Path::new(path).to_owned();
    spawn_blocking(move || {
        let source = fs::read(&path)?;
        if let Some(rgb) = pixels(&path, &source) {
            match jpeg(&rgb) {
                Ok(bytes) => return Ok((bytes, true)),
                Err(error) => warn!("Telegram photo compression failed: {error}"),
            }
        }
        Ok((source, false))
    })
    .await
    .map_err(io::Error::other)?
}

#[cfg(test)]
mod tests {
    use super::{ImageFormat, Path, jpeg, pixels, raster};
    use crate::telegram::tests::cases;
    use serde_json::{Value, json};
    use sha2::{Digest as _, Sha256};

    fn digest(data: &[u8]) -> String {
        base16ct::lower::encode_string(&Sha256::digest(data))
    }

    #[test]
    fn photos_match_pillow_pixels_and_progressive_jpeg_bytes() {
        for (step, expected) in cases::<Value, Value>("raster") {
            let name = step["name"].as_str().unwrap();
            let mut data = base16ct::lower::decode_vec(step["data"].as_str().unwrap()).unwrap();
            data.resize(usize::try_from(step["size"].as_u64().unwrap()).unwrap(), 0);
            let kind = raster(&data).map(|format| match format {
                ImageFormat::Png => "png",
                ImageFormat::WebP => "webp",
                ImageFormat::Bmp => "bmp",
                ImageFormat::Tiff => "tiff",
                _ => panic!("Unexpected raster format {format:?}"),
            });
            let mut actual = json!({"raster":kind});
            if let Some(rgb) = pixels(Path::new(name), &data) {
                actual["dimensions"] = json!(rgb.dimensions());
                actual["pixels"] = json!(digest(rgb.as_raw()));
                assert_eq!(actual["pixels"], expected["pixels"], "{name}");
                actual["jpeg"] = json!(digest(&jpeg(&rgb).unwrap()));
            }
            assert_eq!(actual, expected, "{name}");
        }
    }
}
