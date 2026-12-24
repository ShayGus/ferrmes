//! Who sends a message to the bot. Microsoft signs each request with a token (JWT), and only a good one counts.
//!
//! This has the rules of the Teams SDK, and those that Hermes puts around them: a quick look at a token before the bot
//! reads the body, one check at a time, and a limit for the questions about public keys.

use std::{
    collections::VecDeque,
    fmt,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
use ferrmes_net::client::Client;
use indexmap::IndexMap;
use jsonwebtoken::{
    Algorithm, DecodingKey, Validation, decode,
    errors::ErrorKind,
    jwk::{Jwk, JwkSet, PublicKeyUse},
};
use serde_json::{Map, Value};
use tokio::time::Instant;

use crate::{cloud::Cloud, web};

type Claims = Map<String, Value>;

/// So much a clock can be wrong, in seconds.
const CLOCK: u64 = 300;
/// The public keys are good for this time.
const KEYS_FOR: Duration = Duration::from_mins(5);
/// A key that nobody knows leads to a new question only after this time.
const UNKNOWN_KEY: Duration = Duration::from_secs(30);
/// How many tenants the bot remembers.
const TENANTS: usize = 100;
/// The service of Microsoft that sends for other bots (Agent 365).
const AGENTS: &str = "5a807f24-c9de-44ee-a3a7-329e88a00ffc";
const OLD_ISSUER: &str = "https://sts.windows.net/";

/// Why a request is not from Microsoft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Wrong(String),
    /// Too many questions about keys. The sender can try again after these seconds.
    Later(u64),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wrong(text) => f.write_str(text),
            Self::Later(_) => f.write_str("Teams signing-key refresh budget exhausted"),
        }
    }
}

fn wrong<T>(text: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal::Wrong(text.into()))
}

/// The limit for questions about keys, for all bots of this program together. A stranger can send tokens that need one.
#[derive(Default)]
pub struct Budget(Mutex<VecDeque<Instant>>);

impl Budget {
    const MOST: usize = 3;
    const WINDOW: Duration = Duration::from_secs(10);

    fn take(&self) -> Result<(), Refusal> {
        let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        while asked
            .front()
            .is_some_and(|at| now.duration_since(*at) >= Self::WINDOW)
        {
            asked.pop_front();
        }
        match asked.front() {
            Some(first) if asked.len() >= Self::MOST => {
                let rest = Self::WINDOW.saturating_sub(now.duration_since(*first));
                Err(Refusal::Later(
                    rest.as_millis().div_ceil(1000).try_into().unwrap_or(1),
                ))
            }
            _ => {
                asked.push_back(now);
                Ok(())
            }
        }
    }
}

/// The public keys of one address.
struct Keys {
    address: String,
    known: Option<(Instant, JwkSet)>,
}

impl Keys {
    const fn new(address: String) -> Self {
        Self {
            address,
            known: None,
        }
    }

    /// The key with this name. `is_paid` is true when the budget has the first question already.
    async fn find(
        &mut self,
        name: &str,
        web: &Client,
        budget: &Budget,
        is_paid: bool,
    ) -> Result<DecodingKey, Refusal> {
        let age = self.known.as_ref().map(|(at, _)| at.elapsed());
        let mut is_new = false;
        if age.is_none_or(|age| age >= KEYS_FOR) {
            if !is_paid {
                budget.take()?;
            }
            self.ask(web).await?;
            is_new = true;
        }
        if self.key(name).is_none() && !is_new && age.is_some_and(|age| age >= UNKNOWN_KEY) {
            budget.take()?;
            self.ask(web).await?;
        }
        match self.key(name) {
            Some(key) => DecodingKey::from_jwk(key)
                .map_err(|error| Refusal::Wrong(format!("this key is broken: {error}"))),
            None => wrong(format!(
                "Unable to find a signing key that matches: \"{name}\""
            )),
        }
    }

    fn key(&self, name: &str) -> Option<&Jwk> {
        let (_, keys) = self.known.as_ref()?;
        let mut keys = keys.keys.iter().filter(|key| {
            let usage = key.common.public_key_use.as_ref();
            usage.is_none_or(|usage| *usage == PublicKeyUse::Signature)
        });
        keys.find(|key| key.common.key_id.as_deref() == Some(name))
    }

