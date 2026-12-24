//! What Hermes knows about the turn that runs now: the chat app, the chat, the person and the conversation. It is
//! `gateway/session_context.py` of Hermes.
//!
//! The values belong to one task. So two chats at the same time never see the values of each other, and the threads
//! that a task starts see the same values as the task. A value can also have the mark "never set here". Only then the
//! variable of the environment counts, which the `hermes` command and timed jobs use.

use serde_json::{Map, Value, json};

use super::{
    adapters::text,
    ask::{Done, ask, except, set_name, variable},
};
use crate::{
    commands::step::bound,
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        values::{Object, Set, Truth, Tuple, is_true},
    },
};

/// The mark of a value that nobody set here.
const NOT_SET: &str = "gateway.session_context:_UNSET";
const IS_NOT_SET: &str = ":_UNSET";
const IS_HOST: &str = ":_session_context_engaged";
const KEY: &str = ":_SESSION_KEY.get()";
const HISTORY: &str = ":_SESSION_HISTORY_DELIVERY.get()";
const PROGRAMS: &str = ":NON_MESSAGING_SESSION_SURFACES";
/// The message that the turn answers.
const EVENT: &str = "_SESSION_TURN_EVENT";
/// Whether an answer can still come after the end of the turn.
const LATER: &str = "_SESSION_ASYNC_DELIVERY";
/// Whether the client reads the saved conversation again.
const FROM_HISTORY: &str = "_SESSION_HISTORY_DELIVERY";
const ID: &str = "_SESSION_ID";
const PROFILE: &str = "_SESSION_PROFILE";
const ACTOR_ID: &str = "_SESSION_ACTOR_ID";
const ACTOR_NAME: &str = "_SESSION_ACTOR_NAME";
/// The person who asks. This is not always the person of the chat, because a group has one conversation.
const ACTOR: [&str; 2] = ["HERMES_SESSION_ACTOR_ID", "HERMES_SESSION_ACTOR_NAME"];

/// The values of a turn, and the argument of `set_session_vars` with each one.
const OF_TURN: [(&str, &str); 19] = [
    ("_SESSION_PLATFORM", "platform"),
    ("_SESSION_SOURCE", "source"),
    ("_SESSION_CHAT_ID", "chat_id"),
    ("_SESSION_CHAT_TYPE", "chat_type"),
    ("_SESSION_CHAT_NAME", "chat_name"),
    ("_SESSION_THREAD_ID", "thread_id"),
    ("_SESSION_USER_ID", "user_id"),
    ("_SESSION_USER_ID_ALT", "user_id_alt"),
    ("_SESSION_USER_NAME", "user_name"),
    ("_SESSION_SCOPE_ID", "scope_id"),
    ("_SESSION_KEY", "session_key"),
    (ID, "session_id"),
    ("_SESSION_UI_SESSION_ID", "ui_session_id"),
    ("_SESSION_MESSAGE_ID", "message_id"),
    (PROFILE, "profile"),
    ("_CRON_SESSION", "cron_session"),
    ("_SESSION_PARENT_CHAT_ID", "parent_chat_id"),
    (ACTOR_ID, "actor_id"),
    (ACTOR_NAME, "actor_name"),
];
/// Where the answer of a timed job goes.
const OF_JOB: [&str; 3] = [
    "_CRON_AUTO_DELIVER_PLATFORM",
    "_CRON_AUTO_DELIVER_CHAT_ID",
    "_CRON_AUTO_DELIVER_THREAD_ID",
];

/// A function of the module.
macro_rules! turn {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.session_context:", $name), &[], |$call| {
            let $near = Live::name(&$call, NOT_SET);
            $work.map(|done| json!(done))
        })
    };
}

