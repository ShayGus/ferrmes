//! What a client reads once: the commands, the plugins and the colors of the profile.

use serde_json::{Value, json};

use super::{
    super::{
        loose::{text, whole},
        picker::has,
        step::{Step, except, new, read, refusal},
    },
    Params, check_names, home, in_profile, in_thread,
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Tuple, is_true, members},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_discovery:discover_commands", |call| {
        let authority = Live::argument(&call, "authority");
        let actor = Live::argument(&call, "actor");
        let (params, is_short) = (call.get("params")?, call.get("completion")?);
        commands(&authority, &actor, params, is_short).await
    })
    .in_step(),
    function!(COMMANDS, |call| {
        let authority = Live::argument(&call, "authority");
        let scope = Live::optional(&call, "scope");
        let (params, is_short) = (call.get("params")?, call.get("completion")?);
        read_commands(&authority, scope, params, is_short).await
    }),
    function!("gateway.session_discovery:list_plugins", |call| {
        let authority = Live::argument(&call, "authority");
        let actor = Live::argument(&call, "actor");
        let params: Value = call.get("params")?;
        let list = async {
            check_reader(&authority, &actor).await?;
            if is_true(&params) {
                return Err(refusal("invalid_params"));
            }
            let known = json!({"authority": authority});
            let read = authority.callback(PLUGINS, known, &[]).await?;
            in_thread::<Value>(&authority, [read]).await
        };
        list.await
    })
    .in_step(),
    function!(PLUGINS, |call| {
        let authority = Live::argument(&call, "authority");
        in_profile(&authority, plugins(&authority)).await
    }),
    function!("gateway.session_skin:resolved_skin", |call| {
        let any = Live::name(&call, "hermes_cli.skin_engine:get_active_skin");
        skin(&any).await
    }),
    function!(
        "gateway.session_info_route:channel_override_route",
        |call| {
            let config = Live::optional(&call, "config");
            let source = Live::optional(&call, "source");
            let route = match (config, source) {
                (Some(config), Some(source)) => channel_route(&config, &source).await,
                _ => Ok(Default::default()),
            };
            route.map(|items: (Value, Value, Value)| json!(Tuple { items }))
        }
    ),
];

const COMMANDS: &str = "gateway.session_discovery:discover_commands.<locals>.discover";
const PLUGINS: &str = "gateway.session_discovery:list_plugins.<locals>.rows";

async fn check_reader(authority: &Live<'_>, actor: &Live<'_>) -> Step<()> {
    let profile: Value = authority.field("profile_id").await?;
    if !has(actor, "session:read").await? || actor.field::<Value>("profile_id").await? != profile {
        return Err(refusal("permission_denied"));
    }
    Ok(())
}

/// The list of the commands, or those that fit to a text.
async fn commands(
    authority: &Live<'_>,
    actor: &Live<'_>,
    params: Value,
    is_short: bool,
) -> Step<Value> {
    check_reader(authority, actor).await?;
    let Value::Object(params) = params else {
        return Err(refusal("invalid_params"));
    };
    let names = ["profile", "session_id", "text"];
    check_names(&params, if is_short { &names } else { &names[..2] })?;
    if !params.values().all(Value::is_string) {
        return Err(refusal("invalid_params"));
    }
    let mut scope = None;
    if let Some(id) = params.get("session_id").filter(|id| is_true(id)) {
        // The skills of a project come from the folder of the chat.
        let profile: Value = authority.field("profile_id").await?;
        let chat = new(
            "gateway.session_contract:SessionRef",
            (profile, id),
            json!({}),
        );
        let args = (actor, chat, "session:read");
        authority.call::<Value>("authorize", args).await?;
        let live = authority.part_of("sessions.__getitem__", [id]).await?;
        let folder = authority.other("gateway.session_commands:_session_workspace");
        let args = (
            authority.child("runner").await?,
            live.child("source").await?,
        );
        scope = folder.make("", args).await?;
    }
    let known = json!({
        "authority": authority, "params": params, "completion": is_short, "scope": scope,
    });
    let read = authority.callback(COMMANDS, known, &[]).await?;
    in_thread(authority, [read]).await
}

async fn read_commands(
    authority: &Live<'_>,
    scope: Option<Live<'_>>,
    params: Params,
    is_short: bool,
) -> Step<Value> {
    if let Some(profile) = params.get("profile").filter(|profile| is_true(profile)) {
        let matches = "hermes_cli.profiles:profile_matches_home";
        let args = (profile, home(authority).await?);
        if !is_true(&authority.function(matches, args).await?) {
            return Err(refusal("profile_mismatch"));
        }
    }
    let of_program = |name: &str| authority.other(&format!("tui_gateway.command_discovery:{name}"));
    let named = json!({"scope": scope});
    let list = async {
        if is_short {
            let word = params.get("text").cloned().unwrap_or_else(|| "".into());
            let list = of_program("slash_completions");
            return list.call_named::<Value>("", [word], named).await;
        }
        of_program("command_catalog")
            .call_named("", (), named)
            .await
    };
    in_profile(authority, list).await
}

