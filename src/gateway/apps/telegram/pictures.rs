//! Makes a large picture smaller before the upload, because a slow connection can lose a large one.

use std::{fs::File, io::Read};

use serde_json::{Value, json};

use super::{Done, adapter::Adapter};
use crate::gateway::{
    delivery::{caught, ending},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Tuple},
    },
};

const LIMIT: &str = "_IMG_COMPRESS_THRESHOLD_BYTES";
const SIDE: &str = "_IMG_MAX_DIMENSION";
const QUALITY: &str = "_IMG_JPEG_QUALITY";
const WHITE: [u8; 3] = [255; 3];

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

/// The picture without holes. What one can see through is white, and not black.
async fn without_holes<'a>(library: &Live<'a>, source: &Live<'a>) -> Done<Live<'a>> {
    let mode: String = source.field("mode").await?;
    if !matches!(mode.as_str(), "RGBA" | "LA" | "P") {
        return source.part_of("convert", ["RGB"]).await;
    }
    let size: Tuple<(u32, u32)> = source.field("size").await?;
    let back = library
        .part_of("new", ("RGB", size, Tuple { items: WHITE }))
        .await?;
    let layer = if mode == "P" {
        source.part_of("convert", ["RGBA"]).await?
    } else {
        source.clone()
    };
    let parts = layer.part_of("split", ()).await?;
    let last = parts.length().await?.saturating_sub(1);
    let mask = parts.item(last).await?;
    back.call_named::<()>("paste", [layer], json!({"mask": mask}))
        .await?;
    Ok(back)
}

impl Adapter<'_> {
    /// Writes the picture to a new file as JPEG. `None` means that the picture can go out as it is.
    async fn smaller(&self, path: &str) -> Done<Option<String>> {
        let Ok(size) = std::fs::metadata(path).map(|file| file.len()) else {
            return Ok(None);
        };
        let limit: u64 = self.it.field(LIMIT).await?;
        if matches!(ending(path).as_str(), ".jpg" | ".jpeg") || size < limit || kind(path).is_none()
        {
            return Ok(None);
        }
        let app = self.name();
        let library = self.it.other("importlib:import_module");
        let Ok(library) = caught(library.part_of("", ["PIL.Image"]).await)? else {
            tracing::warn!("[{app}] Pillow not available for image compression");
            return Ok(None);
        };
        let work = async {
            let source = library.open("open", [path], json!({})).await?;
            let object = source.object()?;
            let picture = source.leave(without_holes(&library, &object).await).await?;
            self.write(picture).await
        };
        match caught(work.await)? {
            Ok(new) => {
                let now = std::fs::metadata(&new)
                    .map_err(|error| HermesError::os(&error))?
                    .len();
                let (size, now) = (kilobytes(size), kilobytes(now));
                tracing::info!(
                    "[{app}] Pre-compressed {path} ({size} → {new} {now}) for Telegram upload"
                );
                Ok(Some(new))
            }
            Err(error) => {
                let error: String = self.it.function("builtins:str", [error]).await?;
                tracing::warn!("[{app}] Image compression failed, uploading original: {error}");
                Ok(None)
            }
        }
    }

    async fn write(&self, mut picture: Live<'_>) -> Done<String> {
        let near = &self.it;
        let Tuple {
            items: (width, height),
        }: Tuple<(u32, u32)> = picture.field("size").await?;
        let (longest, most) = (width.max(height), near.field::<u32>(SIDE).await?);
        if longest > most {
            let scale = f64::from(most) / f64::from(longest);
            let size = Tuple {
                items: (scaled(width, scale), scaled(height, scale)),
            };
            let way = Object::name("PIL.Image:LANCZOS");
            picture = picture.part_of("resize", (size, way)).await?;
        }
        let about = json!({"suffix": ".jpg", "prefix": "tg_compress_"});
        let made = near
            .other("tempfile:mkstemp")
            .call_named("", (), about)
            .await?;
        let Tuple { items: (file, new) }: Tuple<(i64, String)> = made;
        near.function::<()>("os:close", [file]).await?;
        let quality: Value = near.field(QUALITY).await?;
        let named = json!({"quality": quality, "progressive": true, "optimize": true});
        picture
            .call_named::<()>("save", (&new, "JPEG"), named)
            .await?;
        Ok(new)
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
