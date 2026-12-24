//! The page of a bot in a terminal: make a profile, show it, change it, and its picture. Each part of a change is on its
//! own, and the answer says which parts are saved.

use std::{
    fs,
    path::{Path, PathBuf},
};

use base64::{
    Engine, alphabet,
    engine::{GeneralPurpose, GeneralPurposeConfig, general_purpose::STANDARD},
};
use serde_json::{Map, Value, json};

use super::own;
use crate::{
    access::ask::{Done, except, is_a, things},
    busy::{NONE, made},
    commands::server::Request,
    python::{is_true, str_of, strip, yes_or_no},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, inner, plain},
        values::{HermesPath, Object, Plain, PlainRef, Tuple},
    },
    turn::tools::{given, inside, is_dict, new, quiet, run_in},
};

macro_rules! page {
    ($name:literal) => {
        concat!("tui_gateway.methods_profiles:", $name)
    };
}

const DECORATE: &str = page!("_profile_handler.<locals>.deco");
const HANDLER: &str = page!("_profile_handler.<locals>.deco.<locals>.handler");
const SETTINGS: &str = "hermes_cli.config:load_config";
const RAW: &str = "hermes_cli.config:read_user_config_raw";
const SAVE: &str = "hermes_cli.config:save_config";
const ITEM: &str = "operator:getitem";
const SERVERS: &str = "mcp_servers";
/// A picture has at most this many bytes.
const LARGEST: usize = 2_000_000;
/// The settings of the page go with each list of the profiles, so they stay small.
const LONGEST: usize = 65_536;
const REVISIONS: &str = "_ui_meta_revisions";
const PICTURES: [(&str, &str); 3] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("webp", "image/webp"),
];
/// Hermes takes base64 whose last letter has bits that nobody uses.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true),
);

const KEPT: &[&str] = &[
    "fn",
    "applied",
    "cfg",
    "enabled",
    "launch_mcp",
    "save_config",
    "entry",
    "servers",
    "key",
];

