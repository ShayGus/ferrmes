//! The linked-device client and its SQLite backend. Do not expose protocol
//! types to the gateway or any HTTP endpoint.
mod client;
mod gate;
mod message;
#[cfg(test)]
mod offline;
pub(super) mod pair;
mod verification;

use std::{path::Path, sync::Arc};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use chrono::Utc;
use serde_json::{Value, json};
use tokio::{
    sync::mpsc,
    task::{JoinHandle, spawn_blocking},
};
use tracing::{info, warn};
use whatsapp_rust::{
    BotRunOutcome, BotShutdownReport, DrainOutcome,
    prelude::{
        Bot, BotHandle, Client, DecryptedPayloadLease, EncDecryptFailedLease, Event, EventDelivery,
        EventKind, Jid, MessageSecret, SqliteStore, wa,
    },
    wacore::{
        store::{
            DevicePropsOverride,
            traits::{DeviceStore, ProtocolStore},
        },
        types::{events::EncDecryptFailureReason, presence::ReceiptType},
    },
};

use super::{
    LOG, WhatsAppSettings,
    bridge::{Bridge, Status},
    identity::device_free,
    session::{self, fatal, storage_error},
    transport::Transport,
    version::{Selection, Selector},
};
use crate::{ConnectError, Gateway};

pub(super) struct Original {
    message: Arc<wa::Message>,
    chat: Jid,
    sender: Jid,
    poll: Option<Poll>,
}

struct Poll {
    creator: Jid,
    secret: MessageSecret,
    options: Vec<String>,
}

pub(super) struct Device {
    gate: Arc<gate::Gate>,
    selector: Selector,
    handle: Option<BotHandle>,
    inbox: mpsc::Receiver<Update>,
    client: Arc<Client>,
    store: Arc<SqliteStore>,
    publishing: Option<JoinHandle<std::io::Result<()>>>,
    _success: DecryptedPayloadLease,
    _failure: EncDecryptFailedLease,
}

pub(super) enum Update {
    Version(Selection),
    Native(Arc<Event>),
    PairingQr(Option<String>),
    Closed { reason: i32, detail: String },
}

impl Update {
    fn native(event: Arc<Event>) -> Self {
        let (reason, detail) = match event.as_ref() {
            Event::PairingQrCode(qr) => return Self::PairingQr(Some(qr.code.clone())),
            Event::PairingQrCodesExhausted(_) => return Self::PairingQr(None),
            Event::Disconnected(_) => (428, String::new()),
            Event::ClientOutdated(_) => (405, String::new()),
            Event::ConnectFailure(error) => (
                error.reason.code(),
                error.message.clone().unwrap_or_default(),
            ),
            _ => return Self::Native(event),
        };
        Self::Closed { reason, detail }
    }
}

pub(super) fn check_transport() -> Result<(), ConnectError> {
    let (tx, _rx) = mpsc::channel(1);
    let _transport = client::tls::factory(
        whatsapp_rust::transport::TokioWebSocketTransportFactory::new(),
        tx,
    )?;
    Ok(())
}

pub(super) async fn check_store(settings: &WhatsAppSettings) -> Result<(), ConnectError> {
    let dir = settings.session.clone();
    let private = session::private(settings);
    let probe = spawn_blocking(move || {
        session::protect(&dir, private)?;
        tempfile::tempdir_in(dir)
    })
    .await
    .map_err(storage_error)?
    .map_err(storage_error)?;
    let store = open(probe.path()).await?;
    linked(&store).await?;
    Ok(())
}

pub(super) async fn open(dir: &Path) -> Result<SqliteStore, ConnectError> {
    let path = dir.join(session::DATABASE);
    SqliteStore::open(
        path.to_str()
            .ok_or_else(|| storage_error("Invalid session path"))?,
    )
    .await
    .map_err(storage_error)
}

