//! The key of the bot. Microsoft gives one for the secret of the bot, for about an hour.
//!
//! This does what the package `msal` does: it keeps a key until 5 minutes before its end, and it does not ask again and
//! again after a refusal.

use std::{
    fmt,
    time::{Duration, SystemTime},
};

use ferrmes_net::client::Client;
use serde_json::Value;
use tokio::{sync::Mutex, time::Instant};

use crate::{
    cloud::Cloud,
    web::{self, Problem},
};

/// A key with less time than this is too old.
const MARGIN: Duration = Duration::from_mins(5);
/// So long the same request has the same refusal.
const REFUSED_FOR: Duration = Duration::from_mins(1);

/// The name and the secret of the bot.
pub struct Login {
    pub id: String,
    secret: String,
    tenant: String,
    cloud: &'static Cloud,
    web: Client,
    state: Mutex<State>,
}

impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Login")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct State {
    /// Where the tenant gives keys.
    address: Option<String>,
    key: Option<Key>,
    refusal: Option<(Instant, String)>,
}

struct Key {
    text: String,
    end: SystemTime,
    /// From here on, a new key is better, but this one is still good.
    renew: SystemTime,
}

impl Login {
    pub fn new(id: &str, secret: &str, tenant: &str, cloud: &'static Cloud) -> Self {
        let tenant = if tenant.is_empty() {
            cloud.tenant
        } else {
            tenant
        };
        Self {
            id: id.to_owned(),
            secret: secret.to_owned(),
            tenant: tenant.to_owned(),
            cloud,
            web: web::client(None),
            state: Mutex::default(),
        }
    }

    /// The key for a request.
    pub async fn key(&self) -> Result<String, Problem> {
        let mut state = self.state.lock().await;
        let now = SystemTime::now();
        let known = state.key.as_ref().filter(|key| key.end > now + MARGIN);
        let old = known.map(|key| (key.text.clone(), key.renew < now));
        if let Some((key, false)) = old {
            return Ok(key);
        }
        match (self.new_key(&mut state).await, old) {
            (Ok(key), _) | (Err(_), Some((key, _))) => Ok(key),
            (Err(problem), None) => {
                tracing::error!("Could not acquire access token: {problem}");
                Err(problem)
            }
        }
    }

    async fn new_key(&self, state: &mut State) -> Result<String, Problem> {
        if let Some((at, text)) = &state.refusal
            && at.elapsed() < REFUSED_FOR
        {
            return Err(Problem::Login(text.clone()));
        }
        let address = match &state.address {
            Some(address) => address.clone(),
            None => state.address.insert(self.address().await?).clone(),
        };
        let request = self
            .web
            .post(&address)
            .header("Accept", "application/json")
            .form([
                ("client_id", self.id.as_str()),
                ("grant_type", "client_credentials"),
                ("client_info", "1"),
                ("client_secret", &self.secret),
                ("scope", self.cloud.scope),
            ]);
        let asked = SystemTime::now();
        let mut reply = request.send().await?;
        let status = reply.status();
        if status >= 500 {
            let text = format!("HTTP Error: {status}");
            return Err(Problem::Answer { status, text });
        }
        let given: Value = reply
            .json()
            .await?
            .map_err(|error| Problem::Login(error.to_string()))?;
        let Some(key) = given["access_token"].as_str().filter(|key| !key.is_empty()) else {
            let text = given["error"].as_str().unwrap_or("Error retrieving token");
            if let Some(more) = given["error_description"].as_str() {
                tracing::error!("{more}");
            }
            if status == 400 {
                state.refusal = Some((Instant::now(), text.to_owned()));
            }
            return Err(Problem::Login(text.to_owned()));
        };
        let end = asked + seconds(&given["expires_in"]).unwrap_or(Duration::from_secs(3599));
        state.key = Some(Key {
            text: key.to_owned(),
            end,
            renew: seconds(&given["refresh_in"]).map_or(end, |time| asked + time),
        });
        Ok(key.to_owned())
    }

    /// The tenant says where it gives keys.
    async fn address(&self) -> Result<String, Problem> {
        let tenant = format!("{}/{}", self.cloud.login, self.tenant);
        let known = self
            .web
            .get(&format!("{tenant}/v2.0/.well-known/openid-configuration"));
        let mut reply = known.send().await?;
        let status = reply.status();
        if !(400..500).contains(&status) {
            if status != 200 {
                let text = format!("HTTP Error: {status}");
                return Err(Problem::Answer { status, text });
            }
            if let Ok(found) = reply.json::<Value>().await?
                && let Some(address) = found["token_endpoint"].as_str()
            {
                return Ok(address.to_owned());
            }
        }
        Err(Problem::Login(format!(
            "Unable to get authority configuration for {tenant}. Authority would typically be in a format of \
             https://login.microsoftonline.com/your_tenant or https://tenant_name.ciamlogin.com or \
             https://tenant_name.b2clogin.com/tenant.onmicrosoft.com/policy.  Also please double check your tenant name \
             or GUID is correct."
        )))
    }
}

/// A time that a server gives as a number or as a text.
fn seconds(value: &Value) -> Option<Duration> {
    let number = value.as_u64().or_else(|| value.as_str()?.parse().ok())?;
    Some(Duration::from_secs(number))
}
