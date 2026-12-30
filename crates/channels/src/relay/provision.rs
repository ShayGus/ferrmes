//! Startup identity, per-platform provisioning and relevance policy.
//! Port of `gateway/relay/__init__.py`, Hermes v1.0.8 (MIT, see `hermes/relay_LICENSE`).

use regex::Regex;
use serde_json::{Value, json};
use std::{sync::LazyLock, time::Duration};
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use super::{
    LOG, RelayIdentity, RelaySettings,
    auth::Credentials,
    diagnostics::redact,
    http::{Api, Body, Request, media_base},
    settings::{clean, nonempty, text, truth},
};
use crate::python::strip;

/// Refusals need operator action. Transient failures use a faster retry schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayProvision {
    Provisioned,
    Skipped,
    Refused,
    Failed,
}

impl RelayProvision {
    pub(super) fn retry(self, attempt: usize) -> Option<Duration> {
        match self {
            Self::Provisioned | Self::Skipped => None,
            Self::Refused => Some(Duration::from_secs(600)),
            Self::Failed => Some(Duration::from_secs([5, 30, 120, 300][attempt.min(3)])),
        }
    }
}

struct Identity {
    url: String,
    client_id: String,
    client_secret: String,
    scope: String,
}

impl Identity {
    fn new(settings: &RelaySettings) -> Self {
        let from_config = settings.env("GATEWAY_RELAY_IDP_TOKEN_URL").is_empty();
        let value = |key: &str| {
            let value = settings.env(&format!("GATEWAY_RELAY_IDP_{}", key.to_ascii_uppercase()));
            if from_config && value.is_empty() {
                clean(&settings.config["gateway"]["idp"][key])
            } else {
                value
            }
        };
        Self {
            url: value("token_url"),
            client_id: value("client_id"),
            client_secret: value("client_secret"),
            scope: value("scope"),
        }
    }

    fn request(&self) -> Result<Body<'_>, String> {
        let missing = match (self.client_id.is_empty(), self.client_secret.is_empty()) {
            (true, true) => return Ok(Body::Get),
            (true, false) => "client_id",
            (false, true) => "client_secret",
            (false, false) => {
                let mut form = form_urlencoded::Serializer::new(String::new());
                form.append_pair("grant_type", "client_credentials")
                    .append_pair("client_id", &self.client_id)
                    .append_pair("client_secret", &self.client_secret);
                if !self.scope.is_empty() {
                    form.append_pair("scope", &self.scope);
                }
                return Ok(Body::Form(form.finish()));
            }
        };
        Err(format!(
            "gateway.idp.token_url is configured with a partial client credential ({missing} missing). Configure both client_id and client_secret for the OAuth2 client_credentials grant, or neither to treat token_url as an ambient token endpoint (plain GET returning the token)."
        ))
    }

    async fn resolve(&self, settings: &RelaySettings) -> Result<String, String> {
        if self.url.is_empty() {
            let Some(provider) = &settings.identity else {
                return Err("ferrmes is not logged into the relay portal.".into());
            };
            return provider.resolve_nous_access_token(&settings.home).await;
        }
        let body = self.request()?;
        let ambient = matches!(body, Body::Get);
        let reply = Request {
            url: &self.url,
            bearer: None,
            body,
            api: Api::Identity,
        }
        .send(settings)
        .await?;
        if !reply.success() {
            let reason = reqwest::StatusCode::from_u16(reply.status)
                .ok()
                .and_then(|status| status.canonical_reason())
                .unwrap_or_default();
            return Err(format!("HTTP Error {}: {reason}", reply.status));
        }
        if ambient {
            return ambient_token(std::str::from_utf8(&reply.data).map_err(|e| e.to_string())?);
        }
        token_in(&reply.json()?)
            .ok_or_else(|| "IdP client_credentials response had no access_token".to_owned())
    }
}

fn token_in(envelope: &Value) -> Option<String> {
    nonempty(strip(envelope["access_token"].as_str()?))
}

fn ambient_token(value: &str) -> Result<String, String> {
    #[expect(
        clippy::expect_used,
        reason = "The fixed bearer grammar is checked on valid and invalid reference responses"
    )]
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+){2,}|[A-Za-z0-9_-]{32,})$")
            .expect("ambient token shape")
    });
    let value = strip(value);
    let token = if value.starts_with('{') {
        serde_json::from_str(value).ok().and_then(|v| token_in(&v))
    } else {
        TOKEN.is_match(value).then(|| value.to_owned())
    };
    token.ok_or_else(||"no client_id/client_secret configured, so gateway.idp.token_url was treated as an ambient token endpoint (GET), but the response body was not a token. For the OAuth2 client_credentials grant, configure client_id and client_secret alongside token_url.".into())
}