pub(super) const RULES: &[Rule] = &[
    flow!(page!("_profile_handler"), |call| async {
        let near = Live::name(call, HANDLER);
        let known = json!({"name": given("name"), "code": given("code")});
        near.callback(DECORATE, known, &["fn"]).await
    }),
    inner!(DECORATE, |call| async {
        let near = Live::name(call, page!("method"));
        let known = json!({"fn": given("fn"), "code": given("code")});
        let handler = near.callback(HANDLER, known, &["rid", "params"]).await?;
        let register = near.part_of("", [given("name")]).await?;
        register.make("", [handler]).await
    })
    .keeps(KEPT),
    inner!(HANDLER, |call, code: i64| async {
        let work = Live::argument(call, "fn");
        match except(work.make("", (given("rid"), given("params"))).await)? {
            Ok(answer) => Ok(json!(answer)),
            Err(error) => {
                let args = (given("rid"), code, error.text());
                Ok(made("tui_gateway.server:_err", &args))
            }
        }
    })
    .keeps(&["fn", "params"]),
    flow!(page!("_lazy"), |call| async {
        let named = json!({"fromlist": [given("name")]});
        let load = Live::name(call, "builtins:__import__");
        let module = load.part_of_named("", [given("module")], named).await?;
        load.made_by("builtins:getattr", (module, given("name")))
            .await
    }),
    flow!(
        page!("_pin_profile_model"),
        |call, profile_dir: HermesPath| async {
            let near = Live::name(call, SAVE);
            pin_model(
                &near,
                &profile_dir,
                [given("provider"), given("model")],
                given("base_url"),
            )
            .await
        }
    ),
    flow!(
        page!("_model_provider_params"),
        |_call, params: Plain| async {
            let text = |name: &str| of(&params).map(|params| text_of(params, name));
            Ok::<_, HermesError>(Tuple {
                items: (text("model")?, text("provider")?),
            })
        }
    ),
    flow!(page!("_try"), |call| async {
        let done = Live::argument(call, "fn").make("", ()).await;
        Ok::<_, HermesError>(match except(done)? {
            Ok(value) => json!(value),
            Err(_) => given("default"),
        })
    })
    .keeps(KEPT),
    flow!(page!("_best_effort"), |call| async {
        let done = Live::argument(call, "fn").make("", ()).await;
        Ok::<_, HermesError>(except(done)?.is_ok())
    })
    .keeps(KEPT),
    flow!(page!("_hermes_home_scope"), |call| async {
        let near = Live::name(call, SCOPE);
        let start = json!({"launch_home": made(START, &NONE)});
        near.make_named("", [given("path")], start).await
    }),
    flow!(page!("_resolve_profile"), |call, params: Plain| async {
        let name = text_of(of(&params)?, "name");
        let found = find(&Live::name(call, SAVE), &name).await?;
        let no = |code: i64, text: String| {
            let args = (given("rid"), code, text);
            made("tui_gateway.server:_err", &args)
        };
        let (path, error) = match found {
            Ok(path) => (json!(path), Value::Null),
            Err((code, text)) => (Value::Null, no(code, text)),
        };
        Ok::<_, HermesError>(Tuple {
            items: (name, path, error),
        })
    }),
    flow!(
        page!("_read_profile_yaml"),
        |call, profile_dir: HermesPath| async {
            read_yaml(&Live::name(call, SAVE), &profile_dir.path).await
        }
    ),
    plain!(page!("_clean_revisions"), &[], |call, raw: Plain| clean(
        &raw.0
    )),
    flow!(page!("_.profiles.create"), |call| async {
        create(&read(call)?).await
    }),
    flow!(page!("_.profiles.describe"), |call| async {
        describe(&read(call)?).await
    }),
    flow!(page!("_.profiles.configure"), |call| async {
        configure(&read(call)?).await
    }),
    flow!(page!("_.profiles.set_asset"), |call| async {
        set_picture(&read(call)?).await
    }),
    flow!(page!("_.profiles.get_asset"), |call| async {
        picture(&read(call)?).await
    }),
    flow!(page!("_describe_toolsets"), |call| async {
        let (toolsets, pinned) = toolsets(&Live::argument(call, "cfg")).await?;
        let pinned = pinned.map(|names| made("builtins:set", &[names]));
        Ok::<_, HermesError>(Tuple {
            items: (toolsets, pinned),
        })
    })
    .keeps(KEPT),
    plain!(page!("_bots_title"), &[], |call, ui_meta: Plain| {
        let bots = ui_meta.0.get("hermes-bots");
        let bots = bots.and_then(Value::as_object);
        bots.and_then(|bots| bots.get("title")).cloned()
    }),
    flow!(
        page!("_configure_ui_meta"),
        |call, profile_dir: HermesPath, params: Plain| async {
            set_page(
                &Live::argument(call, "applied"),
                &profile_dir.path,
                of(&params)?,
            )
            .await
        }
    )
    .keeps(KEPT),
    flow!(page!("_profile_group_selection_context"), |call| async {
        let near = Live::argument(call, "profile_dir");
        largest(&near, &json!(near), &given("target_model")).await
    }),
    flow!(
        page!("_configure_model"),
        |call, profile_dir: HermesPath, params: Plain| async {
            set_model(&Live::argument(call, "applied"), &profile_dir, of(&params)?).await
        }
    )
    .keeps(KEPT),
    flow!(page!("_clean_names"), |call| async {
        let near = Live::name(call, SAVE);
        let names = names(&near, given("values")).await?;
        Ok::<_, HermesError>(made("builtins:set", &[names]))
    }),
    flow!(page!("_save_toolset_pin"), |call| async {
        let settings = Live::argument(call, "cfg");
        let names = names(&settings, given("enabled")).await?;
        pin_toolsets(&settings, &names, &given("save_config")).await
    })
    .keeps(KEPT),
    flow!(page!("_mcp_entry_enabled"), |call| async {
        is_on(&Live::argument(call, "entry")).await
    })
    .keeps(KEPT),
    flow!(page!("_save_mcp_toggles"), |call| async {
        let settings = Live::argument(call, "cfg");
        let names = names(&settings, given("enabled")).await?;
        let launch = settings.given("launch_mcp");
        switch_servers(&settings, &names, &launch, &given("save_config")).await
    })
    .keeps(KEPT),
    flow!(
        page!("_configure_cfg_sections"),
        |call, profile_dir: HermesPath, params: Plain| async {
            set_sections(&Live::argument(call, "applied"), &profile_dir, of(&params)?).await
        }
    )
    .keeps(KEPT),
    flow!(page!("_mcp_toggle_state"), |call| async {
        match Live::optional(call, "servers") {
            Some(servers) => switches(&servers).await,
            None => Ok(Value::Null),
        }
    })
    .keeps(KEPT),
    flow!(page!("_landed"), |call, path: Tuple<Vec<String>>| async {
        let settings = Live::argument(call, "cfg");
        let (now, wanted) = both(&settings, &path.items).await?;
        let key = settings.given("key");
        let [now, wanted] = [now, wanted].map(|value| made("operator:call", &(&key, value)));
        settings
            .function::<bool>("operator:eq", (now, wanted))
            .await
    })
    .keeps(KEPT),
    flow!(
        page!("_unlink_asset_files"),
        |_call, assets_dir: HermesPath, asset: String| async {
            remove_pictures(&assets_dir.path, &asset)
        }
    ),
];

const SCOPE: &str = "tui_gateway.launch_profile_policy:profile_config_scope";
const START: &str = "tui_gateway.server:_launch_home";

/// The values of a request. A program outside sent them.
type Params = Map<String, Value>;

fn of(params: &Plain) -> Done<&Params> {
    params.0.as_object().ok_or_else(for_python)
}

fn read(call: &Call) -> Done<Request<'_>> {
    Request::of(call).ok_or_else(for_python)
}

/// `str(params.get(name) or "").strip()`.
fn text_of(params: &Params, name: &str) -> String {
    let value = params.get(name).filter(|value| is_true(value));
    value.map_or_else(String::new, |value| strip(&str_of(value)).to_owned())
}

/// `is_truthy_value(params.get(name), other)`.
fn is_yes(params: &Params, name: &str, other: bool) -> bool {
    match params.get(name) {
        None | Some(Value::Null) => other,
        Some(Value::String(text)) => yes_or_no(text, false),
        Some(value) => is_true(value),
    }
}

fn path(path: &Path) -> Value {
    made("pathlib:Path", &[path.to_string_lossy()])
}

/// The folder of a profile, or the code and the text of the error.
async fn find(near: &Live<'_>, name: &str) -> Done<Result<HermesPath, (i64, String)>> {
    if name.is_empty() {
        return Ok(Err((4063, "name required".to_owned())));
    }
    let nobody = (4064, format!("profile '{name}' not found"));
    let find = "hermes_cli.profiles:get_profile_dir";
    let folder: HermesPath = match near.function(find, [name]).await {
        Err(error) if is_a(near, &error, &["builtins:ValueError"]).await? => {
            return Ok(Err(nobody));
        }
        folder => folder?,
    };
    Ok(if folder.path.is_dir() {
        Ok(folder)
    } else {
        Err(nobody)
    })
}

