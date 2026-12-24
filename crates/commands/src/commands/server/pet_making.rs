//! How a person makes a pet in the app: some first pictures, one of them as a whole pet, and what changes a pet later.

use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    super::step::{Step, except, is_a, new, read},
    Request,
};
use crate::{
    python::whole_number,
    rules::{
        Call, Rule,
        live::Live,
        macros::inner,
        values::{Plain, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_session:_.pet.remove", |call| {
        remove(&Request::of(&call)?, &call.get::<String>("slug")?).await
    }),
    function!("tui_gateway.methods_session:_.pet.export", |call| {
        export(&Request::of(&call)?, &call.get::<String>("slug")?).await
    }),
    function!("tui_gateway.methods_session:_.pet.rename", |call| {
        rename(&Request::of(&call)?, &call.get::<String>("slug")?).await
    }),
    function!("tui_gateway.methods_session:_.pet.thumb", |call| {
        thumb(&Request::of(&call)?, &call.get::<String>("slug")?).await
    }),
    function!("tui_gateway.methods_session:_.pet.disable", |call| {
        let request = Request::of(&call)?;
        let switch = request.any.other("hermes_cli.pets:_set_enabled");
        switch
            .make("", [false])
            .await
            .map(|_| request.ok(json!({"ok": true})))
    }),
    function!("tui_gateway.methods_session:_.pet.scale", |call| {
        scale(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.pet.cancel", |call| {
        cancel(&Request::of(&call)?).await
    }),
    function!(
        "tui_gateway.methods_session:_.pet.generate.status",
        |call| { can_make(&Request::of(&call)?).await }
    ),
    function!("tui_gateway.methods_session:_.pet.generate", |call| {
        draw(&Request::of(&call)?).await
    }),
    inner!(DRAFT, |call, index: i64, token: String, count: i64| async {
        let draft = Draft {
            index,
            token,
            count,
        };
        draft.keep(call).await
    }),
    inner!(IS_CANCELLED, |call, token: String| async {
        let ask = Live::name(call, "tui_gateway.server:_pet_is_cancelled");
        ask.call::<bool>("", [token]).await
    }),
    function!("tui_gateway.methods_session:_.pet.hatch", |call| {
        hatch(&Request::of(&call)?).await
    }),
    inner!(PROGRESS, |call, event: Value, detail: Value| async {
        let any = Live::name(call, EMIT);
        emit(
            &any,
            "pet.hatch.progress",
            progress(&event, &detail),
            "pet.hatch progress",
        )
        .await
    }),
    inner!(
        "tui_gateway.methods_session:_pet_emit",
        |call, event: String, payload: Plain, what: String| async {
            emit(&Live::name(call, EMIT), &event, payload.0, &what).await
        }
    ),
    inner!(
        "tui_gateway.methods_session:_pet_config_followup",
        |call, what: String| async {
            let follow = Live::argument(call, "fn");
            let args = Live::argument(call, "args");
            let args: Tuple<Vec<Value>> = args.field("").await?;
            done_after(&what, follow.make("", args.items).await)
        }
    ),
];

const EMIT: &str = "tui_gateway.server:_emit";
const DRAFT: &str = "tui_gateway.methods_session:_.<locals>._on_draft";
const PROGRESS: &str = "tui_gateway.methods_session:_.<locals>._on_progress";
const IS_CANCELLED: &str = "tui_gateway.methods_session:_.<locals>.<lambda>";
const WRONG: &str = "agent.pet.generate.imagegen:GenerationError";

fn store<'a>(request: &Request<'a>, name: &str) -> Live<'a> {
    request.any.other(&format!("agent.pet.store:{name}"))
}

/// The pet on the screen follows a change that is already done, so an error only goes to the log.
fn done_after<T>(what: &str, done: Step<T>) -> Step<()> {
    if let Err(error) = except(done)? {
        tracing::debug!("{what} config update failed: {error}");
    }
    Ok(())
}

async fn follow(request: &Request<'_>, what: &str, name: &str, args: &[&str]) -> Step<()> {
    let change = request.any.other(&format!("hermes_cli.pets:{name}"));
    let more = request.server("_pet_config_followup");
    let mut all = vec![json!(what), json!(change)];
    all.extend(args.iter().map(|arg| json!(arg)));
    more.call("", all).await
}

async fn remove(request: &Request<'_>, id: &str) -> Step<Value> {
    let removed: Value = store(request, "remove_pet").call("", [id]).await?;
    follow(request, "pet.remove", "_clear_active_if", &[id]).await?;
    Ok(request.ok(json!({"ok": removed, "slug": id})))
}

