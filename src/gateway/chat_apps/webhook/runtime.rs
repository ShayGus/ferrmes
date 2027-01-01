//! What the connection of the webhooks asks from the gateway.

use std::{collections::HashMap, ffi::OsString, io, path::Path, sync::Arc};

use async_trait::async_trait;
use ferrmes_channels::{
    Admission, Channel, Platform, WebhookDelivery, WebhookProfile, WebhookRuntime,
    normalize_profile,
};
use ferrmes_redact::Options;
use serde_json::Value;
use tokio::fs;

use super::{
    super::{
        live::reading,
        port::Port,
        queue,
        runner::{Bot, both},
    },
    intake, mirror,
};
use crate::gateway::{Gateway, plugins};

/// The chat apps that come with Hermes as plugins and that are not in the list of the connection itself. A subscription
/// can name them, also while none of them is connected.
const OTHER_PLATFORMS: [&str; 11] = [
    "a2a",
    "buzz",
    "google_chat",
    "irc",
    "line",
    "ntfy",
    "photon",
    "raft",
    "simplex",
    "teams",
    "whatsapp_cloud",
];

impl Port {
    fn bot_of(&self, platform: &str) -> Option<Arc<Bot>> {
        let gateway = self.gateway.upgrade()?;
        let bots = gateway.bots.all();
        bots.iter().find(|bot| bot.name() == platform).cloned()
    }
}

#[async_trait]
impl WebhookRuntime for Port {
    async fn admit_webhook(&self, input: WebhookDelivery) -> Result<Admission, String> {
        let (gateway, bot) = both(&self.gateway, &self.bot).ok_or(queue::NOT_FOUND)?;
        Box::pin(intake::admit(&gateway, &bot, self, input)).await
    }

    /// The connection compares the route and checks the destination itself.
    async fn retained_webhook(&self, chat_id: &str) -> Option<Result<(String, Value), String>> {
        let (gateway, bot) = both(&self.gateway, &self.bot)?;
        Some(
            retained(&gateway, &bot, chat_id)
                .await
                .map_err(str::to_owned),
        )
    }

    /// This gateway has one profile, and an address can name only this one.
    fn webhook_profile(&self, name: &str) -> WebhookProfile {
        match self.gateway.upgrade() {
            Some(gateway)
                if normalize_profile(name).is_ok_and(|name| name == gateway.home.name()) =>
            {
                WebhookProfile::Launch
            }
            _ => WebhookProfile::Unknown,
        }
    }

    fn platform_registered(&self, name: &str) -> bool {
        OTHER_PLATFORMS.contains(&name)
            || self.bot_of(name).is_some_and(|bot| {
                bot.live.app.is_for_people() && bot.live.app.is_registered(&bot.live)
            })
    }

    fn webhook_target(
        &self,
        platform: &str,
        _profile: Option<&str>,
    ) -> Result<Option<Arc<dyn Channel>>, String> {
        let connection = self.bot_of(platform).and_then(|bot| bot.channel());
        Ok(connection.map(|connection| Arc::clone(&connection.channel)))
    }

    fn home_chat(&self, platform: &str, _profile: Option<&str>) -> Option<String> {
        let (platform, gateway) = (Platform::from_name(platform)?, self.gateway.upgrade()?);
        // A chat app without a connection can have a home too.
        let live = gateway.bots.profiles.of(platform, gateway.home.path())?;
        let home = &live.profile().home_channel;
        home.as_ref().map(|home| home.chat_id.clone())
    }

    async fn mirror_webhook(
        &self,
        platform: &str,
        _profile: Option<&str>,
        chat: &str,
        thread: Option<&str>,
        text: &str,
    ) -> bool {
        match self.gateway.upgrade() {
            Some(gateway) => mirror::write(&gateway, platform, chat, thread, text).await,
            None => false,
        }
    }

    /// ferrmes does not run cron jobs yet. So a job is not there, or a file of Hermes has it and it does not run.
    async fn run_webhook_job(
        &self,
        _profile: Option<&str>,
        _route: &str,
        job: &str,
        _context: &str,
    ) -> Result<bool, String> {
        let gateway = self.gateway.upgrade().ok_or(queue::NOT_FOUND)?;
        let file = gateway.home.path().join("cron/jobs.json");
        Err(if fs::try_exists(file).await.unwrap_or(true) {
            format!("Cron job '{job}' did not run: ferrmes does not run cron jobs yet.")
        } else {
            format!("Cron job '{job}' not found.")
        })
    }

    fn variables(&self) -> HashMap<String, String> {
        let Some(bot) = self.bot.upgrade() else {
            return HashMap::new();
        };
        let now = bot.live.now();
        let all = now.variables().all().iter();
        all.map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    }

    fn script_environment(&self, _home: &Path) -> io::Result<HashMap<OsString, OsString>> {
        let gateway = self.gateway.upgrade();
        let gateway = gateway.ok_or_else(|| io::Error::other(queue::NOT_FOUND))?;
        // It reads the settings.
        reading(|| gateway.agent.terminal().environment_for_settings())
    }

    fn script_python(&self) -> OsString {
        plugins::program_folder().map_or_else(|_| "python3".into(), |folder| folder.python().into())
    }

    fn redact_script_output(&self, text: &str) -> Result<String, String> {
        let gateway = self.gateway.upgrade().ok_or(queue::NOT_FOUND)?;
        Ok(gateway.agent.redactor().redact(text, Options::default()))
    }
}

/// What the gateway saved about the answer of this chat: the hash of its route and the destination
/// (`retained_destination` in `gateway/platforms/webhook_delivery.py`).
async fn retained(
    gateway: &Gateway,
    bot: &Bot,
    chat_id: &str,
) -> Result<(String, Value), &'static str> {
    let chat = chat_id.to_owned();
    let storage = &gateway.storage;
    let saved = storage
        .read(move |reader| reader.webhook_deliveries(&chat))
        .await;
    let saved = saved.map_err(|_| "storage_unavailable")?;
    let [payload] = &saved[..] else {
        return Err(queue::NOT_FOUND);
    };
    let channel = bot.channel().ok_or(queue::NOT_FOUND)?;
    let source = queue::restore_native_source(payload).ok_or(queue::NOT_FOUND)?;
    let provenance = queue::provenance(gateway, &channel, &source)?;
    if queue::provenance_of(payload) != Some(provenance) {
        return Err("permission_denied");
    }
    let payload: Value = serde_json::from_str(payload.as_str()).map_err(|_| queue::NOT_FOUND)?;
    let envelope = &payload["native_text_v1"];
    let digest = envelope["webhook_route"].as_str().unwrap_or_default();
    Ok((digest.to_owned(), envelope["webhook_delivery"].clone()))
}
