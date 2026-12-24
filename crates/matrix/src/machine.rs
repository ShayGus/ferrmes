//! `mautrix.crypto.OlmMachine`: the encryption, done by the library `matrix-sdk-crypto`.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, PoisonError, RwLock,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use matrix_sdk_crypto::{
    DecryptionSettings, EncryptionSettings, EncryptionSyncChanges, LocalTrust, OlmMachine,
    OlmMachineBuilder, TrustRequirement,
    olm::Account,
    store::{CryptoStore, types::PendingChanges},
    types::requests::AnyOutgoingRequest,
    vodozemac::megolm::MegolmMessage,
};
use matrix_sdk_sqlite::SqliteCryptoStore;
use ruma::{
    DeviceId, OneTimeKeyAlgorithm, OwnedUserId, RoomId, TransactionId, UInt, UserId,
    api::client::{
        keys::{claim_keys, get_keys, upload_keys, upload_signatures},
        message::send_message_event,
        sync::sync_events::DeviceLists,
        to_device::send_event_to_device,
    },
    events::room::history_visibility::HistoryVisibility,
    serde::Raw,
};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::{
    api::Api,
    client::Client,
    errors::{DECRYPTION, ENCRYPTION, value},
    events::{Class, Event},
    store::Keys,
};

const CLASS: &str = "mautrix.crypto:OlmMachine";

pub(crate) const NAMES: Names = &[(
    CLASS,
    Native::Class {
        bases: &[],
        make: |args, _| Box::pin(async move { Machine::made(&args) }),
    },
)];

/// Hermes reads messages of all people, also when it cannot check the device that sent them.
const SETTINGS: DecryptionSettings = DecryptionSettings {
    sender_device_trust_requirement: TrustRequirement::Untrusted,
};

pub(crate) struct Machine {
    pub(crate) client: Arc<Client>,
    keys: Arc<Keys>,
    opened: RwLock<Option<Opened>>,
    account: Arc<Identity>,
    /// Only one request for keys at a time, as the library wants it.
    asking: Mutex<()>,
    /// The answers of the server one after another.
    taking: Mutex<()>,
}

#[derive(Clone)]
struct Opened {
    machine: OlmMachine,
    store: SqliteCryptoStore,
}

pub(crate) fn failed(error: &dyn std::fmt::Display) -> Error {
    Error::new(ENCRYPTION, error.to_string())
}

impl Machine {
    fn made(args: &Args) -> Result {
        let client = args.need(0, "client")?.as_object::<Client>();
        let keys = args.need(1, "crypto_store")?.as_object::<Keys>();
        let (Some(client), Some(keys)) = (client, keys) else {
            return Err(value("the encryption needs a client and a store"));
        };
        Ok(Val::object(Self {
            client,
            keys,
            opened: RwLock::default(),
            account: Arc::default(),
            asking: Mutex::default(),
            taking: Mutex::default(),
        }))
    }

    fn opened(&self) -> Result<Opened> {
        let opened = self.opened.read().unwrap_or_else(PoisonError::into_inner);
        opened
            .clone()
            .ok_or_else(|| value("the keys are not loaded yet"))
    }

    pub(crate) fn machine(&self) -> Result<OlmMachine> {
        Ok(self.opened()?.machine)
    }

    fn api(&self) -> &Api {
        &self.client.api
    }

    /// `load`: opens the keys of this device, and makes new ones when there are none.
    async fn load(&self) -> Result<()> {
        let person = self.client.person();
        let person = UserId::parse(&person).map_err(|error| failed(&error))?;
        let device = self.client.device();
        let store = self.keys.open(&person, &device).await?;
        let machine = OlmMachineBuilder::new(&person, <&DeviceId>::from(device.as_str()))
            .with_crypto_store(store.clone())
            .build()
            .await
            .map_err(|error| failed(&error))?;
        // The library of Python never asks other devices for a key.
        machine.set_room_key_requests_enabled(false);
        let keys = machine.identity_keys();
        let account = load_account(&store).await?;
        self.account.set(
            [
                ("ed25519", keys.ed25519.to_base64()),
                ("curve25519", keys.curve25519.to_base64()),
            ],
            account.is_some_and(|account| account.shared()),
        );
        *self.opened.write().unwrap_or_else(PoisonError::into_inner) =
            Some(Opened { machine, store });
        Ok(())
    }

