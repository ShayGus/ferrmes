//! What a client asks about a chat besides its messages: the state of its goal, its background programs, its helper
//! agents, its tools, a file that it attaches. Each answer is only about things of this chat.

pub(in crate::gateway::busy) mod control;
pub(in crate::gateway::busy) mod file;
pub(in crate::gateway::busy) mod programs;
pub(in crate::gateway::busy) mod read;
pub(in crate::gateway::busy) mod roster;
pub(in crate::gateway::busy) mod tools;

use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::{Step, partial},
    commands::step::refusal,
    rules::{HermesError, live::Live, values::is_word},
};

const KEY_ERROR: &str = "builtins:KeyError";

/// A name of the module `gateway.session_ancillary`. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_ancillary:{name}"))
}

/// A module of Python that something else loaded already.
async fn loaded<'a>(any: &Live<'a>, module: &str) -> Step<Option<Live<'a>>> {
    own(any, "sys.modules").make("get", [module]).await
}

/// Checks that a request has only these fields, and that each field in `needed` is a text.
fn check(params: &Value, known: &[&str], needed: &[&str]) -> Step<()> {
    let empty = Map::new();
    let params = params.as_object().unwrap_or(&empty);
    let has = |name: &&str| text(params, name).is_some_and(|text| !text.is_empty());
    if params.keys().all(|name| known.contains(&name.as_str())) && needed.iter().all(has) {
        Ok(())
    } else {
        Err(refusal("invalid_params"))
    }
}

fn text<'a>(params: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    params.get(name).and_then(Value::as_str)
}

/// The number of the chat of a request. It must be a text.
async fn chat_of(near: &Live<'_>) -> Step<Value> {
    let chat: Value = near.field("session_id").await?;
    if chat.as_str().is_some_and(|chat| !chat.is_empty()) {
        Ok(chat)
    } else {
        Err(refusal("invalid_params"))
    }
}

/// A chat that is open, for a client that may do this with it.
struct Opened<'a> {
    owner: Live<'a>,
    live: Live<'a>,
    near: Live<'a>,
}

/// Only `session.resume` opens a chat. A question about a closed chat is refused.
async fn opened<'a>(connection: &Live<'a>, right: &str) -> Step<Opened<'a>> {
    let near = connection.given("ref");
    let chat = chat_of(&near).await?;
    let owner = connection.part("authority").await?;
    if !owner.call::<bool>("sessions.__contains__", [&chat]).await? {
        return Err(refusal("not_found"));
    }
    let known = (connection, &near, connection.given("params"), right);
    own(connection, "authorize")
        .call::<Value>("", known)
        .await?;
    let live = owner.part_of("sessions.__getitem__", [&chat]).await?;
    Ok(Opened { owner, live, near })
}

/// Whether the state of the chat is still the same one.
async fn is_open(owner: &Live<'_>, near: &Live<'_>, live: &Live<'_>) -> Step<bool> {
    let chat: Value = near.field("session_id").await?;
    match owner.make("sessions.get", [chat]).await? {
        Some(now) => now.same(live).await,
        None => Ok(false),
    }
}

/// Work with a chat that someone can delete at the same time. Then the answer is "not found", and not an error.
async fn while_open<T>(
    owner: &Live<'_>,
    near: &Live<'_>,
    live: &Live<'_>,
    work: impl Future<Output = Step<T>>,
) -> Step<T> {
    match work.await {
        Err(error) if error.is(KEY_ERROR) && !is_open(owner, near, live).await? => {
            Err(refusal("not_found"))
        }
        done => done,
    }
}

/// The number under which the database has the conversation now. A local chat gets a new one when its text gets short.
async fn stored_id(owner: &Live<'_>, near: &Live<'_>) -> Step<Value> {
    own(owner, "physical_target").call("", (owner, near)).await
}

/// Runs a function of this module in a thread, with what it has to know.
async fn in_thread<'a>(any: &Live<'a>, name: &str, known: Value) -> Step<Option<Live<'a>>> {
    let work = any.callback(name, known, &[]).await?;
    own(any, "asyncio.to_thread").make("", [work]).await
}

/// `partial(function_of_this_module, *args)`.
async fn later_call<'a>(any: &Live<'a>, name: &str, args: Vec<Value>) -> Step<Live<'a>> {
    let mut all = vec![json!(own(any, name))];
    all.extend(args);
    partial(any, all, json!({})).await
}

/// Does the work in the scope of a profile, with its settings and its secrets.
async fn in_profile<T>(
    any: &Live<'_>,
    home: Live<'_>,
    work: impl Future<Output = Step<T>>,
) -> Step<T> {
    let scope = any.other("gateway.run:_profile_runtime_scope");
    let scope = scope.open("", [home], json!({})).await?;
    let done = work.await;
    scope.leave(done).await
}

/// The rules of a local chat. A chat of a chat app has none.
async fn policy_of<'a>(opened: &Opened<'a>) -> Step<Option<Live<'a>>> {
    let known = (
        opened.owner.part("runner").await?,
        opened.live.child("source").await?,
    );
    let find = opened
        .owner
        .other("gateway.session_policy:policy_for_source");
    find.make("", known).await
}

/// Whether the chat belongs to a terminal or a window, and not to a chat app.
async fn is_local(live: &Live<'_>) -> Step<bool> {
    match live.child("source").await? {
        Some(source) => Ok(is_word(&source.field("platform").await?, "local")),
        None => Ok(false),
    }
}

fn stale() -> HermesError {
    refusal("stale_generation")
}
