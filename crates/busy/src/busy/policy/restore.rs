//! The settings of a chat from the database. The gateway refuses settings that are not complete. It does not fill them
//! up from the profile of today. The reason says which check failed.

use serde_json::{Value, json};

use super::{Config, POLICY, create::works_here, is_stored_as_local, own, refusal, surface};
use crate::{
    busy::Step,
    python::{NoValue, parse, str_of, strip},
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Plain, Record, Tuple, members},
    },
};

const NOT_THERE: &str = "storage_unavailable";
/// What each chat must have.
const REQUIRED: [&str; 8] = [
    "source",
    "platform",
    "cwd",
    "model",
    "toolsets",
    "config_json",
    "request_json",
    "terminal_json",
];
const NO_TEXT: [&str; 7] = [
    "credential_ref",
    "config_secret_ref",
    "editor_mcp_json",
    "kanban_json",
    "skills_prompt",
    "client_env_json",
    "client_env_rules_json",
];
const NOT_SET: [&str; 4] = [
    "safe_mode",
    "ignore_user_config",
    "coding_posture",
    "client_env_remote",
];
const APPROVAL: &str = "edit_approval_policy";
const APPROVALS: [&str; 3] = ["ask", "workspace_session", "session"];

pub(in crate::busy) const RULES: &[Rule] = &[
    Rule::plain("gateway.session_policy:_refuse", &[], |call| {
        let (field, detail): (String, Option<String>) = (call.get("field")?, call.get("detail")?);
        Some(Answer::raises(refusal(
            "invalid_params",
            Some(&field),
            detail.as_deref(),
        )))
    }),
    flow!(
        "gateway.session_policy:restore_policy",
        |call, data: Value| async {
            let near = Live::argument(call, "data");
            let fields = checked(stored(&near, simple(data)?).await?)?;
            Ok(Record {
                class: POLICY.into(),
                fields,
            })
        }
    ),
    flow!(
        "gateway.session_policy:_stored_policy",
        |call, data: Value| async {
            let near = Live::argument(call, "data");
            Ok(Record {
                class: POLICY.into(),
                fields: stored(&near, simple(data)?).await?,
            })
        }
    ),
    flow!(
        "gateway.session_policy:_adopt_stored_policy",
        |call, data: Value| async {
            let near = Live::argument(call, "data");
            let Value::Object(data) = simple(data)? else {
                return Ok(json!(near));
            };
            let known = data.len();
            let data = adopted(&near, data).await?;
            // Without a strange name, it is the same dictionary.
            Ok(if data.len() == known {
                json!(near)
            } else {
                json!(Plain(Value::Object(data)))
            })
        }
    ),
    plain!(
        "gateway.session_policy:_policy_refused",
        &[],
        |call, field: String, detail: String| { refused(&field, &detail) }
    ),
    flow!(
        "gateway.session_policy:_check_stored_surface",
        |call, policy: Record<Config>| async {
            call.get::<Value>("policy")
                .map(drop)
                .ok_or_else(for_python)?;
            check_surface(&policy.fields)
        }
    ),
    plain!(
        "gateway.session_policy:_stored_cwd_is_absolute",
        &[],
        |call, cwd: String| is_full_anywhere(&cwd)
    ),
    plain!(
        "gateway.session_policy:_valid_client_env",
        &[".kind.__name__"],
        |call, value: Plain| {
            is_environment(&value.0, call.need::<String>(".kind.__name__")? == "list").ok()?
        }
    ),
];

/// The settings as they are in the database. Some callers give the tools as a tuple.
fn simple(mut data: Value) -> Step<Value> {
    if let Some(tools) = data.get_mut("toolsets")
        && let Some(names) = members(tools).cloned()
    {
        *tools = Value::Array(names);
    }
    let data: Plain = serde_json::from_value(data).map_err(|_| for_python())?;
    Ok(data.0)
}

fn refused(field: &str, detail: &str) -> HermesError {
    refusal(NOT_THERE, Some(field), Some(detail))
}

