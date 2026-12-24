//! What the program of a turn gets at its start: its settings, its secrets, and the message.

use serde_json::{Value, json};

use super::{KEPT, at, chat_of, open_chat, value_at};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::refusal,
    busy::{NONE, fields, made, values},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true, members},
    },
    turn::tools::{attributes, some, tell},
};

const MANAGED: &str = "gateway.session_managed_worker";
const FOR_SOURCE: &str = "gateway.session_policy:policy_for_source";
const IS_ROUTED: &str = "terminal_backends.local:_is_routed_home";
const SCRUB: &str = "terminal_backends.local:_scrub_credentials";
const IS_INTERNAL: &str = "terminal_backends.local_env_policy:_is_hermes_internal_secret";
/// The names of the user bus of systemd.
const BUS: [&str; 2] = ["XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_managed_worker:managed_policy",
        |call| async {
            let owner = Live::argument(call, "authority");
            let policy = policy_of(&owner, &chat_of(&Live::argument(call, "ref")).await?).await?;
            let check = owner.other("gateway.session_managed_worker:policy_if_managed");
            check.make("", [policy]).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:policy_if_managed",
        |call| async {
            let Some(policy) = Live::optional(call, "policy") else {
                return Ok(None);
            };
            Ok(is_managed(&policy).await?.then_some(policy))
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_automation_kind",
        |call| async { kind_of(&Live::argument(call, "row")).await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_bootstrap",
        |call, text: Value| async {
            let start = Start {
                owner: Live::argument(call, "authority"),
                chat: chat_of(&Live::argument(call, "ref")).await?,
                row: Live::argument(call, "row"),
                policy: Live::argument(call, "policy"),
            };
            start.frame(&Live::argument(call, "scope"), text).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_worker_config",
        |call| async {
            config(
                &Live::argument(call, "authority"),
                &Live::argument(call, "policy"),
            )
            .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_session_yolo",
        |call, route: Value| async {
            let owner = Live::argument(call, "authority");
            let [yolo] = attributes(&Live::argument(call, "policy"), ["yolo"]).await?;
            let mut entry = None;
            if let Some(store) = owner.child("runner.session_store").await? {
                entry = store.make("lookup_by_session_key", [&route]).await?;
            }
            let saved = match entry {
                Some(entry) => attributes(&entry, ["yolo"]).await?,
                None => [Value::Null],
            };
            let restore = owner.other("approval.yolo:restore_gateway_yolo");
            let named = json!({"launch": is_true(&yolo)});
            restore.make_named("", (&route, &saved[0]), named).await?;
            let check = "approval.gate:is_session_yolo_enabled";
            owner.function::<Value>(check, [route]).await
        }
    )
    .keeps(KEPT),
    flow!("gateway.session_managed_worker:_worker_env", |call| async {
        environment(&Live::argument(call, "authority")).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_launch_env_only_credentials",
        |call, home: Value| async { only_at_start(&Live::argument(call, "env"), &home).await }
    )
    .keeps(&["env"]),
    flow!(
        "gateway.session_managed_worker:_worker_launch",
        |call| async {
            let owner = Live::argument(call, "authority");
            let row = Live::argument(call, "row");
            command(&owner, &row, Live::optional(call, "policy")).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_managed_worker:_unsupported_command_result",
        |call| async { unsupported(&Live::argument(call, "row")).await }
    )
    .keeps(KEPT),
];

/// The settings that a chat was made with.
pub(super) async fn policy_of<'a>(owner: &Live<'a>, chat: &Value) -> Done<Option<Live<'a>>> {
    let run = owner.child("runner").await?;
    let source = open_chat(owner, chat).await?.child("source").await?;
    owner.other(FOR_SOURCE).make("", (run, source)).await
}

/// Whether the turns of a chat run in a program of their own. The settings at the start of the chat say it, and not
/// those of now.
async fn is_managed(policy: &Live<'_>) -> Done<bool> {
    let wanted = ["ignore_user_config", "kanban_json"];
    let [is_bare, card]: [Value; 2] = fields(policy, &wanted).await?;
    if is_true(&is_bare) || !card.is_null() {
        return Ok(true);
    }
    let config: Dictionary = policy.call("config", ()).await?;
    if config.part("gateway").value("managed_workers") != true {
        return Ok(false);
    }
    let wanted = ["request_json", "platform"];
    let [request, platform]: [String; 2] = fields(policy, &wanted).await?;
    let request: Dictionary = policy.function("json:loads", [request]).await?;
    if platform != "cli"
        || request.value("provider") != "custom"
        || request.some("base_url").is_none()
    {
        return Err(refusal("unsupported_managed_policy"));
    }
    Ok(true)
}

/// How the answer of a turn is shown that no person asked for.
pub(super) async fn kind_of(row: &Live<'_>) -> Done<Option<Value>> {
    let payload = at(row, "payload").await?;
    let automation: Value = payload.call("get", ["local_automation_v1"]).await?;
    if !is_true(&automation) {
        return Ok(None);
    }
    let kind = automation.get("display_kind").cloned().unwrap_or_default();
    let kinds = Object::name("gateway.response_filters:MACHINERY_DISPLAY_KINDS");
    if row.function("operator:contains", (kinds, &kind)).await? {
        return Ok(Some(kind));
    }
    let other = Object::name("gateway.response_filters:INTERNAL_NOTIFICATION_DISPLAY_KIND");
    Ok(Some(json!(other)))
}

/// What the start of a program needs.
struct Start<'a> {
    owner: Live<'a>,
    chat: Value,
    row: Live<'a>,
    policy: Live<'a>,
}

impl Start<'_> {
    /// All that the program gets from the gateway. It reads this one time.
    async fn frame(&self, scope: &Live<'_>, text: Value) -> Done<Value> {
        let (owner, policy) = (&self.owner, &self.policy);
        let live = open_chat(owner, &self.chat).await?;
        let payload = at(&self.row, "payload").await?;
        let terminal = self.terminal().await?;
        let request = self.request(&live, &payload).await?;
        let config = format!("{MANAGED}:_worker_config");
        let config = owner.other(&config).part_of("", (owner, policy)).await?;
        let dump = |value: Value| made("json:dumps", &[value]);
        let replace = owner.other("dataclasses:replace");
        let named = json!({
            "toolsets": policy.call::<Value>("current_toolsets", [&config]).await?,
            "config_json": dump(json!(config)),
            "request_json": dump(request.into()),
            "terminal_json": dump(terminal.into()),
            "credential_ref": null,
            "config_secret_ref": null,
        });
        let full = replace.part_of_named("", [policy], named).await?;
        let full: Value = owner.function("dataclasses:asdict", [full]).await?;
        let key = "gateway.session_policy:route_launch_key";
        let key: Value = owner.function(key, (owner, policy, config)).await?;
        let text = if text.is_null() {
            value_at(&payload, "text").await?
        } else {
            text
        };
        let mut frame = Dictionary::default();
        frame.put("version", 1);
        frame.put("home", owner.field::<Value>("profile_id").await?);
        frame.put("scope", json!(scope));
        frame.put("policy", full);
        frame.put("api_key", key);
        frame.put("text", text);
        frame.put("route", live.field::<Value>("route").await?);
        if payload.says("__contains__", ["attachments_v1"]).await? {
            let files: Value = value_at(&payload, "attachments_v1").await?;
            frame.put("attachments_v1", files);
        }
        let wanted = ["source.user_id", "source.chat_id"];
        let [person, place]: [Value; 2] = fields(&live, &wanted).await?;
        frame.put("user_id", person);
        frame.put("chat_id", place);
        let author = "gateway.session_ingress:row_turn_author";
        let author: Value = owner.function(author, (policy, &self.row)).await?;
        frame.put("turn_author", author);
        let wanted = ["safe_mode", "ignore_user_config"];
        let marks: [Value; 2] = fields(policy, &wanted).await?;
        for (name, mark) in wanted.into_iter().zip(marks) {
            frame.put(name, mark);
        }
        Ok(frame.into())
    }

    /// The settings of the terminal, with the secrets that the settings only name.
    async fn terminal(&self) -> Done<Dictionary> {
        let wanted = ["terminal_json", "config_secret_ref"];
        let [saved, secret]: [Value; 2] = fields(&self.policy, &wanted).await?;
        let mut terminal: Dictionary = self.owner.function("json:loads", [saved]).await?;
        if is_true(&secret) {
            let find = "gateway.session_policy_credentials:recover_config_secrets";
            let args = (&self.owner, &self.policy);
            let secrets: Dictionary = self.owner.function(find, args).await?;
            for (path, value) in secrets.0 {
                if let Some([Value::Null, name, ..]) = members(&path).map(Vec::as_slice) {
                    terminal.set(name.clone(), value);
                }
            }
        }
        Ok(terminal)
    }

    /// The settings of the model, and the facts of this turn. A card of the task board is never a turn of a person.
    async fn request(&self, live: &Live<'_>, payload: &Live<'_>) -> Done<Dictionary> {
        let (owner, policy) = (&self.owner, &self.policy);
        let wanted = ["request_json", "kanban_json"];
        let [saved, card]: [Value; 2] = fields(policy, &wanted).await?;
        let mut request: Dictionary = owner.function("json:loads", [saved]).await?;
        let is_card = !card.is_null();
        let wanted = [
            "finite",
            "unattended",
            "hermes_launched",
            "surface_v1",
            "display_v1",
        ];
        let known: [Value; 5] = values(payload, &wanted).await?;
        let [finite, unattended, launched, surface, display] = known;
        let mut turn = Dictionary::default();
        if let Some(kind) = kind_of(&self.row).await?.filter(is_true) {
            turn.put("automation_kind", kind);
        }
        let is_finite = some(&finite).cloned();
        turn.put("finite", is_finite.unwrap_or_else(|| is_card.into()));
        turn.put("unattended", unattended == true);
        let yolo = format!("{MANAGED}:_session_yolo");
        let route: Value = live.field("route").await?;
        let yolo: Value = owner.function(&yolo, (owner, route, policy)).await?;
        turn.put("yolo", yolo);
        if launched == true || is_card {
            turn.put("hermes_launched", true);
        }
        for (name, value) in [("surface_v1", surface), ("display_v1", display)] {
            if is_true(&value) {
                turn.put(name, value);
            }
        }
        request.put("turn_v1", turn);
        let inputs = "gateway.session_worker_construct:construct_inputs";
        let source = live.child("source").await?;
        let place: Value = live.field("source.chat_id").await?;
        let inputs: Value = owner
            .function(inputs, (owner, policy, place, source))
            .await?;
        request.put("construct_v1", inputs);
        // The program says that it works, and often enough for the gateway to see that it is not stuck.
        let limit = made("gateway.run:_float_env", &("HERMES_AGENT_TIMEOUT", 1800));
        let interval = "agent.managed_worker:activity_interval";
        let interval: Value = owner.function(interval, [limit]).await?;
        request.put("activity_frames_v1", json!({"interval": interval}));
        // The program writes a line before each tool, and the gateway keeps it.
        request.put("tool_dispatch_v1", json!({"before_handler": true}));
        Ok(request)
    }
}

/// The settings of the chat. The list of the commands that a person allowed for always is the one of now.
async fn config(owner: &Live<'_>, policy: &Live<'_>) -> Done<Dictionary> {
    let mut config: Dictionary = policy.call("config", [owner]).await?;
    let [is_bare]: [Value; 1] = attributes(policy, ["ignore_user_config"]).await?;
    let Some(home) = home_of(owner).await?.filter(|_| !is_true(&is_bare)) else {
        return Ok(config);
    };
    let file = made("operator:truediv", &(home, "config.yaml"));
    let read = "gateway.run:_load_gateway_config";
    let live: Dictionary = owner.function(read, [file]).await?;
    config.take("command_allowlist");
    if let Some(allowed) = live
        .named("command_allowlist")
        .filter(|list| !list.is_null())
    {
        config.put("command_allowlist", allowed.clone());
    }
    Ok(config)
}

/// The folder of the profile, when it is a full path.
async fn home_of(owner: &Live<'_>) -> Done<Option<Value>> {
    let home: Value = owner.field("profile_id").await?;
    let home = made("pathlib:Path", &[made("builtins:str", &[home])]);
    let is_full: bool = owner.function("pathlib:Path.is_absolute", [&home]).await?;
    Ok(is_full.then_some(home))
}

/// The variables of the program. When one gateway serves many profiles, the program gets only those of its own one.
async fn environment<'a>(owner: &Live<'a>) -> Done<Option<Live<'a>>> {
    let Some(home) = home_of(owner).await? else {
        return Ok(None);
    };
    let is_routed: bool = owner.function(IS_ROUTED, [&home]).await?;
    let is_shared = "agent.secret_scope:is_multiplex_active";
    if !is_routed && !owner.function::<bool>(is_shared, ()).await? {
        return Ok(None);
    }
    let all = made("os:environ.copy", &NONE);
    let base = made(
        "terminal_backends.local:strip_launch_profile_env",
        &(all, &home),
    );
    let build = owner.other("terminal_backends.local:build_subprocess_env");
    let named = json!({"base": base, "scrub_secrets": true});
    let env = build.part_of_named("", (), named).await?;
    let secrets = "agent.secret_scope:build_profile_secret_scope";
    let secrets: Dictionary = dictionary(owner, made(secrets, &[&home])).await?;
    let mut new = Dictionary::default();
    if is_routed {
        // No key of the gateway itself goes to another profile.
        let named = json!({"inherit_credentials": false});
        owner.other(SCRUB).make_named("", [&env], named).await?;
    } else {
        let find = format!("{MANAGED}:_launch_env_only_credentials");
        new = owner.function(&find, (&home, &env)).await?;
    }
    new.update(secrets);
    new.0.retain(|(_, value)| !value.is_null());
    env.make("update", [new]).await?;
    env.put("", "HERMES_HOME", made("builtins:str", &[home]))
        .await?;
    let apply = "hermes_constants:apply_subprocess_home_env";
    owner.other(apply).make("", [&env]).await?;
    Ok(Some(env))
}

