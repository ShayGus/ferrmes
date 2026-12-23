//! How much a chat app shows while the agent works. It is `gateway/display_config.py` of Hermes.
//!
//! The first value counts: the setting for the app, the setting for all apps, the normal value of the app, and the
//! normal value of Hermes. A word that Hermes does not know counts as not there, so a typing error cannot make a quiet
//! chat loud.

use serde_json::{Value, json};

use super::{
    adapters::text,
    ask::{Done, except},
    dictionary::{Dictionary, field, is_dictionary},
};
use crate::gateway::{
    python::{quoted, repr, str_of, strip, whole_number},
    rules::{
        Rule,
        live::Live,
        values::{Object, Truth, Tuple, is_true},
    },
};

const MODULE: &str = "gateway.display_config:_UNSUPPORTED_DISPLAY_WARNED";
/// The name of this computer in the settings of the apps, and what a chat here reads under it.
const LOCAL: &str = "cli";
const LOCAL_SETTINGS: [&str; 2] = ["show_reasoning", "runtime_footer"];

const YES: [&str; 4] = ["true", "1", "yes", "on"];
const NO: [&str; 3] = ["false", "0", "no"];

/// A function of the module. The closure gets the call.
macro_rules! display {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.display_config:", $name), &[], |$call| {
            let $near = Live::name(&$call, MODULE);
            $work.map(|done| json!(done))
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    display!("_platform_defaults", |near, call| {
        let app: String = call.get("platform_key")?;
        normal_of_app(&near, &app).await
    }),
    display!("resolve_display_setting", |near, call| {
        let place = Place {
            app: call.get("platform_key")?,
            setting: call.get("setting")?,
        };
        let settings: Value = call.get("user_config")?;
        async {
            let value = place.value(&near, &settings).await?;
            Ok(if value.is_null() {
                json!(Object::argument("fallback"))
            } else {
                value
            })
        }
        .await
    }),
    Rule::plain(
        "gateway.display_config:_configured_display_values",
        &[],
        |call| {
            let place = Place {
                app: call.get("platform_key")?,
                setting: call.get("setting")?,
            };
            let settings: Value = call.get("user_config")?;
            Some(json!(place.configured(&settings)).into())
        },
    ),
    display!("resolve_tool_progress", |near, call| {
        let place = Place {
            app: call.get("platform_key")?,
            setting: "tool_progress".to_owned(),
        };
        let settings: Value = call.get("user_config")?;
        let variable: Value = call.get("env_mode")?;
        async {
            let mut values = place.configured(&settings);
            values.extend(Some(variable).filter(is_true));
            let known = place.first_known(&near, &values).await?;
            let is_choice = known.is_some();
            let mode = match known {
                Some(mode) => mode,
                None => place.value(&near, &settings).await?,
            };
            let items = (mode, is_choice);
            Ok(Tuple { items })
        }
        .await
    }),
    Rule::plain("gateway.display_config:_normalise", &[], |call| {
        let setting: String = call.get("setting")?;
        let value: Value = call.get("value")?;
        Some(normal_form(&setting, &value).into())
    }),
    display!("_warn_unsupported_value", |near, call| {
        let place = Place {
            app: call.get("platform_key")?,
            setting: call.get("setting")?,
        };
        let value: Value = call.get("value")?;
        place.warn(&near, &value).await
    }),
    Rule::plain("gateway.display_config:local_display_config", &[], |call| {
        Some(Value::from(for_this_computer(&call.get("display")?)).into())
    }),
];

/// One of the normal kinds of a chat app: from an app that can change a message to one that sends only full texts.
fn tier(name: &str) -> Dictionary {
    let mut tier = json!({
        "tool_progress": "all", "show_reasoning": false, "tool_preview_length": 40, "streaming": null,
        "interim_assistant_messages": true, "long_running_notifications": true, "busy_ack_detail": true,
    });
    match name {
        "high" => {}
        "medium" => tier["tool_progress"] = "new".into(),
        "low" | "minimal" => {
            tier["tool_progress"] = "off".into();
            for name in [
                "streaming",
                "interim_assistant_messages",
                "long_running_notifications",
                "busy_ack_detail",
            ] {
                tier[name] = false.into();
            }
            if name == "minimal" {
                tier["tool_preview_length"] = 0.into();
            }
        }
        _ => return Dictionary::default(),
    }
    Dictionary::or_empty(Some(&tier))
}

