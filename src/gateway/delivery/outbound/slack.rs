//! A message to a person in Slack. Slack takes only the number of a chat, so this asks it for the chat with the person.

use serde_json::{Map, Value, json};

use super::{Result, caught, clean, is_true, shown};
use crate::gateway::{
    delivery::media::is_missing_module,
    pattern::Pattern,
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Dict, Tuple},
    },
};

const PERSON: &str = "user:";
const NAME: &str = "user_name:";

static USER: Pattern = Pattern::new(r"\s*(U[A-Z0-9]{8,})\s*", "");

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.outbound.senders:_resolve_slack_user_target",
        &[],
        |call, token: Value, chat_id: String| async {
            let any = Live::argument(call, "chat_id");
            let found = chat_of(&any, &token, chat_id).await?;
            let items = match found {
                Ok(chat) => (Some(chat), None),
                Err(error) => (None, Some(json!({ "error": error }))),
            };
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.outbound.send:_slack_dm_chat_id",
        &[],
        |call, chat_id: String| async {
            let any = Live::argument(call, "chat_id");
            let is_bare = chat_id.starts_with('U') && USER.fits(&chat_id).is_some();
            let person = if is_bare {
                format!("{PERSON}{chat_id}")
            } else {
                chat_id
            };
            if !person.starts_with(PERSON) && !person.starts_with(NAME) {
                let items = (Some(person), None::<Value>);
                return Ok(json!(Tuple { items }));
            }
            let token = any.given("pconfig").part("token").await?;
            let find = any.other("gateway.outbound.send:_resolve_slack_user_target");
            let work = find.later("", (token, person)).await?;
            any.function("gateway.outbound.send:run_async", [work])
                .await
        }
    ),
];

/// The number of the chat with a person. The inner error is a text for the user.
async fn chat_of(any: &Live<'_>, token: &Value, target: String) -> Found {
    if !target.starts_with(PERSON) && !target.starts_with(NAME) {
        return Ok(Ok(target.into()));
    }
    let class = any.other("aiohttp:ClientSession");
    match class.part("").await {
        Err(error) if is_missing_module(&error) => {
            let hint = "gateway.outbound.senders:install_hint";
            let hint: String = any.function(hint, ["messaging"]).await?;
            return Ok(Err(format!("aiohttp not installed. Run: {hint}")));
        }
        found => drop(found?),
    }
    let proxy = any.other("gateway.platforms.base:resolve_proxy_url");
    let proxy: Value = proxy.call("", ()).await?;
    let work = async {
        let ways = "gateway.platforms.base:proxy_kwargs_for_aiohttp";
        let Tuple {
            items: (Dict(mut session), Dict(request)),
        }: Tuple<(Dict, Dict)> = any.function(ways, [&proxy]).await?;
        let time = any.other("aiohttp:ClientTimeout");
        let time = time.part_of_named("", (), json!({"total": 30})).await?;
        session.insert("timeout".to_owned(), json!(time));
        let scope = class.open("", (), session.into()).await?;
        let slack = Slack {
            session: scope.object()?,
            token: shown(token),
            request,
        };
        let done = slack.find(&target).await;
        scope.leave(done).await
    };
    let error = match caught(work.await)? {
        Ok(found) => return Ok(found),
        Err(error) => error,
    };
    // The error of a wrong proxy address has the password of the proxy in it.
    let describe = "gateway.platforms.base:describe_proxy_error";
    let text: Value = any.function(describe, (json!(error), proxy)).await?;
    let text = if is_true(&text) {
        shown(&text)
    } else {
        error.text()
    };
    let text = format!("Slack DM resolution failed: {text}");
    Ok(Err(clean(any, &text).await?))
}

struct Slack<'a> {
    session: Live<'a>,
    token: String,
    /// More settings of each request, such as the proxy.
    request: Map<String, Value>,
}

type Found = Result<std::result::Result<Value, String>>;

impl Slack<'_> {
    async fn ask(&self, method: &str, content: Value) -> Result<Map<String, Value>> {
        let mut named = self.request.clone();
        let token = format!("Bearer {}", self.token);
        let headers = json!({"Authorization": token, "Content-Type": "application/json"});
        named.insert("headers".to_owned(), headers);
        named.insert("json".to_owned(), content);
        let address = format!("https://slack.com/api/{method}");
        let scope = self.session.open("post", [address], named.into()).await?;
        let done = scope.object()?.call::<Dict>("json", ()).await;
        scope.leave(done).await.map(|answer| answer.0)
    }

    async fn find(&self, target: &str) -> Found {
        let person = match target.strip_prefix(NAME) {
            Some(name) => match self.person(name).await? {
                Ok(person) => person,
                Err(text) => return self.no(text).await,
            },
            None => target.trim_start_matches(PERSON).to_owned(),
        };
        let answer = self.ask("conversations.open", json!({ "users": person }));
        let answer = answer.await?;
        if !answer.get("ok").is_some_and(is_true) {
            let error = error_in(&answer);
            let text = format!(
                "Slack conversations.open error: {error}. Check bot permissions (im:write)."
            );
            return self.no(text).await;
        }
        let chat = answer.get("channel").and_then(|chat| chat.get("id"));
        if let Some(chat) = chat.filter(|chat| is_true(chat)) {
            return Ok(Ok(chat.clone()));
        }
        let text = "Slack conversations.open did not return a DM channel ID";
        self.no(text.to_owned()).await
    }

    async fn no(&self, text: String) -> Found {
        Ok(Err(clean(&self.session, &text).await?))
    }

    /// The number of the person with this short name. The full names change, and two people can have the same one.
    async fn person(&self, name: &str) -> Result<std::result::Result<String, String>> {
        let wanted = strip(name).trim_start_matches('@').to_lowercase();
        let mut found = Vec::new();
        let mut page = json!({"limit": 200});
        for _ in 0..20 {
            let answer = self.ask("users.list", page).await?;
            if !answer.get("ok").is_some_and(is_true) {
                return Ok(Err(format!(
                    "Slack users.list error: {}",
                    error_in(&answer)
                )));
            }
            let people = answer.get("members").and_then(Value::as_array);
            for person in people.into_iter().flatten() {
                let is = |name: &str| person.get(name).is_some_and(is_true);
                let handle = person.get("name").map_or_else(String::new, shown);
                if !is("deleted") && !is("is_bot") && strip(&handle).to_lowercase() == wanted {
                    found.push(person.get("id").cloned().unwrap_or_default());
                }
            }
            let next = answer.get("response_metadata");
            let next = next.and_then(|next| next.get("next_cursor"));
            let Some(next) = next.filter(|next| is_true(next)) else {
                break;
            };
            page = json!({"limit": 200, "cursor": next});
        }
        Ok(match found.as_slice() {
            [] => Err(format!("Could not resolve Slack user '@{name}'.")),
            [person] => Ok(shown(person)),
            _ => Err(format!(
                "Slack user '@{name}' matched multiple Slack users. Use a Slack user ID instead."
            )),
        })
    }
}

fn error_in(answer: &Map<String, Value>) -> String {
    let error = answer.get("error");
    error.map_or_else(|| "unknown".to_owned(), shown)
}
