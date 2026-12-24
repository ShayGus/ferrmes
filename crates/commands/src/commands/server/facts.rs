//! What a terminal asks for: the numbers of the last days, the timed jobs, and whether somebody checked the work in a
//! folder.

use serde_json::{Value, json};

use super::{
    super::step::{Step, except, log_error, new},
    Request,
};
use crate::{
    python::{parse, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Plain, Tuple, is_word},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.methods_tools:_.insights.get", |call| {
        let request = Request::of(&call)?;
        // Python says what is wrong with another kind of number.
        let days = request.params.get("days").cloned().unwrap_or(30.into());
        numbers(&request, &days, days.as_f64()?).await
    }),
    function!("tui_gateway.methods_tools:_.cron.manage", |call| {
        jobs(&Request::of(&call)?).await
    }),
    function!(
        "tui_gateway.methods_session:_.verification.status",
        |call| { checked(&Request::of(&call)?).await }
    ),
    function!("tui_gateway.methods_session:_.project.facts", |call| {
        of_project(&Request::of(&call)?).await
    }),
];

/// The most chats that count for the numbers.
const CHATS: u16 = 500;
const DAY: f64 = 86400.0;

/// How many chats and messages there were in the last days.
async fn numbers(request: &Request<'_>, days: &Value, long: f64) -> Step<Value> {
    let place = request.server("_profile_db");
    let params = [Plain(json!(request.params))];
    let place = place.open("", params, json!({})).await?;
    let work = async {
        let store = request.server("_persistence_for");
        let store = store.open("", [place.object().ok()], json!({})).await?;
        let work = match store.object() {
            Ok(all) => count(&all, long).await.map(Some),
            Err(_) => Ok(None),
        };
        store.leave(work).await
    };
    let work = work.await;
    let Some((chats, messages)) = place.leave(work).await? else {
        let no = request.server("_db_unavailable_error");
        return no
            .call_named("", [&request.id], json!({"code": 5017}))
            .await;
    };
    Ok(request.ok(json!({"days": days, "sessions": chats, "messages": messages})))
}

/// The newest chats that are young enough, and their messages.
async fn count(store: &Live<'_>, days: f64) -> Step<(usize, i64)> {
    let now: f64 = store.function("time:time", ()).await?;
    let sessions = |name: &str| format!("persistence.conversation.sessions:{name}");
    let query = new(&sessions("SessionQuery"), (), json!({}));
    let window = new(&sessions("SessionWindow"), (), json!({"limit": CHATS}));
    let read = store.other("persistence_assembly:open_long_read");
    let reader = read.open("", [store], json!({})).await?;
    let rows = async {
        let named = json!({"compact_rows": true});
        let list = reader.object()?;
        let list = list.part_of_named("sessions.list_sessions", (query, window), named);
        let parts = ["session.started_at", "session.message_count"];
        let parts = new("operator:attrgetter", parts, json!({}));
        let rows = new("builtins:map", (parts, list.await?), json!({}));
        store
            .function::<Vec<Tuple<(Option<f64>, i64)>>>("builtins:list", [rows])
            .await
    };
    let rows = rows.await;
    let rows = reader.leave(rows).await?.into_iter().map(|row| row.items);
    let young = rows.filter(|(start, _)| start.unwrap_or_default() >= now - days * DAY);
    Ok(young.fold((0, 0), |(chats, all), (_, messages)| {
        (chats + 1, all + messages)
    }))
}

