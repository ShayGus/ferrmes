//! The settings of the bot when the gateway starts, and the entry of this app in the list of the chat apps.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use super::{HERE, record::own};
use crate::{
    apps::kit::{begin, fill, settings_of},
    commands::step::{Step, is_a, new},
    python::{is_true, str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Dict, Tuple},
    },
};

/// A function of the module.
macro_rules! file {
    ($name:literal, |$near:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.photon.adapter:", $name),
            |call $(, $param: $type)*| async move {
                let $near = &Live::name(call, HERE);
                $work.await
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.photon.adapter:PhotonAdapter.__init__",
        |call| async { begin_adapter(&Live::argument(call, "self")).await }
    ),
    file!(
        "PhotonAdapter._compile_mention_patterns",
        |near| async {
            let named = json!({
                "log_prefix": "photon", "defaults": own(near, "_DEFAULT_MENTION_PATTERNS"),
                "logger_": own(near, "logger"),
            });
            let make = own(near, "compile_mention_patterns");
            make.part_of_named("", [near.given("raw")], named).await
        }
    ),
    file!("validate_config", |near| async {
        let extra: Option<Dict> = near.given("cfg").field("extra").await?;
        let Dict(extra) = extra.unwrap_or_default();
        for (key, variable) in ACCOUNT {
            if !extra.get(key).is_some_and(is_true)
                && !is_true(&secret::<Value>(near, variable).await?)
            {
                let (id, secret) = account(near).await?;
                return Ok(is_true(&id) && is_true(&secret));
            }
        }
        Ok(true)
    }),
    file!("is_connected", |near| async {
        let ask = own(near, "validate_config");
        ask.call::<Value>("", [near.given("cfg")]).await
    }),
    file!("_env_enablement", |near| async {
        let (id, secret) = account(near).await?;
        if !is_true(&id) || !is_true(&secret) {
            return Ok(None);
        }
        let mut found = Map::from_iter([
            ("project_id".to_owned(), id),
            ("project_secret".to_owned(), secret),
        ]);
        let named = json!({"home_env": "PHOTON_HOME_CHANNEL"});
        let more = own(near, "_seed_extra_from_env");
        let nothing: [(); 0] = [];
        let nothing = Tuple { items: nothing };
        let Dict(more) = more.call_named("", [nothing], named).await?;
        found.extend(more);
        Ok(Some(Value::Object(found)))
    }),
    file!("_parse_timestamp", |near, ts_str: Value| async {
        if is_true(&ts_str) {
            let time = own(near, "datetime.fromisoformat").part_of("", [ts_str]);
            match time.await {
                Err(error) if is_a(near, &error, &["builtins:ValueError"]).await? => {}
                time => return time,
            }
        }
        let named = json!({"tz": own(near, "UTC")});
        own(near, "datetime.now").part_of_named("", (), named).await
    }),
    file!("_guess_mime", |near| async {
        let guess = near.other("mimetypes:guess_type");
        let guess: Tuple<(Value, Value)> = guess.call("", [near.given("path")]).await?;
        Ok(Some(guess.items.0).filter(is_true))
    }),
    file!("register", |near| async { register(near).await }),
];

/// The settings and the variables with the account.
const ACCOUNT: [(&str, &str); 2] = [
    ("project_id", "PHOTON_PROJECT_ID"),
    ("project_secret", "PHOTON_PROJECT_SECRET"),
];

async fn secret<T: DeserializeOwned>(near: &Live<'_>, name: &str) -> Step<T> {
    own(near, "_get_scoped_secret").call("", [name]).await
}

/// The account that `hermes photon setup` wrote.
async fn account(near: &Live<'_>) -> Step<(Value, Value)> {
    let load = own(near, "load_project_credentials");
    Ok(load.call::<Tuple<_>>("", ()).await?.items)
}

/// A number from the settings or the variables. A wrong one counts as none.
async fn number(
    bot: &Live<'_>,
    settings: &Live<'_>,
    key: &str,
    class: &str,
    usual: impl Serialize,
) -> Step<Value> {
    let name = format!("PHOTON_{}", key.to_uppercase());
    let read = async {
        let args = (settings, key, name, Value::Null);
        let found: Value = own(bot, "_extra_or_secret").call("", args).await?;
        bot.function(class, [found]).await
    };
    match read.await {
        Err(error) if is_a(bot, &error, &["builtins:TypeError", "builtins:ValueError"]).await? => {
            Ok(json!(usual))
        }
        found => found,
    }
}

async fn begin_adapter(bot: &Live<'_>) -> Step<()> {
    let app = new("gateway.config:Platform", ["photon"], json!({}));
    begin(bot, app).await?;
    let (settings, extra) = settings_of(bot).await?;
    let known = account(bot).await?;
    let mut fields = json!({});
    for ((key, variable), known) in ACCOUNT.into_iter().zip([known.0, known.1]) {
        let own: Value = secret(bot, variable).await?;
        let given = extra.get(key).cloned().unwrap_or_default();
        let found = [own, given, known].into_iter().find(is_true);
        fields[format!("_{key}")] = found.unwrap_or_else(|| "".into());
    }
    let port = match extra.get("sidecar_port").filter(|port| is_true(port)) {
        Some(port) => port.clone(),
        None => secret(bot, "PHOTON_SIDECAR_PORT").await?,
    };
    let port = (port, own(bot, "_DEFAULT_SIDECAR_PORT"));
    let mut key: Value = secret(bot, "PHOTON_SIDECAR_TOKEN").await?;
    if !is_true(&key) {
        key = own(bot, "secrets.token_hex").call("", [16]).await?;
    }
    let read = own(bot, "_get_scoped_secret");
    let starts: Value = read.call("", ("PHOTON_SIDECAR_AUTOSTART", "true")).await?;
    let starts = str_of(&starts).to_lowercase();
    let mut node: Value = secret(bot, "PHOTON_NODE_BIN").await?;
    if !is_true(&node) {
        node = own(bot, "find_node_executable").call("", ["node"]).await?;
    }
    // Zero switches the questions off.
    let float = "builtins:float";
    let pause = number(bot, &settings, "probe_interval_seconds", float, 600.0).await?;
    let limit = number(bot, &settings, "probe_timeout_seconds", float, 10.0).await?;
    let most = number(bot, &settings, "probe_max_failures", "builtins:int", 3).await?;
    let mut needs_call = extra.get("require_mention").cloned().unwrap_or_default();
    if needs_call.is_null() {
        needs_call = secret(bot, "PHOTON_REQUIRE_MENTION").await?;
    }
    let needs_call = str_of(&needs_call).to_lowercase();
    let words = match extra.get("mention_patterns") {
        Some(words) => words.clone(),
        None => secret(bot, "PHOTON_MENTION_PATTERNS").await?,
    };
    // Photon can send a message again, so the bot remembers the last ones.
    let memory = json!({
        "max_size": own(bot, "_DEDUP_MAX_SIZE"), "ttl_seconds": own(bot, "_DEDUP_WINDOW_SECONDS"),
    });
    let more = json!({
        "_sidecar_port": own(bot, "_coerce_port").call::<Value>("", port).await?,
        "_sidecar_bind": own(bot, "_DEFAULT_SIDECAR_BIND"),
        "_sidecar_token": key,
        "_autostart_sidecar": !matches!(&*starts, "0" | "false" | "no"),
        "_node_bin": node,
        "_probe_enabled": pause.as_f64().is_some_and(|pause| pause > 0.0),
        "_probe_interval": pause,
        "_probe_timeout": limit,
        "_probe_max_failures": most,
        "supports_code_blocks": false,
        "_sidecar_proc": null,
        "_http_client": null,
        "_respawn_lock": null,
        "_sidecar_supervisor_task": null,
        "_inbound_task": null,
        "_sidecar_health_task": null,
        "_watchdog_task": null,
        "_inbound_running": false,
        "_watchdog_running": false,
        "_sidecar_health_interval": 15.0,
        "_probe_failures": 0,
        "_last_upstream_activity": 0.0,
        "_dedup": new(&format!("{HERE}MessageDeduplicator"), (), memory),
        "_sent_message_ids": {},
        "_last_inbound_by_chat": {},
        "_recent_richlinks_by_chat": {},
        "_typing_last_sent": {},
        "_ordered_sizes": {},
        "_pending_fffc": {},
        "require_mention": matches!(strip(&needs_call), "true" | "1" | "yes" | "on"),
        "_mention_patterns": bot.part_of("_compile_mention_patterns", [words]).await?,
    });
    if let (Some(fields), Value::Object(more)) = (fields.as_object_mut(), more) {
        fields.extend(more);
    }
    fill(bot, fields).await
}

async fn register(near: &Live<'_>) -> Step<()> {
    let context = near.given("ctx");
    let setup = |name: &str| near.other(&format!("plugins.platforms.photon.cli:{name}"));
    let form = own(near, "_SEND_DM_GUID_RE");
    let about = json!({
        // Such an address is the own form of iMessage.
        "target_ref_syntax_fn": own(near, "regex_stripped_parser").part_of("", [form]).await?,
        "name": "photon",
        "label": "iMessage via Photon",
        "adapter_factory": own(near, "PhotonAdapter"),
        "dashboard_description": "Use Hermes through iMessage via Photon's managed Spectrum platform.",
        "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/photon",
        "check_fn": own(near, "check_requirements"),
        "validate_config": own(near, "validate_config"),
        "is_connected": own(near, "is_connected"),
        "required_env": ACCOUNT.map(|(_, variable)| variable),
        "install_hint": "Run: hermes photon setup  (logs in via device flow, creates a Spectrum project, links your \
                         phone number, installs the spectrum-ts sidecar).",
        "setup_fn": setup("gateway_setup"),
        "env_enablement_fn": own(near, "_env_enablement"),
        "cron_deliver_env_var": "PHOTON_HOME_CHANNEL",
        "standalone_sender_fn": own(near, "_standalone_send"),
        "allowed_users_env": "PHOTON_ALLOWED_USERS",
        "allow_all_env": "PHOTON_ALLOW_ALL_USERS",
        "max_message_length": own(near, "_MAX_MESSAGE_LENGTH"),
        "emoji": "📱",
        // An address is a phone number, so the model does not see it.
        "pii_safe": true,
        "allow_update_command": true,
        "platform_hint": HINT,
        "display_tier": "low",
    });
    context
        .call_named::<()>("register_platform", (), about)
        .await?;
    let command = json!({
        "name": "photon",
        "help": "Set up and manage the Photon iMessage integration",
        "setup_fn": setup("register_cli"),
        "handler_fn": setup("dispatch"),
    });
    context
        .call_named("register_cli_command", (), command)
        .await
}

/// What the agent knows about texts in this app. The helper program changes some marks and takes others away.
const HINT: &str = "You are texting via iMessage (Photon). Write like a person texting: short and conversational, \
answer first, no preamble or recap. Markdown mostly does not survive here: any message containing a link is sent as \
plain text with all formatting stripped, headings flatten to bold, tables to pipe-separated lines, and backtick or \
code-block text turns into Unicode look-alike glyphs that break when copied. So no headers, tables, code fences or \
backticks; an occasional **bold** word is fine in a message without links. Put a command or code snippet on its own \
line as plain text so it copies and runs. Write links as bare URLs; a message that is only a URL sends as a rich \
preview card. You can send files natively: write MEDIA:/absolute/path/to/file in your response (images and video \
appear inline, audio as voice notes, other files as attachments). Recipient identifiers are E.164 phone numbers; \
never expose them in responses unless the user asked.";

