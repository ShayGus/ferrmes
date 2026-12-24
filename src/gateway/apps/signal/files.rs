//! The files of Signal: what a person sends, and whether the bot can send a file.

use std::{fs, path::Path};

use percent_encoding::percent_decode_str;
use serde_json::{Value, json};

use crate::gateway::{
    commands::step::{Step, except, is_a, log_error},
    python::{first_letters, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.signal.adapter:_parse_comma_list",
        &[],
        |call, value: String| {
            let words = value.split(',').map(strip);
            words
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        }
    ),
    flow!(
        "plugins.platforms.signal.adapter:_guess_extension",
        |call| async { ending_of(&Live::argument(call, "data")).await }
    )
    .keeps(&["data"]),
    plain!(
        "plugins.platforms.signal.adapter:_is_image_ext",
        &[],
        |call, ext: String| is_image(&ext)
    ),
    plain!(
        "plugins.platforms.signal.adapter:_is_audio_ext",
        &[],
        |call, ext: String| is_sound(&ext)
    ),
    flow!(
        "plugins.platforms.signal.adapter:_ext_to_mime",
        |call, ext: String| async {
            let find = Live::name(call, "plugins.platforms.signal.adapter:mime_for_ext");
            let usual = json!({"fallback": "application/octet-stream"});
            find.call_named::<Value>("", [ext], usual).await
        }
    ),
    flow!(
        "plugins.platforms.signal.adapter:_remux_aac_to_m4a",
        |call| async {
            let data = Live::argument(call, "aac_data");
            match except(in_a_new_box(&data).await)? {
                Ok(done) => Ok(done.map(|items| Tuple { items })),
                Err(error) => {
                    let class = "plugins.platforms.signal.adapter:subprocess.TimeoutExpired";
                    if is_a(&data, &error, &[class]).await? {
                        tracing::warn!("Signal: AAC→M4A remux timed out (>10s)");
                    } else {
                        let text = "Signal: AAC→M4A remux error";
                        log_error(&data, MODULE, "error", text, &error).await?;
                    }
                    Ok(None)
                }
            }
        }
    )
    .keeps(&["aac_data"]),
    flow!(
        "plugins.platforms.signal.adapter:SignalAdapter._fetch_attachment",
        |call, attachment_id: Value| async {
            let items = load(&Live::argument(call, "self"), &attachment_id).await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "plugins.platforms.signal.adapter:SignalAdapter._resolve_image_path",
        |call, image_url: String| async {
            let bot = Live::argument(call, "self");
            let nothing = Value::Null;
            Ok(Tuple {
                items: match picture(&bot, &image_url).await? {
                    Picture::File(path) => (json!(path), nothing.clone(), nothing),
                    Picture::NotLoaded(error) => (nothing, json!("download"), json!(error)),
                    Picture::Missing => (nothing.clone(), json!("missing"), nothing),
                    Picture::TooLarge(size) => (nothing, json!("oversize"), json!(size)),
                },
            })
        }
    ),
];

const MODULE: &str = "plugins.platforms.signal.adapter";
const LARGEST: &str = "plugins.platforms.signal.adapter:SIGNAL_MAX_ATTACHMENT_SIZE";
/// The first bytes of a file, and what they say about it.
const STARTS: [(&[u8], &str); 4] = [
    (b"\x89PNG", ".png"),
    (b"\xff\xd8", ".jpg"),
    (b"GIF8", ".gif"),
    (b"%PDF", ".pdf"),
];

fn is_image(ending: &str) -> bool {
    let images = [".jpg", ".jpeg", ".png", ".gif", ".webp"];
    images.contains(&ending.to_lowercase().as_str())
}

fn is_sound(ending: &str) -> bool {
    let sounds = [".mp3", ".wav", ".ogg", ".m4a", ".aac"];
    sounds.contains(&ending.to_lowercase().as_str())
}

/// The kind of a file from its first bytes. Signal does not say the name of a file.
async fn ending_of(data: &Live<'_>) -> Step<String> {
    let start = data.made_by("builtins:slice", (0, 12)).await?;
    let Bytes(start) = data.call("__getitem__", [start]).await?;
    let known = STARTS
        .iter()
        .find(|(letters, _)| start.starts_with(letters));
    if let Some((_, ending)) = known {
        return Ok((*ending).to_owned());
    }
    // A sound has the same first letters as this image, so the image is first.
    if start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP") {
        return Ok(".webp".to_owned());
    }
    let is_archive = start.starts_with(b"PK");
    let look = "speech.audio_container:sniff_container";
    let sound: Option<String> = data.function(look, [Bytes(start)]).await?;
    Ok(match sound {
        Some(sound) => format!(".{sound}"),
        None if is_archive => ".zip".to_owned(),
        None => ".bin".to_owned(),
    })
}

