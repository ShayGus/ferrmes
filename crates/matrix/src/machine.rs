//! `mautrix.crypto.OlmMachine`: the encryption, done by the library `matrix-sdk`.
//!
//! Hermes reads the plain answers of the server, so it asks the server itself. The library gets a copy of each answer,
//! and does all requests for keys and all encrypted messages.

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
use matrix_sdk::{
    HttpError, RoomState, SessionMeta, SessionTokens,
    authentication::matrix::MatrixSession,
    config::RequestConfig,
    encryption::EncryptionSettings,
    ruma::{
        DeviceId, OneTimeKeyAlgorithm, OwnedUserId, RoomId, UserId,
        api::{
            IncomingResponseExt as _,
            client::{
                keys::{get_keys, upload_keys},
                sync::sync_events::{DeviceLists, v3::Response},
                to_device::send_event_to_device,
            },
            error::ErrorBody,
        },
        serde::Raw,
    },
    store::RoomLoadSettings,
};
use matrix_sdk_base::{
    BaseClient, DmRoomDefinition, ThreadingSupport,
    cross_process_lock::CrossProcessLockConfig,
    crypto::{
        DecryptionSettings, EncryptionSyncChanges, LocalTrust, OlmMachine, TrustRequirement,
        olm::Account,
        store::{CryptoStore, types::PendingChanges},
        types::requests::{AnyOutgoingRequest, OutgoingRequest},
        vodozemac::megolm::MegolmMessage,
    },
    store::StoreConfig,
};
use matrix_sdk_sqlite::SqliteCryptoStore;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::{
    client::Client,
    errors::{self, CONNECTION, DECRYPTION, ENCRYPTION, value},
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
pub(crate) struct Opened {
    pub(crate) sdk: matrix_sdk::Client,
    base: BaseClient,
    pub(crate) machine: OlmMachine,
    store: SqliteCryptoStore,
}

pub(crate) fn failed(error: &dyn std::fmt::Display) -> Error {
    Error::new(ENCRYPTION, error.to_string())
}

/// The error for a request of the library that the server refused.
pub(crate) fn refused(error: &HttpError) -> Error {
    let Some(answer) = error.as_client_api_error() else {
        return match error {
            HttpError::Reqwest(error) => Error::new(CONNECTION, error.to_string()),
            error => Error::new(errors::RESPONSE, error.to_string()),
        };
    };
    let status = answer.status_code.as_u16().into();
    match &answer.body {
        ErrorBody::Standard(body) => {
            let known = json!({"errcode": body.kind.errcode(), "error": body.message});
            errors::refused(status, &known.to_string(), Some(&known))
        }
        ErrorBody::Json(body) => errors::refused(status, &body.to_string(), None),
        ErrorBody::NotJson { bytes, .. } => {
            errors::refused(status, &String::from_utf8_lossy(bytes), None)
        }
    }
}

/// The same for a whole step of the library.
pub(crate) fn sdk_failed(error: &matrix_sdk::Error) -> Error {
    match error {
        matrix_sdk::Error::Http(error) => refused(error),
        error => failed(error),
    }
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

    pub(crate) fn opened(&self) -> Result<Opened> {
        let opened = self.opened.read().unwrap_or_else(PoisonError::into_inner);
        opened
            .clone()
            .ok_or_else(|| value("the keys are not loaded yet"))
    }

    /// `load`: opens the keys of this device, and makes new ones when there are none.
    async fn load(&self) -> Result<()> {
        let person = self.client.person();
        let person = UserId::parse(&person).map_err(|error| failed(&error))?;
        let device = self.client.device();
        let store = self.keys.open(&person, &device).await?;
        let (sdk, base) = self.sdk(&store).await?;
        let session = MatrixSession {
            meta: SessionMeta {
                user_id: person,
                device_id: device.into(),
            },
            tokens: SessionTokens {
                access_token: self.client.api.token(),
                refresh_token: None,
            },
        };
        sdk.matrix_auth()
            .restore_session(session, RoomLoadSettings::default())
            .await
            .map_err(|error| sdk_failed(&error))?;
        let machine = base.olm_machine().await.clone();
        let machine = machine.ok_or_else(|| failed(&"the library has no keys"))?;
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
        *self.opened.write().unwrap_or_else(PoisonError::into_inner) = Some(Opened {
            sdk,
            base,
            machine,
            store,
        });
        Ok(())
    }

    /// The client of the library, with the store of Hermes and the proxy of its session.
    async fn sdk(&self, store: &SqliteCryptoStore) -> Result<(matrix_sdk::Client, BaseClient)> {
        let config =
            StoreConfig::new(CrossProcessLockConfig::SingleProcess).crypto_store(store.clone());
        let base = BaseClient::new(
            config,
            ThreadingSupport::Disabled,
            DmRoomDefinition::MatrixSpec,
        );
        // Hermes makes a recovery key only when its owner wants one, and never a copy of the keys on the server.
        let settings = EncryptionSettings {
            auto_enable_cross_signing: false,
            auto_enable_backups: false,
            ..EncryptionSettings::default()
        };
        let sdk = matrix_sdk::Client::builder()
            .homeserver_url(&self.client.api.base)
            .http_client(self.client.api.web()?)
            .base_client(base.clone())
            .request_config(RequestConfig::new().disable_retry().timeout(LIMIT))
            .with_encryption_settings(settings)
            .build()
            .await
            .map_err(|error| failed(&error))?;
        Ok((sdk, base))
    }

    /// `share_keys`: gives the server the keys that it does not have.
    async fn share_keys(&self) -> Result<()> {
        let _one = self.asking.lock().await;
        if self.account.must_upload.swap(false, Relaxed) {
            self.forget_upload().await?;
        }
        let Opened { sdk, machine, .. } = self.opened()?;
        let known = sdk.send(upload_keys::v3::Request::new()).await;
        let known = known.map_err(|error| refused(&error))?;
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
        for request in waiting(&machine).await? {
            if matches!(request.request(), AnyOutgoingRequest::KeysUpload(_)) {
                self.send_one(&request).await?;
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

    /// Takes over what an answer of the server says about keys.
    pub(crate) async fn take(&self, data: &Value) {
        let _one = self.taking.lock().await;
        if let Err(error) = self.took(data).await {
            tracing::error!("Failed to run handler: {error}");
        }
    }

    async fn took(&self, data: &Value) -> Result<()> {
        let Opened { base, .. } = self.opened()?;
        let mut data = data.clone();
        if let Some(events) = data
            .pointer_mut("/to_device/events")
            .and_then(Value::as_array_mut)
        {
            self.trust_own_devices(events).await?;
            // The library of Python does not answer when a device asks for the secrets of the account.
            events.retain(|event| event["type"] != "m.secret.request");
        }
        let answer = answer_of(&data).or_else(|error| {
            tracing::warn!("The library cannot read an answer of the server: {error}");
            // The keys do not need the other parts.
            if let Some(parts) = data.as_object_mut() {
                parts.retain(|name, _| {
                    name == "next_batch" || name == "to_device" || name.starts_with("device_")
                });
            }
            answer_of(&data)
        });
        let answer = answer.map_err(|error| failed(&error))?;
        base.receive_sync_response(answer)
            .await
            .map_err(|error| failed(&error))?;
        Ok(())
    }

    /// Hermes gives a room key to each device of its own account that asks (`share_keys_min_trust`).
    async fn trust_own_devices(&self, events: &[Value]) -> Result<()> {
        let machine = self.opened()?.machine;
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
                && let Err(error) = self.find_devices(own.to_owned()).await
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
        Ok(())
    }

    /// Asks the server for the devices of one person.
    pub(crate) async fn find_devices(&self, person: OwnedUserId) -> Result<get_keys::v3::Response> {
        let _one = self.asking.lock().await;
        let Opened { sdk, machine, .. } = self.opened()?;
        let (id, query) = machine.query_keys_for_users([&*person]);
        let mut request = get_keys::v3::Request::new();
        request.device_keys = query.device_keys;
        request.timeout = Some(WAIT);
        let answer = sdk.send(request).await.map_err(|error| refused(&error))?;
        machine
            .mark_request_as_sent(&id, &answer)
            .await
            .map_err(|error| failed(&error))?;
        Ok(answer)
    }

    /// Sends all requests that wait. One that fails waits for the next time.
    pub(crate) async fn send_waiting(&self) {
        let _one = self.asking.lock().await;
        let sent = async {
            let Opened { sdk, machine, .. } = self.opened()?;
            let missing = machine.get_missing_sessions(std::iter::empty()).await;
            if let Some((id, request)) = missing.map_err(|error| failed(&error))? {
                let answer = sdk.send(request).await.map_err(|error| refused(&error))?;
                let done = machine.mark_request_as_sent(&id, &answer).await;
                done.map_err(|error| failed(&error))?;
            }
            for request in waiting(&machine).await? {
                self.send_one(&request).await?;
            }
            Ok::<_, Error>(())
        };
        if let Err(error) = sent.await {
            tracing::warn!("Failed to send keys: {error}");
        }
    }

    /// `matrix-sdk` has the same function, but keeps it for its own loop.
    async fn send_one(&self, request: &OutgoingRequest) -> Result<()> {
        let Opened { sdk, machine, .. } = self.opened()?;
        let id = request.request_id();
        macro_rules! done {
            ($request:expr) => {{
                let answer = sdk.send($request).await.map_err(|error| refused(&error))?;
                machine.mark_request_as_sent(id, &answer).await
            }};
        }
        let done = match request.request() {
            AnyOutgoingRequest::KeysUpload(request) => {
                let done = done!(request.clone());
                self.account.is_shared.store(true, Relaxed);
                done
            }
            AnyOutgoingRequest::KeysQuery(query) => {
                let mut request = get_keys::v3::Request::new();
                request.device_keys.clone_from(&query.device_keys);
                request.timeout = Some(query.timeout.unwrap_or(WAIT));
                done!(request)
            }
            AnyOutgoingRequest::KeysClaim(request) => done!(request.clone()),
            AnyOutgoingRequest::ToDeviceRequest(request) => {
                done!(send_event_to_device::v3::Request::new_raw(
                    request.event_type.clone(),
                    request.txn_id.clone(),
                    request.messages.clone(),
                ))
            }
            AnyOutgoingRequest::SignatureUpload(request) => done!(request.clone()),
            // Only a check of a device with pictures sends such a message, and Hermes has no such check.
            AnyOutgoingRequest::RoomMessage(_) => return Ok(()),
        };
        done.map_err(|error| failed(&error))
    }

    /// Encrypts an event for all people of a room, and sends it. The value is its number.
    pub(crate) async fn send(&self, room: &str, event: &str, content: Value) -> Result<String> {
        let Opened { sdk, base, .. } = self.opened()?;
        let id = RoomId::parse(room).map_err(|error| failed(&error))?;
        // The library knows a room after the next answer of the server. Hermes can write to a new room before.
        let known = sdk.get_room(&id);
        if known.is_none_or(|room| room.state() != RoomState::Joined) {
            let joined = base.room_joined(&id, None).await;
            joined.map_err(|error| failed(&error))?;
        }
        let room = sdk
            .get_room(&id)
            .ok_or_else(|| failed(&"the library does not know the room"))?;
        let sent = room.send_raw(event, content).await;
        let sent = sent.map_err(|error| sdk_failed(&error))?;
        Ok(sent.response.event_id.to_string())
    }

    /// The readable event in an encrypted one. The error is the text for the log.
    pub(crate) async fn decrypt(&self, event: &Event) -> std::result::Result<Event, String> {
        let text = |error: &dyn std::fmt::Display| error.to_string();
        let Opened { machine, store, .. } = self.opened().map_err(|error| error.text())?;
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
/// How long one request can take, as in `aiohttp`.
const LIMIT: Duration = Duration::from_mins(5);

fn answer_of(data: &Value) -> std::result::Result<Response, String> {
    let bytes = data.to_string();
    let answer = Response::try_from_http_response(http::Response::new(bytes.as_bytes()));
    answer.map_err(|error| error.to_string())
}

async fn waiting(machine: &OlmMachine) -> Result<Vec<OutgoingRequest>> {
    let requests = machine.outgoing_requests().await;
    requests.map_err(|error| failed(&error))
}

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
            Ok(match name {
                "load" => world.later(async move { Ok(self.load().await?.into()) }),
                "share_keys" => world.later(async move { Ok(self.share_keys().await?.into()) }),
                "verify_with_recovery_key" => {
                    let key = args.need(0, "recovery_key")?.to_text();
                    world.later(async move { Ok(self.verify(&key).await?.into()) })
                }
                "get_own_cross_signing_public_keys" => {
                    world.later(async move { self.own_public_keys().await })
                }
                "generate_recovery_key" => {
                    world.later(async move { Ok(self.new_recovery_key().await?.into()) })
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
