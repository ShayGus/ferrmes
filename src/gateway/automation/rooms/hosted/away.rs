//! The way to a member that another program on this computer serves. It has the same steps as the way in this program,
//! and it sends each of them to the other program.

use std::time::Duration;

use serde_json::{Value, json};

use super::super::log::hash;
use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    automation::tools::{REFUSAL, with_all},
    busy::{NONE, made},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::HermesPath,
    },
    turn::tools::{set_all, tell},
};

const LOCK: &str = "_lock";
/// The time between two looks for the end of a turn.
const WAIT: Duration = Duration::from_millis(250);
/// The most turns in one question.
const MOST_IDS: usize = 256;
/// One look for the end of a turn. It is a call of its own, so Python can forget its objects at the end of the look.
const LOOK: &str = "gateway.session_hosted_transport:HostedRoomOwnerRPC._watch.<locals>.a_look";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_hosted_transport:HostedRoomOwnerRPC.__init__",
        |call, source_home: Value, room_id: Value, member_id: Value, profile: Value| async {
            let rpc = Live::argument(call, "self");
            let path = |value: &Value| made("pathlib:Path", &[value]);
            let binding = json!({
                "source_home": made("builtins:str", &[path(&source_home)]),
                "selector": {"room_id": room_id, "member_id": member_id, "profile": profile},
            });
            let rows = [
                ("home", path(&json!(rpc.given("home")))),
                ("member_id", member_id.clone()),
                ("binding", binding),
                ("callbacks", json!({})),
                (LOCK, made("threading:Lock", &NONE)),
                ("_monitor", Value::Null),
            ];
            set_all(&rpc, &rows).await
        }
    ),
    flow!(
        "gateway.session_hosted_transport:HostedRoomOwnerRPC._call",
        |call, operation: String, params: Dictionary| async {
            Away(Live::argument(call, "self"))
                .ask(&operation, params)
                .await
        }
    ),
    flow!(
        "gateway.session_hosted_transport:HostedRoomOwnerRPC.history",
        |call, profile: Value, session_id: Value, source: Value| async {
            let rpc = Away(Live::argument(call, "self"));
            let named = json!({"profile": profile, "session_id": session_id, "source": source});
            rpc.history(named).await
        }
    ),
    flow!(
        "gateway.session_hosted_transport:HostedRoomOwnerRPC._deliver",
        |call, history: Vec<Dictionary>| async {
            Away(Live::argument(call, "self")).deliver(&history).await
        }
    ),
    flow!(
        "gateway.session_hosted_transport:HostedRoomOwnerRPC._watch",
        |call, session_id: Value| async {
            let rpc = Live::argument(call, "self");
            let known = json!({"self": rpc, "session_id": session_id});
            let look = rpc.callback(LOOK, known, &[]).await?;
            let look = must(look)?;
            // After an error the turns stay in the list, and the next look of the room at the chat finds their ends.
            while look.call::<bool>("", ()).await? {}
            Ok(())
        }
    ),
    inner!(LOOK, |call, session_id: Value| async {
        let rpc = Away(Live::argument(call, "self"));
        match rpc.look(&session_id).await {
            Err(error) => {
                let expected = ["builtins:OSError", "builtins:ValueError"];
                if is_a(&rpc.0, &error, &expected).await? {
                    return Ok(false);
                }
                Err(error)
            }
            looked => looked,
        }
    }),
];

/// `gateway.session_hosted_transport:HostedRoomOwnerRPC` of Hermes.
struct Away<'a>(Live<'a>);

impl Away<'_> {
    async fn ask(&self, operation: &str, mut params: Dictionary) -> Done<Value> {
        let waits = params.take("on_terminal");
        let is_new = operation == "submit";
        if is_new {
            // The socket takes 64 KiB, and a message in a room can be longer.
            let prompt = str_of(&params.take("prompt"));
            params.put("prompt_sha256", hash(prompt));
        }
        let task = params.value("task");
        if task["$"] == super::IDENTITY {
            params.put("task", task["f"].clone());
        }
        let binding: Dictionary = self.0.field("binding").await?;
        let home: HermesPath = self.0.field("home").await?;
        let mut turn = binding;
        turn.put("operation", operation);
        turn.put("params", params.clone());
        let send = self
            .0
            .other("gateway.session_hosted_transport:owner_request");
        let answer: Value = send.call("", (&home, "hosted-producer", turn)).await?;
        let answered = Dictionary::or_empty(Some(&answer));
        if ["create", "resume", "resolve_exact"].contains(&operation) && !answer.is_null() {
            let id = answered.value("session_id");
            let place = (super::homes::text(&home.path), id);
            let place = made("gateway.session_contract:SessionRef", &place);
            self.0.set("ref", place).await?;
        }
        if is_new && !waits.is_null() {
            let id = answered.value("admission_id");
            self.wait(&id, &waits, &params.value("session_id")).await?;
        }
        if operation == "history" || operation == "results" {
            tell(&self.0, "_deliver", [&answer]).await?;
        }
        Ok(answer)
    }

    /// Keeps the function that wants the end of a turn. One thread looks for the ends of all turns.
    async fn wait(&self, id: &Value, waits: &Value, chat: &Value) -> Done<()> {
        let keep = async {
            self.0.put("callbacks", id, waits).await?;
            if let Some(thread) = self.0.child("_monitor").await?
                && thread.call::<bool>("is_alive", ()).await?
            {
                return Ok(());
            }
            let look = self.0.part("_watch").await?;
            let named = json!({"target": look, "args": [chat], "daemon": true});
            let thread = self.0.other("threading:Thread");
            let thread = thread.part_of_named("", (), named).await?;
            self.0.set("_monitor", &thread).await?;
            tell(&thread, "start", ()).await
        };
        self.0.hold(LOCK, keep).await
    }

    /// The whole chat, or only the receipts when it is too long for one answer. The room needs only the receipts.
    async fn history(&self, named: Value) -> Done<Vec<Dictionary>> {
        let whole = self.0.call_named("_call", ["history"], named.clone()).await;
        match whole {
            Err(error)
                if is_a(&self.0, &error, &[REFUSAL]).await?
                    && error.field("reason") == "response_too_large" => {}
            whole => return whole,
        }
        let mut receipts: Vec<Dictionary> = self.0.call_named("results", (), named).await?;
        for receipt in &mut receipts {
            receipt.put("role", "assistant");
            receipt.put("content", receipt.value("text"));
        }
        Ok(receipts)
    }

    async fn deliver(&self, rows: &[Dictionary]) -> Done<()> {
        for row in rows {
            let id = row.value("settlement_id");
            let take = self.0.make("callbacks.pop", (id, Value::Null));
            if let Some(waits) = self.0.hold(LOCK, take).await? {
                tell(&waits, "", [row]).await?;
            }
        }
        Ok(())
    }

    /// Asks for the ends of the turns. It gives false when nobody waits any more.
    async fn look(&self, chat: &Value) -> Done<bool> {
        let list = self
            .0
            .function("builtins:list", [self.0.part("callbacks").await?]);
        let mut ids: Vec<Value> = self.0.hold(LOCK, list).await?;
        if ids.is_empty() {
            return Ok(false);
        }
        ids.truncate(MOST_IDS);
        let binding: Dictionary = self.0.field("binding").await?;
        let named = json!({
            "profile": binding.part("selector").value("profile"), "session_id": chat,
            "source": "bot_room",
        });
        let named = with_all(named, json!({"admission_ids": ids}));
        self.0.make_named("results", (), named).await?;
        tokio::time::sleep(WAIT).await;
        Ok(true)
    }
}
