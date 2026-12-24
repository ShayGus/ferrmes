//! Values that Slack or the settings of a person give, and errors of Slack.

use serde_json::{Map, Value, json};

use crate::gateway::{
    commands::{
        function,
        loose::dict,
        step::{Step, except},
    },
    python::{is_true, str_of, strip, whole_number},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.slack.adapter:_slack_unfurl_kwargs",
        &[],
        |call| {
            let extra: Option<Map<String, Value>> = call.get("extra")?;
            Some(previews(&extra.unwrap_or_default()).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_str_or_empty",
        &[],
        |call| {
            let value: Value = call.get("value")?;
            Some(
                if is_true(&value) {
                    str_of(&value)
                } else {
                    String::new()
                }
                .into(),
            )
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_int_or_zero",
        &[],
        |call| {
            Some(
                whole_number(&Value::String(call.get("value")?))
                    .unwrap_or_default()
                    .into(),
            )
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:_first_truthy",
        &[],
        |call| {
            let (values, names): (
                Map<String, Value>,
                crate::gateway::commands::loose::Items<String>,
            ) = (call.get("mapping")?, call.get("keys")?);
            Some(first(&values, &names.into_vec()).cloned().into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._truthy_config",
        &[],
        |call| Some(is_on(&call.get("value")?).into()),
    ),
    function!("plugins.platforms.slack.adapter:_slack_error_is", |call| {
        is_error(&Live::argument(&call, "exc"), &call.get::<String>("code")?).await
    }),
    function!(
        "plugins.platforms.slack.adapter:_slack_response_payload",
        |call| { answer(&Live::argument(&call, "response")).await }
    ),
];

/// The settings for link previews. A value that is no yes and no no counts as no setting, so Slack decides.
pub(super) fn previews(settings: &Map<String, Value>) -> Map<String, Value> {
    let read = |value: &Value| match value {
        Value::Bool(value) => Some(*value),
        Value::String(text) => match strip(text).to_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    };
    let names = ["unfurl_links", "unfurl_media"];
    let found = names
        .into_iter()
        .filter_map(|name| Some((name.to_owned(), read(settings.get(name)?)?.into())));
    found.collect()
}

/// The first of these fields with a value.
pub(super) fn first<'a>(
    values: &'a Map<String, Value>,
    names: &[impl AsRef<str>],
) -> Option<&'a Value> {
    names
        .iter()
        .filter_map(|name| values.get(name.as_ref()))
        .find(|value| is_true(value))
}

/// Whether a setting is on. A text can say so too.
pub(super) fn is_on(value: &Value) -> bool {
    match value {
        Value::String(text) => {
            ["1", "true", "yes", "on"].contains(&strip(text).to_lowercase().as_str())
        }
        value => is_true(value),
    }
}

/// Whether Slack gave this reason for an error. The text of an error has the whole answer in it, so it is no proof.
async fn is_error(error: &Live<'_>, code: &str) -> Step<bool> {
    let read = async {
        let Some(answer) = error.child("response").await? else {
            return Ok(Value::Null);
        };
        if !answer.is_true().await? {
            return Ok(Value::Null);
        }
        answer.call("get", ["error"]).await
    };
    let found: Step<Value> = read.await;
    Ok(except(found)?.is_ok_and(|found| found == code))
}

/// An answer of Slack as a plain dictionary. The class of the library is no `dict`.
async fn answer(answer: &Live<'_>) -> Step<Value> {
    if answer.is_one_of(&["builtins:dict"]).await? {
        return Ok(json!(answer));
    }
    let data: Option<Value> = answer.known_field("data").await?;
    Ok(data
        .filter(|data| dict(data).is_some())
        .unwrap_or_else(|| json!({})))
}
