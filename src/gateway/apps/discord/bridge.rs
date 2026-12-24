//! The settings for Discord from `config.yaml`. Many parts of Hermes read them from the environment, so each of them goes
//! there too. A variable that the owner set always wins.

use serde_json::{Map, Value, json};

use crate::gateway::{
    commands::{function, loose::dict, step::Step},
    python::str_of,
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[function!(
    "plugins.platforms.discord.adapter:_apply_yaml_config",
    |call| {
        let (all, own): (Value, Map<String, Value>) =
            (call.get("yaml_cfg")?, call.get("discord_cfg")?);
        let any = Live::name(&call, "plugins.platforms.discord.adapter:_yaml_env_setter");
        async {
            // Python decides whether this profile may change the environment.
            let set = any.part_of("", ()).await?;
            let found = Found::of(&all, &own);
            for (name, text) in found.variables {
                set.call::<Value>("", (name, text)).await?;
            }
            Step::Ok(json!(
                Some(found.settings).filter(|settings| !settings.is_empty())
            ))
        }
        .await
    }
)];

/// The settings for the bot, and the variables for the environment, in the order of Hermes.
#[derive(Default)]
struct Found {
    settings: Map<String, Value>,
    variables: Vec<(String, String)>,
}

impl Found {
    fn of(all: &Value, own: &Map<String, Value>) -> Self {
        let mut found = Self::default();
        let step = |value: Option<&Value>, name: &str| {
            value
                .and_then(dict)
                .and_then(|part| part.get(name))
                .cloned()
        };
        let shared = step(
            step(step(Some(all), "platforms").as_ref(), "discord").as_ref(),
            "extra",
        );
        let shared = shared.as_ref().and_then(dict);
        // A value in the section of Discord wins, also when it is empty.
        let both = |key: &str| own.get(key).or_else(|| shared?.get(key));
        for (key, variable) in [
            ("require_mention", "DISCORD_REQUIRE_MENTION"),
            ("thread_require_mention", "DISCORD_THREAD_REQUIRE_MENTION"),
            (
                "bots_require_inline_mention",
                "DISCORD_BOTS_REQUIRE_INLINE_MENTION",
            ),
        ] {
            found.keep(key, variable, own.get(key));
        }
        found.write(
            ("allow_from", "DISCORD_ALLOWED_USERS"),
            both("allow_from"),
            with_commas,
        );
        found.write(
            ("allowed_roles", "DISCORD_ALLOWED_ROLES"),
            both("allowed_roles"),
            with_commas,
        );
        found.write(
            ("allow_all_users", "DISCORD_ALLOW_ALL_USERS"),
            both("allow_all_users"),
            small,
        );
        found.write(
            ("allow_bots", "DISCORD_ALLOW_BOTS"),
            both("allow_bots"),
            small,
        );
        let mentions = both("approval_mentions").filter(|value| !value.is_null());
        found.keep("approval_mentions", "DISCORD_APPROVAL_MENTIONS", mentions);
        let places = own.get("free_response_channels");
        found.write(
            ("free_response_channels", "DISCORD_FREE_RESPONSE_CHANNELS"),
            places,
            with_commas,
        );
        for (key, variable) in [
            ("auto_thread", "DISCORD_AUTO_THREAD"),
            (
                "free_response_auto_thread",
                "DISCORD_FREE_RESPONSE_AUTO_THREAD",
            ),
            ("reactions", "DISCORD_REACTIONS"),
        ] {
            found.keep(key, variable, own.get(key));
        }
        if let Some(missed) = own
            .get("missed_message_backfill")
            .filter(|value| dict(value).is_some())
        {
            found
                .settings
                .insert("missed_message_backfill".to_owned(), missed.clone());
        }
        for (key, variable) in [
            ("ignored_channels", "DISCORD_IGNORED_CHANNELS"),
            ("allowed_channels", "DISCORD_ALLOWED_CHANNELS"),
            ("no_thread_channels", "DISCORD_NO_THREAD_CHANNELS"),
        ] {
            found.write((key, variable), own.get(key), with_commas);
        }
        found.keep(
            "history_backfill",
            "DISCORD_HISTORY_BACKFILL",
            own.get("history_backfill"),
        );
        if let Some(most) = own
            .get("history_backfill_limit")
            .filter(|most| !most.is_null())
        {
            found
                .settings
                .insert("history_backfill_limit".to_owned(), most.clone());
            found.variable("DISCORD_HISTORY_BACKFILL_LIMIT", str_of(most));
        }
        if let Some(mentions) = own.get("allow_mentions").and_then(dict) {
            found.mentions(mentions);
        }
        found.of_the_connection(own);
        found
    }

    /// Whom a message of the bot may call.
    fn mentions(&mut self, mentions: &Map<String, Value>) {
        self.settings
            .insert("allow_mentions".to_owned(), json!(mentions));
        for key in ["everyone", "roles", "users", "replied_user"] {
            if let Some(value) = mentions.get(key) {
                let variable = format!("DISCORD_ALLOW_MENTION_{}", key.to_uppercase());
                self.variable(&variable, small(value));
            }
        }
    }

    fn of_the_connection(&mut self, own: &Map<String, Value>) {
        let extra = own.get("extra").and_then(dict);
        let either = |key: &str| own.get(key).or_else(|| extra?.get(key));
        if let Some(mode) = either("reply_to_mode").filter(|mode| !mode.is_null()) {
            // `off` without quotes is a no in YAML.
            let mode = if mode == false {
                "off".to_owned()
            } else {
                small(mode)
            };
            self.variable("DISCORD_REPLY_TO_MODE", mode);
        }
        for (key, older, variable) in [
            (
                "websocket_liveness_interval_seconds",
                Some("liveness_interval_seconds"),
                Some("HERMES_DISCORD_LIVENESS_INTERVAL_SECONDS"),
            ),
            (
                "websocket_liveness_failure_threshold",
                Some("liveness_failure_threshold"),
                Some("HERMES_DISCORD_LIVENESS_FAILURE_THRESHOLD"),
            ),
            ("websocket_heartbeat_ack_max_age_seconds", None, None),
            ("websocket_max_latency_seconds", None, None),
            ("websocket_event_max_silence_seconds", None, None),
        ] {
            let given = |key: &str| either(key).filter(|value| !value.is_null());
            let Some(value) = given(key).or_else(|| given(older?)) else {
                continue;
            };
            self.settings.insert(key.to_owned(), value.clone());
            if let Some(variable) = variable {
                self.variable(variable, str_of(value));
            }
        }
    }

    fn variable(&mut self, name: &str, text: String) {
        self.variables.push((name.to_owned(), text));
    }

    /// Keeps a value as it is. The environment gets it as a text in small letters.
    fn keep(&mut self, key: &str, variable: &str, value: Option<&Value>) {
        if let Some(value) = value {
            self.settings.insert(key.to_owned(), value.clone());
            self.variable(variable, small(value));
        }
    }

    /// Keeps a value as a text.
    fn write(
        &mut self,
        (key, variable): (&str, &str),
        value: Option<&Value>,
        form: fn(&Value) -> String,
    ) {
        if let Some(value) = value.filter(|value| !value.is_null()) {
            let text = form(value);
            self.settings.insert(key.to_owned(), text.clone().into());
            self.variable(variable, text);
        }
    }
}

fn small(value: &Value) -> String {
    str_of(value).to_lowercase()
}

fn with_commas(value: &Value) -> String {
    match value {
        Value::Array(items) => items.iter().map(str_of).collect::<Vec<_>>().join(","),
        other => str_of(other),
    }
}
