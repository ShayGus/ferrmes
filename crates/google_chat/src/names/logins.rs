//! The logins: `google-auth` and `google-auth-oauthlib`.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_base::python::json_dumps;
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;
use tokio::fs;

use super::{chat_of, raised, texts, wrong_file, wrong_type};
use crate::{
    callers::Callers,
    chat::Chat,
    consent::Consent,
    login::Login,
    web::{self, Problem},
};

const PROGRAM: &str = "google.oauth2.service_account:Credentials";
const PERSON: &str = "google.oauth2.credentials:Credentials";
const COMPUTER: &str = "google.auth.credentials:Credentials";
const FLOW: &str = "google_auth_oauthlib.flow:Flow";
const MALFORMED: &str = "google.auth.exceptions:MalformedError";
const VALUE: &str = "builtins:ValueError";

pub(super) const NAMES: Names = &[
    (
        COMPUTER,
        Native::Class {
            bases: &[],
            make: no_constructor,
        },
    ),
    (
        PROGRAM,
        Native::Class {
            bases: &[COMPUTER],
            make: no_constructor,
        },
    ),
    (
        PERSON,
        Native::Class {
            bases: &[COMPUTER],
            make: no_constructor,
        },
    ),
    (
        FLOW,
        Native::Class {
            bases: &[],
            make: no_constructor,
        },
    ),
    // Hermes asks for the versions of its Python libraries. Rust does their work, so none is missing or too old.
    (
        "plugins.platforms.google_chat.oauth:_distribution_version",
        Native::Function(|args, _| {
            Box::pin(async move {
                Ok(match args.text(0, "distribution_name")? {
                    "google-cloud-pubsub" => "2.44.1",
                    "google-api-python-client" => "2.204.1",
                    "google-auth" => "2.63.6",
                    "google-auth-oauthlib" => "1.5.0",
                    "google-auth-httplib2" => "0.4.4",
                    "httplib2" => "0.32.1",
                    "pyasn1" => "0.6.5",
                    name => {
                        let class = "importlib.metadata:PackageNotFoundError";
                        return Err(Error::new(class, name));
                    }
                }
                .into())
            })
        }),
    ),
    (
        "google.oauth2.service_account:Credentials.from_service_account_info",
        Native::Function(|args, _| {
            Box::pin(async move {
                let login = Login::of_program(json(args.need(0, "info")?)?);
                keys(login.map_err(|problem| wrong_file(MALFORMED, problem))?)
            })
        }),
    ),
    (
        "google.oauth2.credentials:Credentials.from_authorized_user_file",
        Native::Function(|args, _| {
            Box::pin(async move {
                let mut file = read(args.text(0, "filename")?).await?;
                if let (Some(scopes), Value::Object(file)) = (args.get(1, "scopes"), &mut file) {
                    file.insert("scopes".to_owned(), json(scopes)?);
                }
                keys(of_person(&file)?)
            })
        }),
    ),
    (
        "google.oauth2.credentials:Credentials.from_authorized_user_info",
        Native::Function(|args, _| {
            Box::pin(async move {
                let file = json(args.need(0, "info")?)?;
                keys(of_person(&file)?)
            })
        }),
    ),
    (
        "google.auth:default",
        Native::Function(|_, _| {
            Box::pin(async {
                let client = web::client(LIMIT).map_err(raised)?;
                let login = Login::of_computer(&client).await.map_err(|problem| {
                    Error::new(
                        "google.auth.exceptions:DefaultCredentialsError",
                        problem.to_string(),
                    )
                })?;
                Ok(Val::tuple([keys(login)?, Val::None]))
            })
        }),
    ),
    (
        "google.oauth2.id_token:verify_oauth2_token",
        Native::Function(|args, _| Box::pin(async move { caller(&args).await })),
    ),
    (
        "google.auth.transport.requests:Request",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Ok(Val::object(Request)) }),
        },
    ),
    (
        "google_auth_oauthlib.flow:Flow.from_client_secrets_file",
        Native::Function(|args, _| Box::pin(async move { flow(&args).await })),
    ),
    (
        "google.auth.exceptions:GoogleAuthError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "google.auth.exceptions:RefreshError",
        Native::Error(&["google.auth.exceptions:GoogleAuthError"]),
    ),
    (
        "google.auth.exceptions:DefaultCredentialsError",
        Native::Error(&["google.auth.exceptions:GoogleAuthError"]),
    ),
    (
        MALFORMED,
        Native::Error(&["google.auth.exceptions:DefaultCredentialsError", VALUE]),
    ),
];

/// How long a login server can be silent.
const LIMIT: Duration = Duration::from_mins(2);

/// Hermes makes these objects only with the functions of the class.
fn no_constructor(_: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async { Err(wrong_type("use a function of the class")) })
}

fn json(value: &Val) -> Result<Value> {
    value.to_json().ok_or_else(|| wrong_type("this is no JSON"))
}