pub(super) async fn linked(store: &SqliteStore) -> Result<bool, ConnectError> {
    Ok(store
        .load()
        .await
        .map_err(storage_error)?
        .is_some_and(|d| d.pn.is_some() && d.account.is_some()))
}

const EVENTS: &[EventKind] = &[
    EventKind::Connected,
    EventKind::Disconnected,
    EventKind::Messages,
    EventKind::Receipt,
    EventKind::ServerAck,
    EventKind::DecryptedPayload,
    EventKind::EncDecryptFailed,
    EventKind::ClientOutdated,
    EventKind::PairSuccess,
    EventKind::PairError,
    EventKind::LoggedOut,
    EventKind::PairingQrCode,
    EventKind::PairingQrCodesExhausted,
    EventKind::PairPasskeyRequest,
    EventKind::PairPasskeyConfirmation,
    EventKind::PairPasskeyError,
    EventKind::StreamReplaced,
    EventKind::ConnectFailure,
];

impl Device {
    pub(super) async fn start(
        settings: &WhatsAppSettings,
        pairing: bool,
    ) -> Result<Self, ConnectError> {
        let store = Arc::new(open(&settings.session).await?);
        if !pairing && !linked(&store).await? {
            return Err(session::not_paired());
        }
        let (tx, inbox) = mpsc::channel(100);
        #[cfg(not(test))]
        let transport = client::tls::factory(
            whatsapp_rust::transport::TokioWebSocketTransportFactory::new(),
            tx.clone(),
        )?;
        #[cfg(test)]
        let transport = offline::Offline;
        let gate = Arc::new(gate::Gate::default());
        let props = DevicePropsOverride::new()
            .with_os("ferrmes")
            .with_platform_type(wa::device_props::PlatformType::CHROME);
        let mut builder = Bot::builder()
            .with_backend_arc(store.clone())
            .with_transport_factory(transport)
            .with_connect_admission_arc(gate.clone())
            .with_device_props(props)
            .with_presence_policy(whatsapp_rust::PresencePolicy::Manual)
            .with_event_delivery(EventDelivery::Ordered { capacity: 256 })
            .on_event_for(EVENTS, move |event, _| {
                let tx = tx.clone();
                async move {
                    drop(tx.send(Update::native(event)).await);
                }
            });
        if let Some([a, b, c]) = settings.version.as_ref().map(|(_, v)| *v) {
            builder = builder.with_version((a, b, c));
        }
        // Also replace the HTTP client before build. The library can look up the
        // Web version over HTTP even before it opens a messaging socket.
        #[cfg(test)]
        let builder = builder.with_http_client(offline::Offline);
        let bot = builder.build().await.map_err(storage_error)?;
        let client = bot.client();
        let success = client.acquire_decrypted_payload_forwarding();
        let failure = client.acquire_enc_decrypt_failed_forwarding();
        let handle = bot.spawn();
        Ok(Self {
            gate,
            selector: Selector::new(settings.version.as_ref().map(|(_, v)| *v)),
            handle: Some(handle),
            inbox,
            client,
            store,
            publishing: None,
            _success: success,
            _failure: failure,
        })
    }

    pub(super) fn transport(&self) -> Arc<dyn Transport> {
        Arc::new(client::Socket(self.client.clone()))
    }

    pub(super) async fn next(&mut self) -> Result<Update, ConnectError> {
        let Some(handle) = &mut self.handle else {
            return Err(exited());
        };
        tokio::select! {
            biased;
            event=self.inbox.recv()=>event.ok_or_else(exited),
            _=handle=>{
                self.handle=None;
                Err(exited())
            }
            ()=self.gate.requested()=>{
                let selection = self.selector.next().await;
                self.gate.publish(&self.client,selection.build.version).await;
                Ok(Update::Version(selection))
            }
        }
    }

