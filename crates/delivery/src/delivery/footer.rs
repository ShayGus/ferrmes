//! The small line under a final answer: the model, how full its memory is, the folder and the time. When an answer has
//! photos, the line goes into the text of the last photo.

use serde_json::{Map, Value, json};

use super::{
    Result, caught,
    media::{ending, file_address},
    objects::shown,
    python_text::strip,
    values::is_true,
};
use crate::{
    python::{number, whole_number},
    rules::{
        Call, Rule,
        live::Live,
        values::{Dict, Object, Tuple, members},
    },
};

const FOOTER: &str = "runtime_footer";
const FIELDS: [&str; 3] = ["model", "context_pct", "cwd"];

/// What is between the answer and the line.
const GAP: &str = "\n\n";

pub(super) const RULES: &[Rule] = &[
    // An answer that knows where its line begins. When some code changes the text, the line is a part of the text.
    flow!(
        "gateway.runtime_footer:FooteredReply.__new__",
        &[],
        |call, text: String, footer: String| async {
            let text_class = Live::name(call, "builtins:str");
            let whole = (Object::argument("cls"), format!("{text}{GAP}{footer}"));
            let reply = text_class.part_of("__new__", whole).await?;
            reply.set("runtime_footer", footer).await?;
            reply.set("_text_len", text.chars().count()).await?;
            Ok(reply)
        }
    ),
    // `runtime_footer` can have another value now, so the two parts come from the text itself.
    flow!(
        "gateway.runtime_footer:FooteredReply.__getnewargs_ex__",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let end: usize = this.field("_text_len").await?;
            let part = async |from: Option<usize>, to: Option<usize>| {
                let part = this.other("builtins:slice").part_of("", (from, to)).await?;
                this.call::<String>("__getitem__", [part]).await
            };
            let parts = (
                part(None, Some(end)).await?,
                part(Some(end + GAP.len()), None).await?,
            );
            Ok(Tuple {
                items: (Tuple { items: parts }, json!({})),
            })
        }
    ),
    flow!(
        "gateway.runtime_footer:_home_relative_cwd",
        &[],
        |call, cwd: String| async {
            let any = Live::argument(call, "cwd");
            Ok(match caught(from_home(&any, &cwd).await)? {
                Ok(path) => path,
                Err(_) => cwd,
            })
        }
    ),
    plain!(
        "gateway.runtime_footer:_model_short",
        &[],
        |_call, model: Option<String>| short(model.as_deref()).to_owned()
    ),
    flow!("gateway.runtime_footer:_env_cwd", &[], |call| async {
        folder(&Live::name(call, "builtins:str")).await
    }),
    plain!(
        "gateway.runtime_footer:resolve_footer_config",
        &[],
        |_call, user_config: Option<Dict>, platform_key: Option<Value>| {
            let settings = user_config.map_or_else(Map::new, |settings| settings.0);
            let (is_on, fields) = settings_of(&settings, platform_key.as_ref())?;
            json!({"enabled": is_on, "fields": fields})
        }
    ),
    plain!(
        "gateway.runtime_footer:_format_latency",
        &[],
        |_call, seconds: Value| time_text(number(&seconds)?)
    ),
    flow!(
        "gateway.runtime_footer:format_runtime_footer",
        &[],
        |call, fields: Value| async {
            let fields = members(&fields).cloned().unwrap_or_default();
            let fields: Vec<_> = fields.iter().map(shown).collect();
            line(call, &fields).await
        }
    ),
    flow!(
        "gateway.runtime_footer:build_footer_line",
        &[],
        |call| async {
            let any = Live::argument(call, "user_config");
            let settings = "gateway.runtime_footer:resolve_footer_config";
            let args = (&any, any.given("platform_key"));
            let Dict(settings) = any.function(settings, args).await?;
            if !settings.get("enabled").is_some_and(is_true) {
                return Ok(String::new());
            }
            let fields = settings.get("fields").and_then(Value::as_array);
            let fields: Vec<_> = fields.into_iter().flatten().map(shown).collect();
            line(call, &fields).await
        }
    ),
    flow!(
        "gateway.runtime_footer:caption_with_footer",
        &[],
        |call, footer: String| async {
            let (adapter, images) = (
                Live::argument(call, "adapter"),
                Live::argument(call, "images"),
            );
            let mut pictures = images.items().await?;
            let Some((place, picture)) = with_line(&adapter, &pictures, &footer).await? else {
                return Ok(json!(Tuple {
                    items: (images, false)
                }));
            };
            pictures[place] = picture;
            Ok(json!(Tuple {
                items: (pictures, true)
            }))
        }
    ),
    flow!("gateway.runtime_footer:caption_landed", &[], |call| async {
        let (address, _) = in_photo(&Live::argument(call, "images")).await?;
        is_there(&Live::argument(call, "result"), address).await
    }),
    flow!(
        "gateway.runtime_footer:send_footer_unless_captioned",
        &[],
        |call| async {
            let adapter = Live::argument(call, "adapter");
            let (address, footer) = in_photo(&adapter.given("images")).await?;
            if footer.is_empty() || is_there(&adapter.given("result"), address).await? {
                return Ok(());
            }
            let message = json!({
                "chat_id": adapter.given("chat_id"), "content": footer,
                "metadata": adapter.given("metadata"),
            });
            let send = "_send_with_retry";
            let sent = adapter.make_named(send, (), message).await?;
            adapter.given("record_delivery").run("", [sent]).await
        }
    ),
    flow!(
        "gateway.runtime_footer:footer_onto_photo_caption",
        &[],
        |call, image_exts: Value| async {
            let kinds = members(&image_exts).cloned().unwrap_or_default();
            into_photo(&Live::argument(call, "extracted"), &kinds).await
        }
    ),
];

