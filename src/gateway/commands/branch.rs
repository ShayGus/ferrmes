//! `/branch`: makes a copy of the chat, so that the person can go on in two ways.
//!
//! In an app with threads the copy gets a thread of its own, and this chat stays as it is. In other apps, and with
//! `--here`, this chat goes on with the copy.

use serde_json::{Map, Value, json};

use super::{
    command::Place,
    loose::text as text_of,
    origin::Source,
    status::{UNREADABLE, unreadable},
    step::{Step, except, is_a},
};
use crate::gateway::{
    python::strip,
    rules::{
        Answer, Rule,
        live::Live,
        values::{Member, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands_session:GatewaySessionCommandsMixin._handle_branch_command",
        branch
    ),
    Rule::plain(
        "gateway.slash_commands_branch_thread:parse_branch_args",
        &[],
        |call| {
            let args: Option<String> = call.get("raw")?;
            Answer::of(&Tuple {
                items: read_args(&args.unwrap_or_default()),
            })
        },
    ),
    Rule::plain(
        "gateway.slash_commands_branch_thread:branch_thread_parent",
        &[],
        |call| {
            Some(
                Source::argument(call, "source")?
                    .thread_parent()
                    .map(str::to_owned)
                    .into(),
            )
        },
    ),
    function!(
        "gateway.slash_commands_branch_thread:branch_dest_source",
        |call| {
            let from = Source::argument(&call, "source")?;
            let names = [
                call.get("parent_id")?,
                call.get("thread_id")?,
                call.get("title")?,
            ];
            let there = in_thread(&Live::argument(&call, "source"), &from, names).await;
            there.map(|there| json!(there))
        }
    ),
    Rule::plain(
        "gateway.slash_commands_branch_thread:format_thread_ref",
        &[],
        |call| {
            let app: Option<Member<String>> = call.get("platform")?;
            let thread: String = call.get("thread_id")?;
            Some(link(app.as_ref().map_or("", |app| &app.value), &thread).into())
        },
    ),
];

/// The apps that can open a thread for the copy.
const WITH_THREADS: [&str; 4] = ["discord", "telegram", "slack", "matrix"];

/// Whether the copy stays in this chat, and its title.
fn read_args(args: &str) -> (bool, String) {
    let args = strip(args);
    let (first, rest) = args.split_once(' ').unwrap_or((args, ""));
    if first.to_lowercase() == "--here" {
        (true, strip(rest).to_owned())
    } else {
        (false, args.to_owned())
    }
}

/// A link to the thread, in the form that the app makes clickable.
fn link(app: &str, thread: &str) -> String {
    if app == "discord" {
        format!("<#{thread}>")
    } else {
        format!("`{thread}`")
    }
}

impl Source {
    /// The chat that can have a thread for the copy. It is `None` when no thread is possible here.
    fn thread_parent(&self) -> Option<&str> {
        let kind = self.chat_type.as_deref().unwrap_or_default();
        let has_thread = self.thread_id.as_ref().is_some_and(|id| !id.is_empty());
        let parent = match self.app() {
            "discord" if kind == "dm" => return None,
            // In a thread of Discord, the chat is the thread itself.
            "discord" if has_thread || kind == "thread" => &self.parent_chat_id,
            app if WITH_THREADS.contains(&app) => &self.chat_id,
            _ => return None,
        };
        parent.as_deref().filter(|id| !id.is_empty())
    }
}

/// The source that the next message in the new thread will have. If it is another one, nobody finds the copy.
async fn in_thread<'a>(
    source: &Live<'a>,
    from: &Source,
    [parent, thread, title]: [Value; 3],
) -> Step<Live<'a>> {
    let mut change = json!({
        "thread_id": thread, "message_id": null, "prospective_thread_id": null,
        "auto_thread_created": false, "auto_thread_initial_name": null,
    });
    if from.app() == "discord" {
        change["chat_id"] = thread;
        change["chat_name"] = if is_true(&title) {
            title
        } else {
            json!(from.chat_name)
        };
        change["chat_type"] = "thread".into();
        change["parent_chat_id"] = parent;
    } else {
        change["chat_id"] = parent;
        if from.chat_type.as_deref() == Some("thread") {
            change["chat_type"] = "group".into();
        }
    }
    let replace = source.other("dataclasses:replace");
    replace.part_of_named("", [source], change).await
}