    pub(super) async fn shutdown(mut self) {
        // Close the bounded event inbox before joining the callback driver.
        // A full inbox must not hold up the final flush.
        self.inbox.close();
        if let Err(error) = self.finish_publication().await {
            warn!(target: LOG,"[Whatsapp] Error saving session files: {error}");
        }
        let released = self.client.store_release();
        if let Some(handle) = self.handle.take()
            && let report = handle.shutdown().await
            && !saved_everything(&report)
            && let Err(error) = report.into_result()
        {
            warn!(target: LOG,"[Whatsapp] Error stopping bridge: {error}");
        }
        drop(self);
        released.wait().await;
    }

    // The device owns the blocking writer. Cancelling an event or a pairing
    // prompt leaves the handle here so shutdown observes its outcome before
    // the supervisor releases the profile for a new session.
    async fn publish(
        &mut self,
        write: impl FnOnce() -> std::io::Result<()> + Send + 'static,
    ) -> Result<(), ConnectError> {
        self.finish_publication().await?;
        self.publishing = Some(spawn_blocking(write));
        self.finish_publication().await
    }

    async fn finish_publication(&mut self) -> Result<(), ConnectError> {
        if let Some(task) = &mut self.publishing {
            let result = task.await;
            self.publishing = None;
            result.map_err(storage_error)?.map_err(storage_error)?;
        }
        Ok(())
    }

    pub(super) async fn account(&mut self, path: &Path) -> Result<Value, ConnectError> {
        let device = self.client.persistence_manager().get_device_snapshot();
        let id = device
            .pn
            .as_ref()
            .ok_or_else(session::not_paired)?
            .to_string();
        let account = device.account.as_deref().ok_or_else(session::not_paired)?;
        let account = account_record(account);
        let name = device.push_name.clone();
        let user = json!({"id":id,"name":if name.is_empty(){None}else{Some(name.as_str())}});
        let dir = path.to_owned();
        self.publish(move || session::record_account(&dir, &id, &name, &account))
            .await?;
        self.mappings(path).await?;
        Ok(user)
    }

    async fn mappings(&mut self, path: &Path) -> Result<(), ConnectError> {
        let entries = self
            .store
            .get_all_lid_mappings()
            .await
            .map_err(storage_error)?;
        let dir = path.to_owned();
        self.publish(move || {
            for row in entries {
                session::record_mapping(&dir, &row.phone_number, &row.lid)?;
            }
            Ok(())
        })
        .await
    }

    async fn sync_mapping(&mut self, dir: &Path, a: &Jid, b: &Jid) -> Result<(), ConnectError> {
        let (phone, lid) = if a.is_pn() && b.is_lid() {
            (a, b)
        } else if b.is_pn() && a.is_lid() {
            (b, a)
        } else {
            return Ok(());
        };
        let path = dir.to_owned();
        let phone = phone.user.to_string();
        let lid = lid.user.to_string();
        self.publish(move || session::record_mapping(&path, &phone, &lid))
            .await
    }