/// A path without the vendor of the model: `openai/gpt-5.4` is `gpt-5.4`.
fn short(model: Option<&str>) -> &str {
    let model = model.unwrap_or_default();
    model.rsplit('/').next().unwrap_or(model)
}

/// The path with `~` for the home of the user.
async fn from_home(any: &Live<'_>, path: &str) -> Result<String> {
    if path.is_empty() {
        return Ok(String::new());
    }
    let home: String = any.function("os.path:expanduser", ["~"]).await?;
    let path: String = any.function("os.path:abspath", [path]).await?;
    let rest = path.strip_prefix(&home).filter(|_| !home.is_empty());
    let rest = rest.filter(|rest| rest.is_empty() || rest.starts_with('/'));
    Ok(rest.map_or_else(|| path.clone(), |rest| format!("~{rest}")))
}

/// The folder of the agent.
async fn folder(any: &Live<'_>) -> Result<String> {
    let name = ("TERMINAL_CWD", "");
    let setting = any.other("terminal_backends.terminal_scope:terminal_env");
    let folder: Value = match setting.call("", name).await {
        Err(error) if error.is("ImportError") => any.function("os:environ.get", name).await?,
        folder => folder?,
    };
    Ok(folder.as_str().unwrap_or_default().to_owned())
}

/// Whether the line is on, and its fields. `None` for settings that Python must refuse.
fn settings_of(settings: &Map<String, Value>, app: Option<&Value>) -> Option<(bool, Vec<String>)> {
    let filled = |value: Option<&Value>| match value {
        Some(value) if is_true(value) => value.as_object().cloned(),
        _ => Some(Map::new()),
    };
    let display = filled(settings.get("display"))?;
    let app = app.filter(|app| is_true(app)).and_then(Value::as_str);
    let apps = match app {
        Some(_) => filled(display.get("platforms"))?,
        None => Map::new(),
    };
    let own = app.and_then(|app| apps.get(app)?.get(FOOTER));
    let mut is_on = false;
    let mut fields: Vec<_> = FIELDS.map(str::to_owned).into();
    let parts = [display.get(FOOTER), own].into_iter().flatten();
    for part in parts.filter_map(Value::as_object) {
        if let Some(value) = part.get("enabled") {
            is_on = is_true(value);
        }
        let own = part.get("fields").and_then(Value::as_array);
        if let Some(own) = own.filter(|own| !own.is_empty()) {
            fields = own.iter().map(shown).collect();
        }
    }
    Some((is_on, fields))
}

