//! What the gateway does for webhooks and for no chat app. A program sends each message here, so each one gets a chat of
//! its own, and that chat ends with its answer.
//!
//! Ported from `gateway/platforms/webhook.py` and `gateway/platforms/webhook_ingress.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

mod intake;
mod mirror;
mod runtime;
#[cfg(test)]
mod tests;

use std::{
    collections::HashSet,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_channels::{
    Channel, FileCache, Gateway as ChannelGateway, Platform, WebhookChannel, WebhookSettings,
};
use ferrmes_storage::{AdmissionRow, Reader};
use ferrmes_tools::is_truthy_value;
use ferrmes_types::SessionId as SavedId;
use serde_json::Value;
use tracing::{error, warn};

use super::{
    app::{App, NoChannel},
    chats::Place,
    config::{AppProfile, Warned},
    display::Shown,
    live::LiveProfile,
    port::Port,
    queue::{self, Preflight},
    runner::Bot,
    variables::Variables,
};
use crate::gateway::{Gateway, session::scope_in, storage::StorageError};

const LOG: &str = "gateway.platforms.webhook";
const ENABLED: &str = "WEBHOOK_ENABLED";

pub(crate) struct Webhook;

impl App for Webhook {
    fn platform(&self) -> Platform {
        Platform::Webhook
    }

    /// The subscription says where its answer goes, so no chat of this app can be a home.
    fn home_variable(&self) -> &'static str {
        ""
    }

    fn shown(&self) -> Shown {
        Shown::MINIMAL
    }

    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, warned: &Warned) {
        if variables
            .value(ENABLED)
            .is_some_and(|value| is_truthy_value(&value.into()))
        {
            profile.turn_on(self, ENABLED, warned);
        }
    }

    fn can_connect(&self, _profile: &AppProfile) -> bool {
        true
    }

    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<Port>,
        _files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        let runtime = gateway
            .webhook_runtime()
            .ok_or("This connection has no gateway for webhooks")?;
        Ok(Arc::new(WebhookChannel::new(settings(live)?, runtime)))
    }

    fn wrong_setting(&self, live: &LiveProfile) -> Option<String> {
        settings(live).err()
    }

    fn is_for_people(&self) -> bool {
        false
    }
}

fn settings(live: &LiveProfile) -> Result<WebhookSettings, String> {
    let profile = live.profile();
    WebhookSettings::read(
        |name| live.variable(name),
        live.home().to_owned(),
        Some(profile.enabled),
        &Value::Object(profile.extra.clone()),
    )
}

/// The deliveries that this gateway took.
#[derive(Default)]
pub(super) struct Deliveries {
    /// The same delivery can come twice at once, so one of them is compared and saved at a time.
    turn: tokio::sync::Mutex<()>,
    /// The saved deliveries whose turn has not ended. An older gateway leaves its own to [`end_settled`].
    waiting: Mutex<HashSet<String>>,
}

impl Deliveries {
    fn wait_for(&self, admission: String) {
        let waiting = self.waiting.lock();
        let mut waiting = waiting.unwrap_or_else(PoisonError::into_inner);
        waiting.insert(admission);
    }

    fn take(&self, admission: &str) -> bool {
        let waiting = self.waiting.lock();
        let mut waiting = waiting.unwrap_or_else(PoisonError::into_inner);
        waiting.remove(admission)
    }

    /// The turn of this delivery does not begin now, so its chat stays open.
    pub(super) fn give_up(&self, admission: &str) {
        if self.take(admission) {
            error!(target: LOG, "[webhook] Could not finalize admitted delivery {admission}");
        }
    }
}

/// Ends the chat of a delivery after its turn. Nothing happens to the message of a person.
pub(super) async fn end(gateway: &Gateway, bot: &Bot, admission: &str) {
    if !bot.desk.deliveries.take(admission) {
        return;
    }
    let id = admission.to_owned();
    let ended = async {
        let row = gateway
            .storage
            .read(move |reader| reader.get_session_admission(&id));
        match row.await? {
            Some(row) => end_chat(gateway, row).await,
            None => Ok(()),
        }
    };
    if let Err(problem) = ended.await {
        let problem = problem.log_message();
        error!(target: LOG, "[webhook] Could not finalize admitted delivery {admission}: {problem}");
    }
}

/// Ends the chat of a delivery if nothing more can happen there.
async fn end_chat(gateway: &Gateway, row: AdmissionRow) -> Result<(), StorageError> {
    let epoch = gateway.identity.epoch.into();
    let chat = row.target_session_id.clone().into();
    let has_ended = gateway
        .storage
        .write(move |store| store.end_webhook_chat(epoch, &row))
        .await?;
    if has_ended {
        gateway.remove_session(&chat);
    }
    Ok(())
}

/// Ends the chats whose turn ended in an earlier gateway, if their route still stands
/// (`recover_webhook_finalizations`).
pub(super) async fn end_settled(gateway: &Arc<Gateway>, bot: &Arc<Bot>) {
    let rows = gateway.storage.read(Reader::open_webhook_deliveries).await;
    let rows = rows.unwrap_or_else(|problem| {
        let problem = problem.log_message();
        warn!(target: "gateway.run", "Native session recovery scan failed: {problem}");
        Vec::new()
    });
    for row in rows {
        let route = row.payload.get("native_text_v1");
        let route = route.and_then(|envelope| envelope.get("route")?.to_text());
        let Some(Ok(route)) = route.as_ref().map(|route| route.as_str()) else {
            continue;
        };
        let place = Place {
            route: route.to_owned(),
            scope: scope_in(gateway.home.path()),
        };
        let Ok(chat) = SavedId::new(&*row.target_session_id) else {
            continue;
        };
        let checked = queue::preflight_head(gateway, bot, &place, &chat, &row).await;
        if let Preflight::Ready(_) = checked
            && let Err(problem) = end_chat(gateway, row).await
        {
            let problem = problem.log_message();
            warn!(target: "gateway.run", "Native session recovery scan failed: {problem}");
        }
    }
}
