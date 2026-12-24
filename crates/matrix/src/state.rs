//! What the client knows about the rooms: `mautrix.client.state_store.MemoryStateStore` and `MemorySyncStore`.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use indexmap::IndexMap;
use serde_json::Value;

use crate::{content::Content, events::Event};

pub(crate) const NAMES: Names = &[
    (
        "mautrix.client.state_store:MemoryStateStore",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Ok(Val::object(Rooms::default())) }),
        },
    ),
    (
        "mautrix.client.state_store:MemorySyncStore",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    let place = args.get(0, "next_batch").cloned().unwrap_or_default();
                    Ok(Val::object(Place(Mutex::new(place))))
                })
            },
        },
    ),
];

#[derive(Clone, Default)]
pub(crate) struct Member {
    pub(crate) membership: String,
    name: Option<String>,
    picture: Option<String>,
}

impl Member {
    pub(crate) fn of(content: &Content) -> Self {
        let text = |name| content.raw(name).as_str().map(str::to_owned);
        Self {
            membership: text("membership").unwrap_or_else(|| "leave".to_owned()),
            name: text("displayname"),
            picture: text("avatar_url"),
        }
    }

    /// A person of the list of all people who are in a room.
    fn joined(member: &Value) -> Self {
        let text = |name: &str| Some(member[name].as_str().unwrap_or_default().to_owned());
        Self {
            membership: "join".to_owned(),
            name: text("display_name"),
            picture: text("avatar_url"),
        }
    }

    fn is_near(&self) -> bool {
        ["join", "invite"].contains(&self.membership.as_str())
    }
}

impl Object for Member {
    fn class(&self) -> &'static str {
        "mautrix.types.users:Member"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "membership" => self.membership.as_str().into(),
            "displayname" => self.name.clone().into(),
            "avatar_url" => self.picture.clone().into(),
            _ => return None,
        })
    }
}

#[derive(Default)]
struct Room {
    members: IndexMap<String, Member>,
    /// The list has all people of the room.
    is_full: bool,
    /// The content of `m.room.encryption`, once it is known.
    encryption: Option<Arc<Content>>,
}

#[derive(Default)]
pub(crate) struct Rooms(Mutex<HashMap<String, Room>>);

impl Rooms {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Room>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change<T>(&self, room: &str, change: impl FnOnce(&mut Room) -> T) -> T {
        change(self.lock().entry(room.to_owned()).or_default())
    }

    /// Takes over the state that an event tells.
    pub(crate) fn update(&self, event: &Event) {
        self.take(
            event.event(),
            event.text("room_id"),
            event.text("state_key"),
            &event.content,
        );
    }

    pub(crate) fn take(&self, event: &str, room: &str, key: &str, content: &Arc<Content>) {
        match event {
            "m.room.member" => self.change(room, |room| {
                room.members.insert(key.to_owned(), Member::of(content));
            }),
            "m.room.encryption" => self.change(room, |room| {
                room.encryption = Some(Arc::clone(content));
            }),
            _ => {}
        }
    }

    pub(crate) fn set_membership(&self, room: &str, person: &str, membership: &str) {
        self.change(room, |room| {
            let member = room.members.entry(person.to_owned()).or_default();
            membership.clone_into(&mut member.membership);
        });
    }

    /// The list of all people who are in a room, from the server.
    pub(crate) fn set_joined(&self, room: &str, joined: &serde_json::Map<String, Value>) {
        self.change(room, |room| {
            room.members.retain(|_, member| member.membership != "join");
            for (person, member) in joined {
                room.members.insert(person.clone(), Member::joined(member));
            }
            room.is_full = true;
        });
    }

    /// The people who are in a room or have an invitation, when all of them are known.
    pub(crate) fn all_members(&self, room: &str) -> Option<Vec<String>> {
        let rooms = self.lock();
        let room = rooms.get(room).filter(|room| room.is_full)?;
        Some(near(room))
    }

    pub(crate) fn encryption(&self, room: &str) -> Option<Arc<Content>> {
        self.lock().get(room)?.encryption.clone()
    }
}

fn near(room: &Room) -> Vec<String> {
    let members = room.members.iter().filter(|(_, member)| member.is_near());
    members.map(|(person, _)| person.clone()).collect()
}

impl Object for Rooms {
    fn class(&self) -> &'static str {
        "mautrix.client.state_store:MemoryStateStore"
    }

    fn has(&self, name: &str) -> bool {
        [
            "get_member",
            "get_members",
            "has_full_member_list",
            "is_encrypted",
            "get_encryption_info",
            "set_encryption_info",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if !self.has(name) {
                return Err(Error::no_field(self.class(), name));
            }
            let room = args.need(0, "room_id")?.to_text();
            let answer = match name {
                "get_member" => {
                    let person = args.need(1, "user_id")?.to_text();
                    let rooms = self.lock();
                    let member = rooms.get(&room).and_then(|room| room.members.get(&person));
                    member.cloned().map_or(Val::None, Val::object)
                }
                "get_members" => self
                    .lock()
                    .get(&room)
                    .map_or_default(near)
                    .into_iter()
                    .collect(),
                "has_full_member_list" => self.all_members(&room).is_some().into(),
                // `None` means that nobody asked the server yet.
                "is_encrypted" => match self.encryption(&room) {
                    Some(_) => true.into(),
                    None => Val::None,
                },
                "get_encryption_info" => match self.encryption(&room) {
                    Some(content) => Val::Object(content),
                    None => Val::None,
                },
                _ => {
                    let content = args.need(1, "content")?;
                    let content = content.as_object::<Content>().unwrap_or_else(|| {
                        let fields = content.to_json().unwrap_or_default();
                        Arc::new(Content::state("m.room.encryption", fields))
                    });
                    self.take("m.room.encryption", &room, "", &content);
                    Val::None
                }
            };
            Ok(world.later(async move { Ok(answer) }))
        })
    }
}

/// The place in the list of all events up to which the client has read.
struct Place(Mutex<Val>);

impl Object for Place {
    fn class(&self) -> &'static str {
        "mautrix.client.state_store:MemorySyncStore"
    }

    fn has(&self, name: &str) -> bool {
        ["get_next_batch", "put_next_batch"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let mut place = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let answer = match name {
                "get_next_batch" => place.clone(),
                "put_next_batch" => {
                    *place = args.need(0, "next_batch")?.clone();
                    Val::None
                }
                _ => return Err(Error::no_field(self.class(), name)),
            };
            Ok(world.later(async move { Ok(answer) }))
        })
    }
}
