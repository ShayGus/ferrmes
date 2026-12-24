//! A new chat. Its settings stay as they were at its start.

use serde::Deserialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::super::{
    loose::to_text,
    step::{Explain, Step, is_a, reason, refusal, wrong},
};
use crate::{
    commands::step::storage,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Plain, Tuple, is_true, members},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_local:profile_env_scope", |call| {
        let home = Live::optional(&call, "home");
        let any = Live::name(&call, "gateway.session_local:_");
        with_env(&any, home.as_ref(), call.give::<Value>(Value::Null)).await
    }),
    function!("gateway.session_local:stage_local_session", |call| {
        let authority = Live::argument(&call, "authority");
        let new = New {
            actor: Live::argument(&call, "actor"),
            params: call.get("params")?,
            skills: call.get("skills_prompt")?,
            is_on_computer: call.get("client_local")?,
            is_desktop: call.get("desktop_local")?,
            authority,
        };
        new.stage().await.map(|staged| json!(staged))
    }),
    function!("gateway.session_local:create_local_session", |call| {
        let authority = Live::argument(&call, "authority");
        create(&authority).await.map(|chat| json!(chat))
    }),
    function!("gateway.session_local:commit_local_session", |call| {
        let store = Live::argument(&call, "store");
        commit(&store).await.map(|()| Value::Null)
    }),
    function!("gateway.session_local:staged_creation_follows", |call| {
        let authority = Live::argument(&call, "authority");
        let request = call.get("request_id")?;
        let first = first_request(&authority, &request).await;
        first.map(|first| match first {
            First::None | First::Unknown => true,
            First::Known(request) => {
                let follows = request.get("follow_profile_config");
                follows.is_some_and(|follows| *follows == true)
            }
        })
    }),
    function!("gateway.session_local:staged_creation_source", |call| {
        let authority = Live::argument(&call, "authority");
        let (request, other) = (call.get("request_id")?, call.get::<Value>("default")?);
        let first = first_request(&authority, &request).await;
        first.map(|first| match first {
            First::Known(Value::Object(request)) => {
                let source = request.get("source").cloned();
                let source = source.unwrap_or_else(|| "cli".into());
                if source.is_string() { source } else { other }
            }
            _ => other,
        })
    }),
    function!("gateway.session_local:_bypass_policy", |call| {
        let params = Live::argument(&call, "params");
        let model = call.get::<Params>("params")?.shift_remove("model");
        let policy = without_profile(&params, model.unwrap_or_default()).await;
        policy.map(|policy| json!(policy))
    }),
    function!("gateway.session_local:load_profile_config", |call| {
        let home = Live::argument(&call, "home");
        settings(&home, call.get::<Value>("home")?.is_null()).await
    }),
    function!("gateway.session_local:project_plugins_warning", |call| {
        match Live::optional(&call, "policy") {
            Some(policy) => plugins(&policy).await,
            None => Ok(Value::Null),
        }
    }),
    function!("gateway.session_local:publish_local_policy", |call| {
        let authority = Live::argument(&call, "authority");
        let (id, evict) = (call.get("session_id")?, call.get::<Value>("evict")?);
        let shown = show_policy(&authority, id, is_true(&evict)).await;
        shown.map(|()| Value::Null)
    }),
];

type Params = Map<String, Value>;

const RESTORE: &str = "gateway.session_local_recovery:restore_local_session";

pub(super) fn of_policy<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_policy:{name}"))
}

/// Reads a text that Hermes wrote before.
pub(in crate::commands) fn parse(text: &str) -> Step<Value> {
    serde_json::from_str(text)
        .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))
}

/// The settings with these changes, as JSON. The changes are plain JSON too.
pub(super) async fn with_changes(
    any: &Live<'_>,
    json: &str,
    changes: Value,
    is_sorted: bool,
) -> Step<Value> {
    let mut all = parse(json)?;
    if let (Value::Object(all), Value::Object(changes)) = (&mut all, changes) {
        all.extend(changes);
    }
    let write = any.other("json:dumps");
    write
        .call_named("", [Plain(all)], json!({"sort_keys": is_sorted}))
        .await
}

