//! Email adapter for Hermes Agent v1.0.8 (plugins/platforms/email).
//! See test-kit/HERMES-LICENSE for the upstream MIT notice.

mod decode;
mod identity;
mod imap;
mod message;
mod mime;
mod parts;
mod settings;
mod smtp;
#[cfg(feature = "test-kit")]
pub mod test_kit;
#[cfg(test)]
mod tests;
mod transport;

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use async_trait::async_trait;
use percent_encoding::percent_decode_str;
use tokio::{fs, sync::RwLock, time::sleep};
use tokio_util::task::AbortOnDropHandle;
use tracing::{debug, error, info, warn};

pub use self::settings::{EmailConfig, EmailSettings};
use self::{
    identity::{MISSING_PIN, MISSING_PIN_HINT},
    mime::Include,
};
use crate::{
    Channel, ChatInfo, ChatKind, ConnectError, Connected, FileCache, Gateway, Image, Notices,
    Platform, Recipient, SendError, SendResult, Sent, channel::send_images_default, python::strip,
};

const LOG: &str = "hermes_plugins.platforms__email.adapter";
const MAX_SEEN: usize = 2_000;

#[expect(
    clippy::expect_used,
    reason = "only used for static patterns covered by the fixtures"
)]
fn pattern(source: &str) -> regex::Regex {
    regex::Regex::new(source).expect("valid email pattern")
}

#[derive(Default)]
struct Account {
    snapshot: Option<BTreeSet<u32>>,
    auth_streak: u8,
    warned: bool,
}

/// Mailbox state for one gateway process. Pass a clone to each new adapter
/// on reconnect. Addresses have independent baselines and retry budgets.
#[derive(Clone, Default)]
pub struct EmailAccounts(Arc<Mutex<HashMap<String, Account>>>);

#[derive(Clone)]
struct Thread {
    subject: String,
    id: String,
}

struct Adapter {
    settings: EmailSettings,
    gateway: Arc<dyn Gateway>,
    accounts: EmailAccounts,
    cache: FileCache,
    seen: Mutex<BTreeSet<u32>>,
    threads: RwLock<HashMap<String, Thread>>,
}

impl Adapter {
    async fn hash_for_log(&self, value: &str) -> String {
        crate::log::hash_for_log(self.cache.home(), value).await
    }

    fn account<R>(&self, update: impl FnOnce(&mut Account) -> R) -> R {
        let mut all = self
            .accounts
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        update(all.entry(self.settings.address.clone()).or_default())
    }

    fn seen(&self) -> MutexGuard<'_, BTreeSet<u32>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn trim_seen(&self) {
        let mut seen = self.seen();
        if seen.len() > MAX_SEEN {
            while seen.len() > MAX_SEEN / 2 {
                seen.pop_first();
            }
            debug!(target: LOG, "[Email] Trimmed seen UIDs to {} entries", seen.len());
        }
    }

    fn has_seen(&self, uid: u32) -> bool {
        self.seen().contains(&uid)
    }

    fn consume(&self, uid: u32) {
        self.seen().insert(uid);
        self.trim_seen();
    }

    fn snapshot(&self) {
        let seen = self.seen().clone();
        self.account(|state| state.snapshot = Some(seen));
    }

    async fn poll(self: Arc<Self>) {
        while self.check_inbox().await {
            sleep(self.settings.interval).await;
        }
    }

    async fn reply(&self, to: &Recipient, body: &str, include: Include<'_>) -> SendResult {
        let text = matches!(include, Include::Text);
        let thread = self.threads.read().await.get(&to.chat_id).cloned();
        let mail = mime::reply(&self.settings.address, to, thread, body, include).await?;
        smtp::deliver(&self.settings, &to.chat_id, &mail.message, false)
            .await
            .map_err(|error| SendError::new(error.to_string()))?;
        if text {
            let hash = self.hash_for_log(&to.chat_id).await;
            info!(target: LOG, "[Email] Sent reply {} to {hash}", mail.id);
            debug!(target: LOG, "[Email] Reply to {}, subject: {}", to.chat_id, mail.subject);
        }
        Ok(Sent::new(mail.id))
    }
}

/// An email account. Each poll opens one IMAP session and delivers messages
/// serially. Each SMTP send opens its own session.
pub struct EmailChannel {
    adapter: Arc<Adapter>,
    poll: tokio::sync::Mutex<Option<AbortOnDropHandle<()>>>,
}

impl EmailChannel {
    #[must_use]
    pub fn new(
        settings: EmailSettings,
        gateway: Arc<dyn Gateway>,
        accounts: EmailAccounts,
        cache: FileCache,
    ) -> Self {
        info!(target: LOG, "[Email] Adapter initialized for {}", settings.address);
        Self {
            adapter: Arc::new(Adapter {
                settings,
                gateway,
                accounts,
                cache,
                seen: Mutex::default(),
                threads: RwLock::default(),
            }),
            poll: tokio::sync::Mutex::default(),
        }
    }

