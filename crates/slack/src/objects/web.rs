//! `AsyncWebClient` and its answers.

use std::{
    env,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;

use super::{as_json, field, given, raised, text, wrong_type, wrong_value};
use crate::{
    client::{Answer, Call, Client, Data, Named, SLACK, Settings, TIME_LIMIT, Verb},
    methods,
    upload::{File, Part, Place, file_of},
};

/// `slack_sdk` looks for a proxy in these variables, in this order.
const PROXIES: [&str; 4] = ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"];

pub(super) struct WebClient {
    pub(super) client: Client,
    base: String,
    proxy: Mutex<Val>,
    team: Val,
}

impl WebClient {
    pub(super) fn make(args: &Args) -> Result {
        let token = text(args, 0, "token").unwrap_or_default();
        let base = text(args, 1, "base_url").unwrap_or_else(|| SLACK.to_owned());
        let limit = args.get(2, "timeout").and_then(Val::number);
        let limit = limit.map_or(Ok(TIME_LIMIT), Duration::try_from_secs_f64);
        let limit = limit.map_err(|error| wrong_value(&error.to_string()))?;
        let proxy = text(args, 4, "proxy").filter(|proxy| !proxy.trim().is_empty());
        let proxy = proxy.or_else(|| {
            let mut found = PROXIES.iter().filter_map(|name| env::var(name).ok());
            found.find(|proxy| !proxy.is_empty())
        });
        let proxy = proxy.filter(|proxy| !proxy.trim().is_empty());
        let agent = text(args, 8, "user_agent_prefix").unwrap_or_default();
        let settings = Settings {
            token: &token,
            agent: &agent,
            proxy: proxy.as_deref(),
            base: &base,
            limit,
        };
        let client = Client::new(settings).map_err(|problem| raised(&problem))?;
        Ok(Val::object(Self {
            client,
            base: format!("{}/", base.trim_end_matches('/')),
            proxy: Mutex::new(proxy.into()),
            team: args.get(10, "team_id").cloned().into(),
        }))
    }

    pub(super) fn proxy(&self) -> Val {
        let proxy = self.proxy.lock();
        proxy.unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub(super) fn set_proxy(&self, proxy: Val) {
        self.client.set_proxy(proxy.text());
        *self.proxy.lock().unwrap_or_else(PoisonError::into_inner) = proxy;
    }

    /// The arguments of a method, with the workspace of the client.
    fn with_team(&self, args: &Args) -> Result<Named> {
        if !args.items.is_empty() {
            return Err(wrong_type("the methods of Slack take names"));
        }
        let mut named = as_json(&args.named)?;
        if let Some(team) = self.team.text()
            && !named.contains_key("team_id")
        {
            named.insert("team_id".to_owned(), team.into());
        }
        Ok(named)
    }
}

impl Object for WebClient {
    fn class(&self) -> &'static str {
        "slack_sdk.web.async_client:AsyncWebClient"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "token" => match self.client.token() {
                "" => Val::None,
                token => token.into(),
            },
            "base_url" => self.base.as_str().into(),
            "proxy" => self.proxy(),
            // The certificates of the system.
            "ssl" => Val::None,
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let is_known = name == "proxy";
        if is_known {
            self.set_proxy(value);
        }
        is_known
    }

    fn has(&self, name: &str) -> bool {
        name == "api_call" || methods::is_known(name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if !self.has(name) {
                let text = format!("'AsyncWebClient' object has no attribute '{name}'");
                return Err(Error::new("builtins:AttributeError", text));
            }
            let name = name.to_owned();
            Ok(world.later(async move {
                match name.as_str() {
                    "api_call" => self.api_call(&args).await,
                    "files_upload_v2" => {
                        let (files, place, more) = files(args)?;
                        given(self.client.upload_with(files, place, more).await)
                    }
                    _ => given(self.client.call(&name, self.with_team(&args)?).await),
                }
            }))
        })
    }
}