/// The JSON in a file.
async fn read(path: &str) -> Result<Value> {
    let text = fs::read(Path::new(path)).await;
    let text = text.map_err(|error| Error::new("builtins:OSError", format!("{path}: {error}")))?;
    serde_json::from_slice(&text)
        .map_err(|error| Error::new("json.decoder:JSONDecodeError", error.to_string()))
}

fn of_person(file: &Value) -> Result<Login> {
    Login::of_person(file).map_err(|problem| wrong_file(VALUE, problem))
}

fn keys(login: Login) -> Result {
    let chat = Chat::new(Arc::new(login)).map_err(raised)?;
    Ok(Val::object(Keys(Arc::new(chat))))
}

/// A login, with the connection that uses it.
pub(super) struct Keys(pub(super) Arc<Chat>);

impl Object for Keys {
    fn class(&self) -> &str {
        if self.0.login().is_person() {
            PERSON
        } else {
            PROGRAM
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        let login = self.0.login();
        Some(match name {
            "token" => login.last_key().into(),
            "valid" => login.is_good().into(),
            "expired" => login.is_old().into(),
            "refresh_token" | "client_id" | "scopes" | "granted_scopes" => {
                Val::from_json(login.field(name).unwrap_or_default())
            }
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        ["refresh", "to_json"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "refresh" => self.0.renew().await.map(Val::from).map_err(raised),
                "to_json" => json_dumps(&self.0.login().file())
                    .map(Val::from)
                    .map_err(|error| Error::new("builtins:ValueError", error.to_string())),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// What the libraries need to ask a server. Here each login has its own connection.
struct Request;

impl Object for Request {
    fn class(&self) -> &'static str {
        "google.auth.transport.requests:Request"
    }
}

/// `verify_oauth2_token(token, request, audience)`.
async fn caller(args: &Args) -> Result {
    static KNOWN: LazyLock<Mutex<HashMap<String, Arc<Callers>>>> = LazyLock::new(Mutex::default);
    let (token, audience) = (args.text(0, "id_token")?, args.text(2, "audience")?);
    let callers = {
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let new = || Arc::new(Callers::new(audience));
        Arc::clone(known.entry(audience.to_owned()).or_insert_with(new))
    };
    let caller = callers.check(token).await;
    let caller =
        caller.map_err(|problem| Error::new("builtins:ValueError", problem.to_string()))?;
    Ok(Val::from_json(caller.into()))
}

/// `Flow.from_client_secrets_file(path, scopes=, redirect_uri=, state=, code_verifier=)`.
async fn flow(args: &Args) -> Result {
    let file = read(args.text(0, "client_secrets_file")?).await?;
    let redirect = args
        .named("redirect_uri")
        .and_then(Val::text)
        .unwrap_or_default();
    let known = |name| args.named(name).and_then(Val::text).map(str::to_owned);
    let consent = match (known("state"), known("code_verifier")) {
        (Some(state), Some(proof)) => Consent::again(&file, redirect, state, proof),
        _ => Consent::new(&file, redirect),
    };
    Ok(Val::object(Flow {
        consent: consent.map_err(|problem| wrong_file(VALUE, problem))?,
        scopes: texts(args.get(1, "scopes")),
        login: Mutex::default(),
    }))
}

/// How a person gives the bot a login.
struct Flow {
    consent: Consent,
    scopes: Vec<String>,
    login: Mutex<Val>,
}

impl Object for Flow {
    fn class(&self) -> &'static str {
        FLOW
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "code_verifier" => self.consent.proof.as_str().into(),
            "redirect_uri" => self.consent.redirect.as_str().into(),
            "credentials" => self
                .login
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        ["authorization_url", "fetch_token"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "authorization_url" => {
                    let address = self.consent.address(&self.scopes).map_err(raised)?;
                    let state = self.consent.state.as_str();
                    Ok(Val::tuple([address.into(), state.into()]))
                }
                "fetch_token" => {
                    let client = web::client(LIMIT).map_err(raised)?;
                    let file = self
                        .consent
                        .login(&client, args.text(0, "code")?, &self.scopes);
                    let file = file.await.map_err(no_consent)?;
                    let new = keys(of_person(&file)?)?;
                    *self.login.lock().unwrap_or_else(PoisonError::into_inner) = new;
                    Ok(Val::None)
                }
                _ => Err(Error::no_field(FLOW, name)),
            }
        })
    }
}

/// The error of `oauthlib`: `(invalid_grant) Bad Request` is an `InvalidGrantError`.
fn no_consent(problem: Problem) -> Error {
    let Problem::Login(text) = problem else {
        return raised(problem);
    };
    let code = text
        .split_once(')')
        .map_or("", |(code, _)| code.trim_start_matches('('));
    let words = code.split('_').map(|word| {
        let (first, rest) = word.split_at_checked(1).unwrap_or_default();
        first.to_uppercase() + rest
    });
    let class = format!(
        "oauthlib.oauth2.rfc6749.errors:{}Error",
        words.collect::<String>()
    );
    Error::new(&class, text)
}

/// `chat_of` for the login of the other names.
pub(super) fn chat_in(args: &Args, place: usize) -> Result<Arc<Chat>> {
    chat_of(args.need(place, "credentials")?)
}
