//! The summary of a meeting for Teams.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use crate::gateway::{
    apps::{
        text::{escape_html, text_of},
        things::{fields, say},
    },
    commands::{
        function,
        loose::Items,
        step::{Step, new},
    },
    python::{is_true, str_of, strip},
    rules::{HermesError, Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain(
        "plugins.platforms.teams.summary_writer:_parse_bool",
        &[],
        |call| Some(is_on(&call.get("value")?, call.get("default")?).into()),
    ),
    function!(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter.write_summary",
        |call| { write(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter._resolve_delivery_config",
        |call| { settings(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter._write_summary_via_incoming_webhook",
        |call| { by_address(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter._write_summary_via_graph",
        |call| { by_graph(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter._build_graph_client",
        |call| { graph(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter._render_summary_markdown",
        |call| { as_markdown(&Live::argument(&call, "payload")).await }
    ),
    function!(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter._render_summary_html",
        |call| { as_html(&Live::argument(&call, "payload")).await }
    ),
    function!(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter._title",
        |call| { title(&Live::argument(&call, "payload")).await }
    ),
    Rule::plain(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter._text",
        &[],
        |call| {
            let default: String = call.get("default")?;
            Some(text_or(&call.get("value")?, default).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.teams.summary_writer:TeamsSummaryWriter._bullet_lines",
        &[],
        |call| {
            let values: Option<Items<Value>> = call.get("values")?;
            let values = values.map(Items::into_vec).unwrap_or_default();
            Some(json!(bullets(&values)).into())
        },
    ),
];

const FILE: &str = "plugins.platforms.teams.summary_writer:";
/// The lists of a summary.
const LISTS: [&str; 3] = ["key_decisions", "action_items", "risks"];

fn is_on(value: &Value, default: bool) -> bool {
    match value {
        Value::Bool(value) => *value,
        Value::String(value) => match strip(value).to_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        _ => default,
    }
}

/// `str(value or "").strip()`.
fn word(value: Option<&Value>) -> String {
    let value = value.filter(|value| is_true(value));
    value.map_or_default(|value| strip(&str_of(value)).to_owned())
}

fn wrong_setting(text: &str) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

/// Sends the summary, unless it went out before.
async fn write(me: &Live<'_>) -> Step<Value> {
    // The settings can have a key in them, so they stay in Python.
    let settings = me
        .part_of("_resolve_delivery_config", [me.given("config")])
        .await?;
    let read = async |name: &str| settings.call::<Value>("get", [name]).await;
    let has = async |name: &str| match settings.make("get", [name]).await? {
        Some(value) => value.is_true().await,
        None => Ok(false),
    };
    if let Some(old) = me.given_or_none("existing_record")
        && old.is_true().await?
        && !is_on(&read("force_resend").await?, false)
    {
        let copy = me.other("builtins:dict").part_of("", [old]).await?;
        return Ok(json!(copy));
    }
    let mode = match read("delivery_mode").await? {
        mode if is_true(&mode) => mode,
        _ => read("mode").await?,
    };
    let mut mode = word(Some(&mode)).to_lowercase();
    if mode.is_empty() {
        if has("incoming_webhook_url").await? {
            "incoming_webhook".clone_into(&mut mode);
        } else if has("chat_id").await? || has("team_id").await? && has("channel_id").await? {
            "graph".clone_into(&mut mode);
        }
    }
    let method = match mode.as_str() {
        "incoming_webhook" => "_write_summary_via_incoming_webhook",
        "graph" => "_write_summary_via_graph",
        _ => {
            return Err(wrong_setting(
                "Teams delivery_mode must be 'incoming_webhook' or 'graph'.",
            ));
        }
    };
    let done = me.part_of(method, (me.given("payload"), settings)).await?;
    Ok(json!(done))
}

/// Where the summary goes. The call wins over the settings of the bot, and those win over the variables.
async fn settings(me: &Live<'_>) -> Step<Value> {
    let all = me.other("builtins:dict").part_of("", ()).await?;
    let is_set = async |value: &Option<Live<'_>>| match value {
        Some(value) => value.is_true().await,
        None => Ok(false),
    };
    if let Some(app) = me.child("_platform_config").await? {
        let extra = app.child("extra").await?;
        if is_set(&extra).await? {
            all.call::<IgnoredAny>("update", [extra]).await?;
        }
        let key = app.child("token").await?;
        if is_set(&key).await? {
            all.call::<IgnoredAny>("setdefault", ("access_token", key))
                .await?;
        }
        if let Some(home) = app.child("home_channel").await?
            && home.is_true().await?
        {
            let chat: Value = home.field("chat_id").await?;
            all.call::<IgnoredAny>("setdefault", ("channel_id", chat))
                .await?;
        }
    }
    let own = me.given_or_none("config");
    if is_set(&own).await? {
        all.call::<IgnoredAny>("update", [own]).await?;
    }
    let names = [
        ("delivery_mode", "TEAMS_DELIVERY_MODE"),
        ("incoming_webhook_url", "TEAMS_INCOMING_WEBHOOK_URL"),
        ("access_token", "TEAMS_GRAPH_ACCESS_TOKEN"),
        ("team_id", "TEAMS_TEAM_ID"),
        ("channel_id", "TEAMS_CHANNEL_ID"),
        ("chat_id", "TEAMS_CHAT_ID"),
    ];
    for (key, variable) in names {
        let read = if key == "access_token" {
            "_get_scoped_secret"
        } else {
            "os.getenv"
        };
        let value = me.other(&format!("{FILE}{read}"));
        let value = value.make("", (variable, "")).await?;
        if is_set(&value).await? && !is_set(&all.make("get", [key]).await?).await? {
            all.put("", key, value).await?;
        }
    }
    Ok(json!(all))
}

/// Sends the summary to an address that a channel of Teams gives.
async fn by_address(me: &Live<'_>) -> Step<Value> {
    let address: Value = me
        .given("config")
        .call("get", ["incoming_webhook_url"])
        .await?;
    let address = word(Some(&address));
    if address.is_empty() {
        return Err(wrong_setting(
            "TEAMS_INCOMING_WEBHOOK_URL is required for incoming_webhook mode.",
        ));
    }
    let text: String = me
        .call("_render_summary_markdown", [me.given("payload")])
        .await?;
    let named = json!({"timeout": 20.0, "transport": me.given("self._transport")});
    let client = me
        .other(&format!("{FILE}httpx.AsyncClient"))
        .open("", (), named)
        .await?;
    let work = async {
        let named = json!({"json": {"text": text}});
        let answer = client
            .object()?
            .part_of_named("post", [&address], named)
            .await?;
        answer.call::<IgnoredAny>("raise_for_status", ()).await?;
        answer.field::<Value>("status_code").await
    };
    let done = work.await;
    let status = client.leave(done).await?;
    Ok(json!({
        "delivery_mode": "incoming_webhook", "webhook_url": address, "status_code": status, "delivered": true,
    }))
}

/// Sends the summary to a chat or to a channel, with the service `Graph` of Microsoft.
async fn by_graph(me: &Live<'_>) -> Step<Value> {
    let settings = me.given("config");
    let client = me.part_of("_build_graph_client", [&settings]).await?;
    let read = async |name: &str| {
        let value: Value = settings.call("get", [name]).await?;
        Step::Ok(word(Some(&value)))
    };
    let quote = async |text: &str| {
        me.other(&format!("{FILE}quote"))
            .call_named::<String>("", [text], json!({"safe": ""}))
            .await
    };
    let chat = read("chat_id").await?;
    let mut done = json!({"delivery_mode": "graph"});
    let path = if chat.is_empty() {
        let (team, channel) = (read("team_id").await?, read("channel_id").await?);
        if team.is_empty() || channel.is_empty() {
            return Err(wrong_setting(
                "Graph delivery mode requires chat_id, or both team_id and channel_id.",
            ));
        }
        let path = format!(
            "/teams/{}/channels/{}/messages",
            quote(&team).await?,
            quote(&channel).await?
        );
        done["target_type"] = "channel".into();
        done["team_id"] = team.into();
        done["channel_id"] = channel.into();
        path
    } else {
        let path = format!("/chats/{}/messages", quote(&chat).await?);
        done["target_type"] = "chat".into();
        done["chat_id"] = chat.into();
        path
    };
    let text: String = me
        .call("_render_summary_html", [me.given("payload")])
        .await?;
    let named = json!({"json_body": {"body": {"contentType": "html", "content": text}}});
    let answer: Option<Map<String, Value>> = client.call_named("post_json", [path], named).await?;
    let answer = answer.unwrap_or_default();
    done["message_id"] = answer.get("id").cloned().unwrap_or_default();
    done["web_url"] = answer.get("webUrl").cloned().unwrap_or_default();
    Ok(done)
}

/// The connection to `Graph`. The key for it stays in Python.
async fn graph(me: &Live<'_>) -> Step<Value> {
    if let Some(client) = me.child("_graph_client").await? {
        return Ok(json!(client));
    }
    let Some(make) = me.child("_graph_client_factory").await? else {
        return Err(wrong_setting(
            "Graph delivery mode needs a Microsoft Graph client: install the teams-pipeline plugin, or use delivery_mode: incoming_webhook.",
        ));
    };
    let key = me.given("config").make("get", ["access_token"]).await?;
    let key = match key {
        Some(key) if key.is_true().await? => {
            let key = me.other("builtins:str").part_of("", [key]).await?;
            json!(key.part_of("strip", ()).await?)
        }
        _ => "".into(),
    };
    Ok(json!(make.make("", [key]).await?))
}

fn text_or(value: &Value, default: String) -> String {
    match word(Some(value)) {
        text if text.is_empty() => default,
        text => text,
    }
}

fn bullets(values: &[Value]) -> Vec<String> {
    let lines: Vec<_> = values
        .iter()
        .map(str_of)
        .filter(|value| !strip(value).is_empty())
        .map(|value| format!("- {}", strip(&value)))
        .collect();
    if lines.is_empty() {
        vec!["- None".to_owned()]
    } else {
        lines
    }
}

async fn title(payload: &Live<'_>) -> Step<String> {
    let title = text_of(fields(payload, &["title"]).await?.first());
    if !title.is_empty() {
        return Ok(title);
    }
    let id = match payload.child("meeting_ref").await? {
        Some(meeting) if meeting.is_true().await? => {
            fields(&meeting, &["meeting_id"]).await?.swap_remove(0)
        }
        _ => Value::Null,
    };
    let id = if is_true(&id) {
        id
    } else {
        let key = "platform.teams.summary.title_fallback";
        say(payload, key, json!({})).await?.into()
    };
    let named = json!({"meeting_id": id});
    say(payload, "platform.teams.summary.title", named).await
}

/// The text of the summary and its lists.
async fn content(payload: &Live<'_>) -> Step<(String, Vec<(String, Vec<Value>)>)> {
    let known = fields(payload, &["summary"]).await?;
    let empty = say(payload, "platform.teams.summary.empty", json!({})).await?;
    let mut lists = Vec::new();
    for name in LISTS {
        let values = match payload.child(name).await? {
            Some(values) if values.is_true().await? => {
                let texts = new(
                    "builtins:map",
                    (payload.other("builtins:str"), values),
                    json!({}),
                );
                payload.function("builtins:list", [texts]).await?
            }
            _ => Vec::new(),
        };
        let key = format!("platform.teams.summary.{name}");
        lists.push((say(payload, &key, json!({})).await?, values));
    }
    Ok((text_or(&known[0], empty), lists))
}

async fn as_markdown(payload: &Live<'_>) -> Step<String> {
    let (summary, lists) = content(payload).await?;
    let named = json!({"summary": summary});
    let line = say(payload, "platform.teams.summary.summary_line", named).await?;
    let mut lines = vec![
        format!("**{}**", title(payload).await?),
        String::new(),
        line,
    ];
    for (heading, values) in lists {
        lines.push(String::new());
        lines.push(format!("{heading}:"));
        lines.extend(bullets(&values));
    }
    Ok(lines.join("\n"))
}

async fn as_html(payload: &Live<'_>) -> Step<String> {
    let (summary, lists) = content(payload).await?;
    let heading = say(payload, "platform.teams.summary.heading", json!({})).await?;
    let mut text = format!(
        "<h2>{}</h2><h3>{}</h3><p>{}</p>",
        escape_html(&title(payload).await?),
        escape_html(&heading),
        escape_html(&summary)
    );
    for (heading, values) in lists {
        text.push_str(&format!("<h3>{}</h3>", escape_html(&heading)));
        let entries: String = values
            .iter()
            .map(str_of)
            .filter(|value| !strip(value).is_empty())
            .map(|value| format!("<li>{}</li>", escape_html(&value)))
            .collect();
        if entries.is_empty() {
            let none = say(payload, "platform.teams.summary.none_item", json!({})).await?;
            text.push_str(&format!("<p>{}</p>", escape_html(&none)));
        } else {
            text.push_str(&format!("<ul>{entries}</ul>"));
        }
    }
    Ok(text)
}