pub(super) async fn replace<'a>(policy: &Live<'a>, changes: Value) -> Step<Live<'a>> {
    let replace = policy.other("dataclasses:replace");
    replace.part_of_named("", [policy], changes).await
}

// ---- The first step: all that comes before the write ----

struct New<'a> {
    authority: Live<'a>,
    actor: Live<'a>,
    params: Params,
    /// The text of the skills that the chat starts with.
    skills: Value,
    /// The gateway itself proved that the client is on this computer.
    is_on_computer: Value,
    is_desktop: Value,
}

/// The settings of the new chat.
struct Settings<'a> {
    policy: Live<'a>,
    /// The secrets that belong to them.
    secrets: Live<'a>,
}

/// The names that a saved chat needs.
struct Names {
    id: Value,
    request: String,
    person: Value,
    profile: Value,
}

impl<'a> New<'a> {
    async fn stage(mut self) -> Step<Option<Live<'a>>> {
        let authority = self.authority.clone();
        let profile: Value = authority.field("profile_id").await?;
        if self.actor.field::<Value>("profile_id").await? != profile {
            return Err(refusal("profile_mismatch"));
        }
        let may = "capabilities.__contains__";
        if !self.actor.call(may, ["session:create"]).await? {
            return Err(refusal("permission_denied"));
        }
        let key = self.params.get("api_key").cloned();
        let own_key = key.filter(|key| !key.is_null());
        let made = self.settings().await?;
        let request = match self.params.get("request_id") {
            None => Uuid::new_v4().simple().to_string(),
            Some(id) => {
                let id = id.as_str();
                let id = id.filter(|id| !id.is_empty() && id.chars().count() <= 256);
                let Some(id) = id else {
                    let why = "must be a non-empty string of at most 256 characters";
                    return Err(wrong("request_id").explain(why));
                };
                id.to_owned()
            }
        };
        authority
            .call::<Value>("_require_admission_open", ())
            .await?;
        let person: Value = self.actor.field("subject").await?;
        let id = "persistence.authority.bindings:local_session_id";
        let id: Value = authority
            .function(id, (&profile, &person, &request))
            .await?;
        let names = Names {
            id,
            request,
            person,
            profile,
        };
        let store = storage(&authority).await?;
        if store.make("sessions.get", [&names.id]).await?.is_some() {
            return self
                .same_as_before(&store, &made.policy, &names, own_key)
                .await;
        }
        self.write_down(&store, made, &names, own_key.is_none())
            .await
            .map(Some)
    }

    /// The settings that the client asks for, on top of those of the profile.
    async fn settings(&mut self) -> Step<Settings<'a>> {
        let any = &self.authority.clone();
        let given = any.given("trusted_secrets");
        let copy = any.other("builtins:dict");
        let secrets = if given.is_true().await? {
            copy.part_of("", [given]).await?
        } else {
            copy.part_of("", ()).await?
        };
        let trusted: Value = any.given("trusted_policy").field("").await?;
        if !trusted.is_null() {
            let policy = any.given("trusted_policy");
            return Ok(Settings { policy, secrets });
        }
        let names = any.function("builtins:list", [of_policy(any, "BYPASS_FIELDS")]);
        let names: Vec<String> = names.await?;
        let is_on = |name: &String| self.params.get(name).is_some_and(|value| *value == true);
        if names.iter().any(is_on) {
            let make = any.other("gateway.session_local:_bypass_policy");
            let with = json!({
                "private_secrets": secrets, "client_local": self.is_on_computer,
            });
            let policy = make.part_of_named("", [&self.params], with).await?;
            return Ok(Settings { policy, secrets });
        }
        let (mut policy, config) = self.of_profile(any, &secrets).await?;
        let mut marks = Map::new();
        if is_true(&self.is_desktop) && policy.field::<Value>("source").await? == "gui" {
            let mark: String = of_policy(any, "LOCAL_DESKTOP_CHAT").field("").await?;
            marks.insert(mark, true.into());
        }
        if policy.field::<Value>("model").await?.is_null() {
            let find = any.other("gateway.session_local_route:entry_default_model");
            let of_entry: Value = find.call("", (&self.params, &config)).await?;
            let model = if is_true(&of_entry) {
                of_entry.clone()
            } else {
                let config = policy.make("config", ()).await?;
                let find = "gateway.run:_resolve_gateway_model";
                let model: Value = any.function(find, [config]).await?;
                Some(model).filter(is_true).unwrap_or_default()
            };
            policy = replace(&policy, json!({"model": model})).await?;
            let guest = any.other("hermes_cli.anon_auth:GUEST_MODEL");
            if !is_true(&of_entry) && guest.field::<Value>("").await? == model {
                // The provider that the person connects later takes the place of the free model.
                let mark: String = of_policy(any, "FOLLOW_ADOPTED").field("").await?;
                marks.insert(mark, true.into());
            }
        }
        if !marks.is_empty() {
            let config: String = policy.field("config_json").await?;
            let config = with_changes(any, &config, marks.into(), false).await?;
            policy = replace(&policy, json!({"config_json": config})).await?;
        }
        Ok(Settings { policy, secrets })
    }

    async fn of_profile(
        &mut self,
        any: &Live<'a>,
        secrets: &Live<'a>,
    ) -> Step<(Live<'a>, Live<'a>)> {
        let sent = any
            .other("builtins:dict")
            .part_of("", [&self.params])
            .await?;
        let of_route = |name: &str| any.other(&format!("gateway.session_local_route:{name}"));
        // The key behind a short name of a model comes from the same file.
        let find = async {
            let config = any.other("gateway.session_local:load_profile_config");
            let config = config.part_of("", ()).await?;
            let resolve = of_route("resolve_launch_route");
            let params = resolve.part_of("", (&sent, &config)).await?;
            let is_same = params.same(&sent).await?;
            let provider: Value = if is_same {
                let find = of_route("trial_pick_provider");
                find.call("", (&params, &config)).await?
            } else {
                Value::Null
            };
            Ok((config, params, is_same, provider))
        };
        let (config, params, is_same, provider) = with_env(any, None, find).await?;
        let named = json!({
            "private_secrets": secrets, "workspace_posture": true,
            "client_local": self.is_on_computer, "inferred_provider": provider,
        });
        let make = of_policy(any, "build_policy");
        let mut policy = make.part_of_named("", (&params, &config), named).await?;
        if !is_same {
            // Another gateway cannot know the short name, so it stays with the chat.
            let new: Params = params.field("").await?;
            let is_new = |name: &&str| new.contains_key(*name) && !self.params.contains_key(*name);
            let filled = ["base_url", "provider"].into_iter().filter(is_new);
            let filled: Vec<_> = filled.collect();
            let marks = json!({
                "model_requested": self.params.get("model"), "route_derived": filled,
            });
            let request: String = policy.field("request_json").await?;
            let request = with_changes(any, &request, marks, true).await?;
            policy = replace(&policy, json!({"request_json": request})).await?;
            self.params = new;
        }
        Ok((policy, config))
    }

    /// The client asks again with the same request, for example because it did not get the answer.
    async fn same_as_before(
        &self,
        store: &Live<'a>,
        policy: &Live<'a>,
        names: &Names,
        own_key: Option<Value>,
    ) -> Step<Option<Live<'a>>> {
        let any = &self.authority;
        let saved = store.part_of("bindings.receipt", [&names.id]).await?;
        let saved = saved.part("policy").await?;
        let first = of_policy(any, "restore_policy")
            .part_of("", [&saved])
            .await?;
        let request: Value = policy.field("request_json").await?;
        let of_rules = |name: &str| any.other(&format!("session_rules.local_create:{name}"));
        let args = (&saved, request, &self.params);
        let is_same = of_rules("same_create_retry").call("", &args).await?;
        if !is_true(&is_same) {
            let why: Value = of_rules("refused_retry_detail").call("", args).await?;
            return Err(wrong("request_id").explain(why));
        }
        let first_request: String = first.field("request_json").await?;
        let has_short_name = parse(&first_request)?.get("model_requested").is_some();
        let key = self.params.get("api_key").filter(|key| !key.is_null());
        if has_short_name {
            // The key came from the profile then, so a key now means another request.
            if own_key.is_some() {
                return Err(refusal("admission_conflict"));
            }
        } else if key.is_some() || !first.field::<Value>("credential_ref").await?.is_null() {
            let known: Value = of_policy(any, "launch_key").call("", (any, &first)).await?;
            let key = key.filter(|key| is_true(key)).cloned();
            let key = key.unwrap_or_else(|| "".into());
            let compare = "hmac:compare_digest";
            if known.is_null() || !any.function(compare, (known, key)).await? {
                return Err(refusal("admission_conflict"));
            }
        }
        any.made_by(RESTORE, (any, &names.id)).await
    }

    /// What the next step writes. Nothing is in the database yet.
    async fn write_down(
        &self,
        store: &Live<'a>,
        made: Settings<'a>,
        names: &Names,
        is_owner_key: bool,
    ) -> Step<Live<'a>> {
        let any = &self.authority;
        let project = self.params.get("project_id").filter(|id| is_true(id));
        if let Some(project) = project {
            let check = "hermes_cli.projects_db:is_active_project_id";
            let home = store.child("scope.profile_dir").await?;
            if !is_true(&any.function(check, (home, project)).await?) {
                let why = format!("unknown or archived project: {}", to_text(project));
                return Err(refusal("invalid_project").at("project_id").explain(why));
            }
        }
        let skills: Value = of_policy(any, "launch_skills")
            .call("", [&self.params])
            .await?;
        if is_true(&skills) && self.skills.is_null() {
            let why = "the caller must render -s skills before minting the session";
            return Err(wrong("skills").explain(why));
        }
        let policy = replace(&made.policy, json!({"skills_prompt": self.skills})).await?;
        let warning = "gateway.session_local:project_plugins_warning";
        let warning: Value = any.function(warning, [&policy]).await?;
        if is_true(&warning) {
            let (id, warning) = (to_text(&names.id), to_text(&warning));
            tracing::warn!("session {id}: {warning}");
        }
        let mut client = Map::new();
        if let Some(env) = self.params.get("client_env") {
            client.insert("client_env".to_owned(), env.clone());
        }
        let bind = of_policy(any, "bind_launch_key");
        let with = json!({
            "config_secrets": made.secrets, "owner_key": is_owner_key, "client_request": client,
        });
        let args = (any, &names.id, policy, self.params.get("api_key"));
        let policy = bind.part_of_named("", args, with).await?;
        let source = any.other("gateway.session_local_recovery:local_source");
        let source = source.part_of("", (any, &names.id, &names.person)).await?;
        let sessions = any.part("runner.session_store").await?;
        let route: Value = sessions.call("_generate_session_key", [&source]).await?;
        // The time without a zone, as in all other entries. The clean-up compares them.
        let now = any
            .other("gateway.session_lifecycle:_now")
            .part_of("", ())
            .await?;
        let entry = any.other("gateway.session:SessionEntry");
        let app = any.other("gateway.config:Platform.LOCAL");
        let with = json!({"origin": source, "platform": app});
        let args = (&route, &names.id, &now, &now);
        let entry = entry.part_of_named("", args, with).await?;
        let entry = entry.make("to_dict", ()).await?;
        let fields = any
            .other("dataclasses:asdict")
            .part_of("", [&policy])
            .await?;
        let receipt = json!({
            "profile_id": names.profile, "principal_id": names.person, "request_id": names.request,
            "session_id": names.id, "route": route, "entry": entry, "policy": fields,
        });
        let stage = any.other("gateway.session_worker_construct:stage_session_prefill");
        let staged = stage.part_of("", (any, policy, receipt)).await?;
        staged.set("client_request", client).await?;
        Ok(staged)
    }
}