/// The text of a file, as Python reads it: without the mark at its start, and with one kind of line end.
fn text_in(file: &Path) -> Option<String> {
    let content = fs::read(file).ok()?;
    let content = content.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&content);
    let text = String::from_utf8_lossy(content);
    Some(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// The file `profile.yaml`. A file that is not there or not right counts as an empty one.
async fn read_yaml<'a>(near: &Live<'a>, folder: &Path) -> Done<Live<'a>> {
    let file = folder.join("profile.yaml");
    if file.is_file()
        && let Some(content) = fs::read(&file).ok()
        && let Ok(text) = String::from_utf8(content)
    {
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned();
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let read = near.made_by("hermes_yaml:safe_load", [text]).await;
        if let Some(Some(content)) = quiet(read)?
            && is_dict(&content).await?
        {
            return Ok(content);
        }
    }
    new(near, "builtins:dict").await
}

/// The number of the changes of each setting of the page.
fn clean(raw: &Value) -> Map<String, Value> {
    let rows = raw.as_object().into_iter().flatten();
    let rows = rows.filter_map(|(key, value)| {
        let number = value.as_i64()?;
        Some((key.clone(), number.max(0).into()))
    });
    rows.collect()
}

/// `{str(name).strip() for name in values if str(name).strip()}`, in the order of the values.
async fn names(near: &Live<'_>, values: Value) -> Done<Vec<String>> {
    let texts = made("builtins:map", &(Object::name("builtins:str"), values));
    let texts: Vec<String> = near.function("builtins:list", [texts]).await?;
    let mut names = Vec::new();
    for text in texts {
        let name = strip(&text).to_owned();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    Ok(names)
}

async fn create(request: &Request<'_>) -> Done<Value> {
    let (any, params) = (&request.any, request.all());
    let provision = |name: &str| any.other(&format!("hermes_cli.profile_provision:{name}"));
    let name = text_of(params, "name");
    let refusal = provision("refusal");
    if name.is_empty() {
        let text = "profile name cannot be empty";
        let why = made("builtins:ValueError", &[text]);
        let why = refusal.part_of("", [why]).await?;
        let mut answer = request.no(4061, "name required");
        answer["error"]["data"] = made(ITEM, &(why, 1));
        return Ok(answer);
    }
    let or_none = |name: &str| Some(text_of(params, name)).filter(|text| !text.is_empty());
    let is_on = |name: &str| is_yes(params, name, false);
    let source = or_none("clone_from");
    let is_whole = is_on("clone_all");
    let soul = params.get("soul").and_then(Value::as_str);
    let soul = soul.filter(|soul| !strip(soul).is_empty());
    let named = json!({
        "name": name, "clone_all": is_whole,
        "clone_config": is_on("clone_config") || (source.is_some() && !is_whole),
        "clone_from": source, "no_skills": is_on("no_skills"), "description": or_none("description"),
        "clone_channels": is_on("clone_channels"), "soul": soul, "sync_imports": is_on("sync_imports"),
        "alias": !is_on("no_alias"), "mirror_credentials": is_yes(params, "mirror_credentials", true),
        "share_auth": is_yes(params, "share_auth", true), "model": text_of(params, "model"),
        "provider": text_of(params, "provider"),
    });
    let wish = provision("ProfileCreateRequest")
        .part_of_named("", (), named)
        .await?;
    let work = async {
        let result = provision("provision_profile").part_of("", [&wish]).await?;
        let receipt = if is_on("report") {
            provision("ProfileCreateReceipt.of")
                .make("", (&wish, &result))
                .await?
        } else {
            None
        };
        Ok((result, receipt))
    };
    let (result, receipt) = match work.await {
        Ok(done) => done,
        Err(error) if is_a(any, &error, ERRORS).await? => {
            let why = refusal.part_of("", [json!(error)]).await?;
            let refusals = Object::name("hermes_cli.profile_provision:CREATE_REFUSALS");
            let is_refused: bool = any
                .function("builtins:isinstance", (json!(error), refusals))
                .await?;
            if !is_refused {
                // The profile can be there already, so the answer never says that nothing was made.
                tracing::warn!("profiles.create '{name}' failed: {}", error.text());
            }
            let code = if is_refused { 4062 } else { 5062 };
            let mut answer = request.no(code, made(ITEM, &(&why, 0)));
            answer["error"]["data"] = made(ITEM, &(&why, 1));
            return Ok(answer);
        }
        Err(error) => return Err(error),
    };
    let mut answer = json!({
        "ok": true, "name": name, "path": made("builtins:str", &[inside(&result, "path")]),
        "soul_written": soul.is_some(), "model_set": inside(&result, "model_set"),
        "mirrored": inside(&result, "mirrored"), "warnings": inside(&result, "warnings"),
    });
    if let Some(receipt) = receipt {
        answer["receipt"] = run_in(&receipt, "to_wire", Vec::new());
    }
    Ok(request.ok(answer))
}

/// The second one is a `SystemExit`: the place of the settings does not answer.
const ERRORS: &[&str] = &[
    "builtins:Exception",
    "hermes_cli.config_backend:ConfigBackendUnavailable",
];

/// `load_config() or {}`, in the scope of a profile.
async fn settings_of<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    match near.made_by(SETTINGS, ()).await? {
        Some(settings) if settings.is_true().await? => Ok(settings),
        _ => new(near, "builtins:dict").await,
    }
}

/// A dictionary in the settings, or nothing.
async fn section<'a>(settings: &Live<'a>, name: &str) -> Done<Option<Live<'a>>> {
    match settings.make("get", [name]).await? {
        Some(section) if is_dict(&section).await? => Ok(Some(section)),
        _ => Ok(None),
    }
}