/// The plugins that the gateway loaded. The client reads this and loads no plugin itself.
async fn plugins(any: &Live<'_>) -> Step<Value> {
    let of_plugins = |name: &str| any.other(&format!("hermes_cli.plugins:{name}"));
    of_plugins("discover_plugins").call::<Value>("", ()).await?;
    let manager = of_plugins("get_plugin_manager").part_of("", ()).await?;
    let loaded: Vec<Params> = manager.call("list_plugins", ()).await?;
    let sets: Vec<Tuple<(Value, Value, Value)>> =
        of_plugins("get_plugin_toolsets").call("", ()).await?;
    let apps: Params = of_plugins("get_plugin_toolset_default_platforms")
        .call("", ())
        .await?;
    let servers = manager.part_of("get_portable_mcp_servers", ()).await?;
    let servers: Vec<Value> = any.function("builtins:sorted", [servers]).await?;
    let loaded = loaded.iter().map(|plugin| {
        json!({
            "name": text(&plugin["name"]), "key": text(&plugin["key"]), "version": text(&plugin["version"]),
            "enabled": is_true(&plugin["enabled"]), "tools": whole(&plugin["tools"]),
            "hooks": whole(&plugin["hooks"]), "commands": whole(&plugin["commands"]),
            "error": text(&plugin["error"]),
        })
    });
    let sets = sets.iter().map(|set| {
        let (key, label, about) = &set.items;
        let apps = apps.get(&text(key));
        let mut apps: Vec<_> = match apps {
            Some(Value::Array(apps)) => apps.iter().map(text).collect(),
            Some(apps) => members(apps).into_iter().flatten().map(text).collect(),
            None => Vec::new(),
        };
        apps.sort();
        json!({
            "key": text(key), "label": text(label), "description": text(about), "default_platforms": apps,
        })
    });
    Ok(json!({
        "plugins": loaded.collect::<Vec<_>>(), "toolsets": sets.collect::<Vec<_>>(),
        "portable_mcp_servers": servers.iter().map(text).collect::<Vec<_>>(),
    }))
}

/// The colors and the names of the profile. After an error the client uses its own ones.
async fn skin(any: &Live<'_>) -> Step<Value> {
    let read = async {
        let home = any
            .other("hermes_constants:get_hermes_home")
            .part_of("", ())
            .await?;
        let path = home.part_of("__truediv__", ["config.yaml"]).await?;
        let settings = any.other("hermes_cli.config_effective:load_user_config_effective");
        let settings = settings.part_of("", [path]).await?;
        let start = "hermes_cli.skin_engine:init_skin_from_config";
        any.function::<Value>(start, [settings]).await?;
        let skin = any.other("hermes_cli.skin_engine:get_active_skin");
        let skin = skin.part_of("", ()).await?;
        let mut all = Params::new();
        for (shown, name) in [
            ("name", "name"),
            ("colors", "colors"),
            ("light_colors", "light_colors"),
            ("dark_colors", "dark_colors"),
            ("branding", "branding"),
            ("banner_logo", "banner_logo"),
            ("banner_hero", "banner_hero"),
            ("tool_prefix", "tool_prefix"),
            ("customCSS", "custom_css"),
        ] {
            all.insert(shown.to_owned(), skin.field(name).await?);
        }
        let help = all["branding"].get("help_header").cloned();
        all.insert("help_header".to_owned(), help.unwrap_or_else(|| "".into()));
        Ok(all)
    };
    match except(read.await)? {
        Ok(skin) => Ok(skin.into()),
        Err(error) => {
            tracing::debug!("runtime.describe: skin resolution failed: {}", error.text());
            Ok(json!({}))
        }
    }
}

/// The model that the settings give to the place of a message, how to reach it, and the name of a provider that does
/// not work.
async fn channel_route(config: &Live<'_>, source: &Live<'_>) -> Step<(Value, Value, Value)> {
    let of_gateway = |name: &str| config.other(&format!("gateway.run:{name}"));
    let id = async |name: &str| {
        let id: Value = match source.child(name).await? {
            Some(id) => id.field("").await?,
            None => Value::Null,
        };
        Step::Ok(is_true(&id).then(|| text(&id)))
    };
    let chat = id("chat_id").await?.unwrap_or_default();
    let named =
        json!({"thread_id": id("thread_id").await?, "parent_id": id("parent_chat_id").await?});
    let args = (config, source.child("platform").await?, chat);
    let find = of_gateway("_get_channel_override");
    let Some(own) = find.make_named("", args, named).await? else {
        return Ok(Default::default());
    };
    let own: Tuple<(Value, Value)> = read(&own, &["model", "provider"]).await?;
    let (model, provider) = own.items;
    let model = if is_true(&model) { model } else { Value::Null };
    if !is_true(&provider) {
        return Ok((model, Value::Null, Value::Null));
    }
    let resolve = of_gateway("_resolve_runtime_agent_kwargs_for_provider");
    let named = json!({"target_model": model});
    let runtime = resolve.call_named::<Params>("", [&provider], named).await;
    let runtime = match except(runtime)? {
        Ok(runtime) => runtime,
        Err(error) => {
            tracing::debug!(
                "Channel override provider {} unresolvable for display: {}",
                text(&provider),
                error.text()
            );
            return Ok((model, Value::Null, provider));
        }
    };
    let get = |name| runtime.get(name).cloned().unwrap_or_default();
    // A provider that a person added has its own name there.
    let name = "hermes_cli.runtime_provider_custom:session_provider_identity";
    let args = (
        get("provider"),
        get("requested_provider"),
        get("base_url"),
        &model,
    );
    let name: Value = config.function(name, args).await?;
    let name = if is_true(&name) { name } else { provider };
    let route = json!({
        "provider": name, "base_url": text(&get("base_url")), "api_key": get("api_key"), "_runtime_resolved": true,
    });
    let of_runtime = Some(get("model")).filter(is_true).unwrap_or_default();
    let model = if model.is_null() { of_runtime } else { model };
    Ok((model, route, Value::Null))
}
