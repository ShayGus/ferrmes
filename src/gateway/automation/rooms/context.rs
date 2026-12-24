//! What a room is for, its notes, and the messages that a timed job writes into a room. All of this is in the log of
//! the room, so a turn that began before a change still sees the old text.

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::{
    KEPT,
    checks::clock,
    log::{event_id, room_id},
    storage::placement,
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    busy::made,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Items, Object, Set, is_true},
    },
};

const POST: &str = "cron:";
const NOTICE: &str = "cron-notice:";
const CUT: &str = "\n\n[Output truncated to fit the room.]";
const CONTEXT: &str = "gateway.hosted_room_context:room_context";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.hosted_room_context:_local_authority",
        |call, placement: Value, room_id: Value| async {
            own_room(&Live::argument(call, "store"), &placement, &room_id).await
        }
    )
    .keeps(KEPT),
    flow!(CONTEXT, |call, room_id: Value, before_seq: Value| async {
        let store = Live::argument(call, "store");
        let named = json!({
            "placement": placement(call),
            "room_id": self::room_id(&room_id)?,
            "kind": Object::name("gateway.hosted_room_context:CONTEXT_EVENT_KIND"),
            "before_seq": before_seq,
        });
        let find = "hosted_rooms.latest_event_payload";
        let payload = store.make_named(find, (), named).await?;
        let read = "gateway.hosted_room_context:context_from_payload";
        store.other(read).make("", [payload]).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.hosted_room_context:groups_state_result",
        |call| async {
            let (store, room) = (Live::argument(call, "store"), Live::argument(call, "room"));
            let mut result = json!({"room": room, "change_events": true});
            let end: Value = room.call("get", ["disbanded_at"]).await?;
            if !end.is_null() {
                return Ok(result);
            }
            let id: Value = room.call("__getitem__", ["room_id"]).await?;
            let named = json!({"placement": placement(call), "room_id": id});
            let context = store.other(CONTEXT);
            let context = context.make_named("", [&store], named).await?;
            result["context"] = json!(context);
            if let Some(service) = Live::optional(call, "service") {
                let status = service.make("status", [str_of(&id)]).await?;
                result["driver_status"] = json!(status);
            }
            Ok(result)
        }
    )
    .keeps(&["room", "service", "store"]),
    flow!(
        "gateway.hosted_room_context:set_room_context",
        |call,
         room_id: Value,
         event_id: Value,
         purpose: Value,
         notes: Value,
         routing: Value,
         lead_member_id: Value,
         now: Value| async {
            let store = Live::argument(call, "store");
            let placement = placement(call);
            let state = own_room(&store, &placement, &room_id).await?;
            let members = state.some("members").cloned();
            let members: Items<Dictionary> = members
                .and_then(|members| serde_json::from_value(members).ok())
                .unwrap_or(Items(Vec::new()));
            let seated = members
                .0
                .iter()
                .map(|member| str_of(&member.value("member_id")));
            let mut items: Vec<_> = seated.collect();
            items.sort_unstable();
            items.dedup();
            let seated = Set {
                items,
                is_frozen: false,
            };
            let named = json!({
                "placement": placement,
                "room_id": state.value("room_id"),
                "event_id": self::event_id(&event_id)?,
                "purpose": purpose,
                "notes": notes,
                "routing": routing,
                "lead_member_id": lead_member_id,
                "seated_member_ids": seated,
                "authority_gateway_id": state.value("authority_gateway_id"),
                "authority_epoch": state.value("authority_epoch"),
                "now": clock(&store, &now).await?,
            });
            let save = "hosted_rooms.save_room_settings";
            let saved = store.make_named(save, (), named).await?;
            store.other("builtins:dict").part_of("", [saved]).await
        }
    )
    .keeps(KEPT),
    plain!(
        "gateway.hosted_room_context:scheduled_post_kind",
        &[],
        |_call, actor: Dictionary| post_kind(&actor)
    ),
    flow!(
        "gateway.hosted_room_context:post_scheduled_message",
        |call,
         room_id: Value,
         job_id: String,
         job_name: Value,
         run_key: String,
         text: String,
         notice: Value,
         now: Value| async {
            let post = Post {
                store: Live::argument(call, "store"),
                placement: placement(call),
                room: room_id,
                job: job_id,
                name: job_name,
                run: run_key,
                is_notice: is_true(&notice),
                notice: str_of(&notice),
            };
            post.write(text, &now).await
        }
    )
    .keeps(KEPT),
];

/// The state of a room that this gateway writes.
async fn own_room(store: &Live<'_>, placement: &Value, room: &Value) -> Done<Dictionary> {
    let rooms = store.other("gateway.hosted_rooms:room_state");
    let named = json!({"placement": placement, "room_id": room});
    let state: Dictionary = rooms.call_named("", [store], named).await?;
    let own = "gateway.hosted_rooms:local_authority_gateway_id";
    let own: Value = store.function(own, ()).await?;
    if state.value("authority_gateway_id") != own {
        let class = "persistence.gateway.hosted_rooms:AuthorityConflictError";
        let text = "This Group Chat is managed by another gateway.";
        return Err(HermesError::new(class, text));
    }
    Ok(state)
}