async fn describe(request: &Request<'_>) -> Done<Value> {
    let (any, name) = (&request.any, text_of(request.all(), "name"));
    let folder = match find(any, &name).await? {
        Ok(folder) => folder,
        Err((code, text)) => return Ok(request.no(code, text)),
    };
    let start = json!({"launch_home": made(START, &NONE)});
    let show = Box::pin(show(request, &name, &folder));
    any.other(SCOPE)
        .within_named("", [&folder], start, show)
        .await
}

async fn show(request: &Request<'_>, name: &str, folder: &HermesPath) -> Done<Value> {
    let any = &request.any;
    let settings = settings_of(any).await?;
    let off = "hermes_cli.skills_config:get_disabled_skills";
    let off = made("builtins:list", &[made(off, &[&settings])]);
    let off: Vec<String> = any.function("builtins:list", [off]).await?;
    let off: Vec<_> = off.iter().map(|name| name.to_lowercase()).collect();
    let skills = folder.path.join("skills");
    let mut installed = Vec::new();
    if skills.is_dir() {
        let all = made(
            "agent.skill_utils:iter_skill_index_files",
            &(path(&skills), "SKILL.md"),
        );
        let files: Vec<HermesPath> = any.function("builtins:list", [all]).await?;
        for file in files {
            let folder = file.path.parent().and_then(Path::file_name);
            let name = folder.unwrap_or_default().to_string_lossy();
            let is_on = !off.contains(&name.to_lowercase());
            installed.push(json!({"name": name, "enabled": is_on}));
        }
    }
    let (toolsets, pinned) = toolsets(&settings).await?;
    let soul = folder.path.join("SOUL.md");
    let soul = Some(soul).filter(|soul| soul.is_file());
    let soul = soul.and_then(|soul| text_in(&soul)).unwrap_or_default();
    let servers = match section(&settings, SERVERS).await? {
        Some(servers) => quiet(show_servers(&servers).await)?.unwrap_or_default(),
        None => Vec::new(),
    };
    let (mut provider, mut model) = (String::new(), String::new());
    if let Some(section) = section(&settings, "model").await? {
        provider = word(&section, "provider").await?;
        model = word(&section, "default").await?;
    }
    let about = "hermes_cli.profiles:read_profile_meta";
    let about = quiet(any.made_by(about, [folder]).await)?.flatten();
    let about = match about {
        Some(about) => word(&about, "description").await?,
        None => String::new(),
    };
    Ok(request.ok(json!({
        "name": name, "description": about, "soul": soul,
        "model": {"provider": provider, "default": model}, "skills": installed, "toolsets": toolsets,
        "toolsets_pinned": pinned.is_some(), "mcp_servers": servers,
    })))
}

/// `str(values.get(name) or "")`.
async fn word(values: &Live<'_>, name: &str) -> Done<String> {
    let value: Value = values.call("get", [name]).await?;
    Ok(crate::turn::tools::or_nothing(&value))
}

/// The servers with tools. Their addresses can have keys, so only the kind of each one goes out.
async fn show_servers(servers: &Live<'_>) -> Done<Vec<Value>> {
    let mut all = Vec::new();
    for name in things(servers, made("builtins:sorted", &[servers])).await? {
        let entry = servers.make("__getitem__", [&name]).await?;
        let Some(entry) = entry else { continue };
        if !is_dict(&entry).await? {
            continue;
        }
        let address = run_in(&entry, "get", vec!["url".into()]);
        let kind = if servers.function("builtins:bool", [address]).await? {
            let kind = word(&entry, "transport").await?;
            if kind.is_empty() {
                "http".to_owned()
            } else {
                kind
            }
        } else {
            "stdio".to_owned()
        };
        let name = made("builtins:str", &[name]);
        all.push(json!({"name": name, "enabled": is_on(&entry).await?, "transport": kind}));
    }
    Ok(all)
}

/// The same question that the running gateway asks about a server.
async fn is_on(entry: &Live<'_>) -> Done<bool> {
    let is_on = "tools.mcp.models:mcp_server_enabled";
    let is_on: Value = entry.function(is_on, [entry]).await?;
    Ok(is_true(&is_on))
}

/// The groups of tools as `hermes tools` shows them, and the names that the profile fixed.
async fn toolsets(settings: &Live<'_>) -> Done<(Vec<Value>, Option<Vec<String>>)> {
    let platforms = section(settings, "platform_toolsets").await?;
    let own = match platforms {
        Some(platforms) => run_in(&platforms, "get", vec!["cli".into()]),
        None => Value::Null,
    };
    let own = settings.made_by(
        "tools.toolsets:_coerce_platform_toolsets_value",
        (own, "cli"),
    );
    let pinned = match own.await? {
        Some(own) if own.is_one_of(&["builtins:list"]).await? => {
            Some(names(settings, json!(own)).await?)
        }
        _ => None,
    };
    let texts = async |values: Value| -> Done<Vec<String>> {
        let values = settings.function("builtins:list", [values]).await;
        Ok(quiet(values)?.unwrap_or_default())
    };
    let mut standard = made("tools.toolsets:_get_platform_tools", &(settings, "cli"));
    standard["named"] = json!({"include_default_mcp_servers": false});
    let standard = texts(standard).await?;
    let rare = json!(Object::name(
        "hermes_cli.tools_config:_DEFAULT_OFF_TOOLSETS"
    ));
    let rare = texts(rare).await?;
    let all = "hermes_cli.tools_config:_get_effective_configurable_toolsets";
    let mut shown = Vec::new();
    for row in things(settings, made(all, &NONE)).await? {
        let name: String = row.value(0).await?;
        let is_on = pinned.as_ref().unwrap_or(&standard).contains(&name);
        let is_allowed = "hermes_cli.tools_config:_toolset_allowed_for_platform";
        if !settings.function(is_allowed, (&name, "cli")).await? || (rare.contains(&name) && !is_on)
        {
            continue;
        }
        let tools = made("tools.toolsets:resolve_toolset", &[&name]);
        let tools = made("builtins:set", &[tools]);
        let count = settings.function::<usize>("builtins:len", [tools]).await;
        let text: Value = row.value(2).await?;
        shown.push(json!({
            "name": name, "label": row.value::<Value>(1).await?,
            "description": if is_true(&text) { text } else { "".into() },
            "tool_count": quiet(count)?.unwrap_or_default(), "enabled": is_on,
        }));
    }
    Ok((shown, pinned))
}

