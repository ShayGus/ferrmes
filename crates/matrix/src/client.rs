//! `mautrix.client.Client`: what Hermes asks the server, and how the events of the server reach Hermes.

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::{BoxFuture, join_all};
use serde_json::{Map, Value, json};
use tokio::time::sleep;

use crate::{
    api::{Api, Load, path},
    content::Content,
    errors::{self, missing},
    events::{Class, Event},
    machine::Machine,
    state::Rooms,
};

const CLASS: &str = "mautrix.client:Client";

pub(crate) const NAMES: Names = &[
    (
        CLASS,
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Client::made(&args) }),
        },
    ),
    (
        "mautrix.client:InternalEventType.INVITE",
        Native::Value(|| INVITE.into()),
    ),
    (
        DISPATCHER,
        Native::Class {
            bases: &[],
            make: |_, _| {
                Box::pin(async {
                    let text = "only the client makes a dispatcher";
                    Err(Error::new("builtins:TypeError", text))
                })
            },
        },
    ),
];

const INVITE: &str = "InternalEventType.INVITE";
/// The library tells about joins and invitations only after Hermes switched this on.
const DISPATCHER: &str = "mautrix.client.dispatcher:MembershipEventDispatcher";

pub(crate) struct Client {
    pub(crate) api: Arc<Api>,
    pub(crate) rooms: Arc<Rooms>,
    inner: Mutex<Inner>,
}

struct Inner {
    person: String,
    device: Option<String>,
    /// The object that remembers up to where the client has read.
    place: Val,
    machine: Option<Arc<Machine>>,
    listeners: Vec<Listener>,
    has_invitations: bool,
    versions: Option<Arc<Versions>>,
}

/// A function that wants the events of one type.
#[derive(Clone)]
struct Listener {
    event: String,
    function: Val,
    /// The next question to the server waits for it.
    is_awaited: bool,
}

/// The functions that an event starts.
#[derive(Default)]
struct Started {
    awaited: Vec<BoxFuture<'static, ()>>,
    others: Vec<BoxFuture<'static, ()>>,
}

impl Started {
    /// Starts the other functions, and gives the work that the caller waits for.
    fn run(self) -> impl Future<Output = ()> + Send + 'static {
        if !self.others.is_empty() {
            tokio::spawn(join_all(self.others));
        }
        async {
            join_all(self.awaited).await;
        }
    }
}

