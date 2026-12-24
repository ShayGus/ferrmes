//! The way to a member on another gateway. The program that runs the turns uses it as it uses the way to a member of its
//! own gateway.

use std::collections::HashMap;

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::KEPT;
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::{
        rooms::{driver::can, links::task},
        tools::with_all,
    },
    python::str_of,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Record, Tuple, is_true},
    },
    turn::tools::{attributes, inside, or_nothing, set_all},
};

/// The version of a turn between two gateways.
const VERSION: i64 = 2;
const SOURCE: &str = "bot_room";
const GENERATION: &str = "execution_generation";

pub(in crate::gateway::automation) const RULES: &[Rule] =
    &[
        flow!(
            "tui_gateway.hosted_room_peer_transport:route_identity",
            |call,
             placement: Value,
             home_install_id: String,
             room_id: String,
             member_id: String| async {
                let store = Live::argument(call, "store");
                let list = store.other("gateway.hosted_rooms:list_room_link_records");
                let named = json!({"placement": placement});
                let known: Vec<Dictionary> = list.call_named("", [&store], named).await?;
                let mut known = known.iter();
                let known = known.find(|row| {
                    row.value("room_id") == room_id && row.value("member_id") == member_id
                });
                let items = identity(known, &home_install_id, &room_id, &member_id);
                Done::Ok(Tuple { items })
            }
        )
        .keeps(KEPT),
        flow!(
            "tui_gateway.hosted_room_peer_transport:build_member_dispatch",
            |call,
             room_id: Value,
             task_id: Value,
             target_profile: Value,
             execution_generation: Value,
             source_event_seq: Value,
             prompt: String,
             trace_id: Value| async {
                let turn = Turn {
                    room: room_id,
                    task: task_id,
                    profile: target_profile,
                    generation: execution_generation,
                    event: source_event_seq,
                    prompt,
                    trace: trace_id,
                };
                let route = Live::argument(call, "route");
                turn.dispatch(&Live::argument(call, "binding"), &route)
                    .await
            }
        )
        .keeps(KEPT),
        flow!(
            "tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport.__init__",
            |call, source_event_seq: Value, task_id: Value, execution_generation: Value| async {
                let event = source_event_seq.as_i64().filter(|event| *event >= 1);
                let wrong = || wrong("peer room source_event_seq must be positive");
                let event = event.ok_or_else(wrong)?;
                let [binding, route, client] =
                    ["binding", "route", "client"].map(|name| Live::argument(call, name));
                let rows = [
                    ("binding", json!(binding)),
                    ("route", json!(route)),
                    ("client", json!(client)),
                    ("source_event_seq", json!(event)),
                    ("task_id", task_id),
                    (GENERATION, execution_generation),
                    ("_session_id", Value::Null),
                    ("_dispatch", Value::Null),
                ];
                set_all(&Live::argument(call, "self"), &rows).await?;
                if can(&client, "bind_room_scope").await? {
                    let named = json!({
                        "room_id": inside(&binding, "room_id"),
                        "home_install_id": inside(&route, "home_install_id"),
                        "authority_gateway_id": inside(&binding, "gateway_id"),
                        "authority_epoch": inside(&binding, "authority_epoch"),
                        "member_id": inside(&route, "member_id"),
                        "target_install_id": inside(&route, "target_install_id"),
                        "target_profile": inside(&route, "target_profile"),
                    });
                    client.make_named("bind_room_scope", (), named).await?;
                }
                Ok(())
            }
        )
        .keeps(KEPT),
        flow!(
            "tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport.resolve_exact",
            |call, profile: Value, title: Value, source: Value| async {
                let way = Way::of(call);
                let more = json!({"create": false});
                way.prepare(&profile, &source, Some(&title), more).await
            }
        ),
        flow!(
            "tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport.create",
            |call, profile: Value, title: Value, source: Value| async {
                let way = Way::of(call);
                let more = json!({"create": true});
                let chat = way.prepare(&profile, &source, Some(&title), more).await?;
                let chat = chat.ok_or_else(|| missing("peer did not create the room session"))?;
                let id = chat.some("session_id").or_else(|| chat.some("id"));
                let id = id.map(str_of).unwrap_or_default();
                way.0.set("_session_id", id).await?;
                Ok(chat)
            }
        ),
        flow!(
            "tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport.resume",
            |call, profile: Value, session_id: Value, source: Value| async {
                let way = Way::of(call);
                let more = json!({"create": false, "expected_session_id": session_id});
                let chat = way.prepare(&profile, &source, None, more).await?;
                let chat = chat.ok_or_else(|| missing("peer room session is unavailable"))?;
                way.0.set("_session_id", session_id).await?;
                Ok(chat)
            }
        ),
        flow!(
            "tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport.submit",
            |call,
             profile: Value,
             session_id: Value,
             prompt: String,
             source: Value,
             task: Record<Dictionary>,
             execution_generation: Value,
             member_id: Value,
             attachments: Value| async {
                if is_true(&attachments) {
                    let text = "attachments_unsupported_on_route: peer route cannot carry files";
                    return Err(wrong(text));
                }
                let submit = Submit {
                    chat: session_id,
                    prompt,
                    task: task.fields,
                    generation: execution_generation,
                    member: member_id,
                };
                let done = Live::argument(call, "on_terminal");
                Way::of(call).submit(&profile, &source, submit, &done).await
            }
        )
        .keeps(&["on_terminal"]),
        flow!(
            "tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport.history",
            |call, profile: Value, session_id: Value, source: Value| async {
                Way::of(call)
                    .look("history", &profile, &session_id, &source)
                    .await
            }
        ),
        flow!(
            "tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport.info",
            |call, profile: Value, session_id: Value, source: Value| async {
                Way::of(call)
                    .look("status", &profile, &session_id, &source)
                    .await
            }
        ),
        flow!(
            "tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport.interrupt",
            |call, profile: Value, source: Value, expected_task_id: Value| async {
                Way::of(call)
                    .stop(&profile, &source, &expected_task_id)
                    .await
            }
        ),
    ];