/// All steps in one, for a caller that can wait.
async fn create<'a>(authority: &Live<'a>) -> Step<Option<Live<'a>>> {
    let given = |name: &str| authority.given(name);
    let stage = authority.other("gateway.session_local:stage_local_session");
    let named = json!({
        "trusted_policy": given("trusted_policy"), "trusted_secrets": given("trusted_secrets"),
        "skills_prompt": given("skills_prompt"), "client_local": given("client_local"),
    });
    let args = (authority, given("actor"), given("params"));
    let staged = stage.part_of_named("", args, named).await?;
    if !staged.is_one_of(&["builtins:dict"]).await? {
        return Ok(Some(staged));
    }
    let commit = authority.other("gateway.session_local:commit_local_session");
    let epoch: Value = authority.field("epoch").await?;
    let named = json!({"epoch": epoch, "receipt": staged});
    let store = [storage(authority).await?];
    commit.call_named::<Value>("", store, named).await?;
    let id: Value = staged.call("__getitem__", ["session_id"]).await?;
    authority.made_by(RESTORE, (authority, id)).await
}

// ---- The second step: the write ----

/// What the first step gave.
#[derive(Deserialize)]
struct Receipt {
    profile_id: Value,
    principal_id: Value,
    request_id: Value,
    session_id: Value,
    route: Value,
    entry: Value,
    policy: Value,
    legacy_session_id: Option<Value>,
    lineage: Option<Value>,
}