    async fn ask(&mut self, web: &Client) -> Result<(), Refusal> {
        let failed = |error: &dyn fmt::Display| {
            Refusal::Wrong(format!("Fail to fetch data from the url, err: \"{error}\""))
        };
        let reply = web.get(&self.address).send().await;
        let reply = reply.map_err(|error| failed(&error))?;
        let mut reply = web::good(reply).map_err(|error| failed(&error))?;
        let found = reply.json::<Value>().await;
        let found = found
            .map_err(|error| failed(&error))?
            .map_err(|error| failed(&error))?;
        // A key of a kind that nobody here knows does not make the others useless.
        let keys = found["keys"].as_array().into_iter().flatten();
        let keys = keys
            .filter_map(|key| serde_json::from_value(key.clone()).ok())
            .collect();
        self.known = Some((Instant::now(), JwkSet { keys }));
        Ok(())
    }
}

struct State {
    service: Keys,
    tenants: IndexMap<String, Keys>,
}

/// Checks the tokens for one bot.
pub struct Callers {
    names: [String; 3],
    cloud: &'static Cloud,
    web: Client,
    budget: Arc<Budget>,
    state: tokio::sync::Mutex<State>,
}

impl Callers {
    pub fn new(bot: &str, cloud: &'static Cloud, budget: Arc<Budget>) -> Self {
        Self {
            names: [
                bot.to_owned(),
                format!("api://{bot}"),
                format!("api://botid-{bot}"),
            ],
            cloud,
            web: web::client(Some(Duration::from_secs(30))),
            budget,
            state: tokio::sync::Mutex::new(State {
                service: Keys::new(cloud.keys.to_owned()),
                tenants: IndexMap::new(),
            }),
        }
    }

    /// Whether a token can be good. Nothing in it is proven yet, so this only refuses.
    pub fn look(&self, token: &str) -> Result<(), Refusal> {
        let (head, claims) = parts(token)?;
        if head.get("alg").and_then(Value::as_str) != Some("RS256") {
            return wrong("Unexpected Teams token algorithm");
        }
        if key_name(&head).is_none() {
            return wrong("Missing or invalid Teams token key ID");
        }
        let names = match claims.get("aud") {
            Some(Value::Array(names)) => names.as_slice(),
            Some(name) => std::slice::from_ref(name),
            None => &[],
        };
        let is_ours = |name: &Value| {
            name.as_str()
                .is_some_and(|name| self.names.iter().any(|own| own == name))
        };
        if !names.iter().any(is_ours) {
            return wrong("Unexpected Teams token audience");
        }
        let from = claims.get("iss").and_then(Value::as_str);
        if from == Some(self.cloud.issuer) {
            return Ok(());
        }
        let tenant = claims.get("tid").and_then(Value::as_str);
        match tenant.filter(|tenant| is_tenant(tenant)) {
            Some(tenant)
                if self
                    .issuers(tenant)
                    .iter()
                    .any(|name| Some(name.as_str()) == from) =>
            {
                Ok(())
            }
            _ => wrong("Unexpected Teams token issuer or tenant"),
        }
    }

    /// The names under which a tenant signs.
    fn issuers(&self, tenant: &str) -> [String; 2] {
        [
            format!("{}/{tenant}/v2.0", self.cloud.login),
            format!("{OLD_ISSUER}{tenant}/"),
        ]
    }