/// Whether a timed job wrote the message, or the notice about a job that failed. The messages of a person are neither.
pub(super) fn post_kind(actor: &Dictionary) -> Option<&'static str> {
    if actor.value("kind") != "user" {
        return None;
    }
    let id = actor.some("id").map_or_default(str_of);
    if id.starts_with(NOTICE) {
        return Some("notice");
    }
    id.starts_with(POST).then_some("post")
}

/// A text that fits into a room. The cut is never in the middle of a sign.
fn fitting(text: String, most: usize) -> String {
    if text.len() <= most {
        return text;
    }
    let end = text.floor_char_boundary(most.saturating_sub(CUT.len()));
    format!("{}{CUT}", &text[..end])
}

/// The id of a job with only the signs of a name.
fn job_label(id: &str, most: usize) -> String {
    let sign = |sign: char| {
        if sign.is_ascii_alphanumeric() || "._:-".contains(sign) {
            sign
        } else {
            '-'
        }
    };
    let label: String = id.chars().map(sign).take(most).collect();
    if label.is_empty() {
        "job".into()
    } else {
        label
    }
}

/// The result of one run of a timed job. The same run writes only one time.
struct Post<'a> {
    store: Live<'a>,
    placement: Value,
    room: Value,
    job: String,
    name: Value,
    run: String,
    is_notice: bool,
    /// `str(notice)`, for the id.
    notice: String,
}

impl Post<'_> {
    async fn write(&self, text: String, now: &Value) -> Done<Value> {
        let store = &self.store;
        let state = own_room(store, &self.placement, &self.room).await?;
        let room = state.value("room_id");
        let id = [&str_of(&room), &self.job, &self.run, &self.notice];
        let id = id.map(String::as_str).join("\0");
        let id = base16ct::lower::encode_string(&Sha256::digest(id));
        let most = made(
            "builtins:int",
            &[Object::name(
                "gateway.hosted_room_discussion:MAX_USER_TEXT_BYTES",
            )],
        );
        let most: usize = store.function("builtins:int", [most]).await?;
        let payload = json!({
            "text": fitting(text, most), "thread_id": format!("cron-{}", &id[..24]),
        });
        let check = "gateway.hosted_room_discussion:validate_user_payload";
        let payload: Value = store.function(check, [payload]).await?;
        let prefix = if self.is_notice { NOTICE } else { POST };
        let label = job_label(&self.job, 128 - prefix.len());
        let name = if is_true(&self.name) {
            str_of(&self.name)
        } else {
            self.job.clone()
        };
        let name: String = name.chars().take(200).collect();
        let event = format!("cron-post:{}", &id[..40]);
        let named = json!({
            "placement": self.placement,
            "room_id": self.room,
            "event_id": event,
            "kind": "message.user",
            "actor": {"kind": "user", "id": format!("{prefix}{label}"), "display_name": name},
            "payload": payload,
            "authority_gateway_id": state.value("authority_gateway_id"),
            "authority_epoch": state.value("authority_epoch"),
            "now": now,
        });
        let append = store.other("gateway.hosted_rooms:append_event");
        let error = match append.call_named("", [store], named).await {
            Err(error) => error,
            done => return done,
        };
        let conflict = "persistence.gateway.hosted_rooms:EventConflictError";
        if !is_a(store, &error, &[conflict]).await? {
            return Err(error);
        }
        // The run came a second time with another text. The first message is there, so the job is ready.
        let named = json!({"placement": self.placement, "room_id": room, "event_id": event});
        let find = "hosted_rooms.event_by_id";
        let old: Option<Dictionary> = store.call_named(find, (), named).await?;
        let Some(mut old) = old else {
            return Err(error);
        };
        old.put("idempotent", true);
        Ok(old.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_ends_with_a_note() {
        assert_eq!(fitting("short".into(), 50), "short");
        let text = fitting("ä".repeat(40), 51);
        assert_eq!(text, format!("{}{CUT}", "ä".repeat(6)));
    }

    #[test]
    fn a_label_has_the_signs_of_a_name() {
        assert_eq!(job_label("my job/1", 20), "my-job-1");
        assert_eq!(job_label("", 20), "job");
    }

    #[test]
    fn a_job_is_not_a_person() {
        let kind = |kind: &str, id: &str| {
            post_kind(&Dictionary::of(&json!({"kind": kind, "id": id})).unwrap())
        };
        assert_eq!(kind("user", "cron:a"), Some("post"));
        assert_eq!(kind("user", "cron-notice:a"), Some("notice"));
        assert_eq!(kind("user", "desktop"), None);
        assert_eq!(kind("member", "cron:a"), None);
    }
}