    /// `share_keys`: gives the server the keys that it does not have.
    async fn share_keys(&self, world: &World) -> Result<()> {
        let _one = self.asking.lock().await;
        if self.account.must_upload.swap(false, Relaxed) {
            self.forget_upload().await?;
        }
        let machine = self.machine()?;
        let nothing = upload_keys::v3::Request::new();
        let known = self.api().exchange(world, nothing).await?;
        let count = known
            .one_time_key_counts
            .get(&OneTimeKeyAlgorithm::SignedCurve25519);
        let counts = BTreeMap::from([(
            OneTimeKeyAlgorithm::SignedCurve25519,
            count.copied().unwrap_or_default(),
        )]);
        let changes = EncryptionSyncChanges {
            to_device_events: Vec::new(),
            changed_devices: &DeviceLists::new(),
            one_time_keys_counts: &counts,
            unused_fallback_keys: None,
            next_batch_token: None,
        };
        machine
            .receive_sync_changes(changes, &SETTINGS)
            .await
            .map_err(|error| failed(&error))?;
        for request in self.waiting(&machine).await? {
            if matches!(request.request(), AnyOutgoingRequest::KeysUpload(_)) {
                self.send(request.request_id(), request.request(), &machine, world)
                    .await?;
            }
        }
        Ok(())
    }

    /// The server lost the keys of this device, so they must go out again.
    async fn forget_upload(&self) -> Result<()> {
        let store = self.opened()?.store;
        let Some(account) = load_account(&store).await? else {
            return Ok(());
        };
        let mut pickle = account.pickle();
        pickle.shared = false;
        let account = Account::from_pickle(pickle).map_err(|error| failed(&error))?;
        let changes = PendingChanges {
            account: Some(account),
        };
        store
            .save_pending_changes(changes)
            .await
            .map_err(|error| failed(&error))?;
        self.load().await
    }

    async fn waiting(
        &self,
        machine: &OlmMachine,
    ) -> Result<Vec<matrix_sdk_crypto::types::requests::OutgoingRequest>> {
        machine
            .outgoing_requests()
            .await
            .map_err(|error| failed(&error))
    }

    /// Takes over what an answer of the server says about keys.
    pub(crate) async fn take(&self, data: &Value, world: &World) {
        let _one = self.taking.lock().await;
        if let Err(error) = self.took(data, world).await {
            tracing::error!("Failed to run handler: {error}");
        }
    }

    async fn took(&self, data: &Value, world: &World) -> Result<()> {
        let machine = self.machine()?;
        let events = data["to_device"]["events"].as_array();
        let events = events.map_or(&[][..], Vec::as_slice);
        self.trust_own_devices(events, &machine, world).await;
        // The library of Python does not answer when a device asks for the secrets of the account.
        let events = events
            .iter()
            .filter(|event| event["type"] != "m.secret.request")
            .filter_map(|event| Some(Raw::new(event).ok()?.cast_unchecked()));
        let part = |name: &str| data.get(name).cloned().unwrap_or_default();
        let devices: Option<DeviceLists> = serde_json::from_value(part("device_lists")).ok();
        let counts = serde_json::from_value(part("device_one_time_keys_count"));
        let counts: BTreeMap<OneTimeKeyAlgorithm, UInt> = counts.unwrap_or_default();
        let spare = serde_json::from_value(part("device_unused_fallback_key_types"));
        let spare: Option<Vec<OneTimeKeyAlgorithm>> = spare.unwrap_or_default();
        let changes = EncryptionSyncChanges {
            to_device_events: events.collect(),
            changed_devices: &devices.unwrap_or_default(),
            one_time_keys_counts: &counts,
            unused_fallback_keys: spare.as_deref(),
            next_batch_token: None,
        };
        machine
            .receive_sync_changes(changes, &SETTINGS)
            .await
            .map_err(|error| failed(&error))?;
        Ok(())
    }