async fn configure(request: &Request<'_>) -> Done<Value> {
    let (any, params) = (&request.any, request.all());
    let folder = match find(any, &text_of(params, "name")).await? {
        Ok(folder) => folder,
        Err((code, text)) => return Ok(request.no(code, text)),
    };
    // Settings that Hermes does not read must not change half of the page.
    let ignores: Value = any
        .function("hermes_cli.config_backend:user_config_ignored", ())
        .await?;
    if is_true(&ignores) {
        let why = made("hermes_cli.config_backend:ConfigIgnoredError", &NONE);
        return Ok(request.no(5064, made("builtins:str", &[why])));
    }
    let applied = new(any, "builtins:dict").await?;
    if params.get("ui_meta").is_some_and(Value::is_object) {
        set_page(&applied, &folder.path, params).await?;
    }
    if let Some(soul) = params.get("soul").and_then(Value::as_str) {
        let is_saved = fs::write(folder.path.join("SOUL.md"), soul).is_ok();
        applied.put("", "soul", is_saved).await?;
    }
    if let Some(text) = params.get("description").and_then(Value::as_str) {
        let named = json!({"description": strip(text), "description_auto": false});
        let save = any.other("hermes_cli.profiles:write_profile_meta");
        let is_saved = except(save.make_named("", [&folder], named).await)?.is_ok();
        applied.put("", "description", is_saved).await?;
    }
    let question = set_model(&applied, &folder, params).await?;
    let is_list = |name| params.get(name).is_some_and(Value::is_array);
    if ["disabled_skills", "enabled_toolsets", "enabled_mcp_servers"]
        .into_iter()
        .any(is_list)
    {
        set_sections(&applied, &folder, params).await?;
    }
    let is_ok = made("builtins:all", &[run_in(&applied, "values", Vec::new())]);
    let mut answer = json!({"ok": is_ok, "applied": applied});
    if let Some(question) = question {
        // It is the same question as for the model of a chat, so a program has one way to ask the person.
        answer["confirm_required"] = true.into();
        answer["confirm_message"] = json!(question);
    }
    Ok(request.ok(answer))
}

/// Changes the settings of the page. A client can say which version it saw. When one of them is old, nothing changes.
async fn set_page(applied: &Live<'_>, folder: &Path, params: &Params) -> Done<()> {
    applied.put("", "ui_meta", false).await?;
    let work = Box::pin(change_page(applied, folder, params));
    if except(work.await)?.is_err() {
        applied.put("", "ui_meta", false).await?;
    }
    Ok(())
}

async fn change_page(applied: &Live<'_>, folder: &Path, params: &Params) -> Done<()> {
    let error = |text: &str| HermesError::new("builtins:ValueError", text);
    let new_ones = params.get("ui_meta").and_then(Value::as_object);
    let new_ones = new_ones.ok_or_else(|| error("ui_meta must be an object"))?;
    let length = crate::python::json_dumps(new_ones).map_err(|wrong| error(&wrong.to_string()))?;
    if length.chars().count() > LONGEST {
        return Ok(());
    }
    let seen = params.get("ui_meta_expected_revisions");
    let seen = seen.filter(|seen| !seen.is_null());
    if seen.is_some_and(|seen| !seen.is_object()) {
        return Err(error("ui_meta_expected_revisions must be an object"));
    }
    let lock = own(applied, "_profile_ui_meta_lock");
    let work = async {
        let saved = read_yaml(applied, folder).await?;
        let counts = match section(&saved, REVISIONS).await? {
            Some(counts) => {
                let counts: Plain = counts.field("").await?;
                clean(&counts.0)
            }
            None => Map::new(),
        };
        let count = |key: &str| counts.get(key).and_then(Value::as_i64).unwrap_or(0);
        if let Some(seen) = seen {
            let mut old = Map::new();
            for key in new_ones.keys() {
                let wanted = seen.get(key).unwrap_or(&Value::Null);
                let number = wanted.as_i64().filter(|number| *number >= 0);
                if number != Some(count(key)) {
                    let row = json!({"expected": wanted, "actual": count(key)});
                    old.insert(key.clone(), row);
                }
            }
            if !old.is_empty() {
                let now = new_ones.keys().map(|key| (key.clone(), count(key).into()));
                let now = Value::Object(now.collect());
                applied
                    .put("", "ui_meta_conflicts", Plain(old.into()))
                    .await?;
                return applied.put("", "ui_meta_revisions", Plain(now)).await;
            }
        }
        let page = match section(&saved, "ui_meta").await? {
            Some(page) => page,
            None => new(applied, "builtins:dict").await?,
        };
        let old_title = title(&page).await?;
        let mut next = counts.clone();
        let mut changed = Map::new();
        for (key, value) in new_ones {
            if value.is_null() {
                page.make("pop", (key, Value::Null)).await?;
            } else {
                page.put("", key, PlainRef(value)).await?;
            }
            let number = count(key) + 1;
            next.insert(key.clone(), number.into());
            changed.insert(key.clone(), number.into());
        }
        if page.is_true().await? {
            saved.put("", "ui_meta", &page).await?;
        } else {
            saved.make("pop", ("ui_meta", Value::Null)).await?;
        }
        let bots = next.get("hermes-bots").cloned().unwrap_or_default();
        saved.put("", REVISIONS, Plain(next.into())).await?;
        let file = path(&folder.join("profile.yaml"));
        let write = applied.other("utils:atomic_yaml_write");
        let order = json!({"sort_keys": false});
        write.make_named("", (file, &saved), order).await?;
        applied.put("", "ui_meta", true).await?;
        applied
            .put("", "ui_meta_revisions", Plain(changed.into()))
            .await?;
        let new_title = title(&page).await?;
        if new_title != old_title {
            // Another computer can write a wrong title of a bot here. This line helps to find it.
            let mut name = text_of(params, "name");
            if name.is_empty() {
                name = folder
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
            }
            let (old, new) = (str_of(&old_title), str_of(&new_title));
            tracing::info!(
                "ui_meta hermes-bots title for profile {name}: {old} -> {new} (revision {})",
                str_of(&bots)
            );
        }
        Ok(())
    };
    lock.hold("", work).await
}