pub(super) const RULES: &[Rule] = &[
    turn!("engage_session_context", |near, _call| {
        set_name(&near, &named("_session_context_engaged"), &json!(true)).await
    }),
    Rule::plain(
        "gateway.session_context:session_context_engaged",
        &[IS_HOST],
        |call| Some(call.need::<Value>(IS_HOST)?.into()),
    ),
    turn!("_runtime_cwd", |near, call| {
        let function: String = call.get("func")?;
        let Tuple { items }: Tuple<Vec<Value>> = call.get("args")?;
        let work = near.other(&format!("agent.runtime_cwd:{function}"));
        except(work.run("", items).await).map(drop)
    }),
    turn!("set_current_session_id", |near, _call| async {
        let id = near.given("session_id");
        value(&near, ID).run("set", [&id]).await?;
        let is_child = "agent.delegation_context:is_delegated_child_context";
        // A helper of the agent works in the same program. The variable belongs to its parent.
        if let Ok(Truth(true)) = except(near.function(is_child, ()).await)? {
            return Ok(());
        }
        let all = near.other("os:environ");
        all.run("__setitem__", ("HERMES_SESSION_ID", id)).await
    }
    .await),
    turn!("mask_session_context", |near, call| async {
        near.function::<()>(&named("engage_session_context"), ())
            .await?;
        let mut hidden = Changes::default();
        for name in all_values().filter(|name| *name != PROFILE) {
            hidden.set(value(&near, name), "").await?;
        }
        hidden.during_turn(&call).await
    }
    .await),
    turn!("scoped_current_session_id", |near, call| {
        let id = Live::optional(&call, "session_id");
        async {
            let own = value(&near, ID);
            let before = own.make("get", ()).await?;
            if let Some(id) = id {
                own.run("set", [id]).await?;
            }
            let done = call.give::<Value>(Value::Null).await;
            own.run("set", [before]).await?;
            done.map(drop)
        }
        .await
    }),
    turn!("scoped_turn_actor", |near, call| async {
        let event = near.given("event");
        let person = match event.child("user_id").await? {
            Some(_) => Some(event.clone()),
            None => event.child("source").await?,
        };
        let mut changes = Changes::default();
        for (name, field) in [(ACTOR_ID, "user_id"), (ACTOR_NAME, "user_name")] {
            let person = match &person {
                Some(person) => person.known_field(field).await?.unwrap_or_default(),
                None => Value::Null,
            };
            let person = if is_true(&person) {
                text(&near, &person).await?
            } else {
                String::new()
            };
            changes.set(value(&near, name), person).await?;
        }
        changes.set(value(&near, EVENT), &event).await?;
        let turn = near.given("turn");
        let work = async { call.give::<Value>(Value::Null).await.map(drop) };
        let done = turn.within("running_follow_up", [&event], work).await;
        changes.end().await?;
        done
    }
    .await),
    turn!("scoped_session_key", |_near, call| {
        let key = Object::argument("session_key");
        bound(&call, "gateway.session_context:_SESSION_KEY", key).await
    }),
    Rule::plain(
        "gateway.session_context:bound_session_key",
        &[KEY, IS_NOT_SET],
        |call| {
            let key: Value = call.need(KEY)?;
            let is_set = key != call.need::<Value>(IS_NOT_SET)?;
            Some(if is_set { key } else { "".into() }.into())
        },
    ),
    turn!("source_route_metadata", |near, _call| async {
        let (source, given) = (near.given("source"), near.given("metadata"));
        let mut places = Map::new();
        for name in ["scope_id", "parent_chat_id"] {
            let place = source.known_field(name).await?.unwrap_or_default();
            if is_true(&place) {
                places.insert(name.to_owned(), text(&near, &place).await?.into());
            }
        }
        if places.is_empty() {
            return Ok(json!(given));
        }
        let all = near.other("builtins:dict");
        let all = if given.is_true().await? {
            all.part_of("", [given]).await?
        } else {
            all.part_of("", ()).await?
        };
        all.run("update", [places]).await?;
        Ok(json!(all))
    }
    .await),
    turn!("set_session_vars", |near, call| {
        let is_given = |name| call.get::<Value>(name).is_none_or(|value| !value.is_null());
        let (has_id, has_name) = (is_given("actor_id"), is_given("actor_name"));
        let has_history = is_given("session_history_delivery");
        let Truth(can_wait) = call.get("async_delivery")?;
        async {
            near.function::<()>(&named("engage_session_context"), ())
                .await?;
            let mut changes = Changes::default();
            for (name, argument) in OF_TURN {
                // Without a person who asks, the person of the chat asks.
                let argument = match argument {
                    "actor_id" if !has_id => "user_id",
                    "actor_name" if !has_name => "user_name",
                    argument => argument,
                };
                changes
                    .set(value(&near, name), near.given(argument))
                    .await?;
            }
            changes.set(value(&near, LATER), can_wait).await?;
            let history = if has_history {
                near.given("session_history_delivery")
            } else {
                near.clone()
            };
            changes.set(value(&near, FROM_HISTORY), history).await?;
            changes
                .set(value(&near, EVENT), near.given("turn_event"))
                .await?;
            let folder = ("set_session_cwd", near.given("cwd"));
            near.function::<()>(&named("_runtime_cwd"), folder).await?;
            Ok(changes.tokens())
        }
        .await
    }),
    turn!("clear_session_vars", |near, _call| async {
        for (name, _) in OF_TURN {
            value(&near, name).run("set", [""]).await?;
        }
        forget_turn(&near).await
    }
    .await),
    turn!("reset_session_vars", |near, _call| async {
        for name in all_values() {
            value(&near, name).run("set", [&near]).await?;
        }
        forget_turn(&near).await
    }
    .await),
    turn!("_bound_session_value", |near, call| {
        let name: Value = call.get("name")?;
        bound_value(&near, &name).await
    }),
    turn!("bound_turn_origin", |near, _call| async {
        match value(&near, EVENT).make("get", ()).await? {
            Some(event) => event.call("turn_origin", ()).await,
            None => Ok(Value::Null),
        }
    }
    .await),
    turn!("bound_turn_client", |near, _call| {
        from_event(&near, "turn_client").await
    }),
    turn!("bound_webhook_delivery_platforms", |near, _call| {
        from_event(&near, "webhook_delivery_platforms").await
    }),
    turn!("bound_session_env", |near, call| {
        let name: Value = call.get("name")?;
        own_value(&near, &name)
            .await
            .map(|value| value.unwrap_or_else(|| "".into()))
    }),
    turn!("get_session_env", |near, call| {
        let name: Value = call.get("name")?;
        async {
            match own_value(&near, &name).await? {
                Some(value) => Ok(value),
                None => ask(&near, "os:getenv", json!([name, near.given("default")])).await,
            }
        }
        .await
    }),
    function!(
        "gateway.session_context:session_is_messaging_surface",
        &[PROGRAMS],
        |call| {
            let programs: Set<String> = call.need(PROGRAMS)?;
            let near = Live::name(&call, NOT_SET);
            is_chat(&near, &programs.items).await
        }
    ),
    turn!("declare_stateless_channel", |near, _call| {
        value(&near, LATER).run("set", [false]).await
    }),
    turn!("async_delivery_supported", |near, _call| async {
        let is_worker = near.other("agent.runtime_session_store:is_worker_process");
        let task = variable(&near, "HERMES_KANBAN_TASK").await?;
        // A worker ends with its turn, and then nobody takes the answer.
        if task.is_some_and(|task| !task.is_empty()) || is_worker.says("", ()).await? {
            return Ok(false);
        }
        match value(&near, LATER).make("get", ()).await? {
            Some(later) if later.same(&near).await? => Ok(true),
            Some(later) => later.is_true().await,
            None => Ok(false),
        }
    }
    .await),
    Rule::plain(
        "gateway.session_context:session_history_delivery_supported",
        &[HISTORY],
        |call| Some((call.need::<Value>(HISTORY)? == "1").into()),
    ),
];