async fn commit(store: &Live<'_>) -> Step<()> {
    let given = store.given("receipt");
    // The text that the agent gets at the start of the chat. A reader must not see the chat without it.
    let start = given.child("on_create").await?;
    if let Some(start) = &start {
        start.call::<Value>("read", ()).await?;
    }
    let receipt: Receipt = store.function("builtins:dict", [&given]).await?;
    let source = receipt.policy.get("source").cloned();
    let source: Value = of_policy(store, "created_surface")
        .call("", [source])
        .await?;
    let lineage = receipt.lineage.as_ref().and_then(members);
    let lineage = lineage.cloned().map(|items| Tuple { items });
    let binding = json!({
        "profile_id": receipt.profile_id, "principal_id": receipt.principal_id,
        "request_id": receipt.request_id, "session_id": receipt.session_id,
        "route": receipt.route, "entry": receipt.entry, "policy": receipt.policy,
        "created_source": source, "legacy_session_id": receipt.legacy_session_id,
        "lineage": lineage,
    });
    let make = store.other("persistence.authority.bindings:NewSessionBinding");
    let binding = make.part_of_named("", (), binding).await?;
    let tell = async |what: &str| match &start {
        Some(start) => start.call::<Value>(what, ()).await.map(|_| ()),
        None => Ok(()),
    };
    tell("hold").await?;
    let client = given.child("client_request").await?;
    let named = json!({
        "epoch": store.given("epoch"), "binding": binding, "client_request": client,
        "owner": store.given("owner"),
    });
    let reserved = match store.part_of_named("bindings.reserve", (), named).await {
        Ok(reserved) => reserved,
        Err(error) => {
            // Another request can have made the chat, with a text of its own.
            tell("withdraw").await?;
            return Err(error);
        }
    };
    let is_new = start.is_some() && is_true(&reserved.field("created").await?);
    tell(if is_new { "publish" } else { "withdraw" }).await
}