/// Puts a voice of an Android phone in a file that the programs for speech can read. The sound stays the same. `None`
/// means that this computer cannot do it.
async fn in_a_new_box<'a>(data: &Live<'a>) -> Step<Option<(Option<Live<'a>>, &'static str)>> {
    let own = |name: &str| data.other(&format!("{MODULE}:{name}"));
    let found: Option<String> = own("shutil.which").call("", ["ffmpeg"]).await?;
    let usual = ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"].into_iter();
    let program = found.filter(|path| !path.is_empty());
    let Some(program) = program.or_else(|| usual.map(str::to_owned).find(|path| can_run(path)))
    else {
        tracing::debug!("Signal: ffmpeg not found, skipping AAC→M4A remux");
        return Ok(None);
    };
    let named = json!({"suffix": ".aac", "delete": false});
    let file = own("tempfile.NamedTemporaryFile")
        .open("", (), named)
        .await?;
    let write = async {
        let file = file.object()?;
        file.call::<Value>("write", [data]).await?;
        file.field::<String>("name").await
    };
    let written = write.await;
    let from = file.leave(written).await?;
    let to = format!("{}.m4a", from.strip_suffix(".aac").unwrap_or(&from));
    let work = async {
        let line = [
            &program,
            "-y",
            "-loglevel",
            "error",
            "-i",
            &from,
            "-c:a",
            "copy",
            "-movflags",
            "+faststart",
            &to,
        ];
        let named = json!({
            "stdin": own("subprocess.DEVNULL"), "capture_output": true, "timeout": 10, "check": false,
        });
        let done = own("subprocess.run")
            .part_of_named("", [line], named)
            .await?;
        let status: i64 = done.field("returncode").await?;
        if status != 0 {
            let Bytes(said) = done.field("stderr").await?;
            let said = String::from_utf8_lossy(&said);
            let said = first_letters(&said, 300);
            tracing::warn!("Signal: AAC→M4A remux failed (ffmpeg exit {status}): {said}");
            return Ok(None);
        }
        let file = data.other("pathlib:Path").part_of("", [&to]).await?;
        Ok(Some((file.make("read_bytes", ()).await?, ".m4a")))
    };
    let done = work.await;
    for path in [&from, &to] {
        fs::remove_file(path).ok();
    }
    done
}

fn can_run(path: &str) -> bool {
    use rustix::fs::{Access, access};
    Path::new(path).is_file() && access(path, Access::EXEC_OK).is_ok()
}

/// Asks `signal-cli` for a file of a person and keeps it. The file itself stays in Python.
async fn load(bot: &Live<'_>, id: &Value) -> Step<(Value, String)> {
    let nothing = || (Value::Null, String::new());
    let account: Value = bot.field("account").await?;
    let ask = ("getAttachment", json!({"account": account, "id": id}));
    let Some(mut data) = bot.make("_rpc", ask).await? else {
        return Ok(nothing());
    };
    if !data.is_true().await? {
        return Ok(nothing());
    }
    if data.is_one_of(&["builtins:dict"]).await? {
        data = match data.make("get", ["data"]).await? {
            Some(inside) if inside.is_true().await? => inside,
            _ => {
                tracing::warn!("Signal: attachment response missing 'data' key");
                return Ok(nothing());
            }
        };
    }
    let own = |name: &str| bot.other(&format!("{MODULE}:{name}"));
    let mut data = own("base64.b64decode").part_of("", [data]).await?;
    let mut ending = ending_of(&data).await?;
    if ending == ".aac" {
        let change = own("_remux_aac_to_m4a");
        let changed = own("asyncio.to_thread").make("", (change, &data)).await?;
        if let Some(changed) = changed
            && let Some(better) = changed.item(0).await?
        {
            ending = changed.value(1).await?;
            data = better;
        }
    }
    let keep = own(if is_image(&ending) {
        "cache_image_from_bytes_async"
    } else if is_sound(&ending) {
        "cache_audio_from_bytes_async"
    } else {
        "cache_document_from_bytes_async"
    });
    let path = keep.call("", (data, &ending)).await?;
    Ok((path, ending))
}

/// Whether the bot can send an image.
pub(super) enum Picture {
    File(String),
    /// The error of the server that has the image.
    NotLoaded(HermesError),
    Missing,
    /// Its size.
    TooLarge(i64),
}

/// The image on this computer. An address on the internet is loaded first.
pub(super) async fn picture(bot: &Live<'_>, address: &str) -> Step<Picture> {
    let path = if let Some(path) = address.strip_prefix("file://") {
        percent_decode_str(path).decode_utf8_lossy().into_owned()
    } else {
        let load = "plugins.platforms.signal.adapter:cache_image_from_url";
        let path = bot.function::<Option<String>>(load, [address]).await;
        match except(path)? {
            Ok(path) => path.unwrap_or_default(),
            Err(error) => return Ok(Picture::NotLoaded(error)),
        }
    };
    if path.is_empty() || !Path::new(&path).exists() {
        return Ok(Picture::Missing);
    }
    let size = size_of(bot, &path).await?;
    Ok(if is_too_large(bot, size).await? {
        Picture::TooLarge(size)
    } else {
        Picture::File(path)
    })
}

/// The size of a file in bytes.
pub(super) async fn size_of(bot: &Live<'_>, path: &str) -> Step<i64> {
    let file = bot.other("plugins.platforms.signal.adapter:Path");
    let file = file.part_of("", [path]).await?;
    let about = file.part_of("stat", ()).await?;
    about.field("st_size").await
}

pub(super) async fn is_too_large(bot: &Live<'_>, size: i64) -> Step<bool> {
    Ok(size > bot.other(LARGEST).field::<i64>("").await?)
}
