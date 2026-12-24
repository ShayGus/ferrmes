//! What the keys for encrypted rooms must know about the rooms.

use serde_json::{Value, json};

use crate::{
    apps::kit::fill,
    commands::{
        function,
        step::{Step, except},
    },
    python::str_of,
    rules::{Rule, live::Live, macros::flow},
};

/// The class for `m.room.encryption`.
const CONTENT: &str = "mautrix.types:RoomEncryptionStateEventContent";

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter_crypto:_CryptoStateStore.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            let fields = json!({
                "_ss": me.given("client_state_store"),
                "_joined_rooms": me.given("joined_rooms"),
                "_client": me.given_or_none("client"),
                "_enc_info_cache": {},
            });
            fill(&me, fields).await
        }
    ),
    flow!(
        "plugins.platforms.matrix.adapter_crypto:_CryptoStateStore.is_encrypted",
        |call| async {
            let me = Live::argument(call, "self");
            let known = me
                .make("get_encryption_info", [me.given("room_id")])
                .await?;
            Step::Ok(known.is_some())
        }
    ),
    flow!(
        "plugins.platforms.matrix.adapter_crypto:_CryptoStateStore.get_encryption_info",
        |call, room_id: String| async { encryption(&Live::argument(call, "self"), &room_id).await }
    ),
    // The bot is the only person of this client, so these are all its rooms.
    flow!(
        "plugins.platforms.matrix.adapter_crypto:_CryptoStateStore.find_shared_rooms",
        |call| async {
            let me = Live::argument(call, "self");
            let rooms = me.part("_joined_rooms").await?;
            me.function::<Value>("builtins:list", [rooms]).await
        }
    ),
];

/// How a room encrypts its messages: from the library, from an earlier question, or from the server.
async fn encryption<'a>(me: &Live<'a>, room: &str) -> Step<Option<Live<'a>>> {
    let store = me.part("_ss").await?;
    let has = async |thing: &Live<'a>, name: &str| {
        me.function::<bool>("builtins:hasattr", (thing, name)).await
    };
    if has(&store, "get_encryption_info").await?
        && let Some(known) = store.make("get_encryption_info", [room]).await?
    {
        return Ok(Some(known));
    }
    let cache = me.part("_enc_info_cache").await?;
    if cache.call("__contains__", [room]).await? {
        return cache.make("__getitem__", [room]).await;
    }
    let Some(client) = me.child("_client").await? else {
        return Ok(None);
    };
    let id = me.other("mautrix.types:RoomID");
    let ask = async {
        let id = id.part_of("", [room]).await?;
        let kind = me.other("mautrix.types:EventType.ROOM_ENCRYPTION");
        client.make("get_state_event", (id, kind)).await
    };
    let answer = match except(ask.await)? {
        Ok(answer) => answer,
        Err(error) => {
            let text: Value = me.function("builtins:str", [&error]).await?;
            let text = str_of(&text);
            tracing::debug!("Matrix: homeserver encryption-info query failed for {room}: {text}");
            return Ok(None);
        }
    };
    let Some(answer) = answer else {
        return Ok(None);
    };
    if !answer.is_true().await? {
        return Ok(None);
    }
    let content = if answer.is_one_of(&[CONTENT]).await? {
        answer
    } else {
        let raw = if has(&answer, "serialize").await? {
            answer.part_of("serialize", ()).await?
        } else {
            answer
        };
        let read = me.other(&format!("{CONTENT}.deserialize"));
        read.part_of("", [raw]).await?
    };
    if has(&store, "set_encryption_info").await? {
        let keep = async {
            let id = id.part_of("", [room]).await?;
            store.run("set_encryption_info", (id, &content)).await
        };
        // The next line keeps it too.
        except(keep.await)?.ok();
    }
    cache.put("", room, &content).await?;
    Ok(Some(content))
}
