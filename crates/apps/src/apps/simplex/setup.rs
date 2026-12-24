//! The settings of the app, and what Hermes must know about `SimpleX`.

use serde_json::{Map, Value, json};

use super::HERE;
use crate::{
    apps::{
        kit::{Fields, constructor, extra_of, new, platform, registers, set_of},
        text::text_of,
    },
    commands::step::Step,
    python::{repr, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Set, Truth, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.simplex.adapter:_warn_name_allowlist_entries",
        |call| async {
            let known = "plugins.platforms.simplex.adapter:_NAME_ALLOWLIST_WARNED";
            warn_of_names(&Live::name(call, known)).await
        }
    ),
    plain!(
        "plugins.platforms.simplex.adapter:_as_dict",
        &[],
        |call, value: Value| if value.is_object() { value } else { json!({}) }
    ),
    constructor!(
        "plugins.platforms.simplex.adapter:SimplexAdapter.__init__",
        platform("simplex"),
        |me| fields(me)
    ),
    flow!(
        "plugins.platforms.simplex.adapter:check_requirements",
        |call| async {
            let read = Live::name(call, READ);
            let address: Value = read.call("", ["SIMPLEX_WS_URL"]).await?;
            Ok(is_true(&address))
        }
    ),
    flow!(
        "plugins.platforms.simplex.adapter:validate_config",
        |call| async {
            let config = Live::argument(call, "config");
            let address: Value = config.function(READ, ["SIMPLEX_WS_URL"]).await?;
            Ok(is_true(&address) || extra_of(&config).await?.get("ws_url").is_some_and(is_true))
        }
    ),
    flow!(
        "plugins.platforms.simplex.adapter:is_connected",
        |call| async {
            let config = Live::argument(call, "config");
            let check = format!("{HERE}validate_config");
            config.function::<Value>(&check, [&config]).await
        }
    ),
    flow!(
        "plugins.platforms.simplex.adapter:_env_enablement",
        |call| async { known(&Live::name(call, READ)).await }
    ),
    registers!("plugins.platforms.simplex.adapter", &[], |own| {
        "name": "simplex",
        "label": "SimpleX Chat",
        "adapter_factory": own("SimplexAdapter"),
        "dashboard_description": "Talk to Hermes over SimpleX Chat via a local simplex-chat daemon.",
        "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/simplex",
        "check_fn": own("check_requirements"),
        "validate_config": own("validate_config"),
        "is_connected": own("is_connected"),
        "required_env": ["SIMPLEX_WS_URL"],
        "install_hint": "pip install websockets   # SimpleX adapter requires the websockets package",
        "setup_fn": own("interactive_setup"),
        "env_enablement_fn": own("_env_enablement"),
        "cron_deliver_env_var": "SIMPLEX_HOME_CHANNEL",
        "standalone_sender_fn": own("_standalone_send"),
        "allowed_users_env": "SIMPLEX_ALLOWED_USERS",
        "allow_all_env": "SIMPLEX_ALLOW_ALL_USERS",
        "max_message_length": own("MAX_MESSAGE_LENGTH"),
        "emoji": "🔒",
        "pii_safe": true,
        "allow_update_command": true,
        "platform_hint": "You are chatting via SimpleX Chat, a private decentralised messenger. Contacts are \
             identified by opaque internal IDs, not phone numbers or usernames. SimpleX supports standard markdown \
             formatting. There is no typing indicator and no hard message length limit, but keep responses \
             conversational. You can attach native images, voice notes, and arbitrary files; the adapter handles \
             MEDIA:<path> tags by sending them as inline voice notes (audio extensions) or documents.",
    }),
];

/// Reads a variable of the profile that this bot belongs to.
const READ: &str = "plugins.platforms.simplex.adapter:_get_scoped_secret";
/// How Hermes writes a no in a variable.
const NO: [&str; 3] = ["0", "false", "no"];

/// `value.split(",")` without the empty parts.
fn parts_of(list: &str) -> impl Iterator<Item = &str> {
    list.split(',').map(strip).filter(|part| !part.is_empty())
}

/// Tells the person which names in the list of allowed people have no effect. Anybody can take a name, so only the
/// number of a contact counts. The log has the same warning only one time.
async fn warn_of_names(known: &Live<'_>) -> Step<()> {
    let list: Value = known
        .function(
            &format!("{HERE}_platform_gate_env"),
            ["SIMPLEX_ALLOWED_USERS"],
        )
        .await?;
    let list: Value = known
        .function(&format!("{HERE}_decode_json_list_literal"), [list])
        .await?;
    let entries: Vec<String> = match &list {
        Value::Array(all) => all
            .iter()
            .map(|entry| strip(&str_of(entry)).to_owned())
            .collect(),
        list => parts_of(&text_of(Some(list))).map(str::to_owned).collect(),
    };
    let is_number = |entry: &str| entry.chars().all(char::is_numeric);
    let names: Vec<_> = entries
        .into_iter()
        .filter(|entry| !entry.is_empty() && entry != "*" && !is_number(entry))
        .collect();
    if names.is_empty() {
        return Ok(());
    }
    let home: Value = known
        .function(&format!("{HERE}hermes_home_key"), ())
        .await?;
    let all = Set {
        items: names.clone(),
        is_frozen: true,
    };
    let key = Tuple { items: (home, all) };
    if known.call::<bool>("__contains__", [&key]).await? {
        return Ok(());
    }
    known.call::<Value>("add", [&key]).await?;
    tracing::warn!(
        "SimpleX: SIMPLEX_ALLOWED_USERS entries {} are not numeric contactIds and are ignored (display names are \
         not trusted; see /contacts for IDs)",
        repr(&json!(names))
    );
    Ok(())
}