    /// Hermes gives a room key to each device of its own account that asks (`share_keys_min_trust`).
    async fn trust_own_devices(&self, events: &[Value], machine: &OlmMachine, world: &World) {
        let own = machine.user_id();
        let asking = events.iter().filter(|event| {
            event["type"] == "m.room_key_request"
                && event["sender"] == own.as_str()
                && event["content"]["action"] == "request"
        });
        for event in asking {
            let Some(device) = event["content"]["requesting_device_id"].as_str() else {
                continue;
            };
            let device = <&DeviceId>::from(device);
            if device == machine.device_id() {
                continue;
            }
            if !matches!(machine.get_device(own, device, None).await, Ok(Some(_)))
                && let Err(error) = self.find_devices(machine, own.to_owned(), world).await
            {
                tracing::warn!("Failed to get device {own}/{device}: {error}");
            }
            match machine.get_device(own, device, None).await {
                Ok(Some(device)) if !device.is_locally_trusted() => {
                    if let Err(error) = device.set_local_trust(LocalTrust::Verified).await {
                        tracing::warn!("The device could not be saved: {error}");
                    }
                }
                Ok(Some(_)) => {}
                _ => tracing::warn!("Couldn't find device {own}/{device}"),
            }
        }
    }

    /// Asks the server for the devices of one person.
    pub(crate) async fn find_devices(
        &self,
        machine: &OlmMachine,
        person: OwnedUserId,
        world: &World,
    ) -> Result<get_keys::v3::Response> {
        let _one = self.asking.lock().await;
        let (id, query) = machine.query_keys_for_users([&*person]);
        let mut request = get_keys::v3::Request::new();
        request.device_keys = query.device_keys;
        request.timeout = Some(WAIT);
        let answer = self.api().exchange(world, request).await?;
        machine
            .mark_request_as_sent(&id, &answer)
            .await
            .map_err(|error| failed(&error))?;
        Ok(answer)
    }

    /// Sends all requests that wait. One that fails waits for the next time.
    pub(crate) async fn send_waiting(&self, world: &World) {
        let _one = self.asking.lock().await;
        let sent = async {
            let machine = self.machine()?;
            self.claim(&machine, Vec::new(), world).await?;
            for request in self.waiting(&machine).await? {
                self.send(request.request_id(), request.request(), &machine, world)
                    .await?;
            }
            Ok::<_, Error>(())
        };
        if let Err(error) = sent.await {
            tracing::warn!("Failed to send keys: {error}");
        }
    }

    async fn send(
        &self,
        id: &TransactionId,
        request: &AnyOutgoingRequest,
        machine: &OlmMachine,
        world: &World,
    ) -> Result<()> {
        let api = self.api();
        let done = match request {
            AnyOutgoingRequest::KeysUpload(request) => {
                let answer = api.exchange(world, request.clone()).await?;
                let done = machine.mark_request_as_sent(id, &answer).await;
                self.account.is_shared.store(true, Relaxed);
                done
            }
            AnyOutgoingRequest::KeysQuery(query) => {
                let mut request = get_keys::v3::Request::new();
                request.device_keys.clone_from(&query.device_keys);
                request.timeout = Some(query.timeout.unwrap_or(WAIT));
                let answer = api.exchange(world, request).await?;
                machine.mark_request_as_sent(id, &answer).await
            }
            AnyOutgoingRequest::KeysClaim(request) => {
                let answer = api.exchange(world, request.clone()).await?;
                machine.mark_request_as_sent(id, &answer).await
            }
            AnyOutgoingRequest::ToDeviceRequest(request) => {
                let request = send_event_to_device::v3::Request::new_raw(
                    request.event_type.clone(),
                    request.txn_id.clone(),
                    request.messages.clone(),
                );
                let answer = api.exchange(world, request).await?;
                machine.mark_request_as_sent(id, &answer).await
            }
            AnyOutgoingRequest::SignatureUpload(request) => {
                let answer = api.exchange(world, request.clone()).await?;
                machine.mark_request_as_sent(id, &answer).await
            }
            AnyOutgoingRequest::RoomMessage(request) => {
                let request = send_message_event::v3::Request::new(
                    request.room_id.clone(),
                    request.txn_id.clone(),
                    &*request.content,
                );
                let request = request.map_err(|error| failed(&error))?;
                let answer = api.exchange(world, request).await?;
                machine.mark_request_as_sent(id, &answer).await
            }
        };
        done.map_err(|error| failed(&error))
    }