/// The normal value of Hermes for a setting. `None` in the live answers leaves them to their own settings.
fn normal_of_hermes(setting: &str) -> Value {
    match setting {
        "tool_progress" => "all".into(),
        "tool_progress_grouping" => "accumulate".into(),
        "reasoning_style" => "code".into(),
        "live_status" => "full".into(),
        "tool_preview_length" => 0.into(),
        "show_reasoning" | "suppress_warning_notifications" | "cleanup_progress" => false.into(),
        "interim_assistant_messages"
        | "long_running_notifications"
        | "busy_ack_detail"
        | "busy_steer_ack_enabled" => true.into(),
        _ => Value::Null,
    }
}

/// The normal values of an app. A plugin names its kind and can change single values.
async fn normal_of_app(near: &Live<'_>, app: &str) -> Done<Dictionary> {
    match app {
        "webhook" => return Ok(tier("minimal")),
        "api_server" => {
            let mut normal = tier("high");
            normal.set("tool_preview_length".into(), 0.into());
            return Ok(normal);
        }
        _ => {}
    }
    let list = near.other("gateway.platform_registry:platform_registry");
    let Ok(Some(plugin)) = except(list.make("get", [app]).await)? else {
        return Ok(Dictionary::default());
    };
    let kind: Option<Value> = plugin.known_field("display_tier").await?;
    let kind = match kind.filter(is_true) {
        Some(kind) => text(near, &kind).await?,
        None => String::new(),
    };
    let mut normal = tier(&kind.to_lowercase());
    let changes: Option<Value> = plugin.known_field("display_overrides").await?;
    normal.update(Dictionary::or_empty(changes.as_ref()));
    Ok(normal)
}

/// A setting of an app.
struct Place {
    app: String,
    setting: String,
}

impl Place {
    /// All values of the owner, and the one that counts first is the first.
    fn configured(&self, settings: &Value) -> Vec<Value> {
        let Some(display) = field(settings, "display") else {
            return Vec::new();
        };
        let of_app = |name| field(field(display, name)?, &self.app);
        let own = of_app("platforms").and_then(|app| field(app, &self.setting));
        // The name of an old version for this one setting.
        let old = (self.setting == "tool_progress").then(|| of_app("tool_progress_overrides"));
        // For all apps, this one is only for the command line.
        let all = (self.setting != "streaming").then(|| field(display, &self.setting));
        let values = [own, old.flatten(), all.flatten()];
        values.into_iter().flatten().cloned().collect()
    }

    /// The first value that Hermes knows. The others get a warning.
    async fn first_known(&self, near: &Live<'_>, values: &[Value]) -> Done<Option<Value>> {
        for value in values {
            let known = normal_form(&self.setting, value);
            if !known.is_null() {
                return Ok(Some(known));
            }
            self.warn(near, value).await?;
        }
        Ok(None)
    }

    async fn value(&self, near: &Live<'_>, settings: &Value) -> Done<Value> {
        let values = self.configured(settings);
        if let Some(value) = self.first_known(near, &values).await? {
            return Ok(value);
        }
        let normal = normal_of_app(near, &self.app).await?;
        let normal = normal.named(&self.setting).filter(|value| !value.is_null());
        let hermes = || normal_of_hermes(&self.setting);
        Ok(normal.cloned().unwrap_or_else(hermes))
    }

    /// One warning for each wrong value. Hermes reads the settings for each message.
    async fn warn(&self, near: &Live<'_>, value: &Value) -> Done<()> {
        let word = text(near, value).await?;
        let (app, setting) = (&self.app, &self.setting);
        let items = (app, setting, strip(&word).to_lowercase());
        let key = json!([Tuple { items }]);
        let known = near.other(MODULE);
        let Truth(is_known) = known.call("__contains__", &key).await?;
        if is_known {
            return Ok(());
        }
        known.call::<Value>("add", &key).await?;
        let (app, value) = (quoted(app), repr(value));
        tracing::warn!(
            "display.{setting} for platform {app} is set to unsupported value {value}; ignoring it and inheriting the \
             platform default (accepted values are listed in \
             apps/docs/content/en/user-guide/messaging/index.md)"
        );
        Ok(())
    }
}

/// `gateway.display_config:_norm_bool` of Hermes.
fn is_on(value: &Value) -> bool {
    match value {
        Value::String(word) => {
            let word = strip(word).to_lowercase();
            YES.contains(&word.as_str()) || word == "raw" || word == "verbose"
        }
        value => is_true(value),
    }
}