/// `/cron` of a terminal. The tool of the agent does the work, in the profile of the request.
async fn jobs(request: &Request<'_>) -> Step<Value> {
    let tool = request.any.other("tools.cronjob_tools:cronjob");
    let given = |name| request.given(name);
    let or_empty = |name| given(name).unwrap_or_else(|| "".into());
    let is_on = |value: Value| new("tui_gateway.server:is_truthy_value", [value], json!({}));
    let ask = async |named: Value| {
        let answer: String = tool.call_named("", (), named).await?;
        let no_json =
            |_| HermesError::new("builtins:ValueError", "the answer of the tool is no JSON");
        parse(&answer).map_err(no_json)
    };
    let action = given("action").unwrap_or_else(|| "list".into());
    if is_word(&action, "list") {
        // A job that waits is in the list only when the request asks for it.
        let all = is_on(given("include_disabled").unwrap_or(false.into()));
        let mut answer = ask(json!({"action": "list", "include_disabled": all})).await?;
        let profile = request.text("profile");
        if let Some(answer) = answer.as_object_mut().filter(|_| !profile.is_empty()) {
            // A client can see that these are only the jobs of this profile.
            answer.insert("scoped".to_owned(), profile.into());
        }
        return Ok(request.ok(Plain(answer)));
    }
    if is_word(&action, "add") {
        let repeat = or_empty("repeat");
        let is_number =
            |text: &str| !text.is_empty() && text.chars().all(|sign| sign.is_ascii_digit());
        let repeat = Some(repeat).filter(|repeat| is_number(strip(&str_of(repeat))));
        let repeat = repeat.map(|repeat| new("builtins:int", [repeat], json!({})));
        let place = Some(request.text("deliver")).filter(|place| !place.is_empty());
        let goes_on = given("continuity").filter(|goes_on| !goes_on.is_null());
        let named = json!({
            "action": "create", "name": or_empty("name"), "schedule": or_empty("schedule"),
            "prompt": or_empty("prompt"), "repeat": repeat, "continuity": goes_on.map(is_on), "deliver": place,
        });
        return Ok(request.ok(Plain(ask(named).await?)));
    }
    if ["remove", "pause", "resume"]
        .iter()
        .any(|known| is_word(&action, known))
    {
        let named = json!({"action": action, "job_id": or_empty("name")});
        return Ok(request.ok(Plain(ask(named).await?)));
    }
    Ok(request.no(4016, format!("unknown cron action: {}", str_of(&action))))
}

/// What Hermes knows about the checks in a folder or in a chat. It never starts one.
async fn checked(request: &Request<'_>) -> Step<Value> {
    let read = request
        .any
        .other("agent.verification_evidence:verification_status");
    let chat = if request.is_set("session_id") {
        request.given("session_id")
    } else {
        request.given("session_key")
    };
    let named = json!({"session_id": chat, "cwd": request.given("cwd")});
    let found = read.call_named::<Value>("", (), named).await;
    let found = except(found)?.unwrap_or_else(|error| {
        tracing::error!("verification.status failed: {error}");
        json!({"status": "unknown", "evidence": null})
    });
    Ok(request.ok(json!({"verification": found})))
}

/// What the agent knows about the code in a folder, or `null` for a folder without code.
async fn of_project(request: &Request<'_>) -> Step<Value> {
    let read = request.any.other("agent.coding_context:project_facts_for");
    let facts = read.make("", [request.given("cwd")]).await;
    let facts = match except(facts)? {
        Ok(facts) => facts,
        Err(error) => {
            let text = "project.facts failed";
            log_error(&read, "tui_gateway.server", "error", text, &error).await?;
            None
        }
    };
    Ok(request.ok(json!({"facts": facts})))
}

#[cfg(test)]
mod tests {
    use tokio::sync::mpsc::unbounded_channel;

    use super::*;
    use crate::rules::Rules;

    /// A name that begins with `$` is a mark for Python only in a message of Rust, not in a text of a client.
    #[tokio::test]
    async fn python_gets_a_field_of_a_client_as_it_is() {
        let (sender, mut messages) = unbounded_channel();
        let rules = Rules::new(RULES, move |message| {
            sender.send(message.clone()).unwrap();
        });
        let folder = json!({"$map": [["$ref", 7]]});
        let name = "tui_gateway.methods_session:_.verification.status";
        let args = json!({"rid": 1, "params": {"cwd": folder}});
        rules.receive(&json!({"id": 1, "name": name, "args": args}).to_string());
        let call = messages.recv().await.unwrap();
        assert_eq!(call["named"]["cwd"], folder);
    }
}