/// Locate the provision endpoint on the same connector as the socket.
///
/// # Errors
/// Returns the connector's error when the URL would expose credentials.
pub fn provision_url(dial: &str) -> Result<String, String> {
    media_base(dial).map(|base| format!("{base}/relay/provision"))
}

impl RelaySettings {
    /// Retries need the current state because a warm slot may be claimed later.
    pub async fn provision_pending(&self) -> bool {
        !self.pool_unclaimed().await && self.url().is_some() && self.credentials().is_none()
    }

    #[must_use]
    pub fn provision_problem(&self) -> Option<String> {
        self.problem.borrow().clone()
    }

    /// The delivery key belongs to the same profile and issuance as the bearer.
    /// Pass it only to the gateway's delivery verifier.
    #[must_use]
    pub fn delivery_key(&self) -> Option<String> {
        nonempty(&self.credentials()?.delivery_key)
    }

    fn gateway_id(&self) -> String {
        let host = if self.hostname.is_empty() {
            "hermes"
        } else {
            &self.hostname
        };
        nonempty(&self.env("GATEWAY_RELAY_ID")).unwrap_or_else(|| format!("gw-{host}"))
    }

    fn provision_body(&self, gateway_id: &str, identity: &RelayIdentity) -> Value {
        let mut body = json!({"gatewayId":gateway_id,"platform":identity.platform,"botId":identity.bot_id,
            "gatewayEndpoint":self.setting("relay_endpoint").trim_end_matches('/'),"routeKeys":self.route_keys()});
        for (key, value) in [
            ("instanceId", nonempty(&self.setting("relay_instance_id"))),
            (
                "wakeUrl",
                nonempty(self.setting("relay_wake_url").trim_end_matches('/')),
            ),
            ("displayName", self.display_name()),
        ] {
            if let Some(value) = value {
                body[key] = Value::String(value);
            }
        }
        body
    }

    /// Resolve the current profile identity once and provision every hello
    /// independently. A platform that withholds a secret never erases a prior one.
    pub async fn self_provision(&self) -> RelayProvision {
        let _single = self.provision.lock().await;
        let Some(url) = self.url() else {
            return RelayProvision::Skipped;
        };
        if self.pool_unclaimed().await || self.credentials().is_some() {
            return RelayProvision::Skipped;
        }
        let endpoint = match provision_url(&url) {
            Ok(endpoint) => endpoint,
            Err(message) => return self.failed(format!("GATEWAY_RELAY_URL {message}")),
        };
        let idp = Identity::new(self);
        if idp.url.is_empty() && self.identity.is_none() {
            let shown = redact(
                "could not resolve identity token (ferrmes is not logged into the relay portal.)",
                &[&idp.client_secret],
            );
            let log = redact(
                "could not resolve identity token (Hermes is not logged into Nous Portal.)",
                &[&idp.client_secret],
            );
            return self.failed_split(shown, &log);
        }
        let token = match idp.resolve(self).await {
            Ok(token) => token,
            Err(error) => {
                let message = redact(
                    &format!("could not resolve identity token ({error})"),
                    &[&idp.client_secret],
                );
                return self.failed(message);
            }
        };
        self.provision_all(&endpoint, &token).await
    }

    fn failed(&self, problem: String) -> RelayProvision {
        let log_problem = problem.clone();
        self.failed_split(problem, &log_problem)
    }

    fn failed_split(&self, problem: String, log_problem: &str) -> RelayProvision {
        warn!(target:LOG,"relay self-provision skipped: {log_problem}");
        self.problem.send_replace(Some(problem));
        RelayProvision::Failed
    }

    async fn provision_all(&self, url: &str, token: &str) -> RelayProvision {
        let gateway_id = self.gateway_id();
        let identities = self.identities();
        let mut successes = Vec::new();
        let mut refusals = 0;
        let mut last_error = None;
        let mut issued = self
            .variable("GATEWAY_RELAY_SECRET")
            .is_some_and(|v| !v.is_empty());
        for identity in &identities {
            let body = self.provision_body(&gateway_id, identity);
            let result = match self.provision_one(url, token, &body).await {
                Ok(result) => result,
                Err((message, refused)) => {
                    refusals += usize::from(refused);
                    warn!(target:LOG,"relay self-provision failed for platform={} ({message}); continuing with the rest",identity.platform);
                    last_error = Some(message);
                    continue;
                }
            };
            successes.push(identity.platform.as_str());
            if !issued && truth(&result["secret"]) {
                let id =
                    nonempty(&text(&result["gatewayId"])).unwrap_or_else(|| gateway_id.clone());
                self.auth.send_replace(Credentials::new(
                    id,
                    text(&result["secret"]),
                    text(&result["deliveryKey"]),
                ));
                issued = true;
            }
        }
        if successes.is_empty() {
            self.problem.send_replace(last_error);
            return if refusals == identities.len() {
                RelayProvision::Refused
            } else {
                RelayProvision::Failed
            };
        }
        if !issued {
            self.problem.send_replace(Some(format!(
                "connector withheld credentials for gateway_id={gateway_id}"
            )));
            return RelayProvision::Refused;
        }
        info!(target:LOG,"relay self-provisioned (gateway_id={gateway_id} platforms={})",successes.join(","));
        self.problem.send_replace(None);
        RelayProvision::Provisioned
    }

