//! The pet that a terminal shows beside a chat. A pet is only for fun, so an error in it hides the pet.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{
    super::step::{Step, except, is_a, read, read_each},
    Request,
    small::joined,
};
use crate::{
    python,
    rules::{
        Rule,
        live::Live,
        values::{Plain, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_session:_active_pet", |call| {
        active(&Live::name(
            &call,
            "tui_gateway.server:_pet_active_selection",
        ))
        .await
    }),
    function!("tui_gateway.methods_session:_pet_display_cfg", |call| {
        let settings = Live::name(&call, "hermes_cli.config:load_config");
        let settings = except(display(&settings).await);
        settings.map(|settings| settings.unwrap_or_else(|_| json!({})))
    }),
    function!("tui_gateway.methods_session:_pet_kitty_cells", |call| {
        let (pet, settings) = (Live::argument(&call, "pet"), call.get("pet_cfg")?);
        let (state, scale, terminal) = (
            call.get("state")?,
            call.get("scale")?,
            call.get("terminal")?,
        );
        kitty(&pet, &settings, &Frames { state, scale }, terminal).await
    }),
    function!("tui_gateway.methods_session:_.pet.info", |call| {
        info(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.pet.info.meta", |call| {
        short_info(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.pet.cells", |call| {
        cells(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.pet.gallery", |call| {
        gallery(&Request::of(&call)?).await
    }),
    function!("tui_gateway.methods_session:_.pet.select", |call| {
        select(&Request::of(&call)?, call.get("slug")?).await
    }),
];

/// How large a pet is if the settings do not say it.
const SCALE: f64 = 0.33;

/// How long each picture shows, in milliseconds. A round of all pictures has always the same time.
fn pause(pictures: usize) -> f64 {
    const ROUND: f64 = 1100.0;
    let pictures = u32::try_from(pictures).unwrap_or(u32::MAX);
    ROUND / f64::from(pictures.max(1))
}

fn off(request: &Request<'_>) -> Value {
    request.ok(json!({"enabled": false}))
}

/// The name in the settings or in a request: `str(value or "")`.
fn name(value: Option<&Value>) -> String {
    value
        .filter(|value| is_true(value))
        .map_or_else(String::new, python::str_of)
}

/// The pet that shows now, and its size.
async fn active(selection: &Live<'_>) -> Step<Value> {
    let selection = selection.part_of("", ()).await?;
    let is_on: Value = selection.value(0).await?;
    if !is_true(&is_on) {
        return Ok(Value::Null);
    }
    let Some(pet) = selection.item(1).await? else {
        return Ok(Value::Null);
    };
    if !pet.field::<bool>("exists").await? {
        return Ok(Value::Null);
    }
    let scale: Value = selection.value(2).await?;
    Ok(json!(Tuple {
        items: (pet, scale)
    }))
}

async fn active_pet<'a>(request: &Request<'a>) -> Step<Option<(Live<'a>, Value)>> {
    let active = request.server("_active_pet");
    let Some(active) = active.make("", ()).await? else {
        return Ok(None);
    };
    let Some(pet) = active.item(0).await? else {
        return Ok(None);
    };
    Ok(Some((pet, active.value(1).await?)))
}

/// The settings of the pet. There are none if a person wrote something else in their place.
async fn display(load: &Live<'_>) -> Step<Value> {
    let settings = load.part_of("", ()).await?;
    let mut display: Value = settings.call("get", ["display"]).await?;
    let pet = display.get_mut("pet").map(Value::take);
    Ok(pet.filter(Value::is_object).unwrap_or_else(|| json!({})))
}

/// The pet with its pictures.
async fn info(request: &Request<'_>) -> Step<Value> {
    let Some((pet, scale)) = active_pet(request).await? else {
        return Ok(off(request));
    };
    // The picture has some million letters, so it stays in Python.
    let answer = request.server("_pet_sprite_payload");
    let answer = answer
        .part_of_named("", [pet], json!({"scale": scale}))
        .await?;
    let first = request.any.other("builtins:dict");
    let first = first
        .part_of_named("", (), json!({"enabled": true}))
        .await?;
    first.call::<Value>("update", [&answer]).await?;
    let known = name(request.params.get("knownRevision"));
    let now: Value = first.call("get", ["spritesheetRevision"]).await?;
    if !known.is_empty() && now == *known {
        // The client has this picture.
        first
            .call::<Value>("pop", ("spritesheetBase64", ""))
            .await?;
        first.put("", "spritesheetUnchanged", true).await?;
    }
    Ok(request.ok(first))
}

/// The pet without its pictures: a terminal asks for it again and again.
async fn short_info(request: &Request<'_>) -> Step<Value> {
    let Some((pet, scale)) = active_pet(request).await? else {
        return Ok(off(request));
    };
    let Tuple { items }: Tuple<(Value, Value)> = read(&pet, &["slug", "display_name"]).await?;
    let picture = pet.part("spritesheet").await?;
    let revision: Value = request
        .server("_pet_sheet_revision")
        .call("", [picture])
        .await?;
    let (id, title) = items;
    Ok(request.ok(json!({
        "enabled": true, "slug": id, "displayName": title, "scale": scale, "spritesheetRevision": revision,
    })))
}

/// Which pictures of a pet a terminal wants.
struct Frames {
    state: Value,
    scale: Value,
}

/// The pictures for a terminal of the kind kitty, or nothing for another terminal.
async fn kitty(
    pet: &Live<'_>,
    settings: &Map<String, Value>,
    frames: &Frames,
    terminal: String,
) -> Step<Value> {
    #[derive(Deserialize, Serialize)]
    struct Pictures {
        cols: Value,
        rows: Value,
        placeholder: Value,
        frames: Vec<Value>,
    }

    let wish = name(settings.get("render_mode")).to_lowercase();
    let mode = if wish.is_empty() || wish == "auto" {
        terminal
    } else {
        wish
    };
    if mode != "kitty" {
        return Ok(Value::Null);
    }
    let slug: Value = pet.field("slug").await?;
    let id: Value = pet
        .function("agent.pet.render:kitty_image_id", [slug])
        .await?;
    let picture: String = pet
        .function("builtins:str", [pet.part("spritesheet").await?])
        .await?;
    let named = json!({"mode": "kitty", "scale": frames.scale});
    let draw = pet.other("agent.pet.render:PetRenderer");
    let draw = draw.part_of_named("", [picture], named).await?;
    let named = json!({"image_id": id});
    let pictures: Option<Pictures> = draw
        .call_named("kitty_payload", [&frames.state], named)
        .await?;
    let Some(pictures) = pictures else {
        return Ok(Value::Null);
    };
    let color: Value = pet
        .function("agent.terminal_image:kitty_color_hex", [&id])
        .await?;
    Ok(json!({
        "graphics": "kitty", "imageId": id, "color": color, "cols": pictures.cols, "rows": pictures.rows,
        "placeholder": pictures.placeholder, "frameMs": pause(pictures.frames.len()),
        "frames": pictures.frames, "scale": frames.scale,
    }))
}

async fn is_on(any: &Live<'_>, settings: &Map<String, Value>) -> Step<bool> {
    let is_on = any.other("utils:is_truthy_value");
    is_on
        .call_named("", [settings.get("enabled")], json!({"default": false}))
        .await
}

/// The pictures of the pet for one of its moods.
async fn cells(request: &Request<'_>) -> Step<Value> {
    let settings: Map<String, Value> = request.server("_pet_display_cfg").call("", ()).await?;
    if !is_on(&request.any, &settings).await? {
        return Ok(off(request));
    }
    let find = request.any.other("agent.pet.store:resolve_active_pet");
    let Some(pet) = find.make("", [name(settings.get("slug"))]).await? else {
        return Ok(off(request));
    };
    let Tuple { items }: Tuple<(bool, Value, Value)> =
        read(&pet, &["exists", "slug", "display_name"]).await?;
    let (is_there, id, title) = items;
    if !is_there {
        return Ok(off(request));
    }
    let state = name(request.params.get("state"));
    let state = if state.is_empty() {
        "idle".to_owned()
    } else {
        state
    };
    let scale = match settings.get("scale").filter(|scale| is_true(scale)) {
        None => SCALE,
        Some(scale) => match scale.as_f64() {
            Some(scale) => scale,
            None => request.any.function("builtins:float", [scale]).await?,
        },
    };
    let mut columns = request.number("cols", 0)?;
    if columns == 0 {
        let wish = settings
            .get("unicode_cols")
            .cloned()
            .unwrap_or_else(|| 0.into());
        columns = request
            .any
            .function("agent.pet.constants:resolve_cols", (scale, wish))
            .await?;
    }
    let mut answer = Map::new();
    answer.insert("enabled".to_owned(), true.into());
    answer.insert("slug".to_owned(), id);
    answer.insert("displayName".to_owned(), title);
    answer.insert("state".to_owned(), state.clone().into());
    if request.is_set("graphics") {
        let terminal = python::str_of(request.get("terminal"));
        let kitty = request.server("_pet_kitty_cells");
        let args = (&pet, Plain(json!(settings)), &state, scale, terminal);
        let kitty: Option<Map<String, Value>> = kitty.call("", args).await?;
        if let Some(kitty) = kitty {
            answer.extend(kitty);
            return Ok(request.ok(answer));
        }
    }
    let picture: String = pet
        .function("builtins:str", [pet.part("spritesheet").await?])
        .await?;
    let named = json!({"mode": "unicode", "scale": scale, "unicode_cols": columns});
    let draw = pet.other("agent.pet.render:PetRenderer");
    let draw = draw.part_of_named("", [picture], named).await?;
    let count: usize = draw.call("frame_count", [&state]).await?;
    let count = count.max(1);
    let mut frames = Vec::with_capacity(count);
    for number in 0..count {
        let named = json!({"cols": columns});
        let frame: Value = draw.call_named("cells", (&state, number), named).await?;
        frames.push(joined(frame)?);
    }
    answer.insert("cols".to_owned(), columns.into());
    answer.insert("frameMs".to_owned(), pause(count).into());
    answer.insert("frames".to_owned(), frames.into());
    answer.insert("scale".to_owned(), scale.into());
    Ok(request.ok(answer))
}

/// The pets that a person can choose: those of the public list and those on the computer.
async fn gallery(request: &Request<'_>) -> Step<Value> {
    let any = &request.any;
    let settings: Map<String, Value> = request.server("_pet_display_cfg").call("", ()).await?;
    let here = any
        .other("agent.pet.store:installed_pets")
        .part_of("", ())
        .await?;
    let here: Vec<Tuple<(String, Value, bool)>> =
        read_each(&here, &["slug", "display_name", "generated"]).await?;
    // Two folders can hold the same pet, and Hermes takes the last one.
    let own = |Tuple {
                   items: (id, title, is_own),
               }| { (id, json!({"displayName": title, "generated": is_own})) };
    let mut here: Map<_, _> = here.into_iter().map(own).collect();
    let public = async {
        if request.is_set("localOnly") {
            // The next request can then have the whole list.
            any.function::<Value>("agent.pet.manifest:prefetch", ())
                .await?;
            return Ok(Vec::new());
        }
        let all = any
            .other("agent.pet.manifest:fetch_manifest")
            .part_of("", ())
            .await?;
        read_each(&all, &["slug", "display_name", "spritesheet_url"]).await
    };
    let public: Vec<Tuple<(String, Value, String)>> =
        except(public.await)?.unwrap_or_else(|error| {
            tracing::debug!("pet.gallery manifest fetch failed: {}", error.text());
            Vec::new()
        });
    let mut pets = Vec::new();
    for Tuple {
        items: (id, title, picture),
    } in &public
    {
        let own = here.get(id);
        pets.push(json!({
            "slug": id, "displayName": title, "installed": own.is_some(), "spritesheetUrl": picture,
            "curated": picture.contains("/curated/"), "generated": own.is_some_and(|own| own["generated"] == true),
        }));
    }
    here.retain(|id, _| public.iter().all(|pet| pet.items.0 != *id));
    for (id, own) in here {
        pets.push(json!({
            "slug": id, "displayName": own["displayName"], "installed": true, "spritesheetUrl": "",
            "generated": own["generated"],
        }));
    }
    let is_on = is_on(any, &settings).await?;
    Ok(request.ok(json!({"enabled": is_on, "active": name(settings.get("slug")), "pets": pets})))
}

/// Takes a pet, and loads it first if it is not on the computer.
async fn select(request: &Request<'_>, id: String) -> Step<Value> {
    const KNOWN: [&str; 2] = [
        "agent.pet.store:PetStoreError",
        "agent.pet.manifest:ManifestError",
    ];

    let any = &request.any;
    let pet = match any
        .other("agent.pet.store:install_pet")
        .part_of("", [&id])
        .await
    {
        Ok(pet) => pet,
        Err(error) if is_a(any, &error, &KNOWN).await? => {
            let error = format!("could not adopt '{id}': {}", error.text());
            return Ok(request.no(5031, error));
        }
        Err(error) => return Err(error),
    };
    any.function::<Value>("hermes_cli.pets:_set_active", [&id])
        .await?;
    let title: Value = pet.field("display_name").await?;
    Ok(request.ok(json!({"ok": true, "slug": id, "displayName": title})))
}