/// Yes, no, or one of the words. Another word is nothing. It is `gateway.display_config:_norm_tristate` of Hermes.
fn yes_no_or(value: &Value, [on, off]: [&str; 2], words: &[&str]) -> Value {
    let word = strip(&str_of(value)).to_lowercase();
    match word.as_str() {
        word if NO.contains(&word) => off.into(),
        word if YES.contains(&word) => on.into(),
        word if words.contains(&word) => word.into(),
        _ => Value::Null,
    }
}

/// One of the words. Another word is the first one. It is `gateway.display_config:_norm_choice` of Hermes.
fn one_of(value: &Value, words: &[&str]) -> Value {
    let word = str_of(value).to_lowercase();
    let known = words.iter().find(|known| **known == word);
    known.or(words.first()).copied().into()
}

/// The value as Hermes uses it. `None` is a word that Hermes does not know. A setting without a kind stays as it is.
///
/// It is also `gateway.display_config:_norm_long_running` of Hermes, and
/// `gateway.display_config:_norm_suppress_warning_notifications` of Hermes,
/// `gateway.display_config:_norm_cleanup_progress` of Hermes, `gateway.display_config:_norm_int` of Hermes.
fn normal_form(setting: &str, value: &Value) -> Value {
    let word = value.as_str().map(|word| strip(word).to_lowercase());
    match setting {
        "tool_progress" => yes_no_or(
            value,
            ["all", "off"],
            &["off", "new", "all", "verbose", "log"],
        ),
        "live_status" => match yes_no_or(value, ["full", "off"], &["full", "verb", "off", "all"]) {
            all if all == "all" => "full".into(),
            status => status,
        },
        "tool_progress_grouping" => one_of(value, &["accumulate", "separate"]),
        "reasoning_style" => one_of(value, &["code", "blockquote", "subtext"]),
        "long_running_notifications" if word.as_deref() == Some("generic") => "generic".into(),
        "show_reasoning"
        | "streaming"
        | "interim_assistant_messages"
        | "long_running_notifications"
        | "busy_ack_detail"
        | "busy_steer_ack_enabled"
        | "thinking_progress" => is_on(value).into(),
        // Only a clear yes hides the warnings.
        "suppress_warning_notifications" => {
            (*value == true || word.is_some_and(|word| YES.contains(&word.as_str()))).into()
        }
        "cleanup_progress" => match value {
            Value::String(word) => YES.contains(&word.to_lowercase().as_str()).into(),
            value => is_true(value).into(),
        },
        "tool_preview_length" => whole_number(value).unwrap_or_default().into(),
        _ => value.clone(),
    }
}

/// The settings for a chat on this computer. Its commands save under its own name, and that wins.
fn for_this_computer(display: &Value) -> Dictionary {
    let mut settings = Dictionary::or_empty(Some(display));
    let own = field(display, "platforms").and_then(|apps| field(apps, LOCAL));
    let Some(own) = own.filter(|own| is_dictionary(own)) else {
        return settings;
    };
    for name in LOCAL_SETTINGS {
        let Some(value) = field(own, name) else {
            continue;
        };
        let mut value = value.clone();
        if let (Some(new), Some(mut both)) = (
            Dictionary::of(&value),
            settings.named(name).and_then(Dictionary::of),
        ) {
            both.update(new);
            value = both.into();
        }
        settings.set(name.into(), normal_form(name, &value));
    }
    settings
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::normal_form;

    #[test]
    fn a_word_that_hermes_does_not_know_is_nothing() {
        for (setting, value, expected) in [
            ("tool_progress", json!("errors"), Value::Null),
            ("tool_progress", json!(" New "), json!("new")),
            ("tool_progress", json!(true), json!("all")),
            ("live_status", json!("all"), json!("full")),
            ("live_status", json!("verbose"), Value::Null),
            ("reasoning_style", json!("Subtext"), json!("subtext")),
            ("reasoning_style", json!("other"), json!("code")),
            ("suppress_warning_notifications", json!(1), json!(false)),
            ("suppress_warning_notifications", json!("yes"), json!(true)),
            (
                "long_running_notifications",
                json!("Generic"),
                json!("generic"),
            ),
            ("tool_preview_length", json!("many"), json!(0)),
            (
                "runtime_footer",
                json!({"enabled": true}),
                json!({"enabled": true}),
            ),
        ] {
            assert_eq!(normal_form(setting, &value), expected, "{setting}={value}");
        }
    }
}