    /// Send one plain email without an IMAP account, reply context or poller.
    ///
    /// # Errors
    /// Returns an error if sender credentials are missing or SMTP fails.
    pub async fn send_standalone(
        variable: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
        config: EmailConfig,
        chat_id: &str,
        text: &str,
        notices: &Notices,
    ) -> SendResult {
        // This plugin entry point gives config.yaml precedence for these
        // two keys. The connected adapter gives the environment precedence.
        let address = if config.address.is_empty() {
            variable("EMAIL_ADDRESS").unwrap_or_default()
        } else {
            config.address.clone()
        };
        let host = if config.smtp_host.is_empty() {
            variable("EMAIL_SMTP_HOST").unwrap_or_default()
        } else {
            config.smtp_host.clone()
        };
        let mut settings = EmailSettings::read(variable, config);
        settings.address = address;
        settings.smtp.host = host;
        if settings.address.is_empty()
            || settings.password.is_empty()
            || settings.smtp.host.is_empty()
        {
            return Err(SendError::new(
                "Email not configured (EMAIL_ADDRESS, EMAIL_PASSWORD, EMAIL_SMTP_HOST required)",
            ));
        }
        let message = mime::standalone(
            &settings.address,
            chat_id,
            &notices.email_standalone_subject,
            text,
        )?;
        smtp::deliver(&settings, chat_id, &message, true)
            .await
            .map_err(|error| SendError::new(format!("Email send failed: {error}")))?;
        Ok(Sent::default())
    }

    async fn send_batch(&self, chat_id: &str, images: &[Image]) -> SendResult {
        let mut body = Vec::new();
        let mut files = Vec::new();
        for Image { url, caption } in images {
            if !caption.is_empty() {
                body.push(caption.clone());
            }
            if let Some(path) = url.strip_prefix("file://") {
                let path = percent_decode_str(path).decode_utf8_lossy();
                if fs::try_exists(path.as_ref())
                    .await
                    .is_ok_and(|exists| exists)
                {
                    files.push(path.into_owned());
                } else {
                    warn!(target: LOG, "[Email] Skipping missing image: {path}");
                }
            } else {
                body.push(self.gateway().settings().notices.email_image_line(url));
            }
        }
        if files.is_empty() && body.is_empty() {
            return Err(SendError::new("no valid images in batch"));
        }
        let to = Recipient::chat(chat_id);
        let sent = self
            .adapter
            .reply(&to, &body.join("\n\n"), Include::Images(&files))
            .await?;
        let hash = self.adapter.hash_for_log(chat_id).await;
        info!(target: LOG, "[Email] Sent multi-attachment email to {hash} ({} files)", files.len());
        Ok(sent)
    }
}

#[async_trait]
impl Channel for EmailChannel {
    fn platform(&self) -> Platform {
        Platform::Email
    }

    fn gateway(&self) -> &dyn Gateway {
        self.adapter.gateway.as_ref()
    }

    async fn connect(&self, is_reconnect: bool) -> Result<Connected, ConnectError> {
        let mut poll = self.poll.lock().await;
        let adapter = &self.adapter;
        let settings = &adapter.settings;
        settings
            .check()
            .inspect_err(|error| error!(target: LOG, "[Email] {error}"))?;
        adapter.probe_imap(is_reconnect).await?;
        adapter.probe_smtp().await?;
        if settings.require_auth
            && settings.pin.is_empty()
            && !adapter.account(|account| std::mem::replace(&mut account.warned, true))
        {
            warn!(target: LOG, "[Email] {}: {MISSING_PIN}.{MISSING_PIN_HINT}", settings.address);
        }
        *poll = Some(AbortOnDropHandle::new(tokio::spawn(
            Arc::clone(adapter).poll(),
        )));
        println!("[Email] Connected as {}", settings.address);
        Ok(Connected::default())
    }

    async fn disconnect(&self) {
        if let Some(task) = self.poll.lock().await.take() {
            task.abort();
            if let Err(error) = task.await
                && !error.is_cancelled()
            {
                error!(target: LOG, "[Email] Poll error: {error}");
            }
        }
        info!(target: LOG, "[Email] Disconnected.");
    }

    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        self.adapter
            .reply(to, text, Include::Text)
            .await
            .inspect_err(
                |error| error!(target: LOG, "[Email] Send failed to {}: {error}", to.chat_id),
            )
    }

    async fn send_image(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        let text = format!("{}\n\nImage: {url}", caption.unwrap_or_default());
        self.send(to, strip(&text)).await
    }

    async fn send_images(&self, to: &Recipient, images: &[Image], pause: Duration) -> SendResult {
        if images.is_empty() {
            return Err(SendError::new("no images to send"));
        }
        match self.send_batch(&to.chat_id, images).await {
            Err(error) if error.text != "no valid images in batch" => {
                error!(target: LOG, "[Email] Multi-image send failed, falling back: {error}");
                let to = Recipient::chat(&to.chat_id);
                send_images_default(self, &to, images, pause).await
            }
            result => result,
        }
    }

    async fn send_document(
        &self,
        to: &Recipient,
        path: &str,
        file_name: Option<&str>,
        caption: Option<&str>,
    ) -> SendResult {
        self.adapter
            .reply(
                to,
                caption.unwrap_or_default(),
                Include::Document {
                    path,
                    name: file_name,
                },
            )
            .await
            .inspect_err(|error| error!(target: LOG,"[Email] Send document failed: {error}"))
    }

    async fn chat_info(&self, chat_id: &str) -> ChatInfo {
        let thread = self.adapter.threads.read().await;
        let mut info = ChatInfo::new(chat_id, ChatKind::Direct);
        info.subject = Some(
            thread
                .get(chat_id)
                .map_or_else(String::new, |thread| thread.subject.clone()),
        );
        info
    }
}