// ---- A request that came before ----

/// What the client asked for the first time.
enum First {
    /// This is the first time.
    None,
    Unknown,
    Known(Value),
}

async fn first_request(authority: &Live<'_>, request: &Value) -> Step<First> {
    if request.as_str().is_none_or(str::is_empty) {
        return Ok(First::None);
    }
    let profile: Value = authority.field("profile_id").await?;
    let person: Value = authority.given("actor").field("subject").await?;
    let id = "persistence.authority.bindings:local_session_id";
    let id: Value = authority.function(id, (profile, person, request)).await?;
    let store = storage(authority).await?;
    if store.make("sessions.get", [&id]).await?.is_none() {
        return Ok(First::None);
    }
    let known = async {
        let receipt = store.part_of("bindings.receipt", [&id]).await?;
        let known: String = receipt.call("policy.__getitem__", ["request_json"]).await?;
        parse(&known)
    };
    let bad = [
        "builtins:KeyError",
        "builtins:TypeError",
        "builtins:ValueError",
    ];
    match known.await {
        Ok(known) => Ok(First::Known(known)),
        Err(error) if reason(&error).is_some() || is_a(authority, &error, &bad).await? => {
            Ok(First::Unknown)
        }
        Err(error) => Err(error),
    }
}

// ---- The settings of the profile ----