async fn title(page: &Live<'_>) -> Done<Value> {
    match section(page, "hermes-bots").await? {
        Some(bots) => {
            let title: Plain = bots.call("get", ["title"]).await?;
            Ok(title.0)
        }
        None => Ok(Value::Null),
    }
}

/// The longest chat of a room with this bot, whose model would change.
async fn largest<'a>(near: &Live<'a>, folder: &Value, model: &Value) -> Done<Option<Live<'a>>> {
    let home = json!({"home": made("pathlib:Path", &[folder])});
    let scope = near.other("persistence_assembly:profile_scope");
    let scope = scope.part_of_named("", (), home).await?;
    if !near
        .function("persistence_assembly:store_exists", [&scope])
        .await?
    {
        return Ok(None);
    }
    let open = near.other("persistence_assembly:open_persistence_reader");
    let store = open
        .open("", [inside(&scope, "profile_dir")], json!({}))
        .await?;
    let done = longest(near, &store.object()?, model).await;
    store.leave(done).await
}

async fn longest<'a>(near: &Live<'a>, store: &Live<'_>, model: &Value) -> Done<Option<Live<'a>>> {
    let of_rooms = json!({"sources": Tuple { items: ["bot_room"] }, "include_hidden": true});
    let query = near.other("persistence.conversation.sessions:SessionQuery");
    let query = query.part_of_named("", (), of_rooms).await?;
    let window = near.other("persistence.conversation.sessions:SessionWindow");
    let window = window.part_of_named("", (), json!({"limit": null})).await?;
    let rows = json!({"compact_rows": true});
    let rows = store.part_of_named("sessions.list_sessions", (query, window), rows);
    let model: Value = near.function("copy:copy", [model]).await?;
    let mut largest: Option<(i64, Live<'a>)> = None;
    for row in things(near, json!(rows.await?)).await? {
        let its: Value = row.field("session.model").await?;
        if its == model {
            continue;
        }
        let id = inside(&row, "session.session_id");
        let key = "persistence.workers.vocabulary:USAGE_ANCHOR_MODEL_CONFIG_KEY";
        let mark = store.make("sessions.get_model_config_value", (&id, Object::name(key)));
        let Some(mark) = mark.await? else { continue };
        if !mark.is_true().await? {
            continue;
        }
        let message = made("operator:methodcaller", &["as_openai_message"]);
        let messages = run_in(store, "messages.read_conversation", vec![id]);
        let messages = made("builtins:map", &(message, messages));
        let mark = made("agent.usage_anchor:_serialize", &[mark]);
        let count = "agent.usage_anchor:anchored_context_tokens";
        let count: Option<i64> = near
            .function(count, (made("builtins:list", &[messages]), mark))
            .await?;
        let Some(count) = count.filter(|count| *count != 0) else {
            continue;
        };
        if largest.as_ref().is_none_or(|(most, _)| count > *most) {
            let named = json!({"context_tokens": count, "current_model": its});
            let context = near.other("hermes_cli.model_selection_guards:SelectionContext");
            largest = Some((count, context.part_of_named("", (), named).await?));
        }
    }
    Ok(largest.map(|(_, context)| context))
}

async fn pin_model(
    near: &Live<'_>,
    folder: &HermesPath,
    [provider, model]: [Value; 2],
    address: Value,
) -> Done<()> {
    let write = near.other("hermes_cli.profile_provision:write_profile_model");
    let named = json!({"base_url": address});
    write
        .make_named("", (folder, provider, model), named)
        .await
        .map(drop)
}

/// Fixes the model of the bot. A model that costs much, or that keeps what it reads, needs a yes of the person first.
/// The result is the question then, and nothing is saved.
async fn set_model<'a>(
    applied: &Live<'a>,
    folder: &HermesPath,
    params: &Params,
) -> Done<Option<Live<'a>>> {
    let (model, provider) = (text_of(params, "model"), text_of(params, "provider"));
    if model.is_empty() || provider.is_empty() {
        return Ok(None);
    }
    if !is_yes(params, "confirm_expensive_model", false) {
        // A check that fails is no question. It must not stop the save.
        let context = largest(applied, &json!(folder), &json!(model)).await;
        let context = quiet(context)?.flatten();
        let warn = "hermes_cli.model_selection_guards:combined_selection_warning";
        let warn = applied.other(warn);
        let ask = async {
            let named = json!({"provider": provider, "selection_context": context});
            match quiet(warn.make_named("", [&model], named).await)?.flatten() {
                Some(warning) => Ok(quiet(warning.child("message").await)?.flatten()),
                None => Ok(None),
            }
        };
        let start = json!({"launch_home": made(START, &NONE)});
        let scope = applied.other(SCOPE);
        if let Some(question) = scope.within_named("", [folder], start, ask).await? {
            return Ok(Some(question));
        }
    }
    let names = [provider.into(), model.into()];
    let is_saved = except(pin_model(applied, folder, names, "".into()).await)?.is_ok();
    applied.put("", "model", is_saved).await?;
    Ok(None)
}

