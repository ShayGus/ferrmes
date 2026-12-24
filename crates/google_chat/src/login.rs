//! The logins at Google: the one of the bot, and those of people who let the bot send files.

use std::{
    collections::BTreeSet,
    env,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};
use google_cloud_auth::credentials::{self, AccessTokenCredentials, Credentials, service_account};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use reqwest::{Client, StatusCode, header};
use serde_json::{Map, Value, json};
use tokio::{fs, time::sleep};

use crate::web::{Problem, text};
use ferrmes_base::python;

/// What the bot may do: write in chats, and read its messages from Pub/Sub.
const SCOPES: [&str; 2] = [
    "https://www.googleapis.com/auth/chat.bot",
    "https://www.googleapis.com/auth/pubsub",
];
pub(crate) const TOKENS: &str = "https://oauth2.googleapis.com/token";
/// A key counts as old this long before its end.
const EARLY: TimeDelta = TimeDelta::seconds(225);

pub struct Login {
    who: Who,
    key: Mutex<Key>,
    /// Only one request at a time gets a new key.
    turn: tokio::sync::Mutex<()>,
}

enum Who {
    /// The account of a program, from the file that Google gives to its owner.
    Program(Program),
    Person(Person),
    /// What the computer itself has, such as the account of a server at Google.
    Computer(AccessTokenCredentials, Credentials),
}

struct Program {
    file: Value,
    secret: EncodingKey,
}

/// The file of a person's login, without its key and the end of that key.
struct Person(Map<String, Value>);

#[derive(Clone, Default)]
struct Key {
    text: Option<String>,
    end: Option<DateTime<Utc>>,
}

impl Key {
    fn is_old(&self) -> bool {
        self.end.is_some_and(|end| Utc::now() >= end - EARLY)
    }

    fn is_good(&self) -> bool {
        self.text.as_ref().is_some_and(|text| !text.is_empty()) && !self.is_old()
    }
}

impl Login {
    fn new(who: Who, key: Key) -> Self {
        let (key, turn) = (Mutex::new(key), tokio::sync::Mutex::default());
        Self { who, key, turn }
    }

    fn now(&self) -> MutexGuard<'_, Key> {
        self.key.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The login of a program, from the content of its file.
    pub fn of_program(file: Value) -> Result<Self, Problem> {
        missing(
            &file,
            &["client_email", "token_uri"],
            "Service account info",
        )?;
        let Some(secret) = file.get("private_key").and_then(Value::as_str) else {
            return Err(Problem::Login(
                "The private_key field was not found in the service account info.".to_owned(),
            ));
        };
        let secret = EncodingKey::from_rsa_pem(secret.as_bytes())
            .map_err(|error| Problem::Login(format!("Could not read the private key: {error}")))?;
        Ok(Self::new(
            Who::Program(Program { file, secret }),
            Key::default(),
        ))
    }

    /// The login of a person, from the file that [`Self::file`] makes.
    pub fn of_person(file: &Value) -> Result<Self, Problem> {
        missing(
            file,
            &["client_id", "client_secret", "refresh_token"],
            "Authorized user info",
        )?;
        let mut file = file.as_object().cloned().unwrap_or_default();
        let end = match file.remove("expiry") {
            Some(Value::String(end)) if !end.is_empty() => {
                let end = end
                    .trim_end_matches('Z')
                    .split('.')
                    .next()
                    .unwrap_or_default();
                NaiveDateTime::parse_from_str(end, "%Y-%m-%dT%H:%M:%S")
                    .map_err(|error| Problem::Login(format!("The end of the key: {error}")))?
                    .and_utc()
            }
            _ => Utc::now() - EARLY,
        };
        let key = Key {
            text: file
                .remove("token")
                .and_then(|key| Some(key.as_str()?.to_owned())),
            end: Some(end),
        };
        if let Some(Value::String(scopes)) = file.get("scopes") {
            let scopes = scopes.split(' ').collect();
            file.insert("scopes".to_owned(), scopes);
        }
        file.insert("token_uri".to_owned(), TOKENS.into());
        Ok(Self::new(Who::Person(Person(file)), key))
    }

    /// The login that the computer has for all programs.
    pub async fn of_computer(client: &Client) -> Result<Self, Problem> {
        if !has_login(client).await {
            return Err(Problem::Login(
                "Your default credentials were not found. To set up Application Default Credentials, see \
                 https://cloud.google.com/docs/authentication/external/set-up-adc for more information."
                    .to_owned(),
            ));
        }
        let wrong =
            |error: google_cloud_auth::build_errors::Error| Problem::Login(error.to_string());
        let builder = credentials::Builder::default().with_scopes(SCOPES);
        let keys = builder.build_access_token_credentials().map_err(wrong)?;
        let builder = credentials::Builder::default().with_scopes(SCOPES);
        let all = builder.build().map_err(wrong)?;
        Ok(Self::new(Who::Computer(keys, all), Key::default()))
    }