/// The pet as a ZIP file, which another person can import.
///
/// The text form is `tui_gateway.methods_session:_b64` of Hermes.
async fn export(request: &Request<'_>, id: &str) -> Step<Value> {
    let file = store(request, "export_pet").part_of("", [id]).await?;
    let name: Value = file.value(0).await?;
    let data = new("operator:getitem", (&file, 1), json!({}));
    let data = new("base64:standard_b64encode", [data], json!({}));
    let data = request
        .any
        .other("builtins:str")
        .make("", (data, "ascii"))
        .await?;
    Ok(request.ok(json!({"ok": true, "filename": name, "zipBase64": data})))
}

async fn rename(request: &Request<'_>, id: &str) -> Step<Value> {
    let name = request.text("name");
    if name.is_empty() {
        return Ok(request.no(4004, "missing name"));
    }
    let new: Value = store(request, "rename_pet").call("", (id, &name)).await?;
    let Some(new) = new.as_str().filter(|new| !new.is_empty()) else {
        return Ok(request.no(5031, "pet.rename failed"));
    };
    if new != id {
        follow(request, "pet.rename", "_rename_active_if", &[id, new]).await?;
    }
    Ok(request.ok(json!({"ok": true, "slug": new, "displayName": name})))
}

/// One small picture for the list. The app cannot load it from another server itself.
async fn thumb(request: &Request<'_>, id: &str) -> Step<Value> {
    let place = request.get("url");
    let place = if is_true(place) {
        crate::python::str_of(place)
    } else {
        String::new()
    };
    let named = json!({"source_url": place});
    let data = store(request, "thumbnail_png")
        .make_named("", [id], named)
        .await?;
    let data = match data {
        Some(data) if data.is_true().await? => data,
        _ => return Ok(request.ok(json!({"ok": false, "slug": id}))),
    };
    let bytes: Bytes = data.field("").await?;
    let picture = format!("data:image/png;base64,{}", bytes.text);
    Ok(request.ok(json!({"ok": true, "slug": id, "dataUri": picture})))
}

/// Bytes of Python, as text.
#[derive(serde::Deserialize)]
struct Bytes {
    #[serde(rename = "$bytes")]
    text: String,
}

async fn scale(request: &Request<'_>) -> Step<Value> {
    let set = request.any.other("hermes_cli.pets:set_pet_scale");
    let done: Tuple<(Value, Value)> = set.call("", [request.given("scale")]).await?;
    let (scale, error) = done.items;
    Ok(if is_true(&error) {
        request.no(4004, error)
    } else {
        request.ok(json!({"ok": true, "scale": scale}))
    })
}

/// Stops the work with this mark. A second stop does nothing.
async fn cancel(request: &Request<'_>) -> Step<Value> {
    let token = request.text("token");
    if !token.is_empty() {
        request
            .server("_pet_cancel_request")
            .call::<Value>("", [token])
            .await?;
    }
    Ok(request.ok(json!({"ok": true})))
}

/// Whether a service is set up that draws a picture after another picture.
async fn can_make(request: &Request<'_>) -> Step<Value> {
    let make = |name: &str| {
        request
            .any
            .other(&format!("agent.pet.generate.imagegen:{name}"))
    };
    let find = make("resolve_provider").make_named("", (), json!({"require_references": true}));
    let can = match find.await {
        Err(error) if is_a(&request.any, &error, &[WRONG]).await? => false,
        found => found.map(|_| true)?,
    };
    let all = make("list_sprite_providers").call::<Value>("", ()).await;
    let all = except(all)?.unwrap_or_else(|error| {
        tracing::debug!("pet provider list failed: {error}");
        json!([])
    });
    Ok(request.ok(json!({"available": can, "providers": all})))
}

/// Ends the work with this mark, and refuses the request.
/// It is `tui_gateway.methods_session:_pet_gen_abort` of Hermes.
async fn give_up(request: &Request<'_>, token: &str, code: i64, why: &str) -> Step<Value> {
    request
        .server("_pet_cancel_release")
        .call::<Value>("", [token])
        .await?;
    Ok(request.no(code, why))
}

/// The service that the person picked. A wrong one stops the work before it begins.
/// It is `tui_gateway.methods_session:_pet_pick_provider` of Hermes.
async fn service<'a>(
    request: &Request<'a>,
    has_picture: bool,
) -> Step<Result<Option<Live<'a>>, String>> {
    let name = request.text("provider");
    if name.is_empty() {
        return Ok(Ok(None));
    }
    let find = request
        .any
        .other("agent.pet.generate.imagegen:resolve_provider");
    let named = json!({"require_references": has_picture, "prefer": name});
    match find.make_named("", (), named).await {
        Err(error) if is_a(&request.any, &error, &[WRONG]).await? => Ok(Err(error.text())),
        found => found.map(Ok),
    }
}

