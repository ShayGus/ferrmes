//! The small pictures with which a person or the agent answers a message.

use serde_json::{Value, json};

use super::{
    super::{
        discard::storage,
        loose::is_text,
        step::{Step, new, read_each, refusal},
    },
    Params, authorize, check_names,
};
use crate::gateway::{
    python::strip,
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    Rule::plain("gateway.session_reactions:_parse", &[], |call| {
        let params: Params = call.get("params")?;
        let parsed = parse(&params).map(|items| json!(Tuple { items }));
        Some(crate::gateway::rules::Answer::result(parsed))
    }),
    function!(WRITE, |call| {
        let store = Live::argument(&call, "store");
        let author: Value = call.get("author")?;
        let (chat, role): (Value, Value) = (call.get("target")?, call.get("newest_role")?);
        let reaction = (call.get("row_id")?, role, call.get("emoji")?, author);
        write(&store, &chat, reaction).await
    }),
    function!("gateway.session_reactions:react", |call| {
        let client = Live::argument(&call, "connection");
        let chat = Live::argument(&call, "ref");
        react(&client, &chat, &call.get("params")?).await
    })
    .in_step(),
];

const WRITE: &str = "gateway.session_reactions:_write";

/// The number of the message, or whose newest message it is; the picture, or none to take it away; and who sends it.
type Reaction = (Value, Value, Value, Value);

fn parse(params: &Params) -> Step<Reaction> {
    let names = [
        "session_id",
        "profile",
        "row_id",
        "newest_role",
        "emoji",
        "author",
    ];
    check_names(params, &names)?;
    let get = |name| params.get(name).cloned().unwrap_or_default();
    let (row, role, picture) = (get("row_id"), get("newest_role"), get("emoji"));
    let author = Some(get("author")).filter(is_true);
    let author = author.unwrap_or_else(|| "user".into());
    let is_row = row.is_i64() || row.is_u64();
    let has_message = is_row || (row.is_null() && (role == "user" || role == "assistant"));
    let is_picture = picture.is_null()
        || (is_text(&picture)
            && picture
                .as_str()
                .is_none_or(|picture| !strip(picture).is_empty()));
    if !has_message || !is_picture || (author != "user" && author != "agent") {
        return Err(refusal("invalid_params"));
    }
    let picture = match picture.as_str() {
        Some(text) => strip(text).into(),
        None => picture,
    };
    Ok((row, role, picture, author))
}

/// The number of the message and all its pictures now. There is no list when the message is not in this chat.
async fn write(store: &Live<'_>, chat: &Value, reaction: Reaction) -> Step<Value> {
    let (mut row, role, picture, author) = reaction;
    let answer = |row: &Value, list: Value| {
        let items = (row, list);
        Ok(json!(Tuple { items }))
    };
    if row.is_null() {
        let named = json!({"role": role});
        row = store
            .call_named("messages.latest_row_id", [chat], named)
            .await?;
        if row.is_null() {
            return answer(&row, Value::Null);
        }
    }
    let named = json!({"author": author});
    let set = store.make_named("messages.set_reaction", (chat, &row, picture), named);
    let Some(all) = set.await? else {
        return answer(&row, Value::Null);
    };
    let fields = ["emoji", "author", "at", "seen"];
    let all: Vec<Tuple<(Value, Value, Value, Value)>> = read_each(&all, &fields).await?;
    let all = all.into_iter().map(|reaction| {
        let (picture, author, at, seen) = reaction.items;
        let mut shown = json!({"emoji": picture, "author": author, "at": at});
        if is_true(&seen) {
            shown["seen"] = true.into();
        }
        shown
    });
    answer(&row, all.collect::<Vec<_>>().into())
}

async fn react(client: &Live<'_>, chat: &Live<'_>, params: &Params) -> Step<Value> {
    let (row, role, picture, author) = parse(params)?;
    let authority = client.part("authority").await?;
    let id: Value = chat.field("session_id").await?;
    if !is_true(&id) || !authority.call("sessions.__contains__", [id]).await? {
        return Err(refusal("not_found"));
    }
    authorize(client, chat, params, "session:submit").await?;
    // After a compression the messages belong to another stored chat.
    let target = "gateway.session_ancillary:physical_target";
    let target: Value = client.function(target, (&authority, chat)).await?;
    let store = storage(&authority).await?;
    let args = (
        client.other(WRITE),
        store,
        target,
        row,
        role,
        picture,
        author,
    );
    let write = new("functools:partial", args, json!({}));
    let tracked = "gateway.session_runtime_workers:tracked_write";
    let written: Tuple<(Value, Value)> = client.function(tracked, (authority, write)).await?;
    let (row, all) = written.items;
    if all.is_null() {
        return Err(refusal("not_found"));
    }
    Ok(json!({"row_id": row, "reactions": all}))
}