    /// The same login for the library of Pub/Sub, which renews its keys itself.
    pub(crate) fn for_library(&self) -> Result<Credentials, Problem> {
        match &self.who {
            Who::Program(program) => service_account::Builder::new(program.file.clone())
                .with_access_specifier(service_account::AccessSpecifier::from_scopes(SCOPES))
                .build()
                .map_err(|error| Problem::Login(error.to_string())),
            Who::Computer(_, all) => Ok(all.clone()),
            Who::Person(_) => Err(Problem::Login("a person has no Pub/Sub".to_owned())),
        }
    }

    pub const fn is_person(&self) -> bool {
        matches!(self.who, Who::Person(_))
    }

    pub fn is_good(&self) -> bool {
        self.now().is_good()
    }

    pub fn is_old(&self) -> bool {
        self.now().is_old()
    }

    /// The key that the login has now.
    pub fn last_key(&self) -> Option<String> {
        self.now().text.clone()
    }

    /// A field of the file of a person, such as `refresh_token`.
    pub fn field(&self, name: &str) -> Option<Value> {
        match &self.who {
            Who::Person(person) => person.0.get(name).cloned(),
            Who::Program(program) => program.file.get(name).cloned(),
            Who::Computer(..) => None,
        }
    }

    /// The key for a request.
    pub async fn key(&self, client: &Client) -> Result<String, Problem> {
        if !self.is_good() {
            let old = self.last_key();
            self.renew_after(client, old.as_deref()).await?;
        }
        Ok(self.last_key().unwrap_or_default())
    }

    /// Gets a new key.
    pub async fn renew(&self, client: &Client) -> Result<(), Problem> {
        let _turn = self.turn.lock().await;
        self.replace(client).await
    }

    /// Gets a new key, unless another request got one after this one.
    pub async fn renew_after(&self, client: &Client, old: Option<&str>) -> Result<(), Problem> {
        let _turn = self.turn.lock().await;
        if self.last_key().as_deref() == old {
            self.replace(client).await?;
        }
        Ok(())
    }

    async fn replace(&self, client: &Client) -> Result<(), Problem> {
        let key = self.new_key(client).await?;
        *self.now() = key;
        Ok(())
    }

    async fn new_key(&self, client: &Client) -> Result<Key, Problem> {
        let (address, form) = match &self.who {
            Who::Program(program) => {
                let form = [
                    ("assertion", program.signs()?),
                    (
                        "grant_type",
                        "urn:ietf:params:oauth:grant-type:jwt-bearer".to_owned(),
                    ),
                ];
                (text(&program.file, "token_uri"), form.to_vec())
            }
            Who::Person(person) => (TOKENS, person.asks()),
            Who::Computer(keys, _) => {
                let key = keys.access_token().await;
                let key = key.map_err(|error| Problem::Login(error.to_string()))?;
                // The library has its own memory for the key and its end.
                let end = Some(Utc::now() + EARLY + TimeDelta::seconds(30));
                let text = Some(key.token);
                return Ok(Key { text, end });
            }
        };
        let answer = ask_for_key(client, address, &form).await?;
        key_in(&answer)
    }

    /// The content of the file for a person's login.
    pub fn file(&self) -> Value {
        let Who::Person(person) = &self.who else {
            return Value::Null;
        };
        let key = self.now();
        let known = |name: &str| person.0.get(name).cloned().unwrap_or_default();
        let mut file = json!({
            "token": key.text,
            "refresh_token": known("refresh_token"),
            "token_uri": known("token_uri"),
            "client_id": known("client_id"),
            "client_secret": known("client_secret"),
            "scopes": known("scopes"),
            "rapt_token": known("rapt_token"),
            "universe_domain": person.0.get("universe_domain").unwrap_or(&json!("googleapis.com")),
            "account": person.0.get("account").unwrap_or(&json!("")),
        });
        if let Some(file) = file.as_object_mut() {
            file.retain(|_, value| !value.is_null());
            if let Some(end) = key.end {
                let end = end.format("%Y-%m-%dT%H:%M:%S%.fZ").to_string();
                file.insert("expiry".to_owned(), end.into());
            }
        }
        file
    }
}

impl Program {
    /// A signed text that says who asks.
    fn signs(&self) -> Result<String, Problem> {
        let now = Utc::now().timestamp();
        let mut head = Header::new(Algorithm::RS256);
        head.kid = self
            .file
            .get("private_key_id")
            .and_then(|id| Some(id.as_str()?.to_owned()));
        let claims = json!({
            "iat": now,
            "exp": now + 3600,
            "iss": text(&self.file, "client_email"),
            "aud": TOKENS,
            "scope": SCOPES.join(" "),
        });
        jsonwebtoken::encode(&head, &claims, &self.secret)
            .map_err(|error| Problem::Login(error.to_string()))
    }
}

