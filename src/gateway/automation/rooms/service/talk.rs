//! What a person does in a room: make it, write in it, change its members, and let a talk go on.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{LOG_MOVED, NOT_OURS, PLANS, Service, prepare::TRIES, routes::owner_of, status_of};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    automation::rooms::{
        ROOM_ERROR,
        hosted::members::unseatable,
        log::{event_id, not_negative, room_id},
        plan::{self, events::user_payload, router},
    },
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Items, members},
    },
    turn::tools::{inside, or_nothing, tell},
};

/// The event is in the room already, with another content.
const IS_THERE: &str = "persistence.gateway.hosted_rooms:EventConflictError";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.continue_room",
        |call, room_id: Value, discussion_event_id: String| async {
            Service::of(call)
                .go_on(&room_id, &discussion_event_id)
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.create_room",
        |call, room_id: Value, name: Value, members: Value| async {
            let service = Service::of(call);
            let names: Items<String> = service.0.call("local_profiles", ()).await?;
            let members = plan::seats(&members, &names.0)?;
            let named = json!({
                "room_id": room_id, "name": name, "members": members,
                "authority_gateway_id": service.own_id().await?,
            });
            let room: Dictionary = service.log("create_room", named).await?;
            service.wake().await?;
            Ok(room)
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.replace_members",
        |call,
         room_id: Value,
         event_id: Value,
         expected_revision: Value,
         members: Value,
         eligible_profiles: Value,
         refused_profiles: Value| async {
            let change = Change {
                room: self::room_id(&room_id)?.into(),
                event: format!("members:{}", self::event_id(&event_id)?),
                revision: not_negative(&expected_revision, "expected_revision")?,
                members,
                eligible: names_in(&eligible_profiles),
                refused: Dictionary::or_empty(Some(&refused_profiles)),
            };
            // The id with its new start must also be a good one.
            self::event_id(&change.event.as_str().into())?;
            let service = Service::of(call);
            service.locked(PLANS, service.change_members(&change)).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_service:HostedRoomService.send",
        |call, room_id: Value, event_id: Value, payload: Value| async {
            Service::of(call).send(&room_id, &event_id, &payload).await
        }
    ),
];

/// The names in a collection of Python. `None` means that there is no collection.
fn names_in(value: &Value) -> Option<Vec<String>> {
    let names = members(value).map(|names| names.iter().map(str_of).collect());
    // A dictionary has its names as keys.
    names.or_else(|| {
        Some(
            Dictionary::of(value)?
                .0
                .iter()
                .map(|(name, _)| str_of(name))
                .collect(),
        )
    })
}

/// New members for a room.
struct Change {
    room: Value,
    event: String,
    revision: i64,
    members: Value,
    /// The bots that this person can add. Without it, all bots of this gateway.
    eligible: Option<Vec<String>>,
    /// The bots that nobody can add now, with the reason.
    refused: Dictionary,
}

/// The names of the bots of this gateway in a list of members.
fn local_names(members: &[Dictionary]) -> impl Iterator<Item = String> {
    let locals = members
        .iter()
        .filter(|member| member.part("target").value("kind") != "peer");
    locals.map(|member| str_of(&member.value("profile")))
}

fn rows(value: &Value) -> Vec<Dictionary> {
    let rows = members(value).map_or_default(Vec::as_slice);
    rows.iter().filter_map(Dictionary::of).collect()
}

impl<'a> Service<'a> {
    /// The person lets a talk go on that came to its limit.
    async fn go_on(&self, room: &Value, discussion: &str) -> Done<Dictionary> {
        let owner = self.owned(room).await?;
        let event = self
            .locked(PLANS, self.write_go_on(room, discussion, &owner))
            .await?;
        self.start_again(room).await?;
        if let Some(binding) = self.binding(room).await? {
            // The next look at the rooms tries it again.
            except(tell(&self.0, "_prepare_tracked", [binding]).await)?.ok();
        }
        self.wake().await?;
        Ok(event)
    }

    /// Another program can write a stop or a new message at the same time. Then the talk is over, so the log must still
    /// be the same. `tui_gateway.hosted_room_service:HostedRoomService._append_continue` of Hermes.
    async fn write_go_on(
        &self,
        room: &Value,
        discussion: &str,
        (gateway, epoch): &(String, i64),
    ) -> Done<Dictionary> {
        let fail = |text: &str| HermesError::new(ROOM_ERROR, text);
        let most = "gateway.hosted_room_router:MAX_DISCUSSION_CONTINUES";
        let most: i64 = self.0.other(most).field("").await?;
        for _ in 0..TRIES {
            let events: Vec<Dictionary> = self.0.call("_events", [room]).await?;
            let paused = router::paused(&events, discussion);
            let paused = paused.ok_or_else(|| fail("This discussion is not paused."))?;
            let grant = paused.value("grant").as_i64().unwrap_or_default();
            if grant > most {
                return Err(fail("This discussion already used every Continue."));
            }
            let last = events
                .iter()
                .filter_map(|event| event.value("seq").as_i64())
                .max();
            let named = json!({
                "room_id": room, "event_id": format!("dcontinue:{discussion}:{grant}"),
                "kind": router::CONTINUED, "actor": {"kind": "gateway", "id": gateway},
                "payload": {
                    "discussion_event_id": discussion, "thread_id": paused.value("thread_id"),
                    "grant": grant,
                },
                "authority_gateway_id": gateway, "authority_epoch": epoch,
                "expected_latest_seq": last.unwrap_or_default(),
            });
            match self.log("append_event", named).await {
                Err(error) if is_a(&self.0, &error, &[LOG_MOVED]).await? => {}
                event => return event,
            }
        }
        Err(fail("The room kept changing; try Continue again."))
    }

    async fn change_members(&self, change: &Change) -> Done<Option<Live<'a>>> {
        let id = &change.room;
        let room = self.room(id).await?;
        let (gateway, epoch) = owner_of(&room);
        if gateway != self.own_id().await? {
            let text = "This Group Chat is managed by another gateway.";
            return Err(HermesError::new(NOT_OURS, text));
        }
        let placement = inside(&self.0, "placement");
        let named = json!({"placement": placement, "room_id": id, "event_id": change.event});
        let find = "store.hosted_rooms.event_by_id";
        let before: Option<Dictionary> = self.0.call_named(find, (), named).await?;
        let now = rows(&room.value("members"));
        let recorded = before
            .as_ref()
            .filter(|event| event.value("kind") == "room.members_changed");
        let recorded = recorded.map(|event| rows(&event.part("payload").value("members")));
        let recorded = recorded.unwrap_or_default();
        // A member can stay when its bot is away. The same change can come again after a bot is gone.
        let eligible = match &change.eligible {
            Some(profiles) => profiles.clone(),
            None => self.0.call::<Items<String>>("local_profiles", ()).await?.0,
        };
        let mut profiles: Vec<_> = eligible.iter().cloned().chain(local_names(&now)).collect();
        profiles.extend(local_names(&recorded));
        let seats = plan::seats(&change.members, &profiles)?;
        let mut is_ready = false;
        if before.is_none() {
            let old: HashSet<_> = now
                .iter()
                .map(|member| str_of(&member.value("member_id")))
                .collect();
            let is_new = |seat: &&Value| {
                seat["target"]["kind"] == "local" && !old.contains(&str_of(&seat["member_id"]))
            };
            let new: Vec<_> = seats.iter().filter(is_new).cloned().collect();
            let mut wrong = new.iter().map(|seat| str_of(&seat["profile"]));
            let is_wrong = wrong.any(|name| !eligible.contains(&name));
            if let Some(error) = unseatable(&new.into(), &change.refused) {
                return Err(error);
            }
            if is_wrong {
                return Err(plan::CHECK.fail("A new Bot must be eligible on this gateway."));
            }
            is_ready = self.snapshot(&room).await?.events.0.is_empty() && self.is_quiet(id).await?;
        }
        let named = json!({
            "placement": inside(&self.0, "placement"), "room_id": id,
            "event_id": change.event, "members": seats, "expected_revision": change.revision,
            "expected_latest_seq": room.value("latest_seq"), "authority_gateway_id": gateway,
            "authority_epoch": epoch, "ready": is_ready,
        });
        self.0
            .make_named("store.hosted_rooms.replace_members", (), named)
            .await
    }

    /// Whether all turns are over, and the log has their ends.
    /// `tui_gateway.hosted_room_service:HostedRoomService._room_outcomes_published` of Hermes.
    async fn is_quiet(&self, room: &Value) -> Done<bool> {
        for task in &self.all_tasks(room).await? {
            let is_over = ["settled", "failed", "cancelled"].contains(&status_of(task));
            if !is_over || !self.is_published(room, task).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Writes the message of a person into the room.
    async fn send(&self, room: &Value, event: &Value, payload: &Value) -> Done<Dictionary> {
        let write = async {
            let payload = user_payload(payload)?;
            let (gateway, epoch) = self.owned(room).await?;
            let write = self
                .0
                .other("gateway.session_hosted_attachments:append_user_event");
            let named = json!({
                "room_id": room, "event_id": event, "payload": payload, "gateway_id": gateway,
                "epoch": epoch,
            });
            write.call_named::<Dictionary>("", [&self.0], named).await
        };
        let event = match write.await {
            Err(error) => {
                let is_there = is_a(&self.0, &error, &[IS_THERE]).await?;
                if !is_there && is_a(&self.0, &error, &["builtins:ValueError"]).await? {
                    // Nothing of the message is in the room, so the app can give the text back to the person.
                    return Err(self.not_admitted(error).await?);
                }
                return Err(error);
            }
            Ok(event) => event,
        };
        // The message is in the room now. When the rest fails, the next look at the rooms does it again, so the person
        // gets no error.
        self.start_again(room).await?;
        let prepare = async {
            match self.binding(room).await? {
                Some(binding) => tell(&self.0, "_prepare_tracked", [binding]).await,
                None => Ok(()),
            }
        };
        if let Err(error) = except(prepare.await)? {
            let room = or_nothing(room);
            let line = format!(
                "hosted room {room}: preparing the room after a stored Send failed; the room driver retries it"
            );
            let log = self.0.other("tui_gateway.hosted_room_service:logger");
            log.call_named::<()>("warning", ("%s", line), json!({"exc_info": error}))
                .await?;
        }
        self.wake().await?;
        Ok(event)
    }

    /// The same error with the word that the message is not in the room.
    async fn not_admitted(&self, error: HermesError) -> Done<HermesError> {
        self.0
            .function::<()>("builtins:setattr", (&error, "admitted", false))
            .await?;
        Ok(error.with("admitted", false))
    }
}