fn named(name: &str) -> String {
    format!("gateway.session_context:{name}")
}

/// The variable with a value of the turn.
fn value<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&named(name))
}

/// The names of all values of the turn and of the job.
fn all_values() -> impl Iterator<Item = &'static str> {
    OF_TURN.into_iter().map(|(name, _)| name).chain(OF_JOB)
}

/// New values that end together.
#[derive(Default)]
struct Changes<'a>(Vec<(Live<'a>, Live<'a>)>);

impl<'a> Changes<'a> {
    async fn set(&mut self, value: Live<'a>, new: impl serde::Serialize) -> Done<()> {
        let token = value.part_of("set", [new]).await?;
        self.0.push((value, token));
        Ok(())
    }

    /// Gives each value its old content, the last one first.
    async fn end(self) -> Done<()> {
        for (value, token) in self.0.into_iter().rev() {
            value.run("reset", [token]).await?;
        }
        Ok(())
    }

    /// Keeps the new values while the caller works.
    async fn during_turn(self, call: &Call) -> Done<()> {
        let done = call.give::<Value>(Value::Null).await;
        self.end().await?;
        done.map(drop)
    }

    fn tokens(self) -> Vec<Live<'a>> {
        self.0.into_iter().map(|(_, token)| token).collect()
    }
}

