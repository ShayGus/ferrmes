//! The little animal of a terminal: its settings, its pictures, and the folders for a new one.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::UNIX_EPOCH,
};

use regex::Regex;
use serde_json::{Map, Value, json};

use super::{
    attachments::{last_name, payload, split_end},
    own,
};
use crate::gateway::{
    busy::{NONE, made},
    commands::step::{Step, except, is_a},
    python::{is_true, pattern, str_of, words},
    rules::{
        HermesError, Rule,
        live::Live,
        log::blocking,
        macros::flow,
        values::{Bytes, HermesPath, Tuple},
    },
};
use base64::{Engine as _, prelude::BASE64_STANDARD};

const KNOWN: &str = "agent.pet.constants";
/// How many pictures the older server keeps ready.
const MOST_READY: usize = 8;

pub(super) const RULES: &[Rule] = &[
    flow!("tui_gateway.server:_pet_cfg", |call| async {
        let any = Live::name(call, "tui_gateway.server:logger");
        Ok(except(settings(&any).await)?.unwrap_or_default())
    }),
    flow!("tui_gateway.server:_pet_config_scale", |call| async {
        let any = Live::name(call, "tui_gateway.server:logger");
        let normal = any.other(&format!("{KNOWN}:DEFAULT_SCALE"));
        let normal: Value = normal.field("").await?;
        let read = async {
            let settings = own(&any, "_pet_cfg").call("", NONE).await?;
            scale(&any, &settings, &normal).await
        };
        Ok(except(read.await)?.unwrap_or(normal))
    }),
    flow!("tui_gateway.server:_pet_active_selection", |call| async {
        let any = Live::name(call, "tui_gateway.server:logger");
        let settings: Map<String, Value> = own(&any, "_pet_cfg").call("", NONE).await?;
        let is_on: bool = own(&any, "is_truthy_value")
            .call_named("", [settings.get("enabled")], json!({"default": false}))
            .await?;
        let pet = if is_on {
            let name = settings.get("slug").filter(|name| is_true(name));
            let name = name.map_or_else(String::new, str_of);
            any.other("agent.pet.store:resolve_active_pet")
                .make("", [name])
                .await?
        } else {
            None
        };
        let normal = any.other(&format!("{KNOWN}:DEFAULT_SCALE"));
        let normal: Value = normal.field("").await?;
        let items = (is_on, pet, scale(&any, &settings, &normal).await?);
        Ok(Tuple { items })
    }),
    flow!(
        "tui_gateway.server:_pet_sprite_payload",
        |call, scale: Value| async { picture(&Live::argument(call, "pet"), &scale).await }
    ),
    flow!("tui_gateway.server:_pet_gen_root", |call| async {
        let home = Live::name(call, "tui_gateway.server:get_hermes_home");
        let HermesPath { path } = home.call("", NONE).await?;
        make_folder(path.join("cache/pet-gen")).await
    }),
    flow!(
        "tui_gateway.server:_pet_gen_sweep",
        |call, root: HermesPath, max_age_s: f64| async {
            let now: f64 = Live::name(call, "tui_gateway.server:time.time")
                .call("", NONE)
                .await?;
            let done = blocking(move || sweep(&root.path, now, max_age_s)).await?;
            if let Err(error) = done {
                let error = HermesError::os(&error);
                let line = ("pet-gen sweep failed: %s", error);
                let log = Live::name(call, "tui_gateway.server:logger");
                log.call::<()>("debug", line).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "tui_gateway.server:_pet_png_data_uri",
        |call, max_px: u32| async { small_picture(&Live::argument(call, "path"), max_px).await }
    ),
    flow!(
        "tui_gateway.server:_pet_reference_images_from_data_url",
        |call, ref_raw: String| async { example(&Live::argument(call, "stage"), &ref_raw).await }
    ),
    flow!("tui_gateway.server:_pet_cancel_arm", |call| async {
        with_cancels(&Live::argument(call, "token"), "discard").await
    }),
    flow!("tui_gateway.server:_pet_cancel_request", |call| async {
        with_cancels(&Live::argument(call, "token"), "add").await
    }),
    flow!("tui_gateway.server:_pet_is_cancelled", |call| async {
        with_cancels(&Live::argument(call, "token"), "__contains__").await
    }),
];

async fn with_cancels(token: &Live<'_>, method: &str) -> Step<Value> {
    let all = own(token, "_pet_cancelled");
    let work = all.call::<Value>(method, [token]);
    own(token, "_pet_cancel_lock").hold("", work).await
}

async fn settings(any: &Live<'_>) -> Step<Map<String, Value>> {
    let load = any.other("hermes_cli.config:load_config");
    let display: Value = load
        .part_of("", NONE)
        .await?
        .call("get", ["display"])
        .await?;
    let pet = display.get("pet").and_then(Value::as_object);
    Ok(pet.cloned().unwrap_or_default())
}

/// The size of the animal in the settings, or the normal one.
async fn scale(any: &Live<'_>, settings: &Map<String, Value>, normal: &Value) -> Step<Value> {
    let wanted = settings.get("scale").filter(|scale| is_true(scale));
    any.function("builtins:float", [wanted.unwrap_or(normal)])
        .await
}

/// The picture of an animal with all its sizes, for a program that shows it.
async fn picture<'a>(pet: &Live<'a>, scale: &Value) -> Step<Live<'a>> {
    let sheet = pet.part("spritesheet").await?;
    let path: HermesPath = sheet.field("").await?;
    let path = path.path.to_string_lossy();
    let name = async {
        let state = sheet.part_of("stat", NONE).await?;
        let (slug, shown): (Value, Value) = names(pet).await?;
        let items = (
            &path,
            state.field::<Value>("st_mtime_ns").await?,
            state.field::<Value>("st_size").await?,
            slug,
            shown,
            made("builtins:round", &[scale, &json!(4)]),
        );
        pet.other("builtins:tuple")
            .part_of("", [json!(items)])
            .await
    };
    let name = except(name.await)?.ok();
    let ready = own(pet, "_pet_payload_cache");
    let lock = own(pet, "_pet_payload_cache_lock");
    let copy = own(pet, "_clone_pet_payload");
    if let Some(name) = &name
        && let Some(known) = lock.hold("", ready.make("get", [name])).await?
    {
        return copy.part_of("", [known]).await;
    }
    let count = pet.function("agent.pet.render:state_frame_counts", [&path]);
    let frames: Value = except(count.await)?.unwrap_or_else(|_| json!({}));
    let bytes = sheet.part_of("read_bytes", NONE).await?;
    let text = made("base64:standard_b64encode", &[bytes]);
    let text = pet.made_by("codecs:decode", (text, "ascii")).await?;
    let is_png = split_end(last_name(&path)).1.to_lowercase() == ".png";
    let (slug, shown) = names(pet).await?;
    let known = |name: &str| pet.other(&format!("{KNOWN}:{name}"));
    let about = |name: &str| made(&format!("tui_gateway.server:{name}"), &[&sheet]);
    let whole = json!({
        "slug": slug, "displayName": shown, "mime": if is_png { "image/png" } else { "image/webp" },
        "spritesheetBase64": text, "spritesheetRevision": about("_pet_sheet_revision"),
        "frameW": known("FRAME_W"), "frameH": known("FRAME_H"), "framesPerState": known("FRAMES_PER_STATE"),
        "framesByState": frames, "framesByRow": about("_pet_row_frame_counts"), "loopMs": known("LOOP_MS"),
        "scale": scale, "stateRows": about("_pet_state_rows"),
    });
    let whole = pet.other("builtins:dict").part_of("", [whole]).await?;
    if let Some(name) = name {
        let keep = async {
            ready.put("", &name, &whole).await?;
            while ready.length().await? > MOST_READY {
                let first = made("builtins:next", &[made("builtins:iter", &[&ready])]);
                ready.call::<Value>("pop", [first]).await?;
            }
            Ok(())
        };
        lock.hold("", keep).await?;
    }
    copy.part_of("", [whole]).await
}