    async fn provision_one(
        &self,
        url: &str,
        token: &str,
        body: &Value,
    ) -> Result<Value, (String, bool)> {
        let reply = Request {
            url,
            bearer: Some(token),
            body: Body::Json(body),
            api: Api::Provision,
        }
        .send(self)
        .await
        .map_err(|message| (format!("could not reach connector: {message}"), false))?;
        if !reply.success() {
            let detail = reply.connector_reason(&[token]);
            let code = reply.status;
            if !detail.is_empty()
                && (400..500).contains(&code)
                && !matches!(code, 408 | 429)
                && !reply.by_proxy()
            {
                return Err((format!("connector returned HTTP {code}: {detail}"), true));
            }
            let mut message = reply.description(&[token]);
            if !detail.is_empty() {
                message.push_str(": ");
                message.push_str(&detail);
            }
            return Err((message, false));
        }
        let payload = reply
            .json()
            .map_err(|_| ("connector returned a non-JSON response".into(), false))?;
        if !payload.is_object() {
            return Err(("connector returned an unexpected response".into(), false));
        }
        if !truth(&payload["secret"]) && payload["secretIssued"] != false {
            return Err((
                "connector returned an unexpected response (no secret)".into(),
                false,
            ));
        }
        Ok(payload)
    }

    /// The gateway owns cancellation. The first retry is always five seconds
    /// after boot, even if the initial attempt was refused.
    pub async fn retry_self_provision(&self, cancel: &CancellationToken) -> bool {
        let mut state = RelayProvision::Failed;
        let mut attempt = 0;
        while let Some(delay) = state.retry(attempt) {
            tokio::select! {
                ()=cancel.cancelled()=>return false,
                ()=sleep(delay)=>{}
            }
            if !self.provision_pending().await {
                return false;
            }
            attempt += 1;
            state = tokio::select! {
                ()=cancel.cancelled()=>return false,
                state=self.self_provision()=>state
            };
            if state == RelayProvision::Provisioned {
                self.send_policy().await;
                return true;
            }
        }
        false
    }

    /// A failed declaration leaves the connector's previous policy intact.
    pub async fn send_policy(&self) -> bool {
        let (Some(url), Some(credentials)) = (self.url(), self.credentials()) else {
            return false;
        };
        let Ok(base) = media_base(&url) else {
            return false;
        };
        let url = format!("{base}/relay/policy");
        let token = credentials.upgrade_token();
        let mut posted = false;
        for identity in self.identities() {
            let Some(body) = self.relevance_policy(&identity.platform) else {
                continue;
            };
            let request = Request {
                url: &url,
                bearer: Some(&token),
                body: Body::Json(&body),
                api: Api::Provision,
            };
            match request.send(self).await {
                Ok(reply) if reply.status == 200 => posted = true,
                Ok(reply) => {
                    warn!(target:LOG,"relay policy declaration for platform={} returned HTTP {}; connector keeps prior/default policy",identity.platform,reply.status);
                }
                Err(error) => {
                    warn!(target:LOG,"relay policy declaration failed for platform={} (could not reach connector: {error}); continuing",identity.platform);
                }
            }
        }
        posted
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use serde_json::json;

    use crate::relay::RelaySettings;
    use crate::testing::Log;

    use super::RelayProvision;

    #[tokio::test]
    async fn missing_identity_shows_ferrmes_and_logs_hermes() {
        let mut variables = HashMap::new();
        variables.insert(
            "GATEWAY_RELAY_URL".to_owned(),
            "wss://relay.example.test/ws".to_owned(),
        );
        let settings = RelaySettings::read(
            PathBuf::from("/tmp/ferrmes-relay-test"),
            &json!({}),
            move |key| variables.get(key).cloned(),
        );
        Log::start();
        let outcome = settings.self_provision().await;
        assert_eq!(outcome, RelayProvision::Failed);
        assert_eq!(
            settings.problem.borrow().as_deref(),
            Some("could not resolve identity token (ferrmes is not logged into the relay portal.)")
        );
        let lines = Log::lines().join("\n");
        assert!(
            lines.contains(
                "relay self-provision skipped: could not resolve identity token (Hermes is not logged into Nous Portal.)"
            ),
            "{lines}"
        );
        assert!(
            !lines.contains("ferrmes is not logged into the relay portal."),
            "{lines}"
        );
    }
}
