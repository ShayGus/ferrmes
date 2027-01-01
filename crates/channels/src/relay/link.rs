//! Team Gateway account-linking operations, also used by the control socket.
//! Port of Hermes v1.0.8 `gateway/relay/link.py` (MIT, see `hermes/relay_LICENSE`).

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use unicode_general_category::{GeneralCategory, get_general_category};

use super::{
    RelaySettings,
    http::{Api, Body, Request, media_base},
    settings::{clean, flag, nonempty, text, truth},
};
use crate::{python::strip, url::SplitUrl};

/// A stable slug and an optional upstream status. A local refusal has status zero.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct RelayLinkError {
    pub code: &'static str,
    pub message: String,
    pub status: u16,
}

type Result<T> = std::result::Result<T, RelayLinkError>;

impl RelayLinkError {
    fn new(code: &'static str, message: impl Into<String>, status: u16) -> Self {
        Self {
            code,
            message: message.into(),
            status,
        }
    }

    fn unreachable(error: &str) -> Self {
        Self::new(
            "connector_unreachable",
            format!("Could not reach Team Gateway: {error}"),
            0,
        )
    }

    fn response(status: u16, reason: String) -> Self {
        let (code, message) = match status {
            401 => (
                "relay_not_authorized",
                "Team Gateway no longer accepts this instance's credentials. Restart the gateway to reconnect it.",
            ),
            403 => (
                "platform_not_provisioned",
                "Team Gateway is not set up for this platform on this instance.",
            ),
            409 => (
                "instance_not_bound",
                "This instance is not bound to Team Gateway yet. Restart the gateway and try again.",
            ),
            408 | 429 | 500.. => (
                "connector_unavailable",
                "Team Gateway is not answering right now. Try again shortly.",
            ),
            _ => {
                return Self::new(
                    "connector_refused",
                    if reason.is_empty() {
                        format!("Team Gateway answered HTTP {status}.")
                    } else {
                        reason
                    },
                    status,
                );
            }
        };
        Self::new(code, message, status)
    }
}

impl RelaySettings {
    fn fronted(&self) -> BTreeSet<String> {
        if self.disabled() {
            return BTreeSet::new();
        }
        self.identities()
            .into_iter()
            .map(|identity| identity.platform)
            .filter(|p| p != "relay")
            .collect()
    }

    /// Shared accounts and whether this deployment suppresses direct adapters.
    #[must_use]
    pub fn channel_view(&self) -> (BTreeSet<String>, bool) {
        if self.url().is_none() {
            return (BTreeSet::new(), false);
        }
        let exclusive = !self.env("GATEWAY_RELAY_URL").is_empty()
            && !flag(
                &Value::String(self.env("GATEWAY_RELAY_ALLOW_DIRECT_PLATFORMS")),
                false,
            );
        (self.fronted(), exclusive)
    }

    #[must_use]
    pub fn shared_bot_url(&self, platform: &str, code: Option<&str>) -> Option<String> {
        const QUOTED: &AsciiSet = &NON_ALPHANUMERIC
            .remove(b'-')
            .remove(b'.')
            .remove(b'_')
            .remove(b'~')
            .remove(b'/');
        let bots = self.bot_map();
        let entry = &bots[platform];
        match platform {
            "telegram" => Some(format!(
                "https://t.me/{}",
                nonempty(clean(&entry["username"]).trim_start_matches('@'))?
            )),
            "discord" => Some(format!(
                "https://discord.com/users/{}",
                nonempty(&clean(&entry["botId"]))?
            )),
            "whatsapp" => {
                let number = if truth(&entry["waNumber"]) {
                    &entry["waNumber"]
                } else {
                    &entry["botId"]
                };
                let number = text(number)
                    .chars()
                    .filter(|ch| {
                        get_general_category(*ch) == GeneralCategory::DecimalNumber
                            || matches!(ch, '²' | '³' | '¹')
                    })
                    .collect::<String>();
                let command = code
                    .filter(|s| !s.is_empty())
                    .map_or_else(|| "/link".to_owned(), |code| format!("/link {code}"));
                Some(format!(
                    "https://wa.me/{}?text={}",
                    nonempty(&number)?,
                    utf8_percent_encode(&command, QUOTED)
                ))
            }
            _ => None,
        }
    }

    async fn portal_url(&self) -> String {
        for key in ["HERMES_PORTAL_BASE_URL", "NOUS_PORTAL_BASE_URL"] {
            if let Some(base) = nonempty(self.env(key).trim_end_matches('/')) {
                return format!("{base}/agents");
            }
        }
        if let Some(provider) = &self.identity
            && let Some(stored) = provider.portal_base_url(&self.home).await
        {
            let base = strip(&stored).trim_end_matches('/');
            let host = SplitUrl::new(base).ok().and_then(|s| s.host());
            if matches!(
                host.as_deref(),
                Some("portal.nousresearch.com" | "localhost" | "127.0.0.1")
            ) {
                return format!("{base}/agents");
            }
        }
        "https://portal.nousresearch.com/agents".into()
    }