/// The settings in the database, without the ones that this version of Hermes does not have.
///
/// The log has only the names. The values can have keys and addresses.
async fn adopted(near: &Live<'_>, data: Config) -> Step<Config> {
    let is_known = |name: &str| {
        REQUIRED.contains(&name)
            || NO_TEXT.contains(&name)
            || NOT_SET.contains(&name)
            || name == APPROVAL
    };
    let mut strange: Vec<_> = data
        .keys()
        .filter(|name| !is_known(name))
        .cloned()
        .collect();
    if strange.is_empty() {
        return Ok(data);
    }
    strange.sort();
    // Each turn reads the settings again, and one line in the log is enough.
    let known = own(near, "_ADOPTED_KEY_SETS");
    let key = json!([Tuple { items: &strange }]);
    if !known.call::<bool>("__contains__", &key).await? {
        known.call::<Value>("add", key).await?;
        let names = strange.join(", ");
        tracing::warn!(
            "restore_policy: adopting a stored receipt whose keys this build dropped: {names}"
        );
    }
    Ok(data
        .into_iter()
        .filter(|(name, _)| is_known(name))
        .collect())
}

async fn stored(near: &Live<'_>, data: Value) -> Step<Config> {
    let Value::Object(data) = data else {
        return Err(refused("policy", "the stored policy is not an object"));
    };
    let mut data = adopted(near, data).await?;
    let mut missing: Vec<_> = REQUIRED
        .into_iter()
        .filter(|name| !data.contains_key(*name))
        .collect();
    missing.sort_unstable();
    if let Some(name) = missing.first() {
        return Err(refused(
            name,
            "the stored policy has no value for this required field",
        ));
    }
    for name in NO_TEXT {
        data.entry(name).or_insert(Value::Null);
    }
    for name in NOT_SET {
        data.entry(name).or_insert(json!(false));
    }
    data.entry(APPROVAL).or_insert_with(|| json!(APPROVALS[0]));
    Ok(data)
}

/// A folder that is complete on the computer that wrote it: `/home/name`, or `C:\Users\name`.
pub(super) fn is_full_anywhere(folder: &str) -> bool {
    let start: String = folder
        .chars()
        .take(3)
        .map(|letter| if letter == '/' { '\\' } else { letter })
        .collect();
    folder.starts_with('/') || start.starts_with(r"\\") || start.chars().skip(1).eq(r":\".chars())
}

/// The value of a text in the database. `None` if it is no JSON.
fn stored_json(text: &str) -> Step<Option<Value>> {
    match parse(text) {
        Ok(value) => Ok(Some(value)),
        Err(NoValue::Broken) => Ok(None),
        // Python also reads some texts that are not JSON, for example `NaN`.
        Err(NoValue::OnlyPython) => Err(for_python()),
    }
}

/// The names of the environment of a client, or the rules for them.
fn is_environment(value: &Value, is_rules: bool) -> Step<bool> {
    let text = match value {
        Value::Null => return Ok(true),
        Value::String(text) => text,
        _ => return Ok(false),
    };
    let Some(Value::Object(map)) = stored_json(text)? else {
        return Ok(false);
    };
    let is_good = |value: &Value| match value {
        Value::Array(names) => is_rules && names.iter().all(Value::is_string),
        value => !is_rules && value.is_string(),
    };
    Ok(map.values().all(is_good))
}

/// A chat from another gateway. It is `gateway.session_a2a:is_forward_policy` of Hermes.
fn is_forwarded(policy: &Config) -> Step<bool> {
    if policy["source"] != "a2a" || policy["platform"] != "a2a" {
        return Ok(false);
    }
    let Some(text) = policy["request_json"].as_str() else {
        return Ok(false);
    };
    let Some(request) = stored_json(text)? else {
        return Ok(false);
    };
    let is_peer = |peer: &Vec<Value>| peer.len() == 4 && peer.iter().all(Value::is_string);
    Ok(request["source"] == "a2a" && request["a2a_identity"].as_array().is_some_and(is_peer))
}

fn check_surface(policy: &Config) -> Step<()> {
    let (Some(source), Some(platform)) = (policy["source"].as_str(), policy["platform"].as_str())
    else {
        return Err(refused(
            "source",
            "the stored source/platform is not a pair of names",
        ));
    };
    let expected = match source {
        "cron" => Some("cron"),
        "kanban" => Some("cli"),
        "bot_room" => Some("bot_room"),
        source => surface(source),
    };
    let is_known =
        expected == Some(platform) || (source == "local" && label_of(platform).is_some());
    if is_known || is_forwarded(policy)? {
        return Ok(());
    }
    Err(refused(
        "source",
        &format!("stored source/platform {source}/{platform} is not a known surface pair"),
    ))
}

/// The name that a client gave at the start, from its kind. A later write can have put `local` in the place of it.
fn label_of(platform: &str) -> Option<&'static str> {
    let labels = super::SURFACES
        .iter()
        .filter(|(label, _)| is_stored_as_local(label));
    labels
        .into_iter()
        .find(|(_, surface)| *surface == platform)
        .map(|(label, _)| *label)
}

