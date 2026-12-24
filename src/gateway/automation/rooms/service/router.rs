//! Asks a model which members of a room should answer a message that names nobody. The question runs in its own thread,
//! so the message of the person never waits for a model. Without a good answer, all members answer.

use serde_json::{Value, json};

use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Items, Tuple},
    },
    turn::tools::{or_nothing, set_all, tell},
};

const MODULE: &str = "tui_gateway.hosted_room_router_call";
const RUN: &str = "tui_gateway.hosted_room_router_call:RouterCalls.start.<locals>.run";
const MOST_TOKENS: i64 = 200;
/// The last messages of the room that the model sees come from so many events.
const LOOK_BACK: i64 = 64;
const LETTERS_OF_ROOM: usize = 16;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_router_call:_router_handles",
        |call, room: Dictionary, homes: Dictionary| async {
            handles(
                &Live::name(call, "gateway.hosted_room_discussion:validate_roster"),
                &room,
                &homes,
            )
            .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_router_call:ask_router",
        |call,
         placement: Value,
         room: Dictionary,
         discussion: Dictionary,
         context: Dictionary,
         homes: Dictionary| async {
            let question = Question {
                store: Live::argument(call, "store"),
                placement,
                room,
                message: discussion,
                context,
                homes,
            };
            question.ask(&Live::argument(call, "root")).await
        }
    )
    .keeps(&["root", "store"]),
    flow!(
        "tui_gateway.hosted_room_router_call:RouterCalls.__init__",
        |call, placement: Value| async {
            let rows = [
                ("_store", json!(Live::argument(call, "store"))),
                ("_placement", placement),
                ("_clock", json!(Live::argument(call, "clock"))),
                ("_owner", uuid::Uuid::new_v4().simple().to_string().into()),
                ("_lock", made("threading:Lock", &NONE)),
                ("_inflight", made("builtins:set", &NONE)),
            ];
            set_all(&Live::argument(call, "self"), &rows).await
        }
    )
    .keeps(&["clock", "store"]),
    flow!(
        "tui_gateway.hosted_room_router_call:RouterCalls.start",
        |call, key: Tuple<(Value, Value)>| async {
            let calls = Calls(Live::argument(call, "self"));
            let (ask, record) = (Live::argument(call, "call"), Live::argument(call, "record"));
            calls.start(&key, &ask, &record).await
        }
    )
    .keeps(&["call", "record"]),
    inner!(RUN, |call, key: Tuple<(Value, Value)>| async {
        let calls = Calls(Live::argument(call, "self"));
        let (ask, record) = (Live::argument(call, "call"), Live::argument(call, "record"));
        calls.run(&key, &ask, &record).await
    })
    .keeps(&["call", "record"]),
    flow!(
        "tui_gateway.hosted_room_router_call:RouterCalls.inflight",
        |call, key: Tuple<(Value, Value)>| async {
            let calls = Calls(Live::argument(call, "self"));
            calls
                .locked(calls.0.call::<bool>("_inflight.__contains__", [&key]))
                .await
        }
    ),
];

fn members(room: &Dictionary) -> Vec<Dictionary> {
    let members = serde_json::from_value::<Items<Dictionary>>(room.value("members"));
    members.map(|members| members.0).unwrap_or_default()
}

/// The names that the model can give, and the members behind them. An other name of a member counts when only one member
/// has it.
async fn handles(near: &Live<'_>, room: &Dictionary, homes: &Dictionary) -> Done<Dictionary> {
    let members = members(room);
    let fold = async |names: Vec<String>| {
        let names = made(
            "builtins:map",
            &(near.other("builtins:str.casefold"), names),
        );
        near.function::<Vec<String>>("builtins:list", [names]).await
    };
    let tags = members
        .iter()
        .map(|member| str_of(&member.value("handle")))
        .collect();
    let mut handles = Dictionary::default();
    for (name, member) in fold(tags).await?.into_iter().zip(&members) {
        handles.put(&name, str_of(&member.value("member_id")));
    }
    let homes: Vec<_> = homes.0.iter().map(|(name, _)| name).collect();
    let named = json!({"local_profiles": Tuple { items: homes }});
    let checked = near.make_named("", [room.value("members")], named).await;
    let checked = match checked {
        Err(error)
            if is_a(
                near,
                &error,
                &["gateway.hosted_room_discussion:DiscussionValidationError"],
            )
            .await? =>
        {
            return Ok(handles);
        }
        checked => checked?,
    };
    let Some(checked) = checked else {
        return Ok(handles);
    };
    let mut others: Vec<(String, Vec<String>)> = Vec::new();
    for member in checked.items().await? {
        let id: String = member.field("member_id").await?;
        let names: Items<String> = member.field("aliases").await?;
        for name in fold(names.0).await? {
            if handles.has(&name) {
                continue;
            }
            match others.iter_mut().find(|(other, _)| *other == name) {
                Some((_, owners)) => owners.push(id.clone()),
                None => others.push((name, vec![id.clone()])),
            }
        }
    }
    for (name, owners) in others {
        if let [owner] = owners.as_slice() {
            handles.put(&name, owner.clone());
        }
    }
    Ok(handles)
}