async fn fields(me: &Live<'_>) -> Step<Fields> {
    let extra = extra_of(&me.given("config")).await?;
    let mut all = Fields::default();
    let address = extra.get("ws_url").map(str_of);
    let address = address.unwrap_or_else(|| "ws://127.0.0.1:5225".to_owned());
    let address = address.trim_end_matches('/').to_owned();
    all.set("ws_url", address.clone());
    // The program tells only the end of the path of a file, and no command asks for its start.
    let folder = text_of(extra.get("files_folder"));
    let folder: Value = me
        .function(&format!("{HERE}os.path.expanduser"), [folder])
        .await?;
    all.set("files_folder", folder);
    all.set("_warned_relative_files", false);
    let word: Value = me.function(READ, ["SIMPLEX_AUTO_ACCEPT"]).await?;
    let accepts = match word.as_str() {
        Some(word) => {
            let word = strip(word).to_lowercase();
            !word.is_empty() && !NO.contains(&word.as_str())
        }
        None => extra.get("auto_accept").is_none_or(is_true),
    };
    all.set("auto_accept", accepts);
    // Without this list the bot does not read groups. Each profile has its own list.
    let mut groups: Value = me.function(READ, ("SIMPLEX_GROUP_ALLOWED", "")).await?;
    if !is_true(&groups) {
        groups = extra.get("group_allowed").cloned().unwrap_or_default();
    }
    let groups: Value = me
        .function(
            &format!("{HERE}_parse_comma_list"),
            [text_of(Some(&groups))],
        )
        .await?;
    let groups = groups.as_array().cloned().unwrap_or_default();
    let has_groups = !groups.is_empty();
    all.set("group_allow_from", set_of(groups));

    all.all(["_ws", "_ws_task", "_health_task"], &Value::Null);
    all.set("_running", false);
    all.set("_last_ws_activity", 0.0);
    all.set("_pending_corr_ids", set_of([]));
    all.all(["_max_pending_corr", "_max_pending_files"], &json!(200));
    all.set("_max_requested_files", 200);
    all.all(
        ["_max_delivered_files", "_max_timed_out_files"],
        &json!(500),
    );
    for field in [
        "_pending_file_transfers",
        "_requested_files",
        "_delivered_file_ids",
        "_timed_out_file_ids",
    ] {
        all.set(field, new("collections:OrderedDict"));
    }
    all.all(["_pending_file_timeouts", "_pending_responses"], &json!({}));
    let wait: Value = me
        .other(&format!("{HERE}_FILE_WAIT_SECONDS"))
        .field("")
        .await?;
    all.set("_file_wait_seconds", wait);
    all.set("_corr_counter", 0);
    let delay: Value = me
        .function(
            &format!("{HERE}os.getenv"),
            ("HERMES_SIMPLEX_TEXT_BATCH_DELAY", "0.8"),
        )
        .await?;
    let delay: f64 = me.function("builtins:float", [delay]).await?;
    all.set("_text_batch_delay_seconds", delay);
    all.set("_text_batch_split_delay_seconds", delay);
    tracing::info!(
        "SimpleX adapter initialized: url={address} auto_accept={} groups={}",
        if accepts { "True" } else { "False" },
        if has_groups { "enabled" } else { "disabled" }
    );
    Ok(all)
}

/// The settings that are only in the environment.
async fn known(read: &Live<'_>) -> Step<Value> {
    let address: Value = read.call("", ("SIMPLEX_WS_URL", "")).await?;
    let address = strip(&text_of(Some(&address))).to_owned();
    if address.is_empty() {
        return Ok(Value::Null);
    }
    let rows = Tuple {
        items: [
            ("SIMPLEX_AUTO_ACCEPT", "auto_accept"),
            ("SIMPLEX_GROUP_ALLOWED", "group_allowed"),
        ]
        .map(|(variable, key)| Tuple {
            items: (variable, key, Value::Null),
        }),
    };
    let seed = read.other(&format!("{HERE}_seed_extra_from_env"));
    let named = json!({"home_env": "SIMPLEX_HOME_CHANNEL"});
    let seed: Map<String, Value> = seed.call_named("", [rows], named).await?;
    let mut all = json!({"ws_url": address});
    for (key, value) in seed {
        all[&key] = match value.as_str() {
            Some(word) if key == "auto_accept" => {
                (!NO.contains(&word.to_lowercase().as_str())).into()
            }
            _ => value,
        };
    }
    Ok(all)
}

/// Whether a field of the bot is true for Python.
pub(super) async fn is_on(me: &Live<'_>, name: &str) -> Step<bool> {
    Ok(me.field::<Truth>(name).await?.0)
}