/// The value as a dictionary, also when Python has another kind of map.
async fn dictionary(near: &Live<'_>, map: Value) -> Done<Dictionary> {
    near.function("builtins:dict", [map]).await
}

/// The keys that the gateway got at its own start and that no file has. Only names of keys count, and the keys that
/// Hermes has for itself never go to another program.
async fn only_at_start(env: &Live<'_>, home: &Value) -> Done<Dictionary> {
    let find = "tui_gateway.launch_profile_policy:launch_secret_scope";
    let mut all = dictionary(env, made(find, &[home])).await?;
    let known: Vec<Value> = env.function("builtins:list", [env]).await?;
    all.0.retain(|(name, _)| !known.contains(name));
    let wanted: Vec<_> = all.0.iter().map(|(name, _)| name).collect();
    let check = made("builtins:map", &(Object::name(IS_INTERNAL), wanted));
    let internal: Vec<Value> = env.function("builtins:list", [check]).await?;
    let mut internal = internal.iter();
    all.0.retain(|_| !internal.next().is_some_and(is_true));
    let named = json!({"inherit_credentials": false});
    let plain: Dictionary = env.other(SCRUB).call_named("", [&all], named).await?;
    all.0.retain(|(name, _)| plain.get(name).is_none());
    Ok(all)
}

