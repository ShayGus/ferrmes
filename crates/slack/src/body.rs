//! What a message of Slack to the bot is about.

use serde_json::{Value, json};

/// `body[name]`, or nothing when it is `null`.
fn get<'a>(body: &'a Value, name: &str) -> Option<&'a Value> {
    body.get(name).filter(|value| !value.is_null())
}

fn text<'a>(body: &'a Value, name: &str) -> Option<&'a str> {
    body.get(name)?.as_str()
}

/// The text itself, or the `id` of the thing.
pub(crate) fn id(value: &Value) -> Option<&str> {
    match value {
        Value::String(id) => Some(id),
        value => text(value, "id"),
    }
}

/// The workspace where the app is.
pub(crate) fn team(body: &Value) -> Option<&str> {
    if let Some(view) = body.get("view")
        && let Some(team) = get(view, "app_installed_team_id")
    {
        return team.as_str();
    }
    if let Some(team) = get(body, "team") {
        return id(team);
    }
    if let Some(Value::Array(all)) = body.get("authorizations")
        && let Some(first) = all.first()
    {
        return team(first);
    }
    if let Some(team) = body.get("team_id") {
        return team.as_str();
    }
    if let Some(event @ Value::Object(_)) = body.get("event") {
        return team(event);
    }
    if let Some(user @ Value::Object(_)) = body.get("user") {
        return text(user, "team_id");
    }
    text(body.get("view")?, "team_id")
}

/// The person who did it.
pub(crate) fn user(body: &Value) -> Option<&str> {
    if let Some(user) = get(body, "user") {
        return id(user);
    }
    if let Some(user) = body.get("user_id") {
        return user.as_str();
    }
    let inner = ["event", "message", "previous_message"].into_iter();
    let mut inner = inner.filter_map(|name| body.get(name).filter(|value| value.is_object()));
    user(inner.next()?)
}

pub(crate) fn kind(body: &Value) -> Option<&str> {
    text(body, "type")
}

pub(crate) fn event(body: &Value) -> Option<&Value> {
    let event = body.get("event")?;
    (kind(body) == Some("event_callback") && event.get("type").is_some()).then_some(event)
}

/// The button, and the name that a listener knows it by. An old form has the name in another place.
pub(crate) fn action(body: &Value) -> Option<(&Value, &str)> {
    let first = || body.get("actions")?.get(0);
    let callback = || text(body, "callback_id");
    match kind(body)? {
        "block_actions" => {
            let action = first()?;
            Some((action, text(action, "action_id")?))
        }
        "interactive_message" => Some((first()?, callback()?)),
        "dialog_submission" | "dialog_cancellation" | "workflow_step_edit" => {
            Some((body, callback()?))
        }
        _ => None,
    }
}

/// A form that a person sent.
pub(crate) fn view(body: &Value) -> Option<(&Value, &str)> {
    let view = body.get("view")?;
    let is_sent = kind(body) == Some("view_submission");
    is_sent.then_some((view, text(view, "callback_id")?))
}

/// The parts of a message that may go into a log. The other parts can hold what a person wrote, also a secret.
pub(crate) fn for_the_log(body: &Value) -> Value {
    let part = |value: &Value, name: &str| value.get(name).cloned().unwrap_or_default();
    let mut short = json!({"type": part(body, "type")});
    let mut add = |name: &str, value: Value| {
        if let Some(short) = short.as_object_mut() {
            short.insert(name.to_owned(), value);
        }
    };
    if let Some(view) = body.get("view") {
        let callback = part(view, "callback_id");
        add(
            "view",
            json!({"type": part(view, "type"), "callback_id": callback}),
        );
    }
    match kind(body).unwrap_or_default() {
        "block_actions" => {
            if let Some(first) = body.get("actions").and_then(|all| all.get(0)) {
                add("block_id", part(first, "block_id"));
                add("action_id", part(first, "action_id"));
            }
        }
        "block_suggestion" => {
            add("block_id", part(body, "block_id"));
            add("action_id", part(body, "action_id"));
        }
        "event_callback" => {
            if let Some(event) = body.get("event") {
                let mut about = json!({"type": part(event, "type")});
                if let Some(subtype) = event.get("subtype") {
                    about["subtype"] = subtype.clone();
                }
                add("event", about);
            }
        }
        "workflow_step_edit"
        | "shortcut"
        | "message_action"
        | "interactive_message"
        | "dialog_suggestion"
        | "dialog_submission"
        | "dialog_cancellation" => {
            add("callback_id", part(body, "callback_id"));
        }
        _ => {}
    }
    if body.get("command").is_some() {
        add("command", part(body, "command"));
    }
    short
}