/// The question to the model about one message.
struct Question<'a> {
    store: Live<'a>,
    placement: Value,
    room: Dictionary,
    message: Dictionary,
    context: Dictionary,
    homes: Dictionary,
}

impl Question<'_> {
    /// The members that the model chose. Without names all of them answer, and `None` means that the model gave no good
    /// answer.
    async fn ask(&self, root: &Live<'_>) -> Done<Value> {
        let router = |name: &str| {
            self.store
                .other(&format!("gateway.hosted_room_router:{name}"))
        };
        let payload = self.message.part("payload");
        let files = serde_json::from_value::<Items<Dictionary>>(payload.value("attachments"));
        let files = files.map(|files| files.0).unwrap_or_default();
        let file_name =
            |file: &Dictionary| file.some("name").map_or_else(|| "file".to_owned(), str_of);
        let or_empty = |key| {
            self.context
                .named(key)
                .cloned()
                .unwrap_or_else(|| "".into())
        };
        let named = json!({
            "room_name": or_nothing(&self.room.value("name")),
            "purpose": or_empty("purpose"), "notes": or_empty("notes"),
            "roster": self.roster().await?, "recent": self.recent().await?,
            "message": or_nothing(&payload.value("text")),
            "attachments": files.iter().map(file_name).collect::<Vec<_>>(),
        });
        let prompt: String = router("router_prompt").call_named("", (), named).await?;
        let check = "gateway.hosted_room_discussion:validate_roster";
        let handles = handles(&self.store.other(check), &self.room, &self.homes).await?;
        let id = str_of(&self.room.value("room_id"));
        let text = match except(self.answer(root, &prompt).await)? {
            Ok(text) => text,
            Err(error) => {
                let error: String = root.function("builtins:str", [&error]).await?;
                tracing::warn!("hosted room {id}: router call failed, everyone answers: {error}");
                return Ok(Value::Null);
            }
        };
        let picked: Value = router("parse_router_answer")
            .call("", (&text, &handles))
            .await?;
        if picked.is_null() {
            // Only the length: the answer can have words of the person.
            let letters = or_nothing(&text).chars().count();
            tracing::warn!(
                "hosted room {id}: router answer was not a valid choice ({letters} chars), everyone answers"
            );
        }
        Ok(picked)
    }

    /// Asks the model with the settings and keys of the profile that owns the room.
    async fn answer(&self, root: &Live<'_>, prompt: &str) -> Done<Value> {
        let system: String = self
            .store
            .other("gateway.hosted_room_router:ROUTER_SYSTEM_PROMPT")
            .field("")
            .await?;
        let named = json!({
            "task": "group_router", "temperature": 0, "max_tokens": MOST_TOKENS,
            "messages": [
                {"role": "system", "content": system}, {"role": "user", "content": prompt},
            ],
        });
        let scope = root.other("gateway.run:_profile_runtime_scope");
        let model = root.other("agent.auxiliary_client:call_llm");
        let response = scope
            .within("", [root], model.make_named("", (), named))
            .await?;
        root.function(
            "agent.auxiliary_client:extract_content_or_reasoning",
            [response],
        )
        .await
    }

    /// The members with what their profiles say about them.
    /// `tui_gateway.hosted_room_router_call:_member_roster` of Hermes.
    async fn roster(&self) -> Done<Vec<Value>> {
        let mut roster = Vec::new();
        for member in members(&self.room) {
            let home = self.homes.value(&or_nothing(&member.value("profile")));
            let target = member.part("target");
            let is_here = target.named("kind").is_none_or(|kind| kind == "local");
            let mut about = Dictionary::default();
            if is_here && !home.is_null() {
                let read = "hermes_cli.profiles:read_profile_meta";
                about = self.store.function(read, [home]).await?;
            }
            roster.push(json!({
                "handle": str_of(&member.value("handle")),
                "name": or_nothing(&member.value("display_name")),
                "description": or_nothing(&about.value("description")),
            }));
        }
        Ok(roster)
    }

    /// The last messages before this one. `tui_gateway.hosted_room_router_call:_recent_messages` of Hermes.
    async fn recent(&self) -> Done<Vec<Value>> {
        let before = self.message.value("seq").as_i64().unwrap_or_default();
        let named = json!({
            "placement": self.placement, "room_id": self.room.value("room_id"),
            "since_seq": (before - LOOK_BACK).max(0), "limit": LOOK_BACK,
        });
        let read = self.store.other("gateway.hosted_rooms:read_events");
        let page: Dictionary = read.call_named("", [&self.store], named).await?;
        let events = serde_json::from_value::<Items<Dictionary>>(page.value("events"));
        let events = events.map(|events| events.0).unwrap_or_default();
        let most: usize = self
            .store
            .other("gateway.hosted_room_router:ROUTER_RECENT_MESSAGES")
            .field("")
            .await?;
        let members = members(&self.room);
        let is_message = |event: &&Dictionary| {
            let kind = event.value("kind");
            event.value("seq").as_i64() < Some(before)
                && (kind == "message.user" || kind == "message.member")
        };
        let rows: Vec<_> = events.iter().filter(is_message).collect();
        let row = |event: &&Dictionary| {
            let payload = event.part("payload");
            let id = str_of(&payload.value("member_id"));
            let member = members
                .iter()
                .find(|member| str_of(&member.value("member_id")) == id);
            let author = if event.value("kind") == "message.user" {
                "user".to_owned()
            } else {
                member.map_or_else(
                    || "member".to_owned(),
                    |member| {
                        let name = member.some("display_name").cloned();
                        str_of(&name.unwrap_or_else(|| member.value("handle")))
                    },
                )
            };
            json!({"author": author, "text": or_nothing(&payload.value("text"))})
        };
        Ok(rows[rows.len().saturating_sub(most)..]
            .iter()
            .map(row)
            .collect())
    }
}