impl Person {
    fn asks(&self) -> Vec<(&'static str, String)> {
        let known = |name: &str| {
            self.0
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let mut form = vec![
            ("grant_type", "refresh_token".to_owned()),
            ("client_id", known("client_id")),
            ("client_secret", known("client_secret")),
            ("refresh_token", known("refresh_token")),
        ];
        let scopes = self.0.get("scopes").and_then(Value::as_array);
        let scopes: Vec<_> = scopes
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !scopes.is_empty() {
            form.push(("scope", scopes.join(" ")));
        }
        form
    }
}

/// An error when the file does not have all of these fields.
fn missing(file: &Value, names: &[&str], what: &str) -> Result<(), Problem> {
    let missing: BTreeSet<_> = names
        .iter()
        .filter(|name| file.get(**name).is_none())
        .copied()
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let missing = Vec::from_iter(missing).join(", ");
    Err(Problem::Login(format!(
        "{what} was not in the expected format, missing fields {missing}."
    )))
}

/// Asks a login server, up to three times when it has a problem for a short time.
async fn ask_for_key(
    client: &Client,
    address: &str,
    form: &[(&str, String)],
) -> Result<Value, Problem> {
    const TRIES: u32 = 3;
    let mut pause = Duration::from_secs(1);
    let mut tries = 1;
    loop {
        let answer = client.post(address).form(form).send().await?;
        let (status, body) = (answer.status(), answer.text().await?);
        let body = serde_json::from_str(&body).unwrap_or(Value::String(body));
        if status == StatusCode::OK {
            return Ok(body);
        }
        let short = [
            "internal_failure",
            "server_error",
            "temporarily_unavailable",
        ];
        let can_pass = matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504)
            || short.contains(&text(&body, "error"))
            || short.contains(&text(&body, "error_description"));
        if !can_pass || tries >= TRIES {
            return Err(Problem::Login(refused(&body)));
        }
        sleep(pause).await;
        pause *= 2;
        tries += 1;
    }
}

/// The text of a refused login, as the library of Google writes it.
fn refused(body: &Value) -> String {
    let shown = match (body, body.get("error")) {
        (Value::String(text), _) => return text.clone(),
        (_, Some(error)) => {
            let more = body.get("error_description").unwrap_or(&Value::Null);
            format!("{}: {}", python::str_of(error), python::str_of(more))
        }
        (_, None) => python::json_dumps(body).unwrap_or_default(),
    };
    python::repr(&json!({"$tuple": [shown, body]}))
}

fn key_in(answer: &Value) -> Result<Key, Problem> {
    let Some(text) = answer.get("access_token").and_then(Value::as_str) else {
        let shown = json!({"$tuple": ["No access token in response.", answer]});
        return Err(Problem::Login(python::repr(&shown)));
    };
    let seconds = answer.get("expires_in").and_then(python::whole_number);
    let end = seconds
        .and_then(TimeDelta::try_seconds)
        .map(|time| Utc::now() + time);
    Ok(Key {
        text: Some(text.to_owned()),
        end,
    })
}

/// Whether this computer has a login: a file, or it is a server at Google.
async fn has_login(client: &Client) -> bool {
    let set = |name: &str| env::var_os(name).filter(|value| !value.is_empty());
    if set("GOOGLE_APPLICATION_CREDENTIALS").is_some() {
        return true;
    }
    let folder = set("CLOUDSDK_CONFIG").map(PathBuf::from);
    let folder = folder.or_else(|| Some(PathBuf::from(set("HOME")?).join(".config/gcloud")));
    let file = folder.map(|folder| folder.join("application_default_credentials.json"));
    if let Some(file) = file
        && fs::try_exists(file).await.unwrap_or(false)
    {
        return true;
    }
    if set("NO_GCE_CHECK").is_some_and(|value| value == "true") {
        return false;
    }
    let host = env::var("GCE_METADATA_HOST").unwrap_or_else(|_| "169.254.169.254".to_owned());
    for _ in 0..3 {
        let asked = client
            .get(format!("http://{host}"))
            .header("metadata-flavor", "Google");
        if let Ok(answer) = asked.timeout(Duration::from_secs(3)).send().await {
            let flavor = answer.headers().get("metadata-flavor");
            return flavor.is_some_and(|flavor| flavor == "Google");
        }
    }
    false
}

/// The value of the header `Authorization`.
pub(crate) fn bearer(key: &str) -> Result<header::HeaderValue, Problem> {
    let mut value = header::HeaderValue::from_str(&format!("Bearer {key}"))
        .map_err(|error| Problem::Login(error.to_string()))?;
    value.set_sensitive(true);
    Ok(value)
}