async fn names(pet: &Live<'_>) -> Step<(Value, Value)> {
    Ok((pet.field("slug").await?, pet.field("display_name").await?))
}

/// Makes a folder and those above it.
pub(super) async fn make_folder(path: PathBuf) -> Step<HermesPath> {
    let folder = path.clone();
    blocking(move || fs::create_dir_all(folder))
        .await?
        .map_err(|error| HermesError::os(&error))?;
    Ok(HermesPath { path })
}

/// Deletes the folders of old tries.
fn sweep(root: &Path, now: f64, most: f64) -> std::io::Result<()> {
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        let Ok(state) = fs::metadata(&path) else {
            continue;
        };
        let changed = state.modified()?.duration_since(UNIX_EPOCH);
        let changed = changed.unwrap_or_default().as_secs_f64();
        // Python does not delete a folder through a link either.
        if state.is_dir() && now - changed > most && !path.is_symlink() {
            fs::remove_dir_all(&path).ok();
        }
    }
    Ok(())
}

/// A small copy of a picture, as an address with the bytes in it.
async fn small_picture(path: &Live<'_>, most: u32) -> Step<String> {
    let open = path.other("PIL.Image:open");
    let file = open.open("", [path], json!({})).await?;
    let copy = file.object()?.part_of("convert", ["RGBA"]).await;
    let copy = file.leave(copy).await?;
    let small = path.other("PIL.Image:LANCZOS");
    let size = Tuple {
        items: (most, most),
    };
    copy.call::<()>("thumbnail", (size, small)).await?;
    let to = path.other("io:BytesIO").part_of("", NONE).await?;
    copy.call_named::<()>("save", [&to], json!({"format": "PNG"}))
        .await?;
    let bytes: Bytes = to.call("getvalue", NONE).await?;
    let text = BASE64_STANDARD.encode(bytes.0);
    Ok(format!("data:image/png;base64,{text}"))
}