/// How long a turn took: `<1s`, `22s`, `1m05s`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a turn is not that long, and the text of a wrong time does not matter"
)]
fn time_text(seconds: f64) -> String {
    if seconds < 1.0 {
        return "<1s".to_owned();
    }
    let seconds = seconds.round_ties_even() as i64;
    let (minutes, rest) = (seconds / 60, seconds % 60);
    if minutes == 0 {
        format!("{rest}s")
    } else {
        format!("{minutes}m{rest:02}s")
    }
}

/// The line itself. A field without data is not in it.
async fn line(call: &Call, fields: &[String]) -> Result<String> {
    let text = |name: &str| call.get::<Option<String>>(name).flatten();
    let filled = |name: &str| text(name).filter(|text| !text.is_empty());
    let amount = |name: &str| number(&call.get::<Value>(name)?);
    let mut parts = Vec::new();
    for field in fields {
        parts.push(match field.as_str() {
            "model" => short(text("model").as_deref()).to_owned(),
            "served_model" => {
                let wanted = filled("requested_model").or_else(|| text("model"));
                let alias = short(wanted.as_deref());
                let real = filled("served_model");
                let real = real.filter(|real| real != alias && Some(real) != wanted.as_ref());
                real.map_or_else(String::new, |real| format!("{alias} → {real}"))
            }
            "context_pct" => match (amount("context_tokens"), amount("context_length")) {
                (Some(used), Some(size)) if size > 0.0 && used >= 0.0 => {
                    let share = (used / size * 100.0).round_ties_even();
                    format!("{:.0}%", share.clamp(0.0, 100.0))
                }
                _ => String::new(),
            },
            "latency" => amount("turn_seconds")
                .filter(|seconds| *seconds >= 0.0)
                .map_or_else(String::new, time_text),
            "cwd" => {
                let any = Live::name(call, "builtins:str");
                let path = match filled("cwd") {
                    Some(path) => path,
                    None => any.function("gateway.runtime_footer:_env_cwd", ()).await?,
                };
                match caught(from_home(&any, &path).await)? {
                    Ok(path) => path,
                    Err(_) => path,
                }
            }
            _ => String::new(),
        });
    }
    parts.retain(|part| !part.is_empty());
    Ok(parts.join(" · "))
}

/// The last photo with the line in its text, and its place. An animation goes another way, and the answer about the
/// photos does not name it when it fails.
async fn with_line<'a>(
    adapter: &Live<'a>,
    pictures: &[Live<'a>],
    footer: &str,
) -> Result<Option<(usize, Live<'a>)>> {
    let limit: Value = adapter
        .known_field("media_caption_limit")
        .await?
        .unwrap_or_default();
    let limit = match whole_number(&limit) {
        Some(limit) => limit,
        None if !is_true(&limit) => 0,
        None => adapter.function("builtins:int", [limit]).await?,
    };
    if footer.is_empty() || limit <= 0 {
        return Ok(None);
    }
    for (place, picture) in pictures.iter().enumerate().rev() {
        let Tuple {
            items: (address, text),
        }: Tuple<(String, Option<String>)> = picture.field("").await?;
        if adapter.says("_is_animation_url", [&address]).await? {
            continue;
        }
        let text = text.filter(|text| !text.is_empty());
        let text = text.map_or_else(|| footer.to_owned(), |text| format!("{text}\n\n{footer}"));
        if i64::try_from(text.encode_utf16().count()).is_ok_and(|size| size > limit) {
            return Ok(None);
        }
        let caption = adapter.other("gateway.runtime_footer:_FooterCaption");
        let caption = caption.part_of("", [text]).await?;
        caption.set(FOOTER, footer).await?;
        // A tuple of a tuple: it stays in Python, with the text that carries the line.
        let pair = Tuple {
            items: (address, caption),
        };
        let pair = adapter.other("builtins:tuple").part_of("", [pair]).await?;
        return Ok(Some((place, pair)));
    }
    Ok(None)
}