/// The settings of a start without the profile, for example in the safe mode. A broken file of the profile must not
/// stop such a start, so nothing reads it.
async fn without_profile<'a>(params: &Live<'a>, model: Value) -> Step<Option<Live<'a>>> {
    if !is_true(&model) {
        let why = "a bypass launch has no profile to inherit a model from";
        return Err(wrong("model").explain(why));
    }
    let usual = params.other("hermes_cli.config_defaults:DEFAULT_CONFIG");
    let copy = params.other("copy:deepcopy").part_of("", [usual]).await?;
    let model: Value = copy.call("get", ["model"]).await?;
    if !model.is_object() {
        copy.call::<Value>("__setitem__", ("model", json!({})))
            .await?;
    }
    let named = json!({
        "private_secrets": params.given("private_secrets"), "profile_terminal": false,
        "client_local": params.given("client_local"),
    });
    let make = of_policy(params, "build_policy");
    make.make_named("", (params, copy), named).await
}

/// Does the work with the secrets of the profile. Without a home it is the active profile. A caller that has secrets already keeps them.
async fn with_env<T>(
    any: &Live<'_>,
    home: Option<&Live<'_>>,
    work: impl Future<Output = Step<T>>,
) -> Step<T> {
    let of = |name: &str| any.other(&format!("agent.secret_scope:{name}"));
    if of("current_secret_scope").make("", ()).await?.is_some() {
        return work.await;
    }
    let home = if let Some(home) = home {
        any.other("pathlib:Path").part_of("", [home]).await?
    } else {
        let active = any.other("gateway.run:_gateway_config_home");
        active.part_of("", ()).await?
    };
    let folder: String = any.function("builtins:str", [&home]).await?;
    let secrets = of("build_profile_secret_scope").part_of("", [home]).await?;
    let named = json!({"profile_home": folder});
    let before = of("set_secret_scope");
    let before = before.part_of_named("", [secrets], named).await?;
    let done = work.await;
    of("reset_secret_scope").call::<Value>("", [before]).await?;
    done
}

async fn settings(home: &Live<'_>, is_own: bool) -> Step<Value> {
    let load = async {
        let load = home.other("gateway.run:_load_gateway_config");
        let config = if is_own {
            load.make("", ()).await?
        } else {
            let folder = home.other("pathlib:Path");
            let file = folder.part_of("", (home, "config.yaml")).await?;
            load.make("", [file]).await?
        };
        Ok(json!(config))
    };
    with_env(home, (!is_own).then_some(home), load).await
}