fn wrong(text: &str) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

fn missing(text: &str) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

fn hash(text: &[u8]) -> String {
    base16ct::lower::encode_string(&Sha256::digest(text))
}

/// The name of the stop and the name of the trace for a member. Both are in each turn, and the other gateway compares
/// the whole turn when it comes again, so a new permit must not change them. Only the first route of a member gets new
/// ones.
fn identity(known: Option<&Dictionary>, home: &str, room: &str, member: &str) -> (String, String) {
    let part = |name: &str| known.and_then(|row| row.some(name)).map(str_of);
    if let (Some(stop), Some(trace)) = (part("cancellation_scope_id"), part("trace_id")) {
        return (stop, trace);
    }
    let seed = [home, room, member].join("\0");
    let trace = format!("trace-{}", &hash(seed.as_bytes())[..32]);
    (format!("cancel-{room}"), trace)
}

/// The gateway of a room, and the number of its time as the owner.
pub(in crate::gateway::automation::rooms) const OWNER: [&str; 2] =
    ["gateway_id", "authority_epoch"];

/// One turn for another gateway.
pub(in crate::gateway::automation::rooms) struct Turn {
    pub(in crate::gateway::automation::rooms) room: Value,
    pub(in crate::gateway::automation::rooms) task: Value,
    pub(in crate::gateway::automation::rooms) profile: Value,
    pub(in crate::gateway::automation::rooms) generation: Value,
    pub(in crate::gateway::automation::rooms) event: Value,
    pub(in crate::gateway::automation::rooms) prompt: String,
    pub(in crate::gateway::automation::rooms) trace: Value,
}