/// Fixes the groups of tools of the profile. An empty list takes this back.
async fn pin_toolsets(settings: &Live<'_>, names: &[String], save: &Value) -> Done<()> {
    if names.is_empty() {
        if let Some(platforms) = section(settings, "platform_toolsets").await? {
            platforms.make("pop", ("cli", Value::Null)).await?;
        }
    } else {
        let set = "hermes_cli.tools_config:_save_platform_tools";
        let names = made("builtins:set", &[names]);
        settings.made_by(set, (settings, "cli", names)).await?;
    }
    settings
        .made_by("operator:call", (save, settings))
        .await
        .map(drop)
}

/// Switches the servers with tools on and off. A server that only the first profile has is copied from there, and its
/// keys stay in the file of the keys.
async fn switch_servers(
    settings: &Live<'_>,
    names: &[String],
    launch: &Live<'_>,
    save: &Value,
) -> Done<()> {
    let servers = match section(settings, SERVERS).await? {
        Some(servers) => servers,
        None => new(settings, "builtins:dict").await?,
    };
    for name in names {
        if section(&servers, name).await?.is_none()
            && let Some(entry) = section(launch, name).await?
        {
            let copy = made("builtins:dict", &[entry]);
            servers.put("", name, copy).await?;
        }
    }
    let write = settings.other("tools.mcp.models:write_mcp_server_enabled");
    for name in things(&servers, made("builtins:list", &[&servers])).await? {
        let entry = servers.make("__getitem__", [&name]).await?;
        if let Some(entry) = entry
            && is_dict(&entry).await?
        {
            let name: Value = name.field("").await?;
            let is_on = name
                .as_str()
                .is_some_and(|name| names.iter().any(|on| on == name));
            write.make("", (entry, is_on)).await?;
        }
    }
    if servers.is_true().await? {
        settings.put("", SERVERS, servers).await?;
    }
    settings
        .made_by("operator:call", (save, settings))
        .await
        .map(drop)
}

/// The skills, the groups of tools and the servers of the page.
async fn set_sections(applied: &Live<'_>, folder: &HermesPath, params: &Params) -> Done<()> {
    let list = |name: &str| params.get(name).filter(|list| list.is_array());
    let mut launch = new(applied, "builtins:dict").await?;
    if list("enabled_mcp_servers").is_some() {
        // The first profile is read before the scope of the other one. A copy keeps the names of its keys, not the keys.
        let servers = async {
            match applied.made_by(RAW, ()).await? {
                Some(raw) if raw.is_true().await? => section(&raw, SERVERS).await,
                _ => Ok(None),
            }
        };
        if let Some(Some(servers)) = quiet(servers.await)? {
            launch = servers;
        }
    }
    let work = async {
        let mut settings = settings_of(applied).await?;
        let save = json!(Object::name(SAVE));
        if let Some(off) = list("disabled_skills") {
            let work = async {
                let off = names(applied, json!(PlainRef(off))).await?;
                let set = "hermes_cli.skills_config:save_disabled_skills";
                let off = made("builtins:set", &[off]);
                applied.made_by(set, (&settings, off)).await?;
                let is_saved = is_saved(&settings, &["skills", "disabled"]).await?;
                applied.put("", "skills", is_saved).await?;
                settings_of(applied).await
            };
            match except(work.await)? {
                Ok(new) => settings = new,
                Err(_) => applied.put("", "skills", false).await?,
            }
        }
        if let Some(on) = list("enabled_toolsets") {
            let work = async {
                let on = names(applied, json!(PlainRef(on))).await?;
                pin_toolsets(&settings, &on, &save).await
            };
            let is_done = except(work.await)?.is_ok();
            let is_saved = is_done && is_saved(&settings, &["platform_toolsets", "cli"]).await?;
            applied.put("", "toolsets", is_saved).await?;
        }
        if let Some(on) = list("enabled_mcp_servers") {
            let settings = settings_of(applied).await?;
            let work = async {
                let on = names(applied, json!(PlainRef(on))).await?;
                switch_servers(&settings, &on, &launch, &save).await
            };
            let is_done = except(work.await)?.is_ok();
            applied
                .put("", SERVERS, is_done && are_switched(&settings).await?)
                .await?;
        }
        Ok(())
    };
    let start = json!({"launch_home": made(START, &NONE)});
    applied
        .other(SCOPE)
        .within_named("", [folder], start, Box::pin(work))
        .await
}

/// This part of the saved settings, and of the ones that somebody wanted to save. A manager can lock a part. The save
/// leaves it out then without an error, so the page must look again.
async fn both<'a>(
    wanted: &Live<'a>,
    path: &[impl AsRef<str>],
) -> Done<(Option<Live<'a>>, Option<Live<'a>>)> {
    let saved = match wanted.made_by(RAW, ()).await? {
        Some(saved) if saved.is_true().await? => at(saved, path).await?,
        _ => None,
    };
    Ok((saved, at(wanted.clone(), path).await?))
}