/// `int(value)`, or this number for something else. It is `tui_gateway.methods_session:_int_param` of Hermes.
fn number(request: &Request<'_>, name: &str, other: i64) -> i64 {
    whole_number(request.get(name)).unwrap_or(other)
}

/// The text, or this one for an empty field. It is `tui_gateway.methods_session:_str_param` of Hermes.
fn style(request: &Request<'_>) -> String {
    let style = request.text("style");
    if style.is_empty() {
        "auto".to_owned()
    } else {
        style
    }
}

async fn emit(any: &Live<'_>, event: &str, payload: Value, what: &str) -> Step<()> {
    let sent = any
        .other(EMIT)
        .call::<Value>("", (event, "", Plain(payload)))
        .await;
    if let Err(error) = except(sent)? {
        tracing::debug!("{what} emit failed: {error}");
    }
    Ok(())
}

/// Some first pictures of a new pet, after a text or after a picture. Each one goes to the app when it is ready.
async fn draw(request: &Request<'_>) -> Step<Value> {
    let (wish, picture) = (request.text("prompt"), request.text("referenceImage"));
    if wish.is_empty() && picture.is_empty() {
        return Ok(request.no(4004, "missing prompt"));
    }
    let count = match number(request, "count", 4) {
        0 => 4,
        count => count.clamp(1, 4),
    };
    let any = &request.any;
    let root = request.server("_pet_gen_root").part_of("", ()).await?;
    request
        .server("_pet_gen_sweep")
        .call::<Value>("", [&root])
        .await?;
    // With this mark the person can stop the work, and each picture has its place from the start.
    let mut token = Uuid::new_v4().simple().to_string();
    token.truncate(12);
    request
        .server("_pet_cancel_arm")
        .call::<Value>("", [&token])
        .await?;
    let folder = root.part_of("__truediv__", [&token]).await?;
    let named = json!({"parents": true, "exist_ok": true});
    folder.call_named::<Value>("mkdir", (), named).await?;
    let mut models = None;
    if !picture.is_empty() {
        let keep = request.server("_pet_reference_images_from_data_url");
        models = match keep.make("", (picture, &folder)).await {
            Err(error) if is_a(any, &error, &["builtins:ValueError"]).await? => {
                return give_up(request, &token, 4004, &error.text()).await;
            }
            models => models?,
        };
    }
    let has_models = match &models {
        Some(models) => models.is_true().await?,
        None => false,
    };
    let service = match service(request, has_models).await? {
        Ok(service) => service,
        Err(why) => return give_up(request, &token, 5031, &why).await,
    };
    let start = json!({"token": token, "count": count});
    emit(any, "pet.generate.progress", start, "pet.generate init").await?;
    let drafts = any.other("builtins:list").part_of("", ()).await?;
    let known = json!({"stage": folder, "out": drafts, "token": token, "count": count});
    let on_draft = any.callback(DRAFT, known, &["index", "src"]).await?;
    let is_cancelled = any
        .callback(IS_CANCELLED, json!({"token": token}), &[])
        .await?;
    let wish = if wish.is_empty() {
        "a pet based on the reference image"
    } else {
        &wish
    };
    let named = json!({
        "n": count, "style": style(request), "reference_images": models, "provider": service,
        "on_draft": on_draft, "is_cancelled": is_cancelled,
    });
    let work = any.other("agent.pet.generate:generate_base_drafts");
    match work.make_named("", [wish], named).await {
        Err(error) if is_a(any, &error, &[WRONG]).await? => {
            return give_up(request, &token, 5031, &error.text()).await;
        }
        done => done.map(drop)?,
    }
    let is_cancelled: bool = request
        .server("_pet_is_cancelled")
        .call("", [&token])
        .await?;
    request
        .server("_pet_cancel_release")
        .call::<Value>("", [&token])
        .await?;
    let mut drafts: Vec<Value> = drafts.field("").await?;
    if is_cancelled || drafts.is_empty() {
        let why = if is_cancelled {
            "generation cancelled"
        } else {
            "generation produced no usable drafts"
        };
        return Ok(request.no(5031, why));
    }
    drafts.sort_by_key(|draft| draft["index"].as_i64());
    Ok(request.ok(json!({"ok": true, "token": token, "drafts": drafts})))
}

/// One of the first pictures.
struct Draft {
    index: i64,
    token: String,
    count: i64,
}