/// The end of a turn for the values that have no name in the environment. What the client can do is not known any
/// more. `near` is the mark for this.
async fn forget_turn(near: &Live<'_>) -> Done<()> {
    for name in [LATER, FROM_HISTORY] {
        value(near, name).run("set", [near]).await?;
    }
    value(near, EVENT).run("set", [Value::Null]).await?;
    near.function(&named("_runtime_cwd"), ("clear_session_cwd",))
        .await
}

/// A value of the turn by its name in the environment, or the mark.
async fn bound_value(near: &Live<'_>, name: &Value) -> Done<Value> {
    if name.as_str().is_some_and(|name| ACTOR.contains(&name))
        && let Some(event) = value(near, EVENT).make("get", ()).await?
        && event.known_field::<Value>("user_id").await? == Some("".into())
    {
        // Another person wrote something for the same turn. So no single person asks any more.
        return Ok("".into());
    }
    let values = value(near, "_VAR_MAP");
    Ok(match values.make("get", [name]).await? {
        Some(value) => json!(value.make("get", ()).await?),
        None => json!(near),
    })
}

/// The same. `None` is a value that nobody set here.
async fn own_value(near: &Live<'_>, name: &Value) -> Done<Option<Value>> {
    let read = near.other(&named("_bound_session_value"));
    let Some(value) = read.make("", [name]).await? else {
        return Ok(Some(Value::Null));
    };
    Ok((!value.same(near).await?).then(|| json!(value)))
}

/// What the message of the turn says about itself. A message of another kind does not have the method.
async fn from_event(near: &Live<'_>, method: &str) -> Done<Value> {
    let event = value(near, EVENT).make("get", ()).await?;
    let read = match &event {
        Some(event) => event.method(method).await?,
        None => None,
    };
    match read {
        Some(read) => Ok(json!(read.make("", ()).await?)),
        None => Ok(Value::Null),
    }
}

/// Whether people read the answer in a chat app. An app that nobody knows counts as one.
async fn is_chat(near: &Live<'_>, programs: &[String]) -> Done<bool> {
    let read = named("get_session_env");
    let app = match variable(near, "HERMES_PLATFORM").await? {
        Some(app) if !app.is_empty() => app.into(),
        _ => ask(near, &read, json!(["HERMES_SESSION_PLATFORM", ""])).await?,
    };
    let source: Value = ask(near, &read, json!(["HERMES_SESSION_SOURCE", ""])).await?;
    for name in [app, source] {
        let name = if is_true(&name) {
            strip(&text(near, &name).await?).to_lowercase()
        } else {
            String::new()
        };
        if !name.is_empty() && !programs.contains(&name) {
            return Ok(true);
        }
    }
    Ok(false)
}
