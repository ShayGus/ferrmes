//! The first state of the bot, and what Hermes must know about Buzz.

use serde_json::{Value, json};

use super::{
    own,
    settings::{NO, home_channel, program, reply_mode, server, setting, setting_or},
};
use crate::{
    apps::{
        kit::{Fields, constructor, extra_of, new, platform, registers, set_of},
        text::text_of,
    },
    commands::step::{self, Step, except, is_a},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{Object, is_true},
    },
};

pub const RULES: &[Rule] = &[
    constructor!(
        "plugins.platforms.buzz.adapter:BuzzAdapter.__init__",
        platform("buzz"),
        |me| fields(me)
    ),
    registers!("plugins.platforms.buzz.adapter", &[], |own| {
        "target_ref_syntax_fn": step::new(
            "gateway.platforms.send_targets:regex_stripped_parser",
            [Object::name("plugins.platforms.buzz.send_targets:_SEND_UUID_RE")],
            json!({}),
        ),
        "name": "buzz",
        "label": "Buzz",
        "adapter_factory": own("BuzzAdapter"),
        "check_fn": own("check_requirements"),
        "validate_config": own("validate_config"),
        "is_connected": own("is_connected"),
        "required_env": ["BUZZ_RELAY_URL", "BUZZ_PRIVATE_KEY"],
        "install_hint":
            "Requires the buzz CLI binary (https://github.com/block/buzz) on PATH or at BUZZ_CLI_PATH",
        "setup_fn": own("interactive_setup"),
        "env_enablement_fn": own("_env_enablement"),
        "apply_yaml_config_fn": own("_apply_yaml_config"),
        "cron_deliver_env_var": "BUZZ_HOME_CHANNEL",
        "standalone_sender_fn": own("_standalone_send"),
        "allowed_users_env": "BUZZ_ALLOWED_USERS",
        "allow_all_env": "BUZZ_ALLOW_ALL_USERS",
        "emoji": "🐝",
        "pii_safe": false,
        "allow_update_command": true,
        "platform_hint": "You are collaborating in a Buzz workspace (Block's Nostr-based human+agent platform). \
             Markdown IS supported. Users address you by @-mentioning your name or npub in channels; direct messages \
             reach you without a mention. Keep responses conversational.",
        "display_tier": "medium",
    }),
];

/// The seconds between two questions for new messages.
const PAUSE: f64 = 4.0;
const SHORTEST_PAUSE: f64 = 1.0;

/// The parts of a list. A text has them with a comma between them.
fn parts(value: &Value) -> Vec<Value> {
    match value {
        Value::String(text) => text.split(',').map(Value::from).collect(),
        Value::Array(all) => all.clone(),
        _ => Vec::new(),
    }
}

async fn fields(me: &Live<'_>) -> Step<Fields> {
    let config = me.given("config");
    let extra = extra_of(&config).await?;
    let mut all = Fields::default();
    let known = config.child("extra").await?;
    all.set("_extra", known.map_or(json!({}), |known| json!(known)));
    let address = server(me, &extra).await?;
    // The bot loads files only from its server and from the places that a person named.
    let mut origins = Vec::new();
    let hosts = extra.get("attachment_hosts").map(parts).unwrap_or_default();
    let hosts = hosts.into_iter().filter(Value::is_string);
    for host in hosts.chain([json!(address)]) {
        let origin: Value = own(me, "_attachment_origin").call("", [host]).await?;
        if !origin.is_null() {
            origins.push(origin);
        }
    }
    all.set("_attachment_origins", set_of(origins));
    all.set("relay_url", address);
    all.set("cli_path", program(me, &extra).await?);
    let channels = setting_or(me, "BUZZ_CHANNELS", &extra, "channels", json!([])).await?;
    // An empty list means all channels of the bot.
    let channels: Vec<_> = parts(&channels)
        .iter()
        .filter_map(|channel| Some(strip(channel.as_str()?).to_owned()))
        .filter(|channel| !channel.is_empty())
        .collect();
    all.set("channels", channels);
    all.set("home_channel", home_channel(me, &extra).await?);
    let mut pause = setting(me, "BUZZ_POLL_INTERVAL", &extra, "poll_interval").await?;
    if !is_true(&pause) {
        pause = extra.get("poll_interval").cloned().unwrap_or(PAUSE.into());
    }
    let pause = match except(me.function::<f64>("builtins:float", [pause]).await)? {
        Ok(pause) => pause,
        Err(error) if is_a(me, &error, &["builtins:TypeError", "builtins:ValueError"]).await? => {
            PAUSE
        }
        Err(error) => return Err(error),
    };
    all.set("poll_interval", pause.max(SHORTEST_PAUSE));
    let variable = "BUZZ_REQUIRE_MENTION";
    let needs_call = setting_or(me, variable, &extra, "require_mention", json!(true)).await?;
    let needs_call = strip(&str_of(&needs_call)).to_lowercase();
    all.set("require_mention", !NO.contains(&needs_call.as_str()));
    all.set("_reply_to_mode", reply_mode(&config, &extra).await?);
    let mut way = setting(me, "BUZZ_TRANSPORT", &extra, "transport").await?;
    if !is_true(&way) {
        way = extra.get("transport").cloned().unwrap_or_default();
    }
    let way = strip(&text_of(Some(&way))).to_lowercase();
    let is_way = ["websocket", "poll"].contains(&way.as_str());
    all.set("transport", if is_way { way } else { "auto".to_owned() });
    for (field, variable, key) in [
        ("_allowed_pubkeys", "BUZZ_ALLOWED_USERS", "allowed_users"),
        (
            "_reaction_only_pubkeys",
            "BUZZ_REACTION_ONLY_USERS",
            "reaction_only_users",
        ),
    ] {
        let people = setting_or(me, variable, &extra, key, json!([])).await?;
        let people: Value = own(me, "_pubkey_set").call("", [people]).await?;
        all.set(field, people);
    }
    // The start of the bot reads the key and finds its name.
    let later = [
        "_private_key",
        "_auth_tag",
        "_self_pubkey",
        "_self_npub",
        "_display_name",
    ];
    all.all(later, &json!(""));
    all.all(["_poll_task", "_ws_task", "_ws_ready"], &Value::Null);
    let counts = [
        "_membership_since",
        "_poll_count",
        "_cursor_snapshots",
        "_cursor_written",
    ];
    all.all(counts, &json!(0));
    all.set("_restricted_channels", set_of([]));
    let tables = [
        "_channel_state",
        "_restored_cursors",
        "_channel_names",
        "_channel_meta",
        "_user_names",
        "_member_cache",
        "_profile_name_cache",
    ];
    all.all(tables, &json!({}));
    all.set("_cursor_write_lock", new("asyncio:Lock"));
    all.set("_thread_roots", new("collections:OrderedDict"));
    Ok(all)
}