impl Draft {
    async fn keep(&self, call: &Call) -> Step<()> {
        let Self {
            index,
            token,
            count,
        } = self;
        let folder = Live::argument(call, "stage");
        let copy = async {
            let place = folder
                .part_of("__truediv__", [format!("draft-{index}.png")])
                .await?;
            folder
                .function::<Value>("shutil:copyfile", (folder.given("src"), &place))
                .await?;
            folder
                .function::<String>("tui_gateway.server:_pet_png_data_uri", [place])
                .await
        };
        let picture = match except(copy.await)? {
            Ok(picture) => picture,
            Err(error) => {
                tracing::debug!("pet.generate draft {index} failed: {error}");
                return Ok(());
            }
        };
        let draft = json!({"index": index, "dataUri": picture});
        Live::argument(call, "out")
            .call::<()>("append", [draft])
            .await?;
        let payload = json!({"token": token, "index": index, "dataUri": picture, "count": count});
        emit(
            &folder,
            "pet.generate.progress",
            payload,
            "pet.generate progress",
        )
        .await
    }
}

/// `<state>:<done>:<all>` becomes three fields. The app shows them as "Drawing <state>… (done/all)".
fn progress(event: &Value, detail: &Value) -> Value {
    let parts: Vec<_> = detail
        .as_str()
        .map(|detail| detail.split(':').collect())
        .unwrap_or_default();
    match parts[..] {
        [state, done, all] if event == "row" => {
            json!({"event": "row", "state": state, "done": done, "total": all})
        }
        _ => json!({"event": event, "detail": detail}),
    }
}

/// Makes a whole pet from one of the first pictures. It is installed then, but it is not yet the one on the screen.
async fn hatch(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let (token, name) = (request.text("token"), request.text("name"));
    if token.is_empty() || name.is_empty() {
        let what = if token.is_empty() {
            "missing token"
        } else {
            "missing name"
        };
        return Ok(request.no(4004, what));
    }
    // The work on the first pictures can still hold its own mark.
    let stop = Some(request.text("cancelToken")).filter(|stop| !stop.is_empty());
    let stop = stop.unwrap_or_else(|| token.clone());
    let root = request.server("_pet_gen_root").part_of("", ()).await?;
    let file = format!("draft-{}.png", number(request, "index", 0));
    let picture = root.part_of("joinpath", (token, file)).await?;
    if !picture.call::<bool>("is_file", ()).await? {
        return Ok(request.no(4004, "draft expired — generate again"));
    }
    let service = match service(request, true).await? {
        Ok(service) => service,
        Err(why) => return Ok(request.no(5031, why)),
    };
    request
        .server("_pet_cancel_arm")
        .call::<Value>("", [&stop])
        .await?;
    let id: Value = store(request, "unique_slug").call("", [&name]).await?;
    let on_progress = any
        .callback(PROGRESS, json!({}), &["event", "detail"])
        .await?;
    let is_cancelled = any
        .callback(IS_CANCELLED, json!({"token": stop}), &[])
        .await?;
    let text = |field: &str| match request.get(field) {
        value if is_true(value) => crate::python::str_of(value),
        _ => String::new(),
    };
    let wish = Some(text("prompt")).filter(|wish| !wish.is_empty());
    let named = json!({
        "base_image": picture, "slug": id, "display_name": name, "description": text("description"),
        "concept": wish.unwrap_or(name), "style": style(request), "provider": service,
        "on_progress": on_progress, "is_cancelled": is_cancelled,
    });
    let made = any
        .other("agent.pet.generate:hatch_pet")
        .part_of_named("", (), named)
        .await;
    request
        .server("_pet_cancel_release")
        .call::<Value>("", [stop])
        .await?;
    let made = match made {
        Err(error) if is_a(any, &error, &[WRONG]).await? => {
            return Ok(request.no(5031, error.text()));
        }
        made => made?,
    };
    let fields: Tuple<(Value, Value)> = read(&made, &["slug", "display_name"]).await?;
    let (id, name) = fields.items;
    let warnings = made.make("validation.get", ("warnings", json!([]))).await?;
    let pet = store(request, "load_pet").make("", [&id]).await?;
    let shown = match pet {
        Some(pet) if pet.is_true().await? => {
            let scale: Value = request.server("_pet_config_scale").call("", ()).await?;
            let show = request.server("_pet_sprite_payload");
            json!(
                show.part_of_named("", [pet], json!({"scale": scale}))
                    .await?
            )
        }
        _ => json!({}),
    };
    Ok(request.ok(json!({
        "ok": true, "slug": id, "displayName": name, "warnings": warnings, "pet": shown,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_progress_of_a_row_has_three_parts() {
        let row = progress(&json!("row"), &json!("sleep:2:5"));
        assert_eq!(
            row,
            json!({"event": "row", "state": "sleep", "done": "2", "total": "5"})
        );
        let other = progress(&json!("base"), &json!("a:b:c"));
        assert_eq!(other, json!({"event": "base", "detail": "a:b:c"}));
    }
}