impl Turn {
    async fn dispatch(&self, binding: &Live<'_>, route: &Live<'_>) -> Done<Record<Dictionary>> {
        let owner = attributes(binding, OWNER).await?;
        let names = [
            "home_install_id",
            "member_id",
            "target_install_id",
            "cancellation_scope_id",
            "capability_digest",
            "execution_policy_digest",
        ];
        let route = names.into_iter().zip(attributes(route, names).await?);
        let route: HashMap<_, _> = route.collect();
        let sent = self.sent(owner, |name| route.get(name).cloned().unwrap_or_default())?;
        Ok(task::record(sent))
    }

    /// The turn with everything that the other gateway checks. `route` gives the parts of the way to the member.
    pub(in crate::gateway::automation::rooms) fn sent(
        &self,
        [gateway, epoch]: [Value; 2],
        route: impl Fn(&str) -> Value,
    ) -> Done<Dictionary> {
        task::task(&json!({
            "protocol_version": VERSION,
            "room_id": self.room,
            "home_install_id": route("home_install_id"),
            "authority_gateway_id": gateway,
            "authority_epoch": epoch,
            "member_id": route("member_id"),
            "target_install_id": route("target_install_id"),
            "target_profile": self.profile,
            "task_id": self.task,
            "execution_generation": self.generation,
            "source_event_seq": self.event,
            "cancellation_scope_id": route("cancellation_scope_id"),
            "prompt": self.prompt,
            "prompt_digest": hash(self.prompt.as_bytes()),
            "capability_digest": route("capability_digest"),
            "execution_policy_digest": route("execution_policy_digest"),
            "trace_id": self.trace,
        }))
    }
}

/// What the program that runs the turns gives for a new turn.
struct Submit {
    chat: Value,
    prompt: String,
    task: Dictionary,
    generation: Value,
    member: Value,
}

struct Way<'a>(Live<'a>);

impl<'a> Way<'a> {
    fn of(call: &'a Call) -> Self {
        Self(Live::argument(call, "self"))
    }

    /// The values behind these paths, with one look at Python.
    async fn facts<const N: usize>(&self, paths: [&str; N]) -> Done<[Value; N]> {
        let facts = paths.map(|path| inside(&self.0, path)).to_vec();
        let facts: Vec<Value> = self.0.function("builtins:list", [facts]).await?;
        let wrong = |_| missing("Python gave another number of values");
        facts.try_into().map_err(wrong)
    }

    /// The room and the permit, after the check that the caller means this member.
    /// `tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport._validate_coordinates` of Hermes, and
    /// `tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport._scoped` of Hermes.
    async fn checked(
        &self,
        profile: &Value,
        source: &Value,
        title: Option<&Value>,
    ) -> Done<(Value, Value)> {
        let paths = ["binding.room_id", "route.grant", "route.target_profile"];
        let [room, grant, own] = self.facts(paths).await?;
        if source != SOURCE {
            return Err(wrong("peer room transport requires source=bot_room"));
        }
        if *profile != own {
            return Err(wrong(
                "peer room transport profile does not match its grant",
            ));
        }
        let expected = format!("Group: {}", str_of(&room));
        if title.is_some_and(|title| !title.is_null() && *title != expected) {
            let text = "peer room transport title does not match room identity";
            return Err(wrong(text));
        }
        Ok((room, grant))
    }

    /// `tui_gateway.hosted_room_peer_transport:PeerHostedRoomTransport._prepare` of Hermes.
    async fn prepare(
        &self,
        profile: &Value,
        source: &Value,
        title: Option<&Value>,
        more: Value,
    ) -> Done<Option<Dictionary>> {
        let (room, grant) = self.checked(profile, source, title).await?;
        let named = json!({
            "room_id": room, "grant": grant, "profile": profile, "source": source,
        });
        let named = with_all(named, more);
        self.0.call_named("client.prepare", (), named).await
    }