impl WebClient {
    async fn api_call(&self, args: &Args) -> Result {
        let part = |name: &str| match args.named(name).map(Val::to_json) {
            None => Ok(None),
            Some(Some(Value::Object(part))) => Ok(Some(part)),
            Some(_) => Err(wrong_type(format!("{name} is no dictionary of JSON"))),
        };
        let verb = args.named("http_verb").and_then(Val::text);
        given(
            self.client
                .api_call(Call {
                    method: args.text(0, "api_method")?,
                    verb: if verb == Some("GET") {
                        Verb::Get
                    } else {
                        Verb::Post
                    },
                    params: part("params")?,
                    json: part("json")?,
                    data: part("data")?,
                })
                .await,
        )
    }
}

/// The files of `files_upload_v2`, and the other arguments.
fn files(mut args: Args) -> Result<(Vec<File>, Place, Named)> {
    const OF_THE_FILE: [&str; 7] = [
        "file",
        "content",
        "filename",
        "title",
        "alt_txt",
        "snippet_type",
        "highlight_type",
    ];
    let place = Place {
        channel: text(&args, usize::MAX, "channel"),
        thread: text(&args, usize::MAX, "thread_ts"),
        comment: text(&args, usize::MAX, "initial_comment"),
    };
    let one = |get: &dyn Fn(&str) -> Option<Val>| {
        let part = |name: &str| match get(name)? {
            Val::Text(text) => Some(Part::Text(text.to_string())),
            Val::Bytes(bytes) => Some(Part::Bytes(bytes.to_vec())),
            _ => None,
        };
        file_of(part).map_err(|problem| raised(&problem))
    };
    let files = match args.named("file_uploads") {
        Some(Val::List(files)) => {
            let files = files.items().clone();
            let files = files.iter().map(|file| one(&|name| field(file, name)));
            files.collect::<Result<_>>()?
        }
        _ => vec![one(&|name| args.named(name).cloned())?],
    };
    let known = ["channel", "thread_ts", "initial_comment", "file_uploads"];
    args.named.retain(|(name, _)| {
        !known.contains(&name.as_str()) && !OF_THE_FILE.contains(&name.as_str())
    });
    Ok((files, place, as_json(&args.named)?))
}

/// `AsyncSlackResponse`.
pub(super) struct Response {
    data: Val,
    headers: Val,
    status: u16,
    shown: String,
}

impl Response {
    pub(super) fn of(answer: &Answer) -> Val {
        let headers = answer.headers.iter();
        let headers = headers.map(|(name, value)| (name.as_str(), value.as_str()));
        Val::object(Self {
            data: match &answer.data {
                Data::Json(data) => Val::from_json(data.clone()),
                Data::Text(text) => text.as_str().into(),
                Data::Broken => Val::None,
            },
            headers: headers.collect(),
            status: answer.status,
            shown: answer.to_string(),
        })
    }
}

impl Object for Response {
    fn class(&self) -> &'static str {
        "slack_sdk.web.async_slack_response:AsyncSlackResponse"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "data" => self.data.clone(),
            "headers" => self.headers.clone(),
            "status_code" => self.status.into(),
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        ["get", "__getitem__", "__contains__", "validate"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        _world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let value = || Ok(field(&self.data, args.text(0, "key")?));
            match name {
                "get" => Ok(value()?.or_else(|| args.get(1, "default").cloned()).into()),
                "__getitem__" if self.data.is_none() => Err(wrong_value(
                    "As the response.data is empty, this operation is unsupported",
                )),
                "__getitem__" => Ok(value()?.into()),
                "__contains__" => Ok(value()?.is_some().into()),
                // The client looked at it already.
                "validate" => Ok(Val::Object(self)),
                _ => {
                    let text = format!("'AsyncSlackResponse' object has no attribute '{name}'");
                    Err(Error::new("builtins:AttributeError", text))
                }
            }
        })
    }

    fn text(&self) -> Option<String> {
        Some(self.shown.clone())
    }
}
