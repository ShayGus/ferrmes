//! The keys in the settings of a chat. The database never gets them: it keeps only a check sum of each key and of the
//! address that the key belongs to. Before a turn, the gateway reads the keys from the settings file again. A key that
//! changed is not used any more, and a key never goes to another address.

use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::{
    Config, NONE, Path, Policy, REFUSED, Settings, at, no_key, part, read_settings, refusal,
    route::{address, resolved},
    said, storage,
};
use crate::gateway::{
    busy::{Step, made},
    python::{json_dumps, repr, sorted, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{answer, flow, for_python, plain},
        values::{HermesPath, Plain, Tuple, is_true},
    },
};

/// The start of the text in the database that has the check sums.
pub(super) const PREFIX: &str = "profile-config-v1:";
const HOOKS: &str = "gateway.session_policy_credentials:";
const ENTRIES: [&str; 2] = ["providers", "custom_providers"];
/// What a block says about its address.
const PLACE: [&str; 7] = [
    "provider", "base_url", "api", "url", "command", "args", "api_mode",
];
const ADDRESSES: [&str; 3] = ["base_url", "api", "url"];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_policy_credentials:_field",
        &[],
        |call, path: Tuple<Path>| name_of(&path.items)
    ),
    plain!(
        "gateway.session_policy_credentials:_fingerprint",
        &[],
        |call, value: Plain| sum_of(&value.0)
    ),
    plain!(
        "gateway.session_policy_credentials:_digest_binding",
        &[],
        |call, payload: Plain| digest(&payload.0).ok()?
    ),
    plain!(
        "gateway.session_policy_credentials:_is_header_block",
        &[],
        |call, path: Tuple<Path>| { is_header(&path.items) }
    ),
    flow!(
        "gateway.session_policy_credentials:_url",
        |call, value: Value| async { url(&Live::argument(call, "value"), Some(&value)).await }
    ),
    plain!(
        "gateway.session_policy_credentials:policy_identity",
        &[],
        |call, policy: Policy, unhashed: Tuple<Vec<String>>| {
            let gone: Vec<_> = unhashed.items.iter().map(String::as_str).collect();
            identity(&policy.fields, &gone).ok()?
        }
    ),
    flow!(
        "gateway.session_policy_credentials:_binding",
        |call, config: Plain, path: Value| async {
            let Some(path) = path_of(path) else {
                return Err(for_python());
            };
            binding(&Live::argument(call, "config"), &config.0, &path).await
        }
    ),
    flow!(
        "gateway.session_policy_credentials:config_reference",
        |call, policy: Policy, secrets: Value| async {
            let owner = Live::argument(call, "authority");
            let Some(secrets) = pairs(secrets) else {
                return Err(for_python());
            };
            reference(
                &owner,
                call.get("session_id").unwrap_or_default(),
                &policy,
                &secrets,
            )
            .await
        }
    ),
    plain!(
        "gateway.session_policy_credentials:secrets_moved",
        &[],
        |call, r#ref: Option<String>, secrets: Value, sections: Value| {
            let sections = crate::gateway::rules::values::members(&sections)?.clone();
            have_moved(r#ref.as_deref(), &pairs(secrets)?, &sections)?
        }
    ),
    Rule::flow(
        "gateway.session_policy_credentials:recover_config_secrets",
        &[],
        |call| {
            Box::pin(async move {
                let policy: Policy = call.get("policy")?;
                let skip: Value = call.get("skip")?;
                let skip = match crate::gateway::rules::values::members(&skip) {
                    Some(skip) => skip.clone(),
                    None if skip.is_null() && policy.fields.follows() => {
                        names(&policy.fields.followed())
                    }
                    None => Vec::new(),
                };
                let owner = Live::argument(&call, "authority");
                answer(
                    async {
                        let found = recover_all(&owner, &policy, &skip).await?;
                        found.object(&owner).await
                    }
                    .await,
                )
            })
        },
    )
    .in_step(),
    Rule::flow(
        "gateway.session_policy_credentials:disable_dropped_secrets",
        &[],
        |call| {
            Box::pin(async move {
                let Plain(Value::Object(mut config)) = call.get("config")? else {
                    return None;
                };
                let lost: Value = call.get("dropped")?;
                let lost = crate::gateway::rules::values::members(&lost)?
                    .iter()
                    .cloned()
                    .map(path_of);
                let secrets = Secrets {
                    lost: lost.collect::<Option<_>>()?,
                    session: call.get("session")?,
                    name: call.get("reported_as")?,
                    ..Secrets::default()
                };
                let near = Live::argument(&call, "config");
                let done = secrets.disable_lost(&near, &mut config).await;
                let done = answer(done.map(|()| near.clone()))?;
                Some(done.changes("config", json!(Plain(Value::Object(config)))))
            })
        },
    )
    .in_step(),
];