    async fn submit(
        &self,
        profile: &Value,
        source: &Value,
        submit: Submit,
        done: &Live<'_>,
    ) -> Done<Dictionary> {
        let paths = [
            "route.member_id",
            "route.trace_id",
            "source_event_seq",
            "_session_id",
        ];
        let [member, trace, event, chat] = self.facts(paths).await?;
        // The permit names one member, so a turn of another member took the wrong way.
        if !submit.member.is_null() && submit.member != member {
            return Err(wrong("peer room transport member does not match its grant"));
        }
        let (_, grant) = self.checked(profile, source, None).await?;
        if !chat.is_null() && chat != submit.chat {
            return Err(wrong("peer room session changed during admission"));
        }
        let trace = if is_true(&trace) {
            trace
        } else {
            format!("trace-{}", uuid::Uuid::new_v4().simple()).into()
        };
        let turn = Turn {
            room: submit.task.value("room_id"),
            task: submit.task.value("task_id"),
            profile: profile.clone(),
            generation: submit.generation,
            event,
            prompt: submit.prompt,
            trace,
        };
        let (binding, route) = (self.0.part("binding").await?, self.0.part("route").await?);
        let dispatch = turn.dispatch(&binding, &route).await?;
        let rows = [
            ("_dispatch", json!(dispatch)),
            ("task_id", turn.task.clone()),
            (GENERATION, turn.generation.clone()),
            ("_session_id", submit.chat),
        ];
        set_all(&self.0, &rows).await?;
        let named = json!({"dispatch": dispatch.fields, "grant": grant});
        let answer: Dictionary = self.0.call_named("client.dispatch", (), named).await?;
        let status = or_nothing(&answer.value("status"));
        if matches!(status.as_str(), "settled" | "failed" | "cancelled") {
            done.make("", [&answer]).await?;
        }
        Ok(answer)
    }

    /// Asks the other gateway about the turn of this way.
    async fn look(&self, what: &str, profile: &Value, chat: &Value, source: &Value) -> Done<Value> {
        let (room, grant) = self.checked(profile, source, None).await?;
        let named = json!({
            "room_id": room, "grant": grant, "profile": profile, "session_id": chat,
            "task_id": inside(&self.0, "task_id"),
            GENERATION: inside(&self.0, GENERATION),
        });
        let look = format!("client.{what}");
        self.0.call_named(&look, (), named).await
    }

    /// Stops the turn if it is still the one that the caller means.
    async fn stop(&self, profile: &Value, source: &Value, task: &Value) -> Done<Value> {
        let (_, grant) = self.checked(profile, source, None).await?;
        let dispatch: Option<Record<Dictionary>> = self.0.field("_dispatch").await?;
        if let Some(dispatch) = dispatch {
            if dispatch.fields.value("task_id") != *task {
                return Ok(Value::Null);
            }
            let named = json!({"dispatch": dispatch.fields, "grant": grant});
            return self.0.call_named("client.stop", (), named).await;
        }
        let [known, generation] = self.facts(["task_id", GENERATION]).await?;
        let client = inside(&self.0, "client");
        if known != *task
            || !is_true(&generation)
            || !self
                .0
                .function("builtins:hasattr", (client, "stop_receipt"))
                .await?
        {
            return Ok(Value::Null);
        }
        let named = json!({"task_id": task, GENERATION: generation, "grant": grant});
        self.0.call_named("client.stop_receipt", (), named).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_permit_keeps_the_names_of_a_member() {
        let new = identity(None, "home", "room", "member");
        assert_eq!(new.0, "cancel-room");
        assert_eq!(new.1.len(), "trace-".len() + 32);
        let mut row = Dictionary::default();
        row.put("cancellation_scope_id", "stop");
        row.put("trace_id", "");
        assert_eq!(identity(Some(&row), "home", "room", "member"), new);
        row.put("trace_id", "old");
        let known = identity(Some(&row), "home", "room", "member");
        assert_eq!(known, ("stop".to_owned(), "old".to_owned()));
    }
}
