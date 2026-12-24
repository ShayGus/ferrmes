//! Makes a large picture smaller before the upload, because a slow connection can lose a large one.

use std::{
    error::Error,
    fs::{self, File},
    io::{BufWriter, Read},
};

use image::{DynamicImage, imageops::FilterType};
use jpeg_encoder::{ColorType, Encoder};
use tokio::task::spawn_blocking;

use super::{Done, adapter::Adapter};
use crate::{
    apps::pictures::{on_white, read},
    delivery::ending,
    rules::{
        HermesError, Rule,
        macros::{flow, plain},
    },
};

const LIMIT: &str = "_IMG_COMPRESS_THRESHOLD_BYTES";
const SIDE: &str = "_IMG_MAX_DIMENSION";
const QUALITY: &str = "_IMG_JPEG_QUALITY";

/// The kind of a picture from its first bytes. A GIF is `None`, because its picture would no longer move.
fn kind(path: &str) -> Option<&'static str> {
    let mut start = Vec::new();
    File::open(path)
        .ok()?
        .take(16)
        .read_to_end(&mut start)
        .ok()?;
    let is = |sign: &[u8]| start.starts_with(sign);
    if is(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if is(b"RIFF") && start.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else if is(b"BM") {
        Some("bmp")
    } else if is(b"II*\0") || is(b"MM\0*") {
        Some("tiff")
    } else {
        None
    }
}

/// `int(side * scale)`.
fn scaled(side: u32, scale: f64) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the new side is positive and smaller than the old one"
    )]
    let side = (f64::from(side) * scale) as u32;
    side
}

fn kilobytes(size: u64) -> String {
    #[expect(clippy::cast_precision_loss, reason = "it is only for the log")]
    let size = size as f64 / 1024.0;
    format!("{size:.1}KB")
}

/// Writes the picture as JPEG into a new file, with no side longer than `most`. It gives the path of the file.
fn write(path: &str, most: u32, quality: u8) -> Result<String, Box<dyn Error + Send + Sync>> {
    let mut picture = DynamicImage::from(on_white(&read(path)?));
    let (width, height) = (picture.width(), picture.height());
    let longest = width.max(height);
    if longest > most {
        let scale = f64::from(most) / f64::from(longest);
        let (width, height) = (scaled(width, scale), scaled(height, scale));
        picture = picture.resize_exact(width, height, FilterType::Lanczos3);
    }
    let (width, height) = (picture.width().try_into()?, picture.height().try_into()?);
    let new = tempfile::Builder::new()
        .prefix("tg_compress_")
        .suffix(".jpg")
        .tempfile()?;
    let mut encoder = Encoder::new(BufWriter::new(&new), quality);
    encoder.set_progressive(true);
    encoder.set_optimized_huffman_tables(true);
    encoder.encode(picture.as_bytes(), width, height, ColorType::Rgb)?;
    let (_, new) = new.keep()?;
    Ok(new.to_string_lossy().into_owned())
}

impl Adapter<'_> {
    /// Writes the picture to a new file as JPEG. `None` means that the picture can go out as it is.
    async fn smaller(&self, path: &str) -> Done<Option<String>> {
        let Ok(size) = fs::metadata(path).map(|file| file.len()) else {
            return Ok(None);
        };
        let limit: u64 = self.it.field(LIMIT).await?;
        if matches!(ending(path).as_str(), ".jpg" | ".jpeg") || size < limit || kind(path).is_none()
        {
            return Ok(None);
        }
        let app = self.name();
        let (most, quality) = (
            self.it.field(SIDE).await?,
            self.it.field::<u8>(QUALITY).await?,
        );
        let from = path.to_owned();
        let new = spawn_blocking(move || write(&from, most, quality)).await;
        match new.unwrap_or_else(|error| Err(error.into())) {
            Ok(new) => {
                let now = fs::metadata(&new)
                    .map_err(|error| HermesError::os(&error))?
                    .len();
                let (size, now) = (kilobytes(size), kilobytes(now));
                tracing::info!(
                    "[{app}] Pre-compressed {path} ({size} → {new} {now}) for Telegram upload"
                );
                Ok(Some(new))
            }
            Err(error) => {
                tracing::warn!("[{app}] Image compression failed, uploading original: {error}");
                Ok(None)
            }
        }
    }
}

pub(super) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._sniff_raster_format",
        &[],
        |call, image_path: String| kind(&image_path)
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._compress_image_to_jpeg",
        &["name"],
        |call, image_path: String| async { Adapter::of(call).smaller(&image_path).await }
    ),
];