/// A path as Python has it: a tuple, or a list of the database.
fn path_of(path: Value) -> Option<Path> {
    match path {
        Value::Array(path) => Some(path),
        Value::Object(mut map) => match map.remove("$tuple")? {
            Value::Array(path) => Some(path),
            _ => None,
        },
        _ => None,
    }
}

/// The keys and their places, from a dictionary of Python.
pub(super) fn pairs(secrets: Value) -> Option<Vec<(Path, Value)>> {
    let Value::Object(mut map) = secrets else {
        return None;
    };
    if map.is_empty() {
        return Some(Vec::new());
    }
    let Value::Array(pairs) = map.remove("$map")? else {
        return None;
    };
    let pair = |pair| {
        let (path, value) = serde_json::from_value::<(Value, Value)>(pair).ok()?;
        Some((path_of(path)?, value))
    };
    pairs.into_iter().map(pair).collect()
}

/// The dictionary of Python with these keys.
pub(super) fn dictionary(secrets: &[(Path, Value)]) -> Value {
    if secrets.is_empty() {
        return json!({});
    }
    let pairs = secrets
        .iter()
        .map(|(path, value)| (Tuple { items: path }, value));
    json!({"$map": pairs.collect::<Vec<_>>()})
}

/// The names of parts, as a path begins with them.
pub(super) fn names(parts: &[&str]) -> Vec<Value> {
    parts.iter().map(|part| json!(part)).collect()
}

fn name_of(path: &[Value]) -> String {
    let steps = path.iter().filter(|step| !step.is_null()).map(str_of);
    steps.collect::<Vec<_>>().join(".")
}

fn is_header(path: &[Value]) -> bool {
    let last = path.last().and_then(Value::as_str).map(str::to_lowercase);
    last.is_some_and(|last| ["headers", "extra_headers"].contains(&last.as_str()))
}

fn hash(text: &str) -> String {
    base16ct::lower::encode_string(&Sha256::digest(text))
}

/// The check sum of a key. An empty key has none.
pub(super) fn sum(key: &str) -> Option<String> {
    (!key.is_empty()).then(|| format!("sha256:{}", &hash(key)[..16]))
}

fn sum_of(value: &Value) -> Option<String> {
    match value {
        Value::String(key) => sum(key),
        other => sum(&json_dumps(&sorted(other.clone())).ok()?),
    }
}