    async fn management(&self, path: &str, body: Option<&Value>) -> Result<Value> {
        let url = self.url().ok_or_else(|| {
            RelayLinkError::new(
                "relay_not_configured",
                "Team Gateway is not configured on this instance.",
                0,
            )
        })?;
        let base = media_base(&url).map_err(|error| {
            RelayLinkError::new(
                "relay_url_not_encrypted",
                format!("Team Gateway's address {error}."),
                0,
            )
        })?;
        let auth = self.credentials().ok_or_else(|| {
            RelayLinkError::new(
                "relay_not_provisioned",
                "The gateway has not connected to Team Gateway yet. Wait a minute and try again.",
                0,
            )
        })?;
        let token = auth.upgrade_token();
        let reply = Request {
            url: &format!("{base}{path}"),
            bearer: Some(&token),
            body: body.map_or(Body::Get, Body::Json),
            api: Api::Link,
        }
        .send(self)
        .await
        .map_err(|error| RelayLinkError::unreachable(&error))?;
        if !reply.success() {
            return Err(RelayLinkError::response(
                reply.status,
                reply.connector_reason(&[&token]),
            ));
        }
        if reply.data.is_empty() {
            return Ok(json!({}));
        }
        let payload = reply
            .json()
            .map_err(|error| RelayLinkError::unreachable(&error))?;
        Ok(if payload.is_object() {
            payload
        } else {
            json!({})
        })
    }

    async fn managed_by(&self) -> Result<&'static str> {
        match self.management("/manage/access/list", None).await {
            Ok(payload) if payload["managedBy"] == "portal" => Ok("portal"),
            Ok(_) | Err(RelayLinkError { status: 404, .. }) => Ok("connector"),
            Err(error) => Err(error),
        }
    }

    /// Mint an account-link command. Portal-managed deployments issue codes there.
    ///
    /// # Errors
    /// The platform is unavailable here or the connector declined to issue a code.
    pub async fn request_link(&self, platform: &str) -> Result<Value> {
        if !self.fronted().contains(platform) {
            return Err(RelayLinkError::new(
                "platform_not_fronted",
                format!("Team Gateway does not carry {platform} on this instance."),
                0,
            ));
        }
        if self.managed_by().await? == "portal" {
            return Err(RelayLinkError::new(
                "managed_by_portal",
                "Accounts for this agent are linked from the relay portal: open the agent there and use Message platforms.",
                409,
            ));
        }
        let payload = self
            .management("/manage/link", Some(&json!({"platform":platform})))
            .await?;
        let code = clean(&payload["code"]);
        if code.is_empty() {
            return Err(RelayLinkError::new(
                "connector_refused",
                "Team Gateway did not issue a link code.",
                0,
            ));
        }
        Ok(
            json!({"platform":platform,"code":code,"command":format!("/link {code}"),"expires_at":payload["expiresAt"],"bot_url":self.shared_bot_url(platform,Some(&code))}),
        )
    }

    /// # Errors
    /// Returns a configuration or connector error if the code cannot be checked.
    pub async fn link_code_state(&self, code: &str) -> Result<Value> {
        let payload = self
            .management("/manage/link/state", Some(&json!({"code":code})))
            .await?;
        let state = if truth(&payload["state"]) {
            payload["state"].clone()
        } else {
            json!("inactive")
        };
        Ok(json!({"state":state,"reason":payload["reason"]}))
    }

    /// # Errors
    /// Returns a configuration or connector error when listing fails. A failure
    /// to identify the account manager alone still permits a read-only listing.
    pub async fn link_status(&self) -> Result<Value> {
        let platforms = self.fronted();
        let (payload, manager) = if platforms.is_empty() {
            (Value::Null, "connector")
        } else {
            (
                self.management("/manage/link-status", Some(&json!({"platforms":platforms})))
                    .await?,
                self.managed_by().await.unwrap_or("unknown"),
            )
        };
        let rows = payload["statuses"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let platforms = platforms
            .iter()
            .map(|p| {
                let accounts = rows
                    .iter()
                    .rev()
                    .find(|row| row["platform"] == *p)
                    .map(|r| &r["accounts"])
                    .filter(|v| truth(v))
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                json!({"platform":p,"bot_url":self.shared_bot_url(p,None),"accounts":accounts})
            })
            .collect::<Vec<_>>();
        Ok(json!({"managed_by":manager,"portal_url":self.portal_url().await,"platforms":platforms}))
    }

    /// # Errors
    /// Returns the connector's reason if it cannot unlink this account.
    pub async fn unlink(&self, platform: &str, platform_user_id: &str) -> Result<Value> {
        self.management(
            "/manage/unlink",
            Some(&json!({"platform":platform,"platformUserId":platform_user_id})),
        )
        .await?;
        Ok(json!({"unlinked":true}))
    }

    /// The JSON result of the gateway's `relay-link` control verb.
    pub async fn link_verb(&self, params: &Value) -> Value {
        let response = match text(&params["action"]).as_str() {
            "request" => self.request_link(&text(&params["platform"])).await,
            "state" => self.link_code_state(&text(&params["code"])).await,
            "status" => self.link_status().await,
            "unlink" => {
                self.unlink(
                    &text(&params["platform"]),
                    &text(&params["platform_user_id"]),
                )
                .await
            }
            _ => {
                return json!({"ok":false,"error":"unknown_action","message":"Unknown relay-link action."});
            }
        };
        match response {
            Ok(value) => {
                let mut answer = json!({"ok":true});
                for (key, value) in value.as_object().into_iter().flatten() {
                    answer[key] = value.clone();
                }
                answer
            }
            Err(error) => {
                json!({"ok":false,"error":error.code,"message":error.message,"status":error.status})
            }
        }
    }
}