    pub(super) async fn update(
        &mut self,
        bridge: &Bridge,
        gateway: &dyn Gateway,
        update: &Update,
    ) -> Result<(), ConnectError> {
        let event = match update {
            Update::PairingQr(_) => return Err(session::not_paired()),
            Update::Closed { reason, .. } => {
                self.closed(bridge, *reason).await;
                return Ok(());
            }
            Update::Version(selection) => {
                bridge.state().version = Some(selection.build);
                if let Some(message) = &selection.message {
                    bridge.console(message).await;
                }
                bridge
                    .console(&format!("Connecting with {}.", selection.build))
                    .await;
                return Ok(());
            }
            Update::Native(event) => event.as_ref(),
        };
        match event {
            Event::Connected(_) => {
                self.account(&bridge.settings.session).await?;
                bridge.console("✅ WhatsApp connected!").await;
                let mut state = bridge.state();
                state.status = Status::Connected;
                state.refused = 0;
            }
            Event::Messages(batch) => {
                // The store updates LID mappings when a peer first sends a PN/LID pair.
                // Export only that pair on live traffic, the whole table on reconnect.
                for incoming in batch {
                    let source = &incoming.info.source;
                    if let Some(alt) = source.sender_alt.as_ref() {
                        self.sync_mapping(&bridge.settings.session, &source.sender, alt)
                            .await?;
                    }
                    if let Some(alt) = source.recipient_alt.as_ref() {
                        self.sync_mapping(&bridge.settings.session, &source.chat, alt)
                            .await?;
                    }
                    bridge.accept(message::input(incoming, &self.client)).await;
                }
            }
            Event::Receipt(_) | Event::ServerAck(_) => deliver(bridge, event),
            Event::DecryptedPayload(data) if pairwise(data.enc_type) => {
                let mut state = bridge.state();
                state.health.decrypted(Utc::now().timestamp_millis());
                let change = state.health.change();
                drop(state);
                if let Some(change) = change {
                    change.notify(gateway);
                }
            }
            Event::EncDecryptFailed(data) if data.enc_type.as_deref().is_some_and(pairwise) => {
                let reason = match data.reason {
                    EncDecryptFailureReason::BadMac => "Bad MAC",
                    EncDecryptFailureReason::NoSession => "No session record",
                    _ => return Ok(()),
                };
                let mut state = bridge.state();
                state.health.failed(
                    &data.info.source.chat.to_string(),
                    data.info.id.as_str(),
                    reason,
                    Utc::now().timestamp_millis(),
                );
                let change = state.health.change();
                drop(state);
                if let Some(change) = change {
                    change.notify(gateway);
                }
            }
            Event::PairPasskeyRequest(_) => {
                if self.client.pn().is_none() {
                    return Err(passkey_required());
                }
                info!(target: LOG,"WhatsApp sent a passkey request to an already connected session; ignoring it.");
            }
            Event::LoggedOut(_)
            | Event::StreamReplaced(_)
            | Event::PairError(_)
            | Event::PairPasskeyError(_) => return Err(exited()),
            _ => (),
        }
        Ok(())
    }

    fn describe_version(&self) -> String {
        self.selector.selected.map_or_else(
            || "WhatsApp Web unknown (not connected yet)".into(),
            |build| build.to_string(),
        )
    }

    async fn closed(&mut self, bridge: &Bridge, reason: i32) {
        let (delay, hint, refused) = {
            let mut state = bridge.state();
            state.status = Status::Disconnected;
            let Some((delay, hint)) = self.selector.schedule(&mut state.refused, reason) else {
                return;
            };
            (delay, hint, state.refused)
        };
        let seconds = delay.as_secs();
        let line = match reason {
            405 => format!(
                "⚠️  WhatsApp refused {} (405, {refused} in a row). Reconnecting in {seconds}s...",
                self.describe_version()
            ),
            _ => reconnect_message(reason, delay),
        };
        bridge.console(&line).await;
        if hint {
            let fix = if self.selector.pin.is_some() {
                "This build is pinned by whatsapp.web_version in config.yaml: update or remove the pin, then restart the gateway."
            } else {
                "Run `hermes update`, or pin a current build with whatsapp.web_version in config.yaml and restart the gateway."
            };
            bridge
                .console(&format!(
                    "   The session is kept: a 405 is not a logout, so do not re-pair. {fix}"
                ))
                .await;
        }
    }
}

fn deliver(bridge: &Bridge, event: &Event) {
    match event {
        Event::Receipt(receipt) => {
            let status = match receipt.r#type {
                ReceiptType::Delivered => "delivered",
                ReceiptType::Read | ReceiptType::ReadSelf => "read",
                ReceiptType::Played | ReceiptType::PlayedSelf => "played",
                ReceiptType::ServerError => "error",
                _ => return,
            };
            let chat = device_free(&receipt.source.chat.to_string());
            let sender = receipt
                .source
                .is_group
                .then(|| device_free(&receipt.source.sender.to_string()));
            for id in &receipt.message_ids {
                bridge.delivery(
                    id.as_str(),
                    &chat,
                    status,
                    receipt.timestamp.as_secs(),
                    sender.as_deref(),
                    None,
                );
            }
        }
        Event::ServerAck(ack) => {
            let chat = ack
                .from
                .as_ref()
                .map_or_default(|id| device_free(&id.to_string()));
            let status = if ack.error.is_some() {
                "error"
            } else {
                "server_ack"
            };
            let timestamp = ack
                .timestamp
                .map_or_else(|| Utc::now().timestamp(), whatsapp_rust::Timestamp::as_secs);
            bridge.delivery(
                &ack.id,
                &chat,
                status,
                timestamp,
                None,
                ack.error.as_deref(),
            );
        }
        _ => (),
    }
}