    /// Opens a way to each device of these people that has none yet.
    async fn claim(&self, machine: &OlmMachine, people: Vec<&UserId>, world: &World) -> Result<()> {
        let missing = machine
            .get_missing_sessions(people.into_iter())
            .await
            .map_err(|error| failed(&error))?;
        if let Some((id, request)) = missing {
            let answer: claim_keys::v3::Response = self.api().exchange(world, request).await?;
            machine
                .mark_request_as_sent(&id, &answer)
                .await
                .map_err(|error| failed(&error))?;
        }
        Ok(())
    }

    /// Encrypts an event for all people of a room. Each of their devices gets the key first.
    pub(crate) async fn encrypt(
        &self,
        room: &str,
        event: &str,
        content: Value,
        world: &World,
    ) -> Result<Value> {
        let machine = self.machine()?;
        let id = RoomId::parse(room).map_err(|error| failed(&error))?;
        let people = self.client.members(room, world).await?;
        let people: Vec<_> = people
            .iter()
            .filter_map(|person| UserId::parse(person).ok())
            .collect();
        let people: Vec<&UserId> = people.iter().map(|person| &**person).collect();
        let _one = self.asking.lock().await;
        machine
            .update_tracked_users(people.clone())
            .await
            .map_err(|error| failed(&error))?;
        for request in self.waiting(&machine).await? {
            if matches!(request.request(), AnyOutgoingRequest::KeysQuery(_)) {
                self.send(request.request_id(), request.request(), &machine, world)
                    .await?;
            }
        }
        self.claim(&machine, people.clone(), world).await?;
        let requests = machine
            .share_room_key(&id, people.clone().into_iter(), self.settings(room))
            .await
            .map_err(|error| failed(&error))?;
        for request in requests {
            let id = request.txn_id.clone();
            let request = AnyOutgoingRequest::ToDeviceRequest((*request).clone());
            self.send(&id, &request, &machine, world).await?;
        }
        let content = Raw::new(&content)
            .map_err(|error| failed(&error))?
            .cast_unchecked();
        let locked = machine
            .encrypt_room_event_raw(&id, event, &content)
            .await
            .map_err(|error| failed(&error))?;
        locked
            .content
            .deserialize_as_unchecked()
            .map_err(|error| failed(&error))
    }

    /// How long one key of a room lives.
    fn settings(&self, room: &str) -> EncryptionSettings {
        let content = self.client.rooms.encryption(room);
        let number = |name| content.as_ref()?.raw(name).as_u64();
        let default = EncryptionSettings::default();
        EncryptionSettings {
            rotation_period: number("rotation_period_ms")
                .map_or(default.rotation_period, Duration::from_millis),
            rotation_period_msgs: number("rotation_period_msgs")
                .unwrap_or(default.rotation_period_msgs),
            // The library of Python never says that new members can have an old key.
            history_visibility: HistoryVisibility::Joined,
            ..default
        }
    }

    /// The readable event in an encrypted one. The error is the text for the log.
    pub(crate) async fn decrypt(&self, event: &Event) -> std::result::Result<Event, String> {
        let text = |error: &dyn std::fmt::Display| error.to_string();
        let Opened { machine, store } = self.opened().map_err(|error| error.text())?;
        let room = event.text("room_id");
        let id = RoomId::parse(room).map_err(|error| text(&error))?;
        let content = event.content.wire();
        let mut raw = event.raw.clone();
        raw["content"] = content.clone();
        let raw = Raw::new(&raw).map_err(|error| text(&error))?;
        let open = machine
            .decrypt_room_event(&raw.cast_unchecked(), &id, &SETTINGS)
            .await
            .map_err(|error| text(&error))?;
        check_first_use(&store, &content, event).await?;
        let mut open: Value = open
            .event
            .deserialize_as_unchecked()
            .map_err(|error| text(&error))?;
        open["room_id"] = room.into();
        Ok(Event::new(open, Class::Message))
    }
}

/// How long the server may wait for the servers of other people.
const WAIT: Duration = Duration::from_secs(10);