async fn branch(place: &Place<'_>) -> Step<String> {
    let gateway = &place.gateway;
    let Some(store) = gateway.child("persistence").await? else {
        return place.no_database().await;
    };
    let chat = place.chat().await?;
    let load = "async_session_store.load_transcript";
    let messages: Value = match gateway.call(load, [&chat.id]).await {
        Err(error) if is_a(gateway, &error, &[UNREADABLE]).await? => {
            return unreadable(gateway).await;
        }
        messages => messages?,
    };
    if !is_true(&messages) {
        let nothing = "gateway.branch.no_conversation";
        return place.text(nothing, json!({})).await;
    }
    let (stays_here, title) = read_args(&place.args().await?);
    let title = new_title(&store, &chat.id, title).await?;
    // The thread comes first. So an error there does not leave a copy that nobody can find.
    let thread = if stays_here {
        None
    } else {
        open_thread(place, &title).await?
    };
    let is_here = thread.is_none();
    let target = Target::of(place, thread).await?;
    let new = target.name(place).await?;
    let made = async {
        let old = store.make("aio.sessions.get", [&chat.id]).await?;
        let prompt = match old {
            Some(old) => old.field("system_prompt").await?,
            None => Value::Null,
        };
        let named = target.new_chat(place, &chat.entry, &new, prompt).await?;
        let new = "persistence.conversation.sessions:NewSession";
        let new = gateway.other(new).make_named("", (), named).await?;
        store.call::<Value>("aio.sessions.create", [new]).await
    };
    if let Err(error) = except(made.await)? {
        tracing::error!("Failed to create branch session: {}", error.text());
        let values = json!({"error": error});
        return place.text("gateway.branch.create_failed", values).await;
    }
    let messages = messages.as_array().map_or(&[][..], Vec::as_slice);
    // Without some of the messages or without the title, the copy is still of use.
    except(copy(&store, &new, messages).await)?.ok();
    let named = "aio.sessions.set_title";
    except(store.call::<Value>(named, (&new, &title)).await)?.ok();
    let entry = match target.use_copy(place, &chat.entry, &new, is_here).await? {
        Ok(entry) => entry,
        Err(refusal) => return Ok(refusal),
    };
    let Some(entry) = entry else {
        let failed = "gateway.branch.switch_failed";
        return place.text(failed, json!({})).await;
    };
    for forget in [
        "_clear_session_boundary_security_state",
        "_evict_cached_agent",
    ] {
        place.ask::<Value>(forget, [&target.key]).await?;
    }
    if is_here {
        // This chat left the old conversation, so the programs that belong to it stop.
        let stop = gateway.other("agent.shell_hooks:cancel_session");
        let old = Tuple { items: [&chat.id] };
        place.off_loop::<Value>((stop, old)).await?;
        let args = (&target.source, entry, &title);
        place
            .ask::<Value>("_rename_telegram_topic_after_switch", args)
            .await?;
    }
    let count = messages.iter().filter(|row| row["role"] == "user").count();
    let mut values = json!({"title": title, "count": count, "parent": chat.id, "new": new});
    let how_many = if count == 1 { "one" } else { "many" };
    if is_here {
        let key = format!("gateway.branch.branched_{how_many}");
        let mut answer = place.text(&key, values).await?;
        if !stays_here && WITH_THREADS.contains(&place.from.app()) {
            let note = place.text("gateway.branch.thread_fallback", json!({}));
            answer.push('\n');
            answer += &note.await?;
        }
        return Ok(answer);
    }
    let thread = target.from.thread_id.as_deref().unwrap_or_default();
    values["thread"] = link(place.from.app(), thread).into();
    let key = format!("gateway.branch.branched_thread_{how_many}");
    place.text(&key, values).await
}

