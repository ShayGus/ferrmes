//! Reads the messages of a chat that opens again. While another program writes to the database, it tries again once.

use serde_json::{Value, json};

use super::super::step::{Step, each, is_a, new};
use crate::gateway::rules::{HermesError, Rule, live::Live, values::Tuple};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.resume:read_with_retry", |call| {
        let read = Live::argument(&call, "read");
        let found = match read.make("", ()).await {
            Err(error) => match wait(&read, error).await {
                Ok(()) => read.make("", ()).await,
                Err(error) => Err(error),
            },
            found => found,
        };
        found.map(|found| json!(found))
    }),
    function!("tui_gateway.resume:child_history", |call| {
        let store = Live::argument(&call, "persistence");
        let (id, repair) = (call.get("target")?, call.get("repair")?);
        own_messages(&store, &id, &repair).await
    }),
    function!("tui_gateway.resume:resume_with_prefix", |call| {
        let store = Live::argument(&call, "persistence");
        all_messages(&store, &call.get("target")?).await
    }),
    function!("tui_gateway.resume:read_history", |call| {
        let store = Live::argument(&call, "persistence");
        let (id, is_short) = (call.get("target")?, call.get("omit_messages")?);
        match history(&store, &id, is_short).await {
            Err(error) => match wait(&store, error).await {
                Ok(()) => history(&store, &id, is_short).await,
                Err(error) => Err(error),
            },
            found => found,
        }
    }),
];

/// Waits a short time when another program had the database. Another error goes on.
async fn wait(any: &Live<'_>, error: HermesError) -> Step<()> {
    if !is_a(any, &error, &["tui_gateway.resume:StoreContention"]).await? {
        return Err(error);
    }
    let wait = "tui_gateway.resume:time.sleep";
    any.function::<Value>(wait, [0.25]).await.map(|_| ())
}

/// The messages in the form that a model reads.
async fn for_model(messages: &Live<'_>) -> Step<Value> {
    let make = messages.other("operator:methodcaller");
    let make = make.part_of("", ["as_openai_message"]).await?;
    each(&make, messages).await.map(|messages| json!(messages))
}

/// The messages of the chat without those of the chats before it.
async fn own_messages(store: &Live<'_>, id: &Value, repair: &Value) -> Step<Value> {
    let named = json!({"repair_alternation": repair, "include_row_ids": true});
    let what = new("tui_gateway.resume:ConversationRequest", (), named);
    let read = "messages.read_conversation";
    for_model(&store.part_of(read, (id, what)).await?).await
}

/// The messages for the model, those that the person sees, and those of the chats before it.
async fn all_messages(store: &Live<'_>, id: &Value) -> Step<Value> {
    let messages = store.part("messages").await?;
    let read = messages.child("read_resume_with_prefix").await?;
    let chat = match read {
        Some(read) => read.part_of("", [id]).await?,
        None => messages.part_of("read_resume_conversations", [id]).await?,
    };
    let before = match chat.child("ancestor_prefix").await? {
        Some(before) => before,
        None => {
            store
                .part_of("lineage.ancestor_display_prefix", [id])
                .await?
        }
    };
    let items = (
        for_model(&chat.part("model").await?).await?,
        for_model(&chat.part("display").await?).await?,
        for_model(&before).await?,
    );
    Ok(json!(Tuple { items }))
}

/// It is `tui_gateway.resume:read_history.<locals>.read` of Hermes.
async fn history(store: &Live<'_>, id: &Value, is_short: bool) -> Step<Value> {
    store
        .call::<Value>("sessions.retire_undrained_queue_rows", [id])
        .await?;
    let open = store.other("persistence_assembly:open_long_read");
    let scope = open.open("", [store], json!({})).await?;
    let reader = scope.object()?;
    let read = async {
        if is_short {
            let messages = own_messages(&reader, id, &true.into()).await?;
            let items = (messages, json!([]), json!([]));
            Ok(json!(Tuple { items }))
        } else {
            all_messages(&reader, id).await
        }
    };
    let read = read.await;
    scope.leave(read).await
}