/// Compares two secrets in a time that says nothing about them.
pub(super) fn are_same(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

fn digest(value: &Value) -> Step<String> {
    let text = json_dumps(&sorted(value.clone())).map_err(|_| for_python())?;
    Ok(hash(&text))
}

/// The check sum of all settings of a chat. An older gateway did not have each field, so a field without a value is not
/// in the sum.
fn identity(settings: &Settings, gone: &[&str]) -> Step<String> {
    let Ok(Value::Object(mut data)) = serde_json::to_value(settings) else {
        return Err(for_python());
    };
    data.insert("toolsets".to_owned(), json!(settings.toolsets.items));
    let mut drop = vec!["credential_ref", "config_secret_ref"];
    drop.extend(gone);
    let empty = [
        ("editor_mcp_json", settings.editor_mcp_json.is_none()),
        ("coding_posture", !settings.coding_posture),
        ("client_env_json", settings.client_env_json.is_none()),
        (
            "client_env_rules_json",
            settings.client_env_rules_json.is_none(),
        ),
        ("client_env_remote", !settings.client_env_remote),
        (
            "edit_approval_policy",
            settings.edit_approval_policy == "ask",
        ),
    ];
    drop.extend(
        empty
            .into_iter()
            .filter(|(_, is_empty)| *is_empty)
            .map(|(name, _)| name),
    );
    data.retain(|name, _| !drop.contains(&name.as_str()));
    digest(&Value::Object(data))
}

/// The check sums that an older gateway can have made: it did not have some of the fields.
///
/// It is `gateway.session_policy_credentials:_legacy_identities` of Hermes.
fn has_old_identity(settings: &Settings, known: &str) -> Step<bool> {
    let fields = [
        ("skills_prompt", settings.skills_prompt.is_none()),
        ("kanban_json", settings.kanban_json.is_none()),
        ("safe_mode", !settings.safe_mode),
        ("ignore_user_config", !settings.ignore_user_config),
    ];
    let empty: Vec<_> = fields
        .into_iter()
        .filter(|(_, is_empty)| *is_empty)
        .map(|(name, _)| name)
        .collect();
    for set in 0..1_usize << empty.len() {
        let gone: Vec<_> = empty
            .iter()
            .enumerate()
            .filter(|(index, _)| set >> index & 1 == 1)
            .map(|(_, name)| *name)
            .collect();
        if identity(settings, &gone)? == known {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn url(near: &Live<'_>, value: Option<&Value>) -> Step<String> {
    address(near, Some(&json!(said(value)))).await
}

/// The part of the settings that sends a key: the model, a short name of a model, a second model, or the model of a side
/// task. It is `gateway.session_policy_credentials:_route_owner` of Hermes.
fn route_of(config: &Config, path: &[Value]) -> Option<Path> {
    let (head, rest) = path.split_first()?;
    let head = head.as_str()?;
    let step = |index: usize| rest.get(index).cloned();
    let picked = part(config, "model").and_then(|model| model.get("api_key_from")?.as_array());
    if picked.is_some_and(|picked| picked == path) {
        return Some(vec![json!("model")]);
    }
    let is_number = |index: usize| {
        rest.get(index)
            .is_some_and(|step| step.is_u64() || step.is_i64())
    };
    match head {
        "model" if rest.first() == Some(&json!("aliases")) && rest.len() > 2 => {
            Some(vec![json!("model"), json!("aliases"), step(1)?])
        }
        "model" => Some(vec![json!("model")]),
        "model_aliases" if rest.len() > 1 => Some(vec![json!(head), step(0)?]),
        "fallback_model" | "fallback_providers" => {
            let is_list = config.get(head).is_some_and(Value::is_array) && is_number(0);
            Some(if is_list {
                vec![json!(head), step(0)?]
            } else {
                vec![json!(head)]
            })
        }
        "auxiliary" if rest.len() > 1 => {
            let is_chain = rest[1] == "fallback_chain" && rest.len() > 3 && is_number(2);
            let mut owner = vec![json!(head), step(0)?];
            if is_chain {
                owner.extend([json!("fallback_chain"), step(2)?]);
            }
            Some(owner)
        }
        _ => None,
    }
}

/// The block whose address a key belongs to. It is `gateway.session_policy_credentials:_owner_block` of Hermes.
fn owner_of(config: &Config, path: &[Value]) -> Path {
    if let Some(route) = route_of(config, path) {
        return route;
    }
    let is_entry = path[0].as_str().is_some_and(|head| ENTRIES.contains(&head));
    if is_entry {
        path.iter().take(2).cloned().collect()
    } else {
        path[..path.len() - 1].to_vec()
    }
}

/// The settings that a chat has, with the environment of its profile when an old check sum needs it.
struct Look<'a, 'b> {
    near: &'b Live<'a>,
    config: Value,
    home: Option<HermesPath>,
}

impl Look<'_, '_> {
    /// The provider and the address of a route. With `is_old`, an entry with the name of a known provider means the
    /// known provider, as it did before a change of Hermes. The answer also says whether the old way differs.
    async fn place(&self, owner: &[Value], block: &Value, is_old: bool) -> Step<(Value, bool)> {
        let mut block = block.clone();
        let mut is_main = owner == [json!("model")];
        let mut follows = false;
        if owner[0] == "auxiliary" {
            let provider = said(block.get("provider")).to_lowercase();
            // A side task without a provider goes where the model of the chat goes.
            follows = ["", "auto", "main"].contains(&provider.as_str())
                && said(block.get("base_url")).is_empty();
            if follows {
                let main = self.config.get("model").filter(|model| model.is_object());
                block = main.cloned().unwrap_or_else(|| json!({}));
                is_main = true;
            }
        }
        let mut place = None;
        if is_old {
            place = self.old_place(&block, is_main).await?;
        }
        let differs = place.is_some();
        let (provider, address) = match place {
            Some(place) => place,
            None => resolved(self.near, &block, &self.config).await?,
        };
        let address = url(self.near, Some(&json!(address))).await?;
        let place = if follows {
            json!(["main", provider, address])
        } else {
            json!([provider, address])
        };
        Ok((place, differs))
    }

    /// What the check sum of a key has: its place in the settings, and the address that gets it.
    ///
    /// It is `gateway.session_policy_credentials:_endpoint_snapshot` of Hermes, with
    /// `gateway.session_policy_credentials:_resolved` of Hermes.
    async fn sum(&self, path: &[Value], is_old: bool) -> Step<Option<String>> {
        let empty = Config::new();
        let config = self.config.as_object().unwrap_or(&empty);
        let owner = path
            .first()
            .filter(|first| !first.is_null())
            .map(|_| owner_of(config, path));
        let block = owner
            .as_ref()
            .and_then(|owner| at(&self.config, owner))
            .and_then(Value::as_object);
        let mut endpoint = Config::new();
        let mut differs = false;
        if let (Some(owner), Some(block)) = (&owner, block) {
            for key in PLACE {
                if let Some(value) = block.get(key) {
                    endpoint.insert(key.to_owned(), value.clone());
                }
            }
            if route_of(config, path).is_some() {
                let (place, is_other) = self.place(owner, &json!(block), is_old).await?;
                differs = is_other;
                endpoint.insert("resolved".to_owned(), place);
            } else if path[0].as_str().is_some_and(|head| ENTRIES.contains(&head)) {
                let place = url(self.near, entry_url(block)).await?;
                endpoint.insert("resolved".to_owned(), json!(place));
            }
        }
        for key in ADDRESSES {
            if let Some(value) = endpoint.get(key).filter(|value| value.is_string()) {
                let clean = url(self.near, Some(value)).await?;
                endpoint.insert(key.to_owned(), json!(clean));
            }
        }
        if is_old && !differs {
            return Ok(None);
        }
        digest(&json!([path, endpoint])).map(Some)
    }

    /// It is `gateway.session_policy_credentials:_pre_151775_route` of Hermes: only the way to write the name changed,
    /// so the key still belongs to this address. It is not so when the address moved too.
    async fn old_place(&self, block: &Value, is_main: bool) -> Step<Option<(String, String)>> {
        let (name, address) = resolved(self.near, block, &self.config).await?;
        let given = said(block.get("provider")).to_lowercase();
        if !name.starts_with("custom:") {
            return Ok(None);
        }
        let find = "hermes_cli.runtime_provider_custom:builtin_name_user_entry";
        let providers = self.config.get("providers").cloned().map(Plain);
        if self
            .near
            .function::<Value>(find, json!([given, providers]))
            .await?
            .is_null()
        {
            return Ok(None);
        }
        let known: String = self
            .near
            .function("gateway.session_route_identity:_canonical", [given])
            .await?;
        let own = said(block.get("base_url")).trim_end_matches('/').to_owned();
        let sent = self.known_url(&known, &own, is_main).await?;
        let is_same = url(self.near, Some(&json!(sent))).await?
            == url(self.near, Some(&json!(address))).await?;
        Ok(is_same.then_some((known, own)))
    }

    /// The address of a provider that Hermes knows. The environment can move it.
    ///
    /// It is `gateway.session_policy_credentials:_builtin_effective_url` of Hermes.
    async fn known_url(&self, provider: &str, own: &str, is_main: bool) -> Step<String> {
        let first = |texts: [String; 4]| {
            texts
                .into_iter()
                .find(|text| !text.is_empty())
                .unwrap_or_default()
        };
        if provider == "openrouter" {
            if !is_main && !own.is_empty() {
                return Ok(own.to_owned());
            }
            let standard: String = self
                .near
                .other("hermes_constants:OPENROUTER_BASE_URL")
                .field("")
                .await?;
            let (custom, mirror) = (
                self.environment("CUSTOM_BASE_URL").await?,
                self.environment("OPENROUTER_BASE_URL").await?,
            );
            return Ok(first([custom, own.to_owned(), mirror, standard]));
        }
        let entry = self
            .near
            .other("hermes_cli.auth:PROVIDER_REGISTRY")
            .make("get", [provider])
            .await?;
        let of = async |name: &str| match &entry {
            Some(entry) => Ok(said(entry.known_field::<Value>(name).await?.as_ref())),
            None => Ok::<_, HermesError>(String::new()),
        };
        let name = of("base_url_env_var").await?;
        let moved = if name.is_empty() {
            name
        } else {
            self.environment(&name).await?
        };
        Ok(first([
            own.to_owned(),
            moved,
            of("inference_base_url").await?,
            String::new(),
        ]))
    }

    /// A name of the environment, as the profile of the chat has it.
    ///
    /// It is `gateway.session_policy_credentials:_profile_env_reader` of Hermes.
    async fn environment(&self, name: &str) -> Step<String> {
        let scope = made(
            "tui_gateway.launch_profile_policy:owner_secret_scope",
            &[&self.home],
        );
        let mut value: Value = self
            .near
            .function(
                "operator:call",
                (made("operator:methodcaller", &["get", name]), scope),
            )
            .await?;
        if value.is_null()
            && !self
                .near
                .function::<bool>("agent.secret_scope:is_multiplex_active", NONE)
                .await?
        {
            value = self.near.other("os:environ").call("get", [name]).await?;
        }
        Ok(said(Some(&value)))
    }
}

/// `entry.get('api') or entry.get('url') or entry.get('base_url')`.
fn entry_url(entry: &Config) -> Option<&Value> {
    ["api", "url", "base_url"]
        .iter()
        .filter_map(|key| entry.get(*key))
        .find(|value| is_true(value))
}

async fn binding(near: &Live<'_>, config: &Value, path: &[Value]) -> Step<String> {
    let look = Look {
        near,
        config: config.clone(),
        home: None,
    };
    look.sum(path, false).await?.ok_or_else(for_python)
}

/// The text for the database: a check sum of each key and of its address.
pub(super) async fn reference(
    owner: &Live<'_>,
    session: Value,
    policy: &Policy,
    secrets: &[(Path, Value)],
) -> Step<String> {
    let home: HermesPath = storage(owner).await?.field("scope.profile_dir").await?;
    let config = Value::Object(policy.fields.config_json.value.clone());
    let (mut bound, mut entries) = (Vec::new(), Vec::new());
    for (path, value) in secrets {
        let Ok(Plain(value)) = serde_json::from_value(value.clone()) else {
            return Err(for_python());
        };
        bound.push(json!([path, binding(owner, &config, path).await?]));
        entries.push(json!([path, sum_of(&value)]));
    }
    let profile: Value = owner.field("profile_id").await?;
    let text = json!({
        "home": home.path, "profile": profile, "session": session, "policy": identity(&policy.fields, &[])?,
        "bound": bound, "entries": entries,
    });
    let text = json_dumps(&sorted(text)).map_err(|_| for_python())?;
    Ok(format!("{PREFIX}{text}"))
}

/// Whether the keys of some parts are other ones than those that the chat started with.
pub(super) fn have_moved(
    reference: Option<&str>,
    secrets: &[(Path, Value)],
    parts: &[Value],
) -> Option<bool> {
    let known = match reference {
        Some(reference) => match reference.strip_prefix(PREFIX) {
            Some(known) => serde_json::from_str::<Entries>(known).ok()?.entries,
            None => return Some(false),
        },
        None => Vec::new(),
    };
    let known: Vec<_> = known
        .into_iter()
        .filter(|(path, _)| parts.contains(&path[0]))
        .collect();
    let now: Vec<_> = secrets
        .iter()
        .map(|(path, value)| (path.clone(), sum_of(value)))
        .collect();
    Some(known.len() != now.len() || known.iter().any(|entry| !now.contains(entry)))
}

#[derive(Deserialize)]
struct Entries {
    entries: Vec<(Path, Option<String>)>,
}

/// What the text in the database says.
#[derive(Deserialize)]
struct Known {
    home: String,
    profile: Value,
    session: Value,
    policy: String,
    bound: Option<Vec<(Path, String)>>,
    entries: Vec<(Path, String)>,
}

/// The keys that are still good.
#[derive(Debug, Default)]
pub(super) struct Secrets {
    pub(super) values: Vec<(Path, Value)>,
    /// The places of the keys that changed or that are not there any more.
    lost: Vec<Path>,
    session: Value,
    /// The name of the text in the database, so that each warning comes only one time.
    name: Option<String>,
}

pub(super) async fn recover(owner: &Live<'_>, policy: &Policy, skip: &[&str]) -> Step<Secrets> {
    recover_all(owner, policy, &names(skip)).await
}

/// The keys of a chat, without the ones in the parts of `skip`: the profile gives those.
pub(super) async fn recover_all(
    owner: &Live<'_>,
    policy: &Policy,
    skip: &[Value],
) -> Step<Secrets> {
    let Some(reference) = policy.fields.config_secret_ref.as_deref() else {
        return Err(for_python());
    };
    let held = match owner.child("_local_config_secrets").await? {
        Some(held) => held.call::<Value>("get", [reference]).await?,
        None => Value::Null,
    };
    let held = if held.is_null() {
        None
    } else {
        Some(pairs(held).ok_or_else(for_python)?)
    };
    let wanted = |path: &Path| !skip.contains(&path[0]);
    let of_held = |held: Vec<(Path, Value)>| Secrets {
        values: held.into_iter().filter(|(path, _)| wanted(path)).collect(),
        ..Secrets::default()
    };
    let Some(text) = reference.strip_prefix(PREFIX) else {
        return held
            .map(of_held)
            .ok_or_else(|| refusal("launch_credentials_unavailable", None, None));
    };
    let known: Known = serde_json::from_str(text).map_err(|_| for_python())?;
    let done = async {
        let home: HermesPath = storage(owner).await?.field("scope.profile_dir").await?;
        check(owner, &known, policy, &home, skip).await?;
        if let Some(held) = held {
            return Ok(of_held(held));
        }
        let entries: Vec<_> = known
            .entries
            .iter()
            .filter(|(path, _)| wanted(path))
            .collect();
        let mut config = Config::new();
        if entries.iter().any(|(path, _)| !path[0].is_null()) {
            let path = home.path.join("config.yaml");
            config = read_settings(owner, &HermesPath { path }).await?;
        }
        let name = hash(reference);
        find(
            owner,
            policy,
            &known.session,
            (&home, &Value::Object(config)),
            &entries,
            name,
        )
        .await
    };
    match done.await {
        Err(error) if error.is(REFUSED) => Err(error),
        Err(error) => {
            let classes = [
                "KeyError",
                "TypeError",
                "ValueError",
                "AttributeError",
                "OSError",
            ];
            let classes = classes.map(|class| format!("builtins:{class}"));
            let classes: Vec<_> = classes.iter().map(String::as_str).collect();
            if error.is_cancel()
                || !crate::gateway::commands::step::is_a(owner, &error, &classes).await?
            {
                return Err(error);
            }
            let class = error.class_name();
            tracing::warn!("Frozen config reference unreadable: {class}");
            Err(no_key("config_secret_ref", &format!("unreadable ({class})")).because(&error))
        }
        done => done,
    }
}

/// Refuses keys of another profile, and a key whose address moved.
///
/// It is `gateway.session_policy_credentials:_check_scope` of Hermes, with
/// `gateway.session_policy_credentials:_bound_matches` of Hermes and
/// `gateway.session_policy_credentials:_pre_151775_binding` of Hermes.
async fn check(
    owner: &Live<'_>,
    known: &Known,
    policy: &Policy,
    home: &HermesPath,
    skip: &[Value],
) -> Step<()> {
    let profile: Value = owner.field("profile_id").await?;
    let is_here = home.path.to_str() == Some(known.home.as_str());
    for (name, is_same) in [("home", is_here), ("profile", known.profile == profile)] {
        if !is_same {
            return Err(no_key(
                name,
                &format!("the frozen config credentials belong to another {name}"),
            ));
        }
    }
    let Some(bound) = &known.bound else {
        return if has_old_identity(&policy.fields, &known.policy)? {
            Ok(())
        } else {
            Err(no_key(
                "config_secret_ref",
                "stamped by an older gateway for another session policy",
            ))
        };
    };
    let config = Value::Object(policy.fields.config_json.value.clone());
    let look = Look {
        near: owner,
        config,
        home: Some(home.clone()),
    };
    for (path, sum) in bound.iter().filter(|(path, _)| !skip.contains(&path[0])) {
        let is_moved = |found: Option<String>| found.is_none_or(|found| !are_same(&found, sum));
        let is_route = !path[0].is_null()
            && look
                .config
                .as_object()
                .is_some_and(|config| route_of(config, path).is_some());
        if is_moved(look.sum(path, false).await?)
            && (!is_route || is_moved(look.sum(path, true).await?))
        {
            return Err(no_key(
                &name_of(path),
                "its endpoint moved in the session policy without a re-bind",
            ));
        }
    }
    Ok(())
}

/// Reads each key from the settings of the profile and compares its check sum.
///
/// It has `gateway.session_policy_credentials:_refuse_or_drop` of Hermes too.
async fn find(
    owner: &Live<'_>,
    policy: &Policy,
    session: &Value,
    (home, config): (&HermesPath, &Value),
    entries: &[&(Path, String)],
    name: String,
) -> Step<Secrets> {
    let mut found = Secrets {
        session: session.clone(),
        name: Some(name),
        ..Secrets::default()
    };
    let frozen = Value::Object(policy.fields.config_json.value.clone());
    let mut route = None;
    for (path, sum) in entries.iter().map(|entry| (&entry.0, &entry.1)) {
        let value = if path[0].is_null() {
            let terminal: Value = owner
                .function(
                    "terminal_backends.terminal_scope:build_profile_terminal_scope",
                    [home],
                )
                .await?;
            at(&terminal, &path[1..]).cloned()
        } else if path[0] == "custom_providers" && path.len() > 2 && path[1].is_u64() {
            at(config, &moved_entry(owner, &frozen, config, path).await?).cloned()
        } else {
            at(config, path).cloned()
        };
        let is_same = value
            .as_ref()
            .and_then(sum_of)
            .is_some_and(|now| are_same(&now, sum));
        if let Some(value) = value.clone().filter(|_| is_same) {
            found.values.push((path.clone(), value));
            continue;
        }
        if route.is_none() {
            route = Some(route_paths(owner, &frozen).await?);
        }
        if route.as_ref().is_some_and(|route| route.contains(path)) {
            if value.is_none() && is_header(path) {
                continue; // the profile does not send this header any more, so the chat does not send it too
            }
            let what = if value.is_none() {
                "removed from"
            } else {
                "changed in"
            };
            return Err(no_key(
                &name_of(path),
                &format!("{what} config.yaml since this session started"),
            ));
        }
        let text = format!(
            "Session {}: frozen config secret {} no longer matches the profile config; skipping it",
            str_of(session),
            repr(&json!(path)),
        );
        found
            .warn(owner, json!(Tuple { items: path }), &text)
            .await?;
        found.lost.push(path.clone());
    }
    Ok(found)
}

/// The places of the keys that the model of the chat itself uses.
///
/// It is `gateway.session_policy_credentials:_route_paths` of Hermes.
async fn route_paths(near: &Live<'_>, config: &Value) -> Step<Vec<Path>> {
    let empty = Config::new();
    let model = config
        .get("model")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let mut paths: Vec<Path> = model
        .keys()
        .map(|key| vec![json!("model"), json!(key)])
        .collect();
    if let Some(Value::Array(path)) = model.get("api_key_from") {
        paths.push(path.clone());
    }
    let provider = str_of(
        model
            .get("provider")
            .filter(|name| is_true(name))
            .unwrap_or(&json!("")),
    );
    if let Some(owner) = entry_path(near, &provider, model.get("base_url"), config).await?
        && let Some(Value::Object(entry)) = at(config, &owner)
    {
        paths.extend(
            entry
                .keys()
                .map(|key| [owner.as_slice(), &[json!(key)]].concat()),
        );
    }
    Ok(paths)
}

/// The entry of the settings that has the key for a provider.
async fn entry_path(
    near: &Live<'_>,
    provider: &str,
    url: Option<&Value>,
    config: &Value,
) -> Step<Option<Path>> {
    let config = Plain(config.clone());
    let (find, args) = if strip(provider).to_lowercase() == "custom" {
        ("custom_provider_config_path_for_url", json!([url, config]))
    } else {
        (
            "named_custom_provider_config_path",
            json!([provider, config]),
        )
    };
    let path: Value = near
        .function(&format!("hermes_cli.runtime_provider_custom:{find}"), args)
        .await?;
    Ok(path_of(path).filter(|path| !path.is_empty()))
}

/// The place of an entry in the list of today. A person can move the entries, but the key belongs to the same name.
///
/// It is `gateway.session_policy_credentials:_current_custom_path` of Hermes.
async fn moved_entry(
    near: &Live<'_>,
    frozen: &Value,
    config: &Value,
    path: &[Value],
) -> Step<Path> {
    let name = async |entry: Option<&Value>| -> Step<Option<String>> {
        let entry = entry.and_then(Value::as_object);
        let entry = entry.filter(|entry| {
            ["name", "provider_key"]
                .iter()
                .any(|key| entry.get(*key).is_some_and(is_true))
        });
        let Some(entry) = entry else { return Ok(None) };
        let of = |key: &str| {
            entry
                .get(key)
                .filter(|value| is_true(value))
                .map_or_default(str_of)
        };
        near.function(
            "hermes_cli.providers:custom_provider_slug",
            [of("name"), of("provider_key")],
        )
        .await
    };
    let own = at(frozen, &path[..2]);
    let list = config.get("custom_providers").and_then(Value::as_array);
    let (Some(wanted), Some(list)) = (name(own).await?, list) else {
        return Ok(path.to_vec());
    };
    let here = at(config, &path[..2]);
    if name(here).await?.as_ref() == Some(&wanted) {
        return Ok(path.to_vec());
    }
    let to = |index: usize| [&[path[0].clone(), json!(index)], &path[2..]].concat();
    for (index, entry) in list.iter().enumerate() {
        if name(Some(entry)).await?.as_ref() == Some(&wanted) {
            return Ok(to(index));
        }
    }
    if let (Some(Value::Object(here)), Some(Value::Object(own))) = (here, own) {
        let clean = "hermes_cli.runtime_provider_custom:_normalize_base_url_for_match";
        let clean = async |entry| {
            near.function::<Value>(
                clean,
                [entry_url(entry).cloned().unwrap_or_else(|| json!(""))],
            )
            .await
        };
        if clean(here).await? == clean(own).await? {
            return Ok(path.to_vec()); // a new name for the same address
        }
    }
    Ok(to(list.len())) // it is gone
}

impl Secrets {
    /// The dictionary that Hermes gives to its own functions.
    async fn object(&self, near: &Live<'_>) -> Step<Value> {
        let values = dictionary(&self.values);
        let Some(name) = &self.name else {
            return Ok(values);
        };
        let class = near.other(&format!("{HOOKS}RecoveredSecrets"));
        let object = class.part_of("", [values]).await?;
        let lost: Vec<_> = self.lost.iter().map(|path| Tuple { items: path }).collect();
        let fields =
            json!({"dropped": Tuple { items: lost }, "session": self.session, "reported_as": name});
        object.call::<Value>("__dict__.update", [fields]).await?;
        Ok(json!(object))
    }

    /// Writes a warning one time for each thing. Each turn reads the same keys again.
    ///
    /// It is `gateway.session_policy_credentials:_warn_once` of Hermes.
    async fn warn(&self, near: &Live<'_>, what: Value, text: &str) -> Step<()> {
        let known = near.other(&format!("{HOOKS}_REPORTED_DROPS"));
        let key = json!([Tuple {
            items: (&self.name, what)
        }]);
        if !known.call::<bool>("__contains__", &key).await? {
            known.call::<Value>("add", key).await?;
            tracing::warn!("{text}");
        }
        Ok(())
    }

    /// Turns off what used a lost key. Without a key, Hermes would take the key of another account.
    pub(super) async fn disable_lost(&self, near: &Live<'_>, config: &mut Config) -> Step<()> {
        if self.lost.is_empty() {
            return Ok(());
        }
        let session = str_of(&self.session);
        let mut tasks: Vec<_> = self
            .lost
            .iter()
            .filter(|path| path[0] == "auxiliary" && path.len() > 2)
            .map(|path| &path[1])
            .collect();
        tasks.sort_by_key(|task| str_of(task));
        tasks.dedup();
        for task in tasks {
            let block = task
                .as_str()
                .and_then(|task| config.get_mut("auxiliary")?.get_mut(task)?.as_object_mut());
            let Some(block) = block else { continue };
            let route = near.other("agent.auxiliary_task_config:_AUX_ROUTE_KEYS");
            let route: Vec<String> = near.function("builtins:list", [route]).await?;
            block.retain(|key, _| key != "fallback_chain" && !route.contains(key));
            block.insert("provider".to_owned(), json!("main"));
            let text = format!(
                "Session {session}: auxiliary task {} returned to the primary route: its credential changed in config.yaml since this session started",
                str_of(task),
            );
            self.warn(
                near,
                json!(Tuple {
                    items: ("auxiliary-route", task)
                }),
                &text,
            )
            .await?;
        }
        for section in ["fallback_providers", "fallback_model"] {
            let (entries, is_single) = match config.get(section) {
                Some(Value::Object(entry)) => (vec![json!(entry)], true),
                Some(Value::Array(entries)) => (entries.clone(), false),
                _ => continue,
            };
            let mut kept = Vec::new();
            for (index, entry) in entries.into_iter().enumerate() {
                if !self
                    .has_lost(near, config, (section, index, is_single), &entry)
                    .await?
                {
                    kept.push(entry);
                    continue;
                }
                let of = |key: &str| {
                    entry.as_object().map_or_else(
                        || "?".to_owned(),
                        |entry| entry.get(key).map_or_else(|| "None".to_owned(), str_of),
                    )
                };
                let text = format!(
                    "Session {session}: fallback {}/{} removed: its credential changed in config.yaml since this session started",
                    of("provider"),
                    of("model"),
                );
                self.warn(
                    near,
                    json!(Tuple {
                        items: ("fallback", section, index)
                    }),
                    &text,
                )
                .await?;
            }
            if !is_single {
                config.insert(section.to_owned(), Value::Array(kept));
            } else if kept.is_empty() {
                config.shift_remove(section);
            }
        }
        Ok(())
    }

    /// Whether a second model used a lost key: its own one, or the one of its entry in the settings.
    ///
    /// It has `gateway.session_policy_credentials:_entry_owner_path` of Hermes too.
    async fn has_lost(
        &self,
        near: &Live<'_>,
        config: &Config,
        (section, index, is_single): (&str, usize, bool),
        entry: &Value,
    ) -> Step<bool> {
        let is_own =
            |path: &Path| path[0] == section && (is_single || path.get(1) == Some(&json!(index)));
        if self.lost.iter().any(is_own) {
            return Ok(true);
        }
        let is_entry = |path: &&Path| {
            path.len() > 2 && path[0].as_str().is_some_and(|head| ENTRIES.contains(&head))
        };
        let owners: Vec<_> = self
            .lost
            .iter()
            .filter(is_entry)
            .map(|path| &path[..2])
            .collect();
        let provider = said(entry.get("provider"));
        if owners.is_empty() || !entry.is_object() || provider.is_empty() {
            return Ok(false);
        }
        let owner = entry_path(near, &provider, entry.get("base_url"), &json!(config)).await?;
        Ok(owner.is_some_and(|owner| owners.contains(&owner.as_slice())))
    }
}