// The compatibility file follows the bridge's BufferJSON serialization,
// not protobuf's snake_case Rust field names or arrays of integers.
fn account_record(account: &wa::ADVSignedDeviceIdentity) -> Value {
    let mut out = json!({});
    for (key, value) in [
        ("details", &account.details),
        ("accountSignatureKey", &account.account_signature_key),
        ("accountSignature", &account.account_signature),
        ("deviceSignature", &account.device_signature),
    ] {
        if let Some(bytes) = value {
            out[key] = json!({"type":"Buffer","data":BASE64_STANDARD.encode(bytes)});
        }
    }
    out
}

#[cfg(test)]
pub(super) async fn save_synthetic_device(dir: &Path) {
    let mut device = whatsapp_rust::wacore::store::Device::new();
    device.pn = Some("15550000001:4@s.whatsapp.net".parse().unwrap());
    device.push_name = "Fixture".into();
    let mut account = wa::ADVSignedDeviceIdentity::default();
    account.details = Some(vec![1, 2, 3]);
    account.account_signature = Some(vec![4, 5]);
    let record = account_record(&account);
    assert_eq!(
        record,
        json!({"details":{"type":"Buffer","data":"AQID"},"accountSignature":{"type":"Buffer","data":"BAU="}})
    );
    device.account = Some(Arc::new(account));
    let store = open(dir).await.unwrap();
    store.save(&device).await.unwrap();
    session::record_account(dir, "15550000001:4@s.whatsapp.net", "Fixture", &record).unwrap();
}

fn reconnect_message(reason: i32, delay: std::time::Duration) -> String {
    let seconds = delay.as_secs();
    if reason == 515 {
        return "↻ WhatsApp requested restart (code 515). Reconnecting...".into();
    }
    format!("⚠️  Connection closed (reason: {reason}). Reconnecting in {seconds}s...")
}

/// Whether the stop saved everything. Hermes writes no line for such a stop.
fn saved_everything(report: &BotShutdownReport) -> bool {
    let stop = &report.shutdown;
    stop.device.is_ok()
        && stop.message_secrets.failed_batches == 0
        && stop.message_secrets.first_error.is_none()
        && [stop.inbound, stop.outbound] == [DrainOutcome::Completed; 2]
        && ended_as_usual(stop.signal_settle, &report.run)
}

/// `Unobserved` says that the loop of the client closed the connection, and saved its keys, before the stop could.
/// The loop ends for another reason than the stop when the person removes the device on the phone.
fn ended_as_usual(keys: DrainOutcome, run: &BotRunOutcome) -> bool {
    matches!(keys, DrainOutcome::Completed | DrainOutcome::Unobserved)
        && matches!(run, BotRunOutcome::Completed(_))
}

fn pairwise(kind: &str) -> bool {
    matches!(kind, "msg" | "pkmsg")
}

pub(super) fn exited() -> ConnectError {
    fatal(
        "whatsapp_bridge_exited",
        "WhatsApp bridge process exited unexpectedly (code 1).",
        true,
    )
}

pub(super) fn passkey_required() -> ConnectError {
    fatal(
        "whatsapp_passkey_required",
        "WhatsApp requires passkey verification. Run `ferrmes whatsapp --passkey-browser EXECUTABLE` in a local interactive terminal, then restart the gateway.",
        false,
    )
}