async fn at<'a>(from: Live<'a>, path: &[impl AsRef<str>]) -> Done<Option<Live<'a>>> {
    let mut node = from;
    for name in path {
        if !is_dict(&node).await? {
            return Ok(None);
        }
        match node.make("get", [name.as_ref()]).await? {
            Some(next) => node = next,
            None => return Ok(None),
        }
    }
    Ok(Some(node))
}

async fn is_saved(settings: &Live<'_>, path: &[&str]) -> Done<bool> {
    let (saved, wanted) = both(settings, path).await?;
    settings.function("operator:eq", (saved, wanted)).await
}

async fn are_switched(settings: &Live<'_>) -> Done<bool> {
    let (saved, wanted) = both(settings, &[SERVERS]).await?;
    let state = async |servers: Option<Live<'_>>| match servers {
        Some(servers) => switches(&servers).await,
        None => Ok(Value::Null),
    };
    let both = (state(saved).await?, state(wanted).await?);
    settings.function("operator:eq", both).await
}

/// The switches of each server: the one of today and the one of an older version, which a save takes out.
async fn switches(servers: &Live<'_>) -> Done<Value> {
    if !is_dict(servers).await? {
        return Ok(json!(servers));
    }
    let state = new(servers, "builtins:dict").await?;
    for name in things(servers, made("builtins:list", &[servers])).await? {
        let entry = servers.make("__getitem__", [&name]).await?;
        if let Some(entry) = entry
            && is_dict(&entry).await?
        {
            let get =
                |args: &[&str]| run_in(&entry, "get", args.iter().map(|arg| json!(arg)).collect());
            let row = Tuple {
                items: (get(&["enabled"]), get(&["disabled", "<absent>"])),
            };
            state.put("", name, row).await?;
        }
    }
    Ok(json!(state))
}

fn asset(params: &Params) -> String {
    let name = text_of(params, "asset").to_lowercase();
    if name.is_empty() {
        "avatar".to_owned()
    } else {
        name
    }
}

/// The names that a picture can have. There is one file for each picture.
fn files(folder: &Path, asset: &str) -> [PathBuf; 3] {
    PICTURES.map(|(end, _)| folder.join(format!("{asset}.{end}")))
}

fn remove_pictures(folder: &Path, asset: &str) -> Done<usize> {
    let there = files(folder, asset)
        .into_iter()
        .filter(|file| file.is_file());
    let mut count = 0;
    for file in there {
        fs::remove_file(&file).map_err(|error| HermesError::os(&error))?;
        count += 1;
    }
    Ok(count)
}

async fn set_picture(request: &Request<'_>) -> Done<Value> {
    let params = request.all();
    let (asset, name) = (asset(params), text_of(params, "name"));
    if name.is_empty() {
        return Ok(request.no(4063, "name required"));
    }
    if asset != "avatar" {
        let text = format!("unknown asset '{asset}' (supported: avatar)");
        return Ok(request.no(4066, text));
    }
    let folder = match find(&request.any, &name).await? {
        Ok(folder) => folder.path.join("assets"),
        Err((code, text)) => return Ok(request.no(code, text)),
    };
    if is_yes(params, "clear", false) {
        let count = remove_pictures(&folder, &asset)?;
        let answer = json!({"ok": true, "asset": asset, "size": 0, "removed": count});
        return Ok(request.ok(answer));
    }
    let data = params.get("data").filter(|data| is_true(data));
    let data = data.map_or_else(String::new, str_of);
    if data.is_empty() {
        return Ok(request.no(4067, "data required (data URL or base64)"));
    }
    let start = ["png", "jpeg", "webp"].map(|kind| format!("data:image/{kind};base64,"));
    let mut start = start.iter().filter_map(|start| data.strip_prefix(start));
    let Ok(picture) = BASE64.decode(start.next().unwrap_or(&data)) else {
        return Ok(request.no(4068, "data is not valid base64"));
    };
    let size = picture.len();
    if size > LARGEST {
        let text = format!("asset too large ({size} bytes; max 2MB)");
        return Ok(request.no(4069, text));
    }
    let end = if picture.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if picture.starts_with(b"\xff\xd8\xff") {
        "jpg"
    } else if picture.starts_with(b"RIFF") && picture.get(8..12) == Some(b"WEBP".as_slice()) {
        "webp"
    } else {
        let text = "unsupported image format (PNG/JPEG/WebP only)";
        return Ok(request.no(4070, text));
    };
    let error = |error: std::io::Error| HermesError::os(&error);
    fs::create_dir_all(&folder).map_err(error)?;
    remove_pictures(&folder, &asset)?;
    let part = folder.join(format!("{asset}.{end}.tmp"));
    fs::write(&part, picture).map_err(error)?;
    fs::rename(&part, folder.join(format!("{asset}.{end}"))).map_err(error)?;
    Ok(request.ok(json!({"ok": true, "asset": asset, "size": size})))
}

async fn picture(request: &Request<'_>) -> Done<Value> {
    let params = request.all();
    let folder = match find(&request.any, &text_of(params, "name")).await? {
        Ok(folder) => folder.path.join("assets"),
        Err((code, text)) => return Ok(request.no(code, text)),
    };
    let kinds = PICTURES.map(|(_, kind)| kind);
    for (file, kind) in files(&folder, &asset(params)).iter().zip(kinds) {
        if file.is_file() {
            let picture = fs::read(file).map_err(|error| HermesError::os(&error))?;
            let data = format!("data:{kind};base64,{}", STANDARD.encode(&picture));
            let answer = json!({"found": true, "mime": kind, "size": picture.len(), "data": data});
            return Ok(request.ok(answer));
        }
    }
    Ok(request.ok(json!({"found": false})))
}