fn checked(mut policy: Config) -> Step<Config> {
    let fail = |field: &str, detail: &str| Err(refused(field, detail));
    check_surface(&policy)?;
    let folder = policy["cwd"]
        .as_str()
        .filter(|folder| is_full_anywhere(folder))
        .map(str::to_owned);
    let Some(folder) = folder else {
        return fail(
            "cwd",
            "the stored working directory is missing or not absolute",
        );
    };
    // A gateway that cannot find the model writes nothing here. Then the settings of the profile say it.
    let is_model = match &policy["model"] {
        Value::Null => true,
        Value::String(model) => model.is_empty() || !strip(model).is_empty(),
        _ => false,
    };
    if !is_model {
        return fail("model", "the stored model is not a model name");
    }
    let tools = match policy["toolsets"].clone() {
        Value::Array(tools) if tools.iter().all(Value::is_string) => tools,
        _ => return fail("toolsets", "the stored toolsets are not a list of names"),
    };
    for name in ["safe_mode", "ignore_user_config"] {
        if !policy[name].is_boolean() {
            return fail(name, "the stored flag is not a boolean");
        }
    }
    if !policy["skills_prompt"].is_null() && !policy["skills_prompt"].is_string() {
        return fail("skills_prompt", "the stored skills prompt is not a string");
    }
    if !policy["coding_posture"].is_boolean() {
        return fail("coding_posture", "the stored flag is not a boolean");
    }
    if !is_environment(&policy["client_env_json"], false)? {
        return fail(
            "client_env_json",
            "the stored client environment map is malformed",
        );
    }
    if !policy["client_env_remote"].is_boolean() {
        return fail("client_env_remote", "the stored flag is not a boolean");
    }
    if !is_environment(&policy["client_env_rules_json"], true)? {
        return fail(
            "client_env_rules_json",
            "the stored client environment rules are malformed",
        );
    }
    if !policy[APPROVAL]
        .as_str()
        .is_some_and(|name| APPROVALS.contains(&name))
    {
        return fail(APPROVAL, "the stored edit approval policy is unknown");
    }
    let is_editor =
        policy["platform"] == "acp" && (policy["source"] == "acp" || policy["source"] == "local");
    if policy[APPROVAL] != APPROVALS[0] && !is_editor {
        return fail(
            APPROVAL,
            "only an acp receipt may store a non-ask edit approval policy",
        );
    }
    if policy["safe_mode"] == true && policy["ignore_user_config"] != true {
        return fail("safe_mode", "safe mode requires ignore_user_config");
    }
    let mut terminal = Config::new();
    for name in ["config_json", "request_json", "terminal_json"] {
        let Some(text) = policy[name].as_str() else {
            return fail(name, "the stored policy object is not valid JSON");
        };
        let Some(value) = stored_json(text)? else {
            return fail(name, "the stored policy object is not valid JSON");
        };
        let Value::Object(value) = value else {
            return fail(name, "the stored policy object is not a JSON object");
        };
        terminal = value;
    }
    if works_here(&terminal) && terminal.get("TERMINAL_CWD") != Some(&json!(folder)) {
        return fail(
            "terminal_json",
            "TERMINAL_CWD does not match the stored cwd",
        );
    }
    if policy["source"] == "local" {
        let label =
            label_of(&str_of(&policy["platform"])).ok_or_else(|| refusal(NOT_THERE, None, None))?;
        policy.insert("source".to_owned(), json!(label));
    }
    policy.insert("toolsets".to_owned(), json!(Tuple { items: tools }));
    Ok(policy)
}