/// The questions that run now. A row in the storage also stops the other programs, because each question costs money.
struct Calls<'a>(Live<'a>);

type Key = Tuple<(Value, Value)>;

impl Calls<'_> {
    async fn locked<T>(&self, work: impl Future<Output = Done<T>>) -> Done<T> {
        self.0.hold("_lock", work).await
    }

    async fn forget(&self, key: &Key) -> Done<()> {
        self.locked(tell(&self.0, "_inflight.discard", [key])).await
    }

    async fn named(&self, key: &Key) -> Done<Dictionary> {
        let (room, message) = &key.items;
        let named = json!({
            "placement": self.0.field::<Value>("_placement").await?, "room_id": room,
            "discussion_event_id": message, "owner": self.0.field::<Value>("_owner").await?,
        });
        Ok(Dictionary::or_empty(Some(&named)))
    }

    /// Takes the question for this program, unless another one has it.
    /// `tui_gateway.hosted_room_router_call:RouterCalls._claim` of Hermes.
    async fn claim(&self, key: &Key) -> Done<bool> {
        let now: f64 = self.0.call("_clock", ()).await?;
        let seconds: f64 = self.0.other(MODULE).field("CLAIM_TTL_SECONDS").await?;
        let mut named = self.named(key).await?;
        named.put("expires_at", now + seconds);
        named.put("now", now);
        let claim = "_store.hosted_rooms.claim_router_call";
        self.0.call_named(claim, (), named.into()).await
    }

    /// `tui_gateway.hosted_room_router_call:RouterCalls._release` of Hermes.
    async fn release(&self, key: &Key) -> Done<()> {
        let named = self.named(key).await?;
        let release = "_store.hosted_rooms.release_router_call";
        self.0.call_named(release, (), named.into()).await
    }

    async fn start(&self, key: &Key, ask: &Live<'_>, record: &Live<'_>) -> Done<bool> {
        let add = async {
            if self.0.call("_inflight.__contains__", [key]).await? {
                return Ok(false);
            }
            tell(&self.0, "_inflight.add", [key]).await.map(|()| true)
        };
        if !self.locked(add).await? {
            return Ok(false);
        }
        let is_own = self.claim(key).await;
        if !matches!(is_own, Ok(true)) {
            self.forget(key).await?;
            return is_own;
        }
        let known = json!({"self": self.0, "key": key, "call": ask, "record": record});
        let run = self.0.callback(RUN, known, &[]).await?;
        let room: String = str_of(&key.items.0).chars().take(LETTERS_OF_ROOM).collect();
        let named = json!({"name": format!("hosted-room-router-{room}")});
        let spawn = self
            .0
            .other("tui_gateway.hosted_room_router_call:spawn_context_thread");
        let thread = spawn.part_of_named("", [run], named).await?;
        tell(&thread, "start", ()).await?;
        Ok(true)
    }

    async fn run(&self, key: &Key, ask: &Live<'_>, record: &Live<'_>) -> Done<()> {
        let work = async {
            let picked: Value = ask.call("", ()).await?;
            tell(record, "", [picked]).await
        };
        let work = work.await;
        let is_kept = self
            .or_log(key, "recording the router answer failed", work)
            .await;
        let release = self.release(key).await;
        // A claim that stays ends by itself after some time.
        let is_free = self
            .or_log(key, "releasing the router claim failed", release)
            .await;
        self.forget(key).await?;
        is_kept.and(is_free)
    }

    async fn or_log(&self, key: &Key, what: &str, done: Done<()>) -> Done<()> {
        let Err(error) = except(done)? else {
            return Ok(());
        };
        let line = format!("hosted room {}: {what}", str_of(&key.items.0));
        let log = self.0.other("tui_gateway.hosted_room_router_call:logger");
        log.call_named("warning", ("%s", line), json!({"exc_info": error}))
            .await
    }
}
