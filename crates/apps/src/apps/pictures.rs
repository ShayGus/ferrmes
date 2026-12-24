//! What more than one chat app does with a picture.

use image::{DynamicImage, ImageError, ImageReader, Rgb, RgbImage};

/// The first picture of a file. Its bytes say its kind, not its name.
pub fn read(path: &str) -> Result<DynamicImage, ImageError> {
    ImageReader::open(path)?.with_guessed_format()?.decode()
}

/// JPEG has no clear parts, so they become white.
pub fn on_white(picture: &DynamicImage) -> RgbImage {
    let points = picture.to_rgba8();
    RgbImage::from_fn(points.width(), points.height(), |x, y| {
        let [red, green, blue, alpha] = points.get_pixel(x, y).0.map(u32::from);
        let mix = |color: u32| {
            let color = (color * alpha + 255 * (255 - alpha) + 127) / 255;
            u8::try_from(color).unwrap_or(u8::MAX)
        };
        Rgb([mix(red), mix(green), mix(blue)])
    })
}