/// Refuses the text of one message in another one. A server could send an old message again in this way.
async fn check_first_use(
    store: &SqliteCryptoStore,
    content: &Value,
    event: &Event,
) -> std::result::Result<(), String> {
    let part = |name: &str| content[name].as_str().unwrap_or_default();
    let message =
        MegolmMessage::from_base64(part("ciphertext")).map_err(|error| error.to_string())?;
    let place = format!("message:{}:{}", part("session_id"), message.message_index());
    let own = event.text("event_id").as_bytes();
    let known = store.get_custom_value(&place).await;
    match known.map_err(|error| error.to_string())? {
        Some(known) if known == own => Ok(()),
        Some(_) => Err("Duplicate message index".to_owned()),
        None => {
            let saved = store.set_custom_value(&place, own.to_vec()).await;
            saved.map_err(|error| error.to_string())
        }
    }
}

async fn load_account(store: &SqliteCryptoStore) -> Result<Option<Account>> {
    store.load_account().await.map_err(|error| failed(&error))
}

/// `OlmMachine.account`: the keys of this device.
#[derive(Default)]
struct Identity {
    keys: RwLock<Vec<(&'static str, String)>>,
    /// The server has them.
    is_shared: AtomicBool,
    must_upload: AtomicBool,
}

impl Identity {
    fn set(&self, keys: [(&'static str, String); 2], is_shared: bool) {
        *self.keys.write().unwrap_or_else(PoisonError::into_inner) = keys.into();
        self.is_shared.store(is_shared, Relaxed);
    }
}

impl Object for Identity {
    fn class(&self) -> &'static str {
        "mautrix.crypto.account:OlmAccount"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "shared" => Some(self.is_shared.load(Relaxed).into()),
            "identity_keys" => {
                let keys = self.keys.read().unwrap_or_else(PoisonError::into_inner);
                let keys = keys.iter().map(|(name, key)| (*name, key.as_str()));
                Some(keys.collect())
            }
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name != "shared" {
            return false;
        }
        self.is_shared.store(value.is_true(), Relaxed);
        self.must_upload.store(!value.is_true(), Relaxed);
        true
    }
}

impl Machine {
    pub(crate) fn is_shared(&self) -> bool {
        self.account.is_shared.load(Relaxed)
    }

    /// Sends the signatures of the own keys.
    pub(crate) async fn upload_signatures(
        &self,
        request: upload_signatures::v3::Request,
        world: &World,
    ) -> Result<()> {
        let answer = self.api().exchange(world, request).await?;
        if answer.failures.is_empty() {
            return Ok(());
        }
        let text = serde_json::to_string(&answer.failures).unwrap_or_default();
        Err(failed(&format!(
            "the server refused the signatures: {text}"
        )))
    }
}

impl Object for Machine {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "account" => Some(Val::Object(Arc::clone(&self.account) as Arc<dyn Object>)),
            _ => None,
        }
    }

    fn set(&self, name: &str, _: Val) -> bool {
        // Hermes takes keys from all devices and gives them to all of its own devices. This is how it works here.
        ["share_keys_min_trust", "send_keys_min_trust"].contains(&name)
    }

    fn has(&self, name: &str) -> bool {
        [
            "load",
            "share_keys",
            "verify_with_recovery_key",
            "get_own_cross_signing_public_keys",
            "generate_recovery_key",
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
            let near = world.clone();
            Ok(match name {
                "load" => world.later(async move { Ok(self.load().await?.into()) }),
                "share_keys" => {
                    world.later(async move { Ok(self.share_keys(&near).await?.into()) })
                }
                "verify_with_recovery_key" => {
                    let key = args.need(0, "recovery_key")?.to_text();
                    world.later(async move { Ok(self.verify(&key, &near).await?.into()) })
                }
                "get_own_cross_signing_public_keys" => {
                    world.later(async move { self.own_public_keys(&near).await })
                }
                "generate_recovery_key" => {
                    world.later(async move { Ok(self.new_recovery_key(&near).await?.into()) })
                }
                _ => return Err(Error::no_field(CLASS, name)),
            })
        })
    }
}

/// The error of the library for a message that it cannot read.
pub(crate) fn unreadable(text: &str) -> Error {
    Error::new(DECRYPTION, text)
}