/// Puts the picture that a person gives as an example into the folder of the new animal.
async fn example<'a>(folder: &Live<'a>, address: &str) -> Step<[Live<'a>; 1]> {
    static FORM: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?s)^data:image/([a-zA-Z0-9.+-]+);base64,(.*)$"));
    static NO_FORM: LazyLock<Regex> = LazyLock::new(|| pattern("^$"));
    let refused = |text: &str| HermesError::new("builtins:ValueError", text);
    let too_large = || refused("reference image too large");
    let found = FORM.captures(address);
    let found = found.ok_or_else(|| refused("invalid reference image format"))?;
    let ends: Map<String, Value> = own(folder, "_PET_REFERENCE_MIME_EXT").field("").await?;
    let end = ends.get(&found[1].to_lowercase()).and_then(Value::as_str);
    let end = end.ok_or_else(|| refused("unsupported reference image type"))?;
    let most: usize = own(folder, "_PET_REFERENCE_MAX_BYTES").field("").await?;
    let text: String = words(&found[2]).collect();
    if text.chars().count() * 3 / 4 > most {
        return Err(too_large());
    }
    let bytes = match payload(folder, &text, &NO_FORM, usize::MAX, "").await {
        Err(error) if is_a(folder, &error, &["builtins:ValueError"]).await? => {
            return Err(refused("invalid reference image data").because(&error));
        }
        bytes => bytes?,
    };
    if bytes.0.len() > most {
        return Err(too_large());
    }
    let path = folder
        .part_of("__truediv__", [format!("reference.{end}")])
        .await?;
    path.call::<Value>("write_bytes", [bytes]).await?;
    Ok([path])
}
