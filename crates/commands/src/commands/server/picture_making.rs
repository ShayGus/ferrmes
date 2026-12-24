//! `image.generate`: a client asks for a new picture and gets it as text. The program of the agent makes the picture.

use std::path::PathBuf;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Map, Value, json};
use tokio::{fs, io::AsyncReadExt};

use super::{
    super::{
        loose::{Items, to_text},
        step::{Step, except},
    },
    Request, whole,
};
use crate::{
    python::{parse, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Bytes, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_images:_.image.generate", |call| {
        generate(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_images:_image_to_data_url", |call| {
        let from: String = call.get("ref")?;
        let most: u64 = call.get("cap")?;
        let any = Live::argument(&call, "ref");
        except(as_text(&any, &from, most).await).map(|text| text.ok().flatten())
    })
    .alone(),
];

/// The usual size of the biggest picture that a client gets as text.
const USUAL_SIZE: i64 = 8_000_000;
const MOST_SIZE: i64 = 16_000_000;
const PNG: &str = "image/png";

async fn generate(request: &Request<'_>) -> Step<Value> {
    let tool = |name: &str| {
        let name = format!("tools.image_generation_tool:{name}");
        request.any.other(&name)
    };
    let can_make = tool("check_image_generation_requirements");
    let can_make = except(can_make.call::<Value>("", ()).await)?;
    let can_make = can_make.is_ok_and(|can_make| is_true(&can_make));
    let is_question = request.given("probe").unwrap_or(false.into());
    let is_question = request
        .server("is_truthy_value")
        .call("", [is_question])
        .await?;
    if is_question {
        return Ok(request.ok(json!({"available": can_make})));
    }
    if !can_make {
        let no = "No image generation backend configured (run `hermes tools` to enable one).";
        return Ok(request.ok(json!({"available": false, "success": false, "error": no})));
    }
    let prompt = request.text("prompt");
    if prompt.is_empty() {
        return Ok(request.no(4071, "prompt required"));
    }
    let form = if request.is_set("aspect_ratio") {
        request.text("aspect_ratio").to_lowercase()
    } else {
        "square".to_owned()
    };
    let most = match request.get("max_bytes") {
        size if is_true(size) => whole(size).unwrap_or(USUAL_SIZE),
        _ => USUAL_SIZE,
    };
    let most = most.min(MOST_SIZE);
    let make = async {
        let wish = json!({"prompt": prompt, "aspect_ratio": form});
        let answer: String = tool("_handle_image_generate").call("", [wish]).await?;
        let made = parse(&answer).ok();
        let made: Option<Map<String, Value>> =
            made.and_then(|made| serde_json::from_value(made).ok());
        made.ok_or_else(|| {
            HermesError::new("builtins:ValueError", "the answer of the tool is no JSON")
        })
    };
    let made = match except(make.await)? {
        Ok(made) => made,
        Err(error) => return Ok(request.no(5071, error.to_string())),
    };
    let text = |name: &str, other: &str| match made.get(name).filter(|value| is_true(value)) {
        Some(value) => to_text(value),
        None => other.to_owned(),
    };
    if !made.get("success").is_some_and(is_true) {
        let error = text("error", "generation failed");
        return Ok(request.ok(json!({"available": true, "success": false, "error": error})));
    }
    let place = text("image", "");
    let mut answer = json!({"available": true, "success": true, "image": place});
    if !place.is_empty() {
        let read = request.server("_image_to_data_url");
        let picture: Option<String> = read.call("", (place, most)).await?;
        if let Some(picture) = picture.filter(|picture| !picture.is_empty()) {
            answer["image_data"] = picture.into();
        }
    }
    Ok(request.ok(answer))
}

/// The picture at an address or in a file, as a `data:` address. `None` is a picture that is not there or too big.
async fn as_text(any: &Live<'_>, from: &str, most: u64) -> Step<Option<String>> {
    let found = if from.starts_with("http://") || from.starts_with("https://") {
        loaded(any, from, most).await?
    } else {
        in_file(any, from, most).await?
    };
    let Some((data, kind)) = found.filter(|(data, _)| data.len() as u64 <= most) else {
        return Ok(None);
    };
    let kind = if kind.starts_with("image/") {
        &kind
    } else {
        PNG
    };
    Ok(Some(format!(
        "data:{kind};base64,{}",
        STANDARD.encode(data)
    )))
}

/// Another company wrote the address. So the client of Hermes checks that it does not lead into the network of the
/// person.
async fn loaded(any: &Live<'_>, from: &str, most: u64) -> Step<Option<(Vec<u8>, String)>> {
    let is_safe: bool = any.function("utils.url_safety:is_safe_url", [from]).await?;
    if !is_safe {
        return Ok(None);
    }
    let client = any.other("utils.url_safety:create_ssrf_safe_client");
    let named = json!({"timeout": 60, "follow_redirects": true});
    let client = client.open("", (), named).await?;
    let work = async {
        let named = json!({"headers": {"User-Agent": "hermes-agent"}});
        let answer = client.object()?;
        let answer = answer.open("stream", ("GET", from), named).await?;
        let read = read_all(&answer.object()?, most).await;
        answer.leave(read).await
    };
    let work = work.await;
    client.leave(work).await
}

async fn read_all(answer: &Live<'_>, most: u64) -> Step<Option<(Vec<u8>, String)>> {
    answer.call::<Value>("raise_for_status", ()).await?;
    let head = async |name: &str| answer.call::<Option<String>>("headers.get", [name]).await;
    if let Some(size) = head("content-length")
        .await?
        .filter(|size| !size.is_empty())
        && whole(&size.into())?.cast_unsigned() > most
    {
        return Ok(None);
    }
    let kind = head("content-type").await?.filter(|kind| !kind.is_empty());
    let kind = kind.as_deref().unwrap_or(PNG);
    let kind = strip(kind.split(';').next().unwrap_or_default()).to_owned();
    let parts = answer.part_of("iter_bytes", ()).await?;
    let next = answer.other("builtins:next");
    let mut data = Vec::new();
    while let Some(Bytes(part)) = next.call("", (&parts, Value::Null)).await? {
        data.extend(part);
        if data.len() as u64 > most {
            return Ok(None);
        }
    }
    Ok(Some((data, kind)))
}

async fn in_file(any: &Live<'_>, from: &str, most: u64) -> Step<Option<(Vec<u8>, String)>> {
    let path = PathBuf::from(from);
    let Ok(facts) = fs::metadata(&path).await else {
        return Ok(None);
    };
    if !facts.is_file() || facts.len() > most {
        return Ok(None);
    }
    let mut data = Vec::new();
    let read = async {
        let file = fs::File::open(&path).await?;
        // The file can grow while this reads it.
        file.take(most + 1).read_to_end(&mut data).await
    };
    read.await.map_err(|error| HermesError::os(&error))?;
    let kind: Items<Option<String>> = any.function("mimetypes:guess_type", [from]).await?;
    let kind = kind.into_vec().swap_remove(0);
    Ok(Some((data, kind.unwrap_or_else(|| PNG.to_owned()))))
}
