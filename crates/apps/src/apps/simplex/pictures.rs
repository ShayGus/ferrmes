//! Pictures for `SimpleX`: a form that each client shows, and the small picture in the message.

use std::{io::Cursor, path::Path};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{
    DynamicImage, ImageError, ImageFormat, Rgb, RgbImage, codecs::jpeg::JpegEncoder,
    imageops::FilterType,
};

use crate::{
    apps::kit::ending,
    rules::{HermesError, Rule, macros::flow, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[flow!(
    "plugins.platforms.simplex.adapter:SimplexAdapter._prepare_image",
    |_call, file_path: String| async {
        let ready = ready(&file_path);
        ready
            .map(|items| Tuple { items })
            .map_err(|error| HermesError::new("builtins:OSError", error.to_string()))
    }
)];

/// The most points of a side of the small picture.
const SMALL: u32 = 128;
const QUALITY: u8 = 70;

/// The path of a picture that the clients can show, and the small picture as an address with the data in it.
fn ready(path: &str) -> Result<(String, String), ImageError> {
    let picture = image::ImageReader::open(path)?.with_guessed_format()?;
    let picture = picture.decode()?;
    let is_known = [".png", ".jpg", ".jpeg"].contains(&ending(path).to_lowercase().as_str());
    let shown = if is_known {
        path.to_owned()
    } else {
        let new = Path::new(path).with_extension("png");
        picture.save_with_format(&new, ImageFormat::Png)?;
        new.to_string_lossy().into_owned()
    };
    let is_large = picture.width() > SMALL || picture.height() > SMALL;
    let small = if is_large {
        picture.resize(SMALL, SMALL, FilterType::CatmullRom)
    } else {
        picture
    };
    let mut data = Cursor::new(Vec::new());
    let small = on_white(&small);
    small.write_with_encoder(JpegEncoder::new_with_quality(&mut data, QUALITY))?;
    let data = STANDARD.encode(data.into_inner());
    Ok((shown, format!("data:image/jpg;base64,{data}")))
}

/// JPEG has no clear parts, so they become white.
fn on_white(picture: &DynamicImage) -> RgbImage {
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

#[cfg(test)]
mod tests {
    use std::error::Error;

    use image::{Rgba, RgbaImage};

    use super::*;

    #[test]
    fn a_picture_gets_a_form_that_each_client_shows() -> Result<(), Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("a.webp");
        let half = RgbaImage::from_pixel(256, 128, Rgba([255, 0, 0, 128]));
        half.save_with_format(&path, ImageFormat::WebP)?;
        let (shown, small) = ready(&path.to_string_lossy())?;
        assert_eq!(image::open(&shown)?.to_rgba8(), half);
        assert!(shown.ends_with("/a.png"), "{shown}");
        let data = small
            .strip_prefix("data:image/jpg;base64,")
            .ok_or("no data")?;
        let small = image::load_from_memory(&STANDARD.decode(data)?)?.to_rgb8();
        assert_eq!(small.dimensions(), (128, 64));
        let [red, green, blue] = small.get_pixel(60, 30).0;
        assert!(red > 250 && green.abs_diff(127) < 4 && blue.abs_diff(127) < 4);
        Ok(())
    }
}