/// The title of the copy: that of the person, or that of the chat with the next number.
async fn new_title(store: &Live<'_>, id: &Value, title: String) -> Step<String> {
    if !title.is_empty() {
        return Ok(title);
    }
    let title: Value = store.call("aio.sessions.get_title", [id]).await?;
    let title = Some(title).filter(is_true).unwrap_or("branch".into());
    store
        .call("aio.sessions.next_title_in_lineage", [title])
        .await
}

/// Opens a thread beside this chat. It is `None` when this chat cannot have one. Then the copy stays here.
async fn open_thread<'a>(place: &Place<'a>, title: &str) -> Step<Option<Live<'a>>> {
    let Some(parent) = place.from.thread_parent() else {
        return Ok(None);
    };
    let Some(app) = place.app().await? else {
        return Ok(None);
    };
    let made = app.call::<Value>("create_handoff_thread", (parent, title));
    let Ok(thread) = except(made.await)? else {
        let app = place.from.app();
        tracing::warn!("Branch: create_handoff_thread failed on {app}; branching in place");
        return Ok(None);
    };
    if !is_true(&thread) {
        return Ok(None);
    }
    let thread = text_of(&thread);
    // Discord answers only in the threads where the bot already wrote.
    if let Some(threads) = app.child("_threads").await? {
        threads.call::<Value>("mark_async", [&thread]).await?;
    }
    let names = [parent.into(), thread.into(), title.into()];
    in_thread(&place.source, &place.from, names).await.map(Some)
}

/// Where the copy goes on.
struct Target<'a> {
    source: Live<'a>,
    from: Source,
    /// The key of the chat there.
    key: Value,
    is_thread: bool,
}

impl<'a> Target<'a> {
    async fn of(place: &Place<'a>, thread: Option<Live<'a>>) -> Step<Self> {
        let is_thread = thread.is_some();
        let source = thread.unwrap_or_else(|| place.source.clone());
        let from = if is_thread {
            Source::read(&source).await?
        } else {
            place.from.clone()
        };
        let key = place.ask("_session_key_for_source", [&source]).await?;
        Ok(Self {
            source,
            from,
            key,
            is_thread,
        })
    }

    /// The id of the copy: the time and a few random letters.
    async fn name(&self, place: &Place<'_>) -> Step<String> {
        let now: String = place
            .gateway
            .other("datetime:datetime.now")
            .part_of("", ())
            .await?
            .call("strftime", ["%Y%m%d_%H%M%S"])
            .await?;
        let mut random = uuid::Uuid::new_v4().simple().to_string();
        random.truncate(6);
        Ok(format!("{now}_{random}"))
    }

    /// The fields of the copy. The place goes there at once. If the program stops before the end, `/resume` can still
    /// find the copy.
    async fn new_chat(
        &self,
        place: &Place<'_>,
        chat: &Live<'_>,
        new: &str,
        prompt: Value,
    ) -> Step<Value> {
        let gateway = &place.gateway;
        let mut origin = &self.source;
        let known = chat.child("origin").await?;
        if let (false, Some(known)) = (self.is_thread, &known) {
            origin = known;
        }
        let origin = async {
            let origin: Value = origin.call("to_dict", ()).await?;
            gateway.function::<String>("json:dumps", [origin]).await
        };
        let origin = except(origin.await)?.unwrap_or_default();
        let origin: Value = serde_json::from_str(&origin).unwrap_or_default();
        let model = match gateway.child("config").await? {
            Some(settings) if settings.is_one_of(&["builtins:dict"]).await? => {
                let model: Value = settings.call("get", ["model"]).await?;
                model.get("default").cloned().unwrap_or_default()
            }
            _ => Value::Null,
        };
        let kind = "persistence.conversation.sessions:SessionLineageKind.BRANCH";
        let app = Some(place.from.app()).filter(|app| !app.is_empty());
        Ok(json!({
            "session_id": new, "source": app.unwrap_or("gateway"), "model": model,
            "parent_session_id": chat.field::<Value>("session_id").await?,
            "lineage_kind": gateway.other(kind), "user_id": self.from.user_id,
            "session_key": self.key, "chat_id": self.from.chat_id, "chat_type": self.from.chat_type,
            "thread_id": self.from.thread_id, "origin": origin,
            "display_name": chat.field::<Value>("display_name").await?,
            "system_prompt": Some(prompt).filter(is_true),
        }))
    }