type Command<'a> = Tuple<(Value, Option<Live<'a>>, bool)>;

/// The command, its variables, and whether the program can live longer than the gateway. Under systemd it needs a
/// place of its own for this, because a restart of the service ends all programs of the service.
async fn command<'a>(
    owner: &Live<'a>,
    row: &Live<'_>,
    policy: Option<Live<'_>>,
) -> Done<Command<'a>> {
    let python = Object::name("gateway.session_managed_worker:sys.executable");
    let command = json!([python, "-m", "agent.managed_worker"]);
    let env = owner.other("gateway.session_managed_worker:_worker_env");
    let env = env.make("", [owner]).await?;
    let answer = |command, env, lives_on| {
        Ok(Tuple {
            items: (command, env, lives_on),
        })
    };
    let check = "gateway.session_detached_workers:detach_enabled";
    let may_live_on = match policy {
        Some(policy) => is_true(&owner.function(check, [policy]).await?),
        None => false,
    };
    if !may_live_on {
        return answer(command, env, false);
    }
    let id: String = value_at(row, "admission_id").await?;
    let id: String = id.chars().take(12).collect();
    let named = json!({
        "unit_suffix": format!("mw-{id}"),
        "require_restart_safe_scope": false,
        "degraded_consequence":
            Object::name("gateway.session_managed_worker:_UNSCOPED_DETACH_CONSEQUENCE"),
    });
    let find = owner.other("gateway.systemd_scope:restart_safe_gateway_child_argv");
    let dispatch = find.part_of_named("", [&command], named).await?;
    let mode: String = dispatch.field("mode").await?;
    if mode != "scoped" {
        return answer(command, env, mode == "in_process");
    }
    let probed = "gateway.systemd_scope:systemd_user_bus_env";
    let probed = dictionary(owner, made(probed, &NONE)).await?;
    let mut bus = Dictionary::default();
    for name in BUS {
        if let Some(value) = probed.named(name) {
            bus.put(name, value.clone());
        }
    }
    let all = env.map_or_else(|| json!(Object::name("os:environ")), |env| json!(env));
    let env = owner.other("builtins:dict").part_of("", [all]).await?;
    tell(&env, "update", [bus]).await?;
    answer(dispatch.field("argv").await?, Some(env), true)
}