impl Client {
    fn made(args: &Args) -> Result {
        let api = args.named("api").and_then(Val::as_object::<Api>);
        let api = api.ok_or_else(|| errors::value("the client needs an HTTPAPI"))?;
        let rooms = args.named("state_store").and_then(Val::as_object::<Rooms>);
        let text = |name| args.named(name).map(Val::to_text);
        Ok(Val::object(Self {
            api,
            rooms: rooms.unwrap_or_default(),
            inner: Mutex::new(Inner {
                person: text("mxid").unwrap_or_default(),
                device: text("device_id"),
                place: args.named("sync_store").cloned().unwrap_or_default(),
                machine: None,
                listeners: Vec::new(),
                has_invitations: false,
                versions: None,
            }),
        }))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn person(&self) -> String {
        self.lock().person.clone()
    }

    pub(crate) fn device(&self) -> String {
        self.lock().device.clone().unwrap_or_default()
    }

    /// The names of the methods that ask the server.
    const QUESTIONS: &[&str] = &[
        "sync",
        "whoami",
        "login",
        "query_keys",
        "create_room",
        "join_room",
        "leave_room",
        "invite_user",
        "get_joined_rooms",
        "send_message_event",
        "redact",
        "upload_media",
        "versions",
        "set_typing",
        "send_receipt",
        "set_fully_read_marker",
        "set_presence",
        "get_account_data",
        "set_account_data",
        "get_state_event",
    ];

    async fn ask(&self, name: &str, args: &Args, world: &World) -> Result {
        let api = &self.api;
        Ok(match name {
            "sync" => {
                let timeout = args
                    .get(1, "timeout")
                    .map_or_else(|| "30000".to_owned(), Val::to_text);
                let mut query = vec![("timeout", timeout)];
                query.extend(given(args, 0, "since").map(|since| ("since", since)));
                query.extend(given(args, 2, "filter_id").map(|filter| ("filter", filter)));
                query.extend(
                    given(args, 3, "full_state").map(|_| ("full_state", "true".to_owned())),
                );
                let answer = api
                    .request(world, "GET", &path(&["sync"]), &query, None)
                    .await?;
                Val::from_json(answer)
            }
            "whoami" => {
                let answer = api.get(world, &path(&["account", "whoami"])).await?;
                if answer["user_id"].is_null() {
                    let text = "Missing value for required key user_id in WhoamiResponse";
                    return Err(Error::new(
                        "mautrix.types.util.serializable:SerializerError",
                        text,
                    ));
                }
                Val::object(Answer("mautrix.types.auth:WhoamiResponse", answer))
            }
            "login" => self.login(args, world).await?,
            "query_keys" => {
                let body = json!({"timeout": 10000, "device_keys": json(args, 0, "device_keys")?});
                let answer = api.post(world, &path(&["keys", "query"]), body).await?;
                Val::object(Answer("mautrix.types.crypto:QueryKeysResponse", answer))
            }
            "create_room" => self.create_room(args, world).await?,
            "join_room" => {
                self.join(&text(args, 0, "room_id_or_alias")?, world)
                    .await?
            }
            "leave_room" => {
                let room = text(args, 0, "room_id")?;
                let reason =
                    given(args, 1, "reason").map(|reason| ("reason".to_owned(), reason.into()));
                let body = Value::Object(reason.into_iter().collect());
                let left = api
                    .post(world, &path(&["rooms", &room, "leave"]), body)
                    .await;
                if let Err(error) = left {
                    let is_out = world.comes_from(error.class(), errors::NOT_JOINED)
                        || world.comes_from(error.class(), errors::REQUEST)
                            && error.text().contains("not in room");
                    if !is_out {
                        return Err(error);
                    }
                }
                self.rooms.set_membership(&room, &self.person(), "leave");
                Val::None
            }
            "invite_user" => {
                let (room, person) = (text(args, 0, "room_id")?, text(args, 1, "user_id")?);
                let mut body = json!({"user_id": person});
                if let Some(reason) = given(args, 2, "reason") {
                    body["reason"] = reason.into();
                }
                let at = path(&["rooms", &room, "invite"]);
                api.post(world, &at, body).await?;
                self.rooms.set_membership(&room, &person, "invite");
                Val::None
            }
            "get_joined_rooms" => {
                let answer = api.get(world, &path(&["joined_rooms"])).await?;
                wanted(answer, "joined_rooms")?
            }
            "send_message_event" => {
                let (room, event) = (text(args, 0, "room_id")?, text(args, 1, "event_type")?);
                self.send(&room, &event, json(args, 2, "content")?, world)
                    .await?
            }
            "redact" => {
                let (room, event) = (text(args, 0, "room_id")?, text(args, 1, "event_id")?);
                let reason =
                    given(args, 2, "reason").map(|reason| ("reason".to_owned(), reason.into()));
                let body = Value::Object(reason.into_iter().collect());
                let at = path(&["rooms", &room, "redact", &event, &api.new_message()]);
                wanted(api.put(world, &at, body).await?, "event_id")?
            }
            _ => return self.ask_more(name, args, world).await,
        })
    }

    async fn ask_more(&self, name: &str, args: &Args, world: &World) -> Result {
        let api = &self.api;
        Ok(match name {
            "versions" => Val::Object(self.versions(world).await?),
            "upload_media" => {
                let bytes = args.need(0, "data")?.clone();
                let name = given(args, 2, "filename").map(|name| ("filename", name));
                let kind = given(args, 1, "mime_type");
                let query: Vec<_> = name.into_iter().collect();
                let load = Some(Load::Bytes { bytes, kind });
                let answer = api
                    .request(world, "POST", "_matrix/media/v3/upload", &query, load)
                    .await?;
                wanted(answer, "content_uri")?
            }

            "set_typing" => {
                let room = text(args, 0, "room_id")?;
                let time = args
                    .get(1, "timeout")
                    .and_then(Val::int)
                    .unwrap_or_default();
                let body = if time > 0 {
                    json!({"typing": true, "timeout": i64::try_from(time).unwrap_or(i64::MAX)})
                } else {
                    json!({"typing": false})
                };
                let at = path(&["rooms", &room, "typing", &self.person()]);
                api.put(world, &at, body).await?;
                Val::None
            }
            "send_receipt" => {
                let (room, event) = (text(args, 0, "room_id")?, text(args, 1, "event_id")?);
                let kind = given(args, 2, "receipt_type").unwrap_or_else(|| "m.read".to_owned());
                let at = path(&["rooms", &room, "receipt", &kind, &event]);
                api.post(world, &at, json!({})).await?;
                Val::None
            }
            "set_fully_read_marker" => {
                let mut body = json!({"m.fully_read": text(args, 1, "fully_read")?});
                if let Some(read) = given(args, 2, "read_receipt") {
                    body["m.read"] = read.into();
                }
                let at = path(&["rooms", &text(args, 0, "room_id")?, "read_markers"]);
                api.post(world, &at, body).await?;
                Val::None
            }
            "set_presence" => {
                let presence = given(args, 0, "presence").unwrap_or_else(|| "online".to_owned());
                let mut body = json!({"presence": presence});
                if let Some(status) = given(args, 1, "status") {
                    body["status_msg"] = status.into();
                }
                let at = path(&["presence", &self.person(), "status"]);
                api.put(world, &at, body).await?;
                Val::None
            }
            "get_account_data" => {
                Val::from_json(self.account_data(&text(args, 0, "type")?, world).await?)
            }
            "set_account_data" => {
                self.set_account_data(&text(args, 0, "type")?, json(args, 1, "data")?, world)
                    .await?;
                Val::None
            }
            "get_state_event" => {
                let (room, event) = (text(args, 0, "room_id")?, text(args, 1, "event_type")?);
                let key = given(args, 2, "state_key").unwrap_or_default();
                Val::Object(self.state_of(&room, &event, &key, world).await?)
            }
            _ => return Err(Error::no_field(CLASS, name)),
        })
    }

    async fn login(&self, args: &Args, world: &World) -> Result {
        let person = args
            .get(0, "identifier")
            .map_or_else(|| self.person(), Val::to_text);
        let mut body = json!({
            "type": "m.login.password",
            "identifier": {"type": "m.id.user", "user": person},
        });
        for (name, wire) in [
            ("password", "password"),
            ("device_name", "initial_device_display_name"),
        ] {
            if let Some(value) = args.named(name) {
                body[wire] = value.to_text().into();
            }
        }
        let device = args.named("device_id").filter(|device| device.is_true());
        let device = device.map_or_else(|| self.device(), Val::to_text);
        if !device.is_empty() {
            body["device_id"] = device.into();
        }
        let answer = self.api.post(world, &path(&["login"]), body).await?;
        for name in ["user_id", "device_id", "access_token"] {
            if answer[name].is_null() {
                let text = format!("Missing value for required key {name} in LoginResponse");
                return Err(Error::new(
                    "mautrix.types.util.serializable:SerializerError",
                    text,
                ));
            }
        }
        let text = |name: &str| answer[name].as_str().unwrap_or_default().to_owned();
        let mut inner = self.lock();
        inner.person = text("user_id");
        inner.device = Some(text("device_id"));
        drop(inner);
        self.api.set_token(text("access_token"));
        Ok(Val::object(Answer(
            "mautrix.types.auth:LoginResponse",
            answer,
        )))
    }

    async fn create_room(&self, args: &Args, world: &World) -> Result {
        let body = new_room(args);
        let invited = body["invite"].clone();
        let answer = self.api.post(world, &path(&["createRoom"]), body).await?;
        let room = wanted(answer, "room_id")?;
        for person in invited.as_array().into_iter().flatten() {
            let person = person.as_str().unwrap_or_default();
            self.rooms.set_membership(&room.to_text(), person, "invite");
        }
        Ok(room)
    }

    /// Synapse can fail to accept an invitation from another server, so the library asks some times.
    async fn join(&self, room: &str, world: &World) -> Result {
        let mut tries = 0;
        let answer = loop {
            match self
                .api
                .post(world, &path(&["join", room]), json!({}))
                .await
            {
                Ok(answer) => break answer,
                Err(error) if tries < 4 && world.comes_from(error.class(), errors::REQUEST) => {
                    tries += 1;
                    let wait = tries * 10;
                    tracing::error!(
                        "Failed to join room {room}, retrying in {wait} seconds...: {error}"
                    );
                    sleep(Duration::from_secs(wait)).await;
                }
                Err(error) => return Err(error),
            }
        };
        let room = wanted(answer, "room_id")?;
        self.rooms
            .set_membership(&room.to_text(), &self.person(), "join");
        Ok(room)
    }

    async fn versions(&self, world: &World) -> Result<Arc<Versions>> {
        let known = self.lock().versions.clone();
        if let Some(versions) = known {
            return Ok(versions);
        }
        let answer = self.api.get(world, "_matrix/client/versions").await?;
        let versions = Arc::new(Versions(answer));
        self.lock().versions = Some(Arc::clone(&versions));
        Ok(versions)
    }

    pub(crate) async fn account_data(&self, event: &str, world: &World) -> Result<Value> {
        let at = path(&["user", &self.person(), "account_data", event]);
        self.api.get(world, &at).await
    }

    pub(crate) async fn set_account_data(
        &self,
        event: &str,
        data: Value,
        world: &World,
    ) -> Result<()> {
        let at = path(&["user", &self.person(), "account_data", event]);
        self.api.put(world, &at, data).await.map(drop)
    }

    async fn state_of(
        &self,
        room: &str,
        event: &str,
        key: &str,
        world: &World,
    ) -> Result<Arc<Content>> {
        let at = path(&["rooms", room, "state", event, key]);
        let answer = self.api.get(world, &at).await?;
        let content = Arc::new(Content::state(event, answer));
        self.rooms.take(event, room, key, &content);
        Ok(content)
    }

    /// All people who must get the keys of a room.
    pub(crate) async fn members(&self, room: &str, world: &World) -> Result<Vec<String>> {
        if let Some(members) = self.rooms.all_members(room) {
            return Ok(members);
        }
        let at = path(&["rooms", room, "joined_members"]);
        let answer = self.api.get(world, &at).await?;
        let joined = answer["joined"]
            .as_object()
            .ok_or_else(|| missing("joined"))?;
        self.rooms.set_joined(room, joined);
        Ok(joined.keys().cloned().collect())
    }

    /// Sends an event, with encryption when the room has it. Reactions stay readable, as in the library.
    async fn send(&self, room: &str, event: &str, content: Value, world: &World) -> Result {
        if room.is_empty() {
            return Err(errors::value("Room ID not given"));
        }
        let machine = self.lock().machine.clone();
        let (event, content) = match machine {
            Some(machine) if event != "m.reaction" && self.is_encrypted(room, world).await? => {
                let content = machine.encrypt(room, event, content, world).await?;
                ("m.room.encrypted", content)
            }
            _ => (event, content),
        };
        let at = path(&["rooms", room, "send", event, &self.api.new_message()]);
        wanted(self.api.put(world, &at, content).await?, "event_id")
    }

    async fn is_encrypted(&self, room: &str, world: &World) -> Result<bool> {
        if self.rooms.encryption(room).is_some() {
            return Ok(true);
        }
        match self.state_of(room, "m.room.encryption", "", world).await {
            Ok(_) => Ok(true),
            Err(error) if world.comes_from(error.class(), errors::NOT_FOUND) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// `handle_sync`: gives all events of an answer to the functions of Hermes. The value is the work that the next
    /// question waits for.
    fn take_all(self: &Arc<Self>, mut data: Value, world: &World) -> Val {
        let mut started = Started::default();
        let mut locked = Vec::new();
        let rooms = data.get_mut("rooms").map_or_default(Value::take);
        for (place, class) in [
            ("account_data", Class::Account),
            ("ephemeral", Class::Ephemeral),
            ("to_device", Class::Device),
        ] {
            for event in events(&data[place]) {
                let event = Arc::new(Event::new(event.clone(), class));
                self.give(&event, world, &mut started);
            }
        }
        for (room, data) in fields(&rooms["join"]) {
            for (place, class) in [
                ("state", Some(Class::State)),
                ("timeline", None),
                ("ephemeral", Some(Class::Ephemeral)),
            ] {
                for event in events(&data[place]) {
                    let is_state = event.get("state_key").is_some_and(|key| !key.is_null());
                    let class = class.unwrap_or(if is_state {
                        Class::State
                    } else {
                        Class::Message
                    });
                    let event = Arc::new(Event::new(within(event, room), class));
                    if class == Class::Message && event.event() == "m.room.encrypted" {
                        locked.push(Arc::clone(&event));
                    }
                    self.give(&event, world, &mut started);
                }
            }
        }
        for (room, data) in fields(&rooms["invite"]) {
            self.take_invitation(room, events(&data["invite_state"]), world, &mut started);
        }
        for (room, data) in fields(&rooms["leave"]) {
            let states = events(&data["timeline"]).iter();
            for event in states.filter(|event| event.get("state_key").is_some()) {
                let event = Arc::new(Event::new(within(event, room), Class::State));
                self.give(&event, world, &mut started);
            }
        }
        let machine = self.lock().machine.clone();
        let mut tasks = Vec::new();
        if let Some(machine) = machine {
            let (this, near) = (Arc::clone(self), world.clone());
            tasks.push(world.start(async move {
                this.unlock(&machine, &data, locked, &near).await;
                Ok(Val::None)
            }));
        }
        let work = started.run();
        tasks.push(world.start(async {
            work.await;
            Ok(Val::None)
        }));
        tasks.into_iter().collect()
    }

    fn take_invitation(
        self: &Arc<Self>,
        room: &str,
        events: &[Value],
        world: &World,
        started: &mut Started,
    ) {
        let person = self.person();
        let is_own = |event: &&Value| {
            event["type"] == "m.room.member" && event["state_key"] == person.as_str()
        };
        let Some(own) = events.iter().find(is_own) else {
            tracing::warn!("Corrupted invite section in sync: no invite event present for {room}");
            return;
        };
        let mut event = within(own, room);
        if let Some(fields) = event.as_object_mut() {
            fields.entry("event_id").or_insert(Value::Null);
            fields
                .entry("origin_server_ts")
                .or_insert_with(|| now().into());
        }
        let event = Event::new(event, Class::State);
        let others = events.iter().filter(|event| *event != own);
        let others = others.map(|event| Val::object(Event::new(within(event, room), Class::State)));
        event.invite_state.get_or_init(|| others.collect());
        self.give(&Arc::new(event), world, started);
    }

    /// Finds the functions for an event.
    fn give(self: &Arc<Self>, event: &Arc<Event>, world: &World, started: &mut Started) {
        if event.is_state() {
            self.rooms.update(event);
        }
        let (listeners, has_invitations) = {
            let inner = self.lock();
            (inner.listeners.clone(), inner.has_invitations)
        };
        let found = |name: &str| {
            let listeners = listeners.iter().filter(|listener| listener.event == name);
            listeners.cloned().collect::<Vec<_>>()
        };
        if Class::of(event.event()) == event.class {
            for listener in found(event.event()) {
                let is_awaited = listener.is_awaited;
                let work = Box::pin(runs(listener, Arc::clone(event), world.clone()));
                if is_awaited {
                    started.awaited.push(work);
                } else {
                    started.others.push(work);
                }
            }
        }
        let is_invitation = event.is_state()
            && event.event() == "m.room.member"
            && event.content.raw("membership") == "invite";
        if has_invitations && is_invitation {
            for listener in found(INVITE) {
                let work = Box::pin(runs(listener, Arc::clone(event), world.clone()));
                started.others.push(work);
            }
        }
    }

    /// Takes over the keys of an answer, and reads the encrypted messages.
    async fn unlock(
        self: &Arc<Self>,
        machine: &Arc<Machine>,
        data: &Value,
        locked: Vec<Arc<Event>>,
        world: &World,
    ) {
        machine.take(data, world).await;
        let mut started = Started::default();
        for event in locked {
            match machine.decrypt(&event).await {
                Ok(event) => self.give(&Arc::new(event), world, &mut started),
                Err(error) => {
                    tracing::warn!("Failed to decrypt {}: {error}", event.text("event_id"));
                }
            }
        }
        tokio::spawn(started.run());
        let (machine, near) = (Arc::clone(machine), world.clone());
        tokio::spawn(async move { machine.send_waiting(&near).await });
    }
}

fn text(args: &Args, place: usize, name: &str) -> Result<String> {
    Ok(args.need(place, name)?.to_text())
}

/// The text of an argument that counts as true.
fn given(args: &Args, place: usize, name: &str) -> Option<String> {
    let given = args.get(place, name).filter(|given| given.is_true());
    given.map(Val::to_text)
}

fn json(args: &Args, place: usize, name: &str) -> Result<Value> {
    let given = args.need(place, name)?;
    let given = given
        .as_object::<Content>()
        .map(|content| content.wire())
        .or_else(|| given.to_json());
    given.ok_or_else(|| Error::new("builtins:TypeError", format!("{name} is no JSON")))
}

/// The question for a new room.
fn new_room(args: &Args) -> Value {
    let given = |name| args.named(name).filter(|given| given.is_true());
    let mut body = json!({
        "visibility": given("visibility").map_or_else(|| "private".to_owned(), Val::to_text),
        "is_direct": given("is_direct").is_some(),
        "preset": given("preset").map_or_else(|| "private_chat".to_owned(), Val::to_text),
    });
    if let Some(invited) = given("invitees").and_then(Val::to_json) {
        body["invite"] = invited;
    }
    for name in ["name", "topic"] {
        if let Some(value) = given(name) {
            body[name] = value.to_text().into();
        }
    }
    body
}

async fn runs(listener: Listener, event: Arc<Event>, world: World) {
    let args = Args::new([Val::Object(event)]);
    if let Err(error) = world.run(&listener.function, args).await {
        tracing::error!("Failed to run handler: {error}");
    }
}

fn now() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH);
    now.map_or(0, |now| u64::try_from(now.as_millis()).unwrap_or(u64::MAX))
}

/// `value["events"]`
fn events(value: &Value) -> &[Value] {
    value["events"].as_array().map_or(&[], Vec::as_slice)
}

fn fields(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

/// An event with the number of its room, which the server gives only once for all events.
fn within(event: &Value, room: &str) -> Value {
    let mut event = event.clone();
    if let Some(fields) = event.as_object_mut() {
        fields.insert("room_id".to_owned(), room.into());
    }
    event
}

/// A field that must be in the answer.
fn wanted(mut answer: Value, name: &str) -> Result {
    if answer.is_array() {
        let text = "list indices must be integers or slices, not str";
        return Err(Error::new("builtins:TypeError", text));
    }
    match answer.get_mut(name) {
        Some(value) => Ok(Val::from_json(value.take())),
        None => Err(missing(name)),
    }
}

impl Object for Client {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn get(&self, name: &str) -> Option<Val> {
        let inner = self.lock();
        Some(match name {
            "api" => Val::Object(Arc::clone(&self.api) as Arc<dyn Object>),
            "state_store" => Val::Object(Arc::clone(&self.rooms) as Arc<dyn Object>),
            "sync_store" => inner.place.clone(),
            "mxid" => (!inner.person.is_empty())
                .then(|| inner.person.clone())
                .into(),
            "device_id" => inner.device.clone().into(),
            "crypto" => match &inner.machine {
                Some(machine) => Val::Object(Arc::clone(machine) as Arc<dyn Object>),
                None => Val::None,
            },
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let mut inner = self.lock();
        match name {
            "mxid" => inner.person = value.to_text(),
            "device_id" => inner.device = (!value.is_none()).then(|| value.to_text()),
            "sync_store" => inner.place = value,
            "crypto" => inner.machine = value.as_object::<Machine>(),
            _ => return false,
        }
        true
    }

    fn has(&self, name: &str) -> bool {
        Self::QUESTIONS.contains(&name)
            || [
                "handle_sync",
                "add_event_handler",
                "remove_event_handler",
                "add_dispatcher",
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
            if let Some(name) = Self::QUESTIONS.iter().find(|known| **known == name) {
                let near = world.clone();
                let work = async move { self.ask(name, &args, &near).await };
                return Ok(world.later(work));
            }
            match name {
                "handle_sync" => {
                    let data = args.need(0, "data")?.to_json();
                    let data = data.unwrap_or_else(|| Value::Object(Map::new()));
                    return Ok(self.take_all(data, world));
                }
                "add_event_handler" => {
                    let listener = Listener {
                        event: args.need(0, "event_type")?.to_text(),
                        function: args.need(1, "handler")?.clone(),
                        is_awaited: args.get(2, "wait_sync").is_some_and(Val::is_true),
                    };
                    self.lock().listeners.push(listener);
                }
                "remove_event_handler" => {
                    let event = args.need(0, "event_type")?.to_text();
                    let function = args.need(1, "handler")?;
                    self.lock().listeners.retain(|listener| {
                        listener.event != event || !same(&listener.function, function)
                    });
                }
                "add_dispatcher" => self.lock().has_invitations = true,
                _ => return Err(Error::no_field(CLASS, name)),
            }
            Ok(Val::None)
        })
    }
}

fn same(one: &Val, other: &Val) -> bool {
    match (one, other) {
        (Val::Object(one), Val::Object(other)) => Arc::ptr_eq(one, other),
        _ => false,
    }
}

/// An answer whose fields Hermes reads one by one.
struct Answer(&'static str, Value);

impl Object for Answer {
    fn class(&self) -> &'static str {
        self.0
    }

    fn get(&self, name: &str) -> Option<Val> {
        match self.1.get(name) {
            Some(devices) if name == "device_keys" => {
                let people = fields(devices).map(|(person, devices)| {
                    let devices = fields(devices).map(|(device, keys)| {
                        let keys = Self("mautrix.types.crypto:DeviceKeys", keys.clone());
                        (device.as_str(), Val::object(keys))
                    });
                    (person.as_str(), devices.collect::<Val>())
                });
                Some(people.collect())
            }
            value => Some(Val::from_json(value.cloned().unwrap_or_default())),
        }
    }
}

/// `VersionsResponse`
struct Versions(Value);

impl Object for Versions {
    fn class(&self) -> &'static str {
        "mautrix.types.versions:VersionsResponse"
    }

    fn has(&self, name: &str) -> bool {
        name == "supports"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "supports" {
                return Err(Error::no_field(self.class(), name));
            }
            let thing = args.need(0, "thing")?.to_text();
            let known = self.0["versions"].as_array();
            let is_known = known.is_some_and(|known| known.contains(&thing.as_str().into()));
            Ok(
                if thing.starts_with(['v', 'r'])
                    && thing[1..].starts_with(|c: char| c.is_ascii_digit())
                {
                    is_known.into()
                } else {
                    Val::from_json(self.0["unstable_features"][&thing].clone())
                },
            )
        })
    }
}