/// The note that the gateway does not load the plugins of a project folder, for a person who switched them on.
async fn plugins(policy: &Live<'_>) -> Step<Value> {
    if is_true(&policy.field("client_env_remote").await?) {
        return Ok(Value::Null);
    }
    let env: Value = policy.call("client_env", ()).await?;
    let is_on = "utils:is_truthy_value";
    let switch = env.get("HERMES_ENABLE_PROJECT_PLUGINS");
    if !is_true(&env) || !is_true(&policy.function(is_on, [switch]).await?) {
        return Ok(Value::Null);
    }
    let folder: String = policy.field("cwd").await?;
    let path = policy.other("pathlib:Path");
    let path = path.part_of("", (folder, ".hermes", "plugins")).await?;
    let folder: String = path.function("builtins:str", [&path]).await?;
    if !has_files(&folder) {
        return Ok(Value::Null);
    }
    Ok(format!(
        "project plugins in {folder} are not loaded: the gateway that runs Hermes sessions does not load \
         ./.hermes/plugins, so HERMES_ENABLE_PROJECT_PLUGINS has no effect here."
    )
    .into())
}

/// A folder that nobody can list does not stop the new chat. It only has no note.
fn has_files(folder: &str) -> bool {
    std::fs::read_dir(folder).is_ok_and(|mut files| files.next().is_some())
}

/// The settings of a chat changed. The next turn makes a new agent with them.
async fn show_policy(authority: &Live<'_>, id: Value, evict: bool) -> Step<()> {
    let live = authority.part_of("sessions.__getitem__", [&id]).await?;
    let all = authority.other("gateway.session_local_recovery:local_adapter_map");
    let all = all.part_of("", [authority]).await?;
    let app = authority.other("gateway.config:Platform.LOCAL");
    let adapter = all.part_of("__getitem__", [app]).await?;
    let store = storage(authority).await?;
    let receipt = store.part_of("bindings.receipt", [&id]).await?;
    let policy = [receipt.part("policy").await?];
    let policy = of_policy(authority, "restore_policy")
        .part_of("", policy)
        .await?;
    let chat: Value = live.field("source.chat_id").await?;
    adapter
        .call::<Value>("policies.__setitem__", (chat, policy))
        .await?;
    if evict {
        let route: Value = live.field("route").await?;
        authority
            .call::<Value>("runner._evict_cached_agent", [route])
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{Permissions, create_dir, set_permissions, write},
        os::unix::fs::PermissionsExt,
    };

    use rustix::process::geteuid;
    use tokio::sync::mpsc::unbounded_channel;

    use super::*;
    use crate::rules::Rules;

    const RULES: &[Rule] = &[function!("m:change", |call| {
        let settings = r##"{"form": {"$ref": "#/a"}, "old": 1}"##;
        let any = Live::argument(&call, "any");
        with_changes(&any, settings, json!({"new": 2}), true).await
    })];

    /// The description of a form in the settings can have a name such as `$ref`.
    #[tokio::test]
    async fn python_gets_the_names_of_the_settings_as_they_are() {
        let (sender, mut messages) = unbounded_channel();
        let rules = Rules::new(RULES, move |message| {
            sender.send(message.clone()).unwrap();
        });
        rules.receive(&json!({"id": 1, "name": "m:change", "args": {}}).to_string());
        let call = messages.recv().await.unwrap();
        let all = json!({"form": {"$map": [["$ref", "#/a"]]}, "old": 1, "new": 2});
        assert_eq!(call["args"], json!([all]));
    }

    /// Hermes has a test for this too, but it replaces a function of Python, and Rust does not see that.
    #[test]
    fn a_folder_that_nobody_can_list_has_no_files() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("plugins");
        let text = path.to_string_lossy();
        assert!(!has_files(&text));
        create_dir(&path).unwrap();
        assert!(!has_files(&text));
        write(path.join("mine"), "").unwrap();
        assert!(has_files(&text));
        set_permissions(&path, Permissions::from_mode(0o000)).unwrap();
        // Root can list each folder.
        assert_eq!(has_files(&text), geteuid().is_root());
        set_permissions(&path, Permissions::from_mode(0o700)).unwrap();
    }
}