/// `/moa` needs more than one model, and a turn in a program of its own has only the one of the chat.
async fn unsupported(row: &Live<'_>) -> Done<Option<Value>> {
    let payload = at(row, "payload").await?;
    let wanted = ["text", "finite"];
    let [text, finite]: [Value; 2] = values(&payload, &wanted).await?;
    let Some(text) = text.as_str() else {
        return Ok(None);
    };
    let event = row.other("gateway.platforms.event:MessageEvent");
    let event = event.part_of_named("", (), json!({"text": text})).await?;
    let name: Value = event.call("get_command", ()).await?;
    if !is_true(&name) {
        return Ok(None);
    }
    let find = row.other("hermes_cli.commands:resolve_command");
    let is_moa = match find.make("", [name]).await? {
        Some(command) => command.field::<Value>("name").await? == "moa",
        None => false,
    };
    if !is_moa {
        return Ok(None);
    }
    let text: Value = row
        .function("agent.i18n:t", ["gateway.moa.managed_session"])
        .await?;
    if finite != true {
        return Ok(Some(json!({"final_response": text, "messages": []})));
    }
    // The end code of a program with one question is its only answer, so the question fails.
    let result = json!({
        "final_response": text, "messages": [], "api_calls": 0, "tools": [], "failed": true,
        "completed": false, "error": text,
    });
    let stamp = "agent.turn_failure_copy:stamp_failure";
    let args = (result, "command_unavailable", false);
    row.function(stamp, args).await.map(Some)
}