    /// Lets the chat there go on with the copy. It gives the refusal when a topic of Telegram belongs to another
    /// conversation in the meantime.
    async fn use_copy(
        &self,
        place: &Place<'a>,
        old: &Live<'a>,
        new: &str,
        is_here: bool,
    ) -> Step<Result<Option<Live<'a>>, String>> {
        let gateway = &place.gateway;
        if !is_here {
            // The thread gets an entry of its own, and only that one changes.
            let make = "async_session_store.get_or_create_session";
            gateway.call::<Value>(make, [&self.source]).await?;
        }
        let change = async {
            let switch = "async_session_store.switch_session";
            let entry = gateway.make(switch, (&self.key, new)).await?;
            let Some(entry) = entry else {
                return Ok(Ok(None));
            };
            if is_here {
                let named = json!({"reason": "branch-command", "departed": old});
                let followed = gateway
                    .call_named::<Value>(
                        "_follow_telegram_topic_switch",
                        (&self.source, &entry),
                        named,
                    )
                    .await;
                let elsewhere = "gateway.run_topics:TopicLinkedElsewhere";
                match followed {
                    Err(error) if is_a(gateway, &error, &[elsewhere]).await? => {
                        return Ok(Err(gateway.function("builtins:str", [error]).await?));
                    }
                    followed => followed?,
                };
            }
            Ok(Ok(Some(entry)))
        };
        gateway
            .within("_telegram_topic_publication", [&self.source], change)
            .await
    }
}

/// Copies the messages. Each copy keeps the exact text that the model got, so that the provider does not have to read
/// the whole chat again.
async fn copy(store: &Live<'_>, new: &str, messages: &[Value]) -> Step<()> {
    const COPIED: [&str; 9] = [
        "content",
        "tool_call_id",
        "finish_reason",
        "reasoning",
        "reasoning_content",
        "reasoning_details",
        "codex_reasoning_items",
        "codex_message_items",
        "timestamp",
    ];
    // An empty message shows all fields and their defaults.
    let empty: Value = store
        .other("persistence.conversation.messages:NewMessage")
        .part_of("", ("user", ""))
        .await?
        .field("")
        .await?;
    let empty_map = Map::new();
    let copies = messages.iter().map(|message| {
        let message = message.as_object().unwrap_or(&empty_map);
        let field = |name: &str| message.get(name).cloned().unwrap_or_default();
        let mut copy = empty.clone();
        let fields = &mut copy["f"];
        for name in COPIED {
            fields[name] = field(name);
        }
        for name in ["tool_calls", "data_use"] {
            fields[name] = as_tuple(field(name));
        }
        if message.contains_key("role") {
            fields["role"] = field("role");
        }
        let tool = Some(field("tool_name")).filter(is_true);
        fields["tool_name"] = tool.unwrap_or_else(|| field("name"));
        let sent = Some(field("api_content")).filter(is_text);
        fields["api_content"] = sent.unwrap_or_default();
        copy
    });
    let copies: Vec<Value> = copies.collect();
    let named = json!({"chunk_rows": 500});
    store
        .call_named::<Value>("aio.messages.append_batch", (new, copies), named)
        .await?;
    Ok(())
}

/// Whether it is a text of Python, also one that Rust cannot hold.
fn is_text(value: &Value) -> bool {
    value.is_string() || value.get("$codes").is_some()
}

/// The same members as a `tuple`.
fn as_tuple(value: Value) -> Value {
    match value {
        Value::Array(items) => json!({"$tuple": items}),
        tuple if tuple.get("$tuple").is_some() => tuple,
        _ => json!({"$tuple": []}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_leading_here_is_a_flag() {
        for (args, stays_here, title) in [
            ("", false, ""),
            ("--here", true, ""),
            (" --HERE  a plan ", true, "a plan"),
            ("a plan --here", false, "a plan --here"),
        ] {
            assert_eq!(read_args(args), (stays_here, title.to_owned()), "{args:?}");
        }
    }
}