    /// Whether Microsoft signed this token for the bot. `service` is the address that the message names for its answers.
    pub async fn check(&self, token: &str, service: Option<&str>) -> Result<Claims, Refusal> {
        self.look(token)?;
        // One at a time, so that many requests with the same unknown key lead to one question.
        let mut state = self.state.lock().await;
        let (head, claims) = parts(token)?;
        let name = key_name(&head).unwrap_or_default();
        let from = claims
            .get("iss")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !from.starts_with(self.cloud.login) && !from.starts_with(OLD_ISSUER) {
            let key = state
                .service
                .find(name, &self.web, &self.budget, false)
                .await?;
            let claims = self.decoded(token, &key, &[self.cloud.issuer.to_owned()])?;
            if let Some(service) = service.filter(|service| !service.is_empty()) {
                same_service(&claims, service)?;
            }
            return Ok(claims);
        }
        let tenant = claims
            .get("tid")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let is_new = !state.tenants.contains_key(tenant);
        if is_new {
            self.budget.take()?;
            let address = format!("{}/{tenant}/discovery/v2.0/keys", self.cloud.login);
            state.tenants.insert(tenant.to_owned(), Keys::new(address));
            if state.tenants.len() > TENANTS {
                state.tenants.shift_remove_index(0);
            }
        }
        let Some(keys) = state.tenants.get_mut(tenant) else {
            return wrong("Entra inbound token is missing tid");
        };
        let key = keys.find(name, &self.web, &self.budget, is_new).await?;
        let claims = self.decoded(token, &key, &self.issuers(tenant))?;
        let caller = claims.get("azp").or_else(|| claims.get("appid"));
        let caller = caller.and_then(Value::as_str).unwrap_or_default();
        if !caller.eq_ignore_ascii_case(AGENTS) {
            return wrong("Entra inbound token caller app is not allowed");
        }
        Ok(claims)
    }

    fn decoded(
        &self,
        token: &str,
        key: &DecodingKey,
        issuers: &[String],
    ) -> Result<Claims, Refusal> {
        let mut rules = Validation::new(Algorithm::RS256);
        rules.leeway = CLOCK;
        rules.validate_nbf = true;
        rules.set_audience(&self.names);
        rules.set_issuer(issuers);
        rules.set_required_spec_claims(&["exp", "aud", "iss"]);
        let found = decode::<Claims>(token, key, &rules).map_err(|error| {
            Refusal::Wrong(
                match error.kind() {
                    ErrorKind::InvalidSignature => "Signature verification failed",
                    ErrorKind::ExpiredSignature => "Signature has expired",
                    ErrorKind::ImmatureSignature => "The token is not yet valid (nbf)",
                    ErrorKind::InvalidAudience => "Audience doesn't match",
                    ErrorKind::InvalidIssuer => "Invalid issuer",
                    _ => return Refusal::Wrong(error.to_string()),
                }
                .to_owned(),
            )
        })?;
        let now = chrono::Utc::now().timestamp();
        let made = found.claims.get("iat").and_then(Value::as_i64);
        if made.is_some_and(|made| made > now.saturating_add_unsigned(CLOCK)) {
            return wrong("The token is not yet valid (iat)");
        }
        Ok(found.claims)
    }
}

fn same_service(claims: &Claims, service: &str) -> Result<(), Refusal> {
    let known = claims.get("serviceurl").and_then(Value::as_str);
    let Some(known) = known.filter(|known| !known.is_empty()) else {
        return wrong("Token missing serviceurl claim");
    };
    let (known, service) = (known.trim_end_matches('/'), service.trim_end_matches('/'));
    if known != service {
        return wrong(format!(
            "Service URL mismatch. Token: {known}, Expected: {service}"
        ));
    }
    Ok(())
}

/// The head and the claims of a token, without a proof.
fn parts(token: &str) -> Result<(Claims, Claims), Refusal> {
    let mut parts = token.split('.').map(|part| {
        let part = BASE64_URL_SAFE_NO_PAD
            .decode(part.trim_end_matches('='))
            .ok()?;
        serde_json::from_slice(&part).ok()
    });
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(head), Some(claims)) => Ok((head, claims)),
        _ => wrong("Not enough segments"),
    }
}

fn key_name(head: &Claims) -> Option<&str> {
    head.get("kid")?.as_str().filter(|name| !name.is_empty())
}

/// Whether a text has the form of the number of a tenant, such as `11111111-2222-3333-4444-555555555555`.
fn is_tenant(text: &str) -> bool {
    let parts: Vec<_> = text.split('-').collect();
    parts.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12])
        && parts
            .iter()
            .all(|part| part.bytes().all(|byte| byte.is_ascii_hexdigit()))
}