/// The address of the photo with the line, and the line.
async fn in_photo(images: &Live<'_>) -> Result<(Option<String>, String)> {
    for picture in images.items().await? {
        let Some(text) = picture.item(1).await? else {
            continue;
        };
        let footer: Option<String> = text.known_field(FOOTER).await?;
        if let Some(footer) = footer.filter(|footer| !footer.is_empty()) {
            return Ok((picture.value(0).await?, footer));
        }
    }
    Ok((None, String::new()))
}

/// Whether the photo with the line arrived, or goes out later, or went out as an address with its text.
async fn is_there(result: &Live<'_>, address: Option<String>) -> Result<bool> {
    let Some(address) = address else {
        return Ok(false);
    };
    let raw = match result.child("raw_response").await? {
        Some(raw) if raw.is_one_of(&["builtins:dict"]).await? => raw.field::<Dict>("").await?.0,
        _ => Map::new(),
    };
    let all = |name: &str| raw.get(name).and_then(members).into_iter().flatten();
    let is_in = |name| all(name).any(|other| other.as_str() == Some(&address));
    if is_in("deferred") || is_in("linked") {
        return Ok(true);
    }
    if !result.is_on("success").await? {
        return Ok(false);
    }
    let path = address.strip_prefix("file://").unwrap_or(&address);
    let path = percent_encoding::percent_decode_str(path).decode_utf8_lossy();
    let lost = all("failed").filter_map(|item| members(item)?.first().map(shown));
    let is_lost = lost.into_iter().any(|lost| lost == address || lost == path);
    Ok(!is_lost)
}

/// An answer with only the line as its text: the line goes into the last photo, and there is no text left.
async fn into_photo<'a>(answer: &Live<'a>, kinds: &[Value]) -> Result<Live<'a>> {
    let before = answer.part("pre_extract").await?;
    let footer: Option<String> = before.known_field(FOOTER).await?;
    let footer = footer.unwrap_or_default();
    let text: String = answer.field("text_content").await?;
    if footer.is_empty()
        || answer.is_on("force_document_attachments").await?
        || strip(&text) != strip(&footer)
    {
        return Ok(answer.clone());
    }
    let files: Vec<Tuple<(String, Value)>> = answer.field("media_files").await?;
    let is_photo = |file: &Tuple<(String, Value)>| {
        let kind = ending(&file.items.0);
        !is_true(&file.items.1) && kinds.iter().any(|other| other.as_str() == Some(&kind))
    };
    let photos: Vec<String> = files
        .iter()
        .filter(|file| is_photo(file))
        .map(|file| file.items.0.clone())
        .collect();
    let mut images: Vec<Value> = answer
        .part("images")
        .await?
        .items()
        .await?
        .iter()
        .map(|image| json!(image))
        .collect();
    images.extend(photos.iter().map(|path| {
        json!(Tuple {
            items: (file_address(path), "")
        })
    }));
    let add = answer.other("gateway.runtime_footer:caption_with_footer");
    let args = (answer.given("adapter"), images, footer);
    let added = add.part_of("", args).await?;
    if !added.value::<bool>(1).await? {
        return Ok(answer.clone());
    }
    let files: Vec<_> = files
        .into_iter()
        .filter(|file| !photos.contains(&file.items.0))
        .collect();
    let new = json!({"text_content": "", "images": added.item(0).await?, "media_files": files});
    answer
        .other("dataclasses:replace")
        .part_of_named("", [answer], new)
        .await
}
