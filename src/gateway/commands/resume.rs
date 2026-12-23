//! `/resume`: lists the chats of the person, or goes on with one of them.

use serde_json::{Map, Value, json};

use super::{
    command::{Place, Step, args},
    loose::is_true,
    origin::{Row, SHARING, Sharing, Source},
    quoting,
};
use crate::gateway::rules::{
    Answer, Call, HermesError, Rule,
    live::Live,
    values::{Record, Tuple},
};

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_resume_command",
        SHARING,
        |call| {
            Box::pin(
                async move { Some(Answer::result(resume(&call, Place::of_event(&call)?).await)) },
            )
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._resume_listing_reply",
        SHARING,
        |call| {
            Box::pin(async move {
                let wanted = Wanted::argument(&call)?;
                let key = call.get("session_key")?;
                let place = Place::of_source(&call)?;
                Some(Answer::result(
                    list(Sharing::of(&call), &place, &key, &wanted).await,
                ))
            })
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._resume_listing_rows",
        SHARING,
        |call| {
            Box::pin(async move {
                let wanted = Wanted::argument(&call)?;
                let key = call.get("session_key")?;
                let place = Place::of_source(&call)?;
                match rows(Sharing::of(&call), &place, &key, &wanted).await {
                    Ok(found) => Answer::of(&Tuple {
                        items: (found.rows, found.has_other_places, found.notice),
                    }),
                    Err(error) => Some(Answer::raises(error)),
                }
            })
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._resolve_resume_target",
        SHARING,
        |call| {
            Box::pin(async move {
                let wanted = Wanted {
                    has_all: call.get("allow_all")?,
                    has_unnamed: call.get("include_unnamed")?,
                    search: None,
                };
                let (key, name) = (call.get("session_key")?, call.get("name")?);
                let place = Place::of_source(&call)?;
                match find(Sharing::of(&call), &place, &key, name, &wanted).await {
                    Ok(Ok((id, name))) => Answer::of(&Tuple { items: (id, name) }),
                    Ok(Err(answer)) => Some(answer.into()),
                    Err(error) => Some(Answer::raises(error)),
                }
            })
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._resume_access_denied_reply",
        SHARING,
        |call| {
            Box::pin(async move {
                let (id, name): (Value, String) = (call.get("target_id")?, call.get("name")?);
                let (all, cross) = (call.get("allow_all")?, call.get("allow_cross_room")?);
                let place = Place::of_source(&call)?;
                let refusal = refusal(Sharing::of(&call), &place, &id, &name, all, cross);
                Some(Answer::result(refusal.await))
            })
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._resume_target_allowed",
        SHARING,
        |call| {
            Box::pin(async move {
                let id: Value = call.get("target_id")?;
                let can_override = call.get("allow_override")?;
                let place = Place::of_source(&call)?;
                let allowed = is_allowed(Sharing::of(&call), &place, &id, can_override);
                Some(Answer::result(allowed.await))
            })
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._resume_row_visible",
        SHARING,
        |call| {
            Box::pin(async move {
                let row: Map<String, Value> = call.get("row")?;
                let has_all = call.get("allow_all")?;
                let place = Place::of_source(&call)?;
                let visible = is_visible(Sharing::of(&call), &place, &row, has_all);
                Some(Answer::result(visible.await))
            })
        },
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._resume_caller_is_admin",
        &[],
        |call| Box::pin(async move { Some(is_admin(&Place::of_source(&call)?).await.into()) }),
    ),
    Rule::flow(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._gateway_session_origin_for_id",
        &[],
        |call| {
            Box::pin(async move {
                let id = call.get("session_id")?;
                match origin(&Live::argument(&call, "self"), &id).await {
                    Ok(origin) => Answer::of(&origin),
                    Err(error) => Some(Answer::raises(error)),
                }
            })
        },
    ),
    Rule::plain(
        "gateway.slash_commands_session:_parse_resume_args",
        &[],
        |call| {
            let raw: String = call.get("raw")?;
            match Request::read(&raw) {
                Ok(request) => Answer::of(&Tuple {
                    items: (
                        request.wanted.has_all,
                        request.wanted.has_unnamed,
                        request.has_other_rooms,
                        request.name,
                        request.wanted.search,
                    ),
                }),
                Err(error) => Some(Answer::raises(error)),
            }
        },
    ),
];

/// How many chats a list shows.
const SHOWN: usize = 10;
/// How many chats come from the database for a search. Some of them can belong to another person.
const SEARCHED: usize = 50;

/// Which chats a list has.
struct Wanted {
    /// Also the chats of other apps and people. Only an admin gets them.
    has_all: bool,
    has_unnamed: bool,
    /// Only the chats with this text. An empty one is a search for nothing.
    search: Option<String>,
}

impl Wanted {
    fn argument(call: &Call) -> Option<Self> {
        Some(Self {
            has_all: call.get("allow_all")?,
            has_unnamed: call.get("include_unnamed")?,
            search: call.get("search_query")?,
        })
    }
}

/// The words after `/resume`.
struct Request {
    wanted: Wanted,
    /// A chat of another Matrix room is allowed.
    has_other_rooms: bool,
    /// The number, the id or the title of a chat. Without one, the person wants the list.
    name: String,
}

impl Request {
    fn read(raw: &str) -> Result<Self, HermesError> {
        let words = quoting::split(raw)
            .map_err(|problem| HermesError::new("builtins:ValueError", problem.to_string()))?;
        let has = |flag: &str| words.iter().any(|word| word == flag);
        let words: Vec<&str> = words
            .iter()
            .map(String::as_str)
            .filter(|word| !["--all", "--cross-room"].contains(word))
            .collect();
        let mut wanted = Wanted {
            has_all: has("--all"),
            has_unnamed: false,
            search: None,
        };
        // The first word that is no flag begins the name, because a title can hold the words of the flags.
        let mut rest = words.as_slice();
        while let [word, after @ ..] = rest {
            match word.trim().to_lowercase().as_str() {
                "list" | "ls" | "browse" => {}
                "all" | "--all" => wanted.has_all = true,
                "full" | "--full" => wanted.has_unnamed = true,
                "search" | "find" => {
                    wanted.search = Some(after.join(" ").trim().to_owned());
                    rest = &[];
                    break;
                }
                _ => break,
            }
            rest = after;
        }
        let name = rest.join(" ");
        let name = name.trim();
        // A person can copy the signs around the name from the help.
        let plain = [("<", ">"), ("[", "]"), ("\"", "\""), ("'", "'")]
            .into_iter()
            .find_map(|(begin, end)| name.strip_prefix(begin)?.strip_suffix(end));
        Ok(Self {
            wanted,
            has_other_rooms: has("--cross-room"),
            name: plain.map_or(name, str::trim).to_owned(),
        })
    }
}

/// Two rules of this file, called by way of Python: the tests of Hermes replace them.
impl<'a> Place<'a> {
    async fn is_admin(&self) -> Step<bool> {
        let answer = self.ask("_resume_caller_is_admin", json!([self.source]));
        Ok(is_true(&answer.await?))
    }

    async fn origin_of(&self, id: &Value) -> Step<Option<Live<'a>>> {
        self.gateway
            .make("_gateway_session_origin_for_id", json!([id]), json!({}))
            .await
    }
}

async fn resume(call: &Call, place: Place<'_>) -> Step<String> {
    let Some(store) = place.gateway.child("persistence").await? else {
        return place.no_database().await;
    };
    let request = match Request::read(&args(call).await?) {
        Ok(request) => request,
        Err(error) => {
            return place
                .text("gateway.resume.parse_error", json!({"error": error}))
                .await;
        }
    };
    let Request { wanted, name, .. } = &request;
    if wanted.search.as_deref() == Some("") {
        return place.text("gateway.sessions.usage_search", json!({})).await;
    }
    let place = place.normal().await?;
    let key = place.chat_key().await?;
    let sharing = Sharing::of(call);
    if name.is_empty() {
        return match list(sharing, &place, &key, wanted).await {
            Ok(list) => Ok(list),
            Err(error) => {
                tracing::debug!(%error, "/resume could not list the chats");
                place
                    .text("gateway.resume.list_failed", json!({"error": error}))
                    .await
            }
        };
    }
    let (id, name) = match find(sharing, &place, &key, name.clone(), wanted).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    // A chat of the command line goes on from its newest part, also when the title is that of an older part.
    let head = place
        .gateway
        .other("gateway.session_route_recovery:conversation_head")
        .make("", json!([place.gateway, id]), json!({}))
        .await?;
    let head = head.ok_or_else(|| problem("the chat has no newest part"))?;
    let authority = head.item(0).await?;
    let [local_owner, newest]: [Value; 2] = [head.value(1).await?, head.value(2).await?];
    let id = if local_owner.is_null() { id } else { newest };
    let refusal = refusal(
        sharing,
        &place,
        &id,
        &name,
        wanted.has_all,
        request.has_other_rooms,
    );
    if let Some(answer) = refusal.await? {
        return Ok(answer);
    }
    let old = place.chat().await?;
    if old.id == id {
        return place
            .text("gateway.resume.already_on", json!({"name": name}))
            .await;
    }
    let conflict: Option<String> = place
        .ask("_telegram_topic_switch_conflict", json!([place.source, id]))
        .await?;
    if let Some(answer) = conflict {
        return Ok(answer);
    }
    place
        .ask::<Value>("_release_running_agent_state", json!([key]))
        .await?;
    let new = match switch(&place, &key, &id, &old.entry).await? {
        Ok(new) => new,
        Err(answer) => return Ok(answer),
    };
    // The waiting messages belong to the old chat, and the end of the change forgets them.
    let left = waiting_messages(&place.gateway, &old.id).await?;
    if let Some(authority) = authority.filter(|_| !local_owner.is_null()) {
        // The desktop app can still show the chat, and it follows.
        let owner: Value = authority
            .call("logical_owner", json!([id]), json!({}))
            .await?;
        place
            .function::<Value>(
                "gateway.session_route_recovery:follow_hand_off",
                json!([authority, place.source, key, owner, local_owner]),
            )
            .await?;
    }
    forget(&place, &key, &old.id).await?;
    let title: Option<String> = store
        .call("aio.sessions.get_title", json!([id]), json!({}))
        .await?;
    let title = title.filter(|title| !title.is_empty()).unwrap_or(name);
    place
        .ask::<Value>(
            "_rename_telegram_topic_after_switch",
            json!([place.source, new, title]),
        )
        .await?;
    let answer = went_on(&place, &id, &title, request.has_other_rooms).await?;
    Ok(answer + &left_behind(&place, left, &old.id).await?)
}

/// The line about the messages that wait in the old chat. It is empty when there are none.
async fn left_behind(place: &Place<'_>, count: u64, old: &Value) -> Step<String> {
    if count == 0 {
        return Ok(String::new());
    }
    let values = json!({
        "count": count, "session_id": old, "discard": place.from.discard_command(),
    });
    place.text("gateway.reset.paused_left", values).await
}

/// Drops what belongs to the old chat of the place: its model, its permissions and its waiting messages.
async fn forget(place: &Place<'_>, key: &Value, old: &Value) -> Step<()> {
    place
        .gateway
        .call::<Value>(
            "_clear_conversation_scope",
            json!([key]),
            json!({"reason": "resume"}),
        )
        .await?;
    let stop_hooks = place.gateway.other("agent.shell_hooks:cancel_session");
    let old_id = Tuple {
        items: [old.clone()],
    };
    place.off_loop::<Value>(json!([stop_hooks, old_id])).await?;
    // The place keeps the model of `/model` in the database too.
    place
        .ask::<Value>("async_session_store.set_model_override", json!([key, null]))
        .await?;
    // The agent in memory would write into the old chat.
    place
        .ask::<Value>("_evict_cached_agent", json!([key]))
        .await
        .map(drop)
}

/// The answer after a change to the chat `id`: its title and the number of the messages of the person.
async fn went_on(
    place: &Place<'_>,
    id: &Value,
    title: &str,
    has_other_rooms: bool,
) -> Step<String> {
    let messages: Step<Option<Vec<Map<String, Value>>>> = place
        .ask("async_session_store.load_transcript", json!([id]))
        .await;
    let messages = match messages {
        Ok(messages) => messages.unwrap_or_default(),
        Err(error) if error.is("gateway.session_transcript:TranscriptReadError") => {
            let answer = place
                .text("gateway.resume.resumed_no_count", json!({"title": title}))
                .await?;
            let problem = place
                .text("gateway.shared.history_unreadable", json!({}))
                .await?;
            return Ok(answer + "\n" + &problem);
        }
        Err(error) => return Err(error),
    };
    let is_of_person = |message: &&Map<_, _>| message.get("role") == Some(&"user".into());
    let count = messages.iter().filter(is_of_person).count();
    if place.from.app() == "matrix" && has_other_rooms {
        let part = match count {
            0 => String::new(),
            1 => {
                place
                    .text("gateway.resume.msg_count_one", json!({"count": count}))
                    .await?
            }
            _ => {
                place
                    .text("gateway.resume.msg_count_other", json!({"count": count}))
                    .await?
            }
        };
        let values = json!({"title": title, "room": place.from.room(), "msg_part": part});
        return place
            .text("gateway.resume.matrix_cross_room_success", values)
            .await;
    }
    let (key, values) = match count {
        0 => ("gateway.resume.resumed_no_count", json!({"title": title})),
        1 => (
            "gateway.resume.resumed_one",
            json!({"title": title, "count": count}),
        ),
        _ => (
            "gateway.resume.resumed_many",
            json!({"title": title, "count": count}),
        ),
    };
    place.text(key, values).await
}

/// Lets the place go on with another chat. Returns the new entry, or the answer that says why it does not work.
async fn switch<'a>(
    place: &Place<'a>,
    key: &Value,
    id: &Value,
    old: &Live<'a>,
) -> Step<Result<Live<'a>, String>> {
    // Between the two changes, the topic of Telegram must not go back to the old chat.
    let change = place
        .gateway
        .enter(
            "_telegram_topic_publication",
            json!([place.source]),
            json!({}),
        )
        .await?;
    let new = place
        .gateway
        .make(
            "async_session_store.switch_session",
            json!([key, id]),
            json!({"preserve_prompt_pin": false}),
        )
        .await?;
    let Some(new) = new else {
        change.leave().await?;
        let answer = place.text("gateway.resume.switch_failed", json!({}));
        return Ok(Err(answer.await?));
    };
    let followed: Step<Value> = place
        .gateway
        .call(
            "_follow_telegram_topic_switch",
            json!([place.source, new]),
            json!({"reason": "resume-command", "departed": old}),
        )
        .await;
    match followed {
        Err(error) if error.is("gateway.run_topics:TopicLinkedElsewhere") => {
            change.leave().await?;
            Ok(Err(error.text()))
        }
        Err(error) => Err(error),
        Ok(_) => {
            change.leave().await?;
            Ok(Ok(new))
        }
    }
}

/// The number of messages that wait behind an answer that a restart cut, in the chat that the person left.
async fn waiting_messages(gateway: &Live<'_>, id: &Value) -> Step<u64> {
    gateway
        .other("gateway.slash_commands_session:paused_followers")
        .call("", json!([gateway, id]), json!({}))
        .await
}

/// The list of the chats, with numbers for `/resume NUMBER`.
async fn list(sharing: Sharing, place: &Place<'_>, key: &Value, wanted: &Wanted) -> Step<String> {
    let mut found = rows(sharing, place, key, wanted).await?;
    if place.from.app() == "matrix" {
        let has_filter = wanted.has_all || wanted.has_unnamed || wanted.is_search();
        if found.rows.is_empty() && !has_filter {
            return place
                .text("gateway.resume.matrix_no_named_sessions", json!({}))
                .await;
        }
        if found.has_other_places {
            for row in &mut found.rows {
                if let Some(origin) = place.origin_of(&id_of(row)).await? {
                    let origin = source(&origin).await?.unwrap_or_default();
                    let title = row.get("title").and_then(Value::as_str);
                    let title = title.filter(|title| !title.is_empty()).unwrap_or("—");
                    let title = format!("{title} — {}", origin.room().unwrap_or("None"));
                    row.insert("title".to_owned(), title.into());
                }
            }
        }
    }
    let title = match &wanted.search {
        Some(words) if !words.is_empty() => {
            let values = json!({"query": words});
            place
                .text("gateway.sessions.title_matching", values)
                .await?
        }
        _ if wanted.has_unnamed => place.text("gateway.sessions.title_all", json!({})).await?,
        _ => {
            place
                .text("gateway.sessions.title_named", json!({}))
                .await?
        }
    };
    let mut command = "/resume".to_owned();
    for (word, is_on) in [(" all", wanted.has_all), (" full", wanted.has_unnamed)] {
        if is_on {
            command += word;
        }
    }
    place
        .gateway
        .other("hermes_cli.session_listing:format_gateway_session_listing")
        .call(
            "",
            json!([found.rows]),
            json!({
                "include_source": found.has_other_places, "title": title, "notice": found.notice,
                "resume_command": (!wanted.is_search()).then_some(command),
            }),
        )
        .await
}

impl Wanted {
    fn is_search(&self) -> bool {
        self.search
            .as_deref()
            .is_some_and(|words| !words.is_empty())
    }
}

/// The chats of a list.
struct Found {
    rows: Vec<Map<String, Value>>,
    /// The list has chats of all apps and people.
    has_other_places: bool,
    /// Why the list has fewer chats than the person wanted.
    notice: Option<String>,
}

/// The chats of this place, the one with the last message first. The chat of now is one of them, with a mark.
async fn rows(sharing: Sharing, place: &Place<'_>, key: &Value, wanted: &Wanted) -> Step<Found> {
    let store = place.gateway.child("persistence").await?;
    let has_other_places = wanted.has_all && place.is_admin().await?;
    let notice = if wanted.has_all && !has_other_places {
        let notice = place.text("gateway.sessions.all_requires_admin", json!({}));
        Some(notice.await?)
    } else {
        None
    };
    let current = place.chat().await?.id;
    let read = place
        .gateway
        .other("hermes_cli.session_listing:query_session_listing");
    let app = place.from.platform.as_ref().map(|app| &app.value);
    let mut rows: Vec<Map<String, Value>> = place
        .gateway
        .other("asyncio:to_thread")
        .call(
            "",
            json!([read, store]),
            json!({
                "persistence": store, "source": app,
                "session_key": if has_other_places { &Value::Null } else { key },
                "current_session_id": current, "include_current_session": true,
                "include_all_sources": has_other_places, "include_unnamed": wanted.has_unnamed,
                "search_query": wanted.search, "order_by_last_active": true,
                "limit": if wanted.is_search() { SEARCHED } else { SHOWN },
                // Timed jobs make many chats. They have a list of their own.
                "exclude_sources": ["tool", "cron"],
            }),
        )
        .await?;
    if !has_other_places {
        let mut own = Vec::with_capacity(rows.len());
        for row in rows {
            if is_visible(sharing, place, &row, false).await? {
                own.push(row);
            }
        }
        rows = own;
    }
    rows.truncate(SHOWN);
    Ok(Found {
        rows,
        has_other_places,
        notice,
    })
}

/// The chat with a number of the list, an id or a title. The other result is the answer that says that there is none.
async fn find(
    sharing: Sharing,
    place: &Place<'_>,
    key: &Value,
    name: String,
    wanted: &Wanted,
) -> Step<Result<(Value, String), String>> {
    let store = place.gateway.child("persistence").await?;
    let store = store.ok_or_else(|| problem("the gateway has no database"))?;
    let (id, name) = if !name.is_empty() && name.chars().all(|digit| digit.is_ascii_digit()) {
        let all = Wanted {
            search: None,
            ..*wanted
        };
        let found = match rows(sharing, place, key, &all).await {
            Ok(found) => found.rows,
            Err(error) => {
                tracing::debug!(%error, "/resume could not list the chats for a number");
                let answer = place.text("gateway.resume.list_failed", json!({"error": error}));
                return Ok(Err(answer.await?));
            }
        };
        let is_other = |row: &&Map<_, _>| !row.get("is_current_session").is_some_and(is_true);
        let number: usize = name.parse().unwrap_or(usize::MAX);
        let row = number
            .checked_sub(1)
            .and_then(|index| found.iter().filter(is_other).nth(index));
        let Some(row) = row else {
            let answer = place.text("gateway.resume.out_of_range", json!({"index": number}));
            return Ok(Err(answer.await?));
        };
        let known = |field| row.get(field).filter(|value| is_true(value));
        let id = row.get("id").cloned().unwrap_or_default();
        let title = known("title").or(known("id")).and_then(Value::as_str);
        (id, title.map_or(name, str::to_owned))
    } else {
        let chat = store
            .make("aio.sessions.get", json!([name]), json!({}))
            .await?;
        let id: Value = match chat {
            Some(chat) => chat.field("session_id").await?,
            None => {
                store
                    .call("aio.sessions.resolve_by_title", json!([name]), json!({}))
                    .await?
            }
        };
        (id, name)
    };
    if !is_true(&id) {
        let answer = place.text("gateway.resume.not_found", json!({"name": name}));
        return Ok(Err(answer.await?));
    }
    // A long chat has more than one part. The person wants to go on with the last one.
    let last: Step<Value> = store
        .call("aio.lineage.resolve_resume_target", json!([id]), json!({}))
        .await;
    Ok(Ok(match last {
        Ok(last) => (last, name),
        Err(error) => {
            tracing::debug!(%error, "/resume could not find the last part of the chat");
            (id, name)
        }
    }))
}

/// The answer when the person may not open the chat.
async fn refusal(
    sharing: Sharing,
    place: &Place<'_>,
    id: &Value,
    name: &str,
    has_all: bool,
    has_other_rooms: bool,
) -> Step<Option<String>> {
    if place.from.app() != "matrix" {
        if is_allowed(sharing, place, id, has_all || has_other_rooms).await? {
            return Ok(None);
        }
        let answer = place.text("gateway.resume.blocked_not_owner", json!({"name": name}));
        return answer.await.map(Some);
    }
    let origin = match place.origin_of(id).await? {
        Some(origin) => source(&origin).await?,
        None => None,
    };
    let is_same_room = |origin| place.from.same_matrix_room(origin);
    if has_other_rooms || origin.as_ref().is_some_and(is_same_room) {
        return Ok(None);
    }
    let answer = match origin {
        None => {
            place
                .text(
                    "gateway.resume.matrix_blocked_no_origin",
                    json!({"name": name}),
                )
                .await?
        }
        Some(origin) => {
            let values = json!({"name": name, "room": origin.room()});
            place
                .text("gateway.resume.matrix_blocked_other_room", values)
                .await?
        }
    };
    Ok(Some(answer))
}

/// Whether the person may open the chat. A chat that an app uses now is judged by its place, and another one by the
/// database.
async fn is_allowed(
    sharing: Sharing,
    place: &Place<'_>,
    id: &Value,
    can_override: bool,
) -> Step<bool> {
    if can_override && place.is_admin().await? {
        return Ok(true);
    }
    if let Ok(Some(origin)) = place.origin_of(id).await
        && let Some(origin) = source(&origin).await?
    {
        return Ok(sharing.is_same_chat(&place.from, &origin));
    }
    let Some(store) = place.gateway.child("persistence").await? else {
        return Ok(false);
    };
    let chat = store.make("aio.sessions.get", json!([id]), json!({})).await;
    let row: Row = match chat {
        Err(_) => return Ok(false),
        Ok(Some(chat)) => chat.call("as_session_row", json!([]), json!({})).await?,
        Ok(None) => Row::default(),
    };
    Ok(sharing.owns(&place.from, &row))
}

/// Whether a list may show the chat to the person.
async fn is_visible(
    sharing: Sharing,
    place: &Place<'_>,
    row: &Map<String, Value>,
    has_all: bool,
) -> Step<bool> {
    if has_all && place.is_admin().await? {
        return Ok(true);
    }
    let id = id_of(row);
    if place.from.app() != "matrix" {
        return is_allowed(sharing, place, &id, false).await;
    }
    let origin = match place.origin_of(&id).await? {
        Some(origin) => source(&origin).await?,
        None => None,
    };
    Ok(origin.is_some_and(|origin| place.from.same_matrix_room(&origin)))
}

fn id_of(row: &Map<String, Value>) -> Value {
    row.get("id")
        .map_or_else(String::new, super::loose::text)
        .into()
}

/// Whether the settings name the person as an admin. Without a list of admins, everybody can use each command, but
/// nobody is an admin here.
async fn is_admin(place: &Place<'_>) -> bool {
    let is_admin = async {
        let policy = place
            .gateway
            .other("gateway.slash_access:policy_for_runner_source")
            .make("", json!([place.gateway, place.source]), json!({}))
            .await?;
        let Some(policy) = policy else {
            return Ok(false);
        };
        let person: Value = place.source.field("user_id").await?;
        if !is_true(&policy.field("enabled").await?) || !is_true(&person) {
            return Ok::<_, HermesError>(false);
        }
        let answer = policy.call("is_admin", json!([person]), json!({})).await?;
        Ok(is_true(&answer))
    };
    is_admin.await.unwrap_or(false)
}

/// The source of a chat that an app uses now.
async fn origin<'a>(gateway: &Live<'a>, id: &Value) -> Step<Option<Live<'a>>> {
    let store = gateway.child("session_store").await?;
    let store = store.ok_or_else(|| problem("the gateway has no list of its chats"))?;
    let class = gateway
        .other("builtins:type")
        .make("", json!([store]), json!({}))
        .await?;
    let lookup = match class {
        Some(class) => class.child("lookup_by_session_id").await?,
        None => None,
    };
    let entry = if let Some(lookup) = lookup {
        lookup.make("", json!([store, id]), json!({})).await?
    } else {
        // A test of Hermes can have a simple list.
        let mut found = None;
        let entries = store.make("_entries.values", json!([]), json!({})).await?;
        let entries = gateway
            .other("builtins:list")
            .make("", json!([entries]), json!({}))
            .await?;
        if let Some(entries) = entries {
            for index in 0..entries.length().await? {
                if let Some(entry) = entries.item(index).await?
                    && entry.known_field::<Value>("session_id").await?.as_ref() == Some(id)
                {
                    found = Some(entry);
                    break;
                }
            }
        }
        found
    };
    match entry {
        Some(entry) => entry.child("origin").await,
        None => Ok(None),
    }
}

/// The fields of a source. It is `None` for an object that is no real one.
async fn source(origin: &Live<'_>) -> Step<Option<Source>> {
    let origin: Value = origin.field("").await?;
    let origin: Option<Record<Source>> = serde_json::from_value(origin).ok();
    let origin = origin.filter(|origin| origin.class == "gateway.session:SessionSource");
    Ok(origin.map(|origin| origin.fields))
}

fn problem(text: &str) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}
