//! The requests to Google Chat: `google-api-python-client`, `httplib2` and `google-auth-httplib2`.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use reqwest::StatusCode;
use serde_json::Value;
use tokio::fs;

use super::{logins::chat_in, raised, wrong_type};
use crate::{
    chat::{Chat, File, message, space},
    web::words_of,
};

pub(super) const NAMES: Names = &[
    (
        "googleapiclient.discovery:build",
        Native::Function(|args, _| {
            Box::pin(async move {
                let chat = chat_in(&args, usize::MAX)?;
                Ok(Val::object(Service { chat, path: "" }))
            })
        }),
    ),
    (
        "httplib2:Http",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Ok(Val::object(Http(None))) }),
        },
    ),
    (
        "google_auth_httplib2:AuthorizedHttp",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move { Ok(Val::object(Http(Some(chat_in(&args, 0)?)))) })
            },
        },
    ),
    (
        "googleapiclient.http:MediaFileUpload",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { file(&args).await }),
        },
    ),
    (
        "googleapiclient.http:MediaIoBaseDownload",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    let request = args.need(1, "request")?.as_object::<Request>();
                    let request = request.ok_or_else(|| wrong_type("this is no request"))?;
                    let to = args.need(0, "fd")?.clone();
                    Ok(Val::object(Loader {
                        to,
                        request,
                        place: Mutex::new(0),
                    }))
                })
            },
        },
    ),
    (
        "google.auth.transport.requests:AuthorizedSession",
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Ok(Val::object(Session(chat_in(&args, 0)?))) }),
        },
    ),
    (
        "googleapiclient.errors:Error",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "googleapiclient.errors:HttpError",
        Native::Error(&["googleapiclient.errors:Error"]),
    ),
    (
        "requests.exceptions:RequestException",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "requests.exceptions:HTTPError",
        Native::Error(&["requests.exceptions:RequestException"]),
    ),
];

/// The head of an answer.
pub(super) struct Head(pub(super) u16);

impl Object for Head {
    fn class(&self) -> &'static str {
        "httplib2:Response"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "status" => Some(self.0.into()),
            "reason" => Some(words(self.0).into()),
            _ => None,
        }
    }
}

fn words(status: u16) -> &'static str {
    StatusCode::from_u16(status).map_or("", words_of)
}

/// The connection for one request. Each login has its own, so this is only a name for it.
struct Http(Option<Arc<Chat>>);

impl Object for Http {
    fn class(&self) -> &'static str {
        "httplib2:Http"
    }
}

/// A part of the service, such as `spaces().messages()`.
struct Service {
    chat: Arc<Chat>,
    path: &'static str,
}

impl Object for Service {
    fn class(&self) -> &'static str {
        "googleapiclient.discovery:Resource"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let part = match (self.path, name) {
                ("", "spaces") => "spaces",
                ("", "media") => "media",
                ("spaces", "messages") => "messages",
                ("spaces", "members") => "members",
                (path, name) => {
                    let ask = Ask::new(path, name, &args)?;
                    let ask = ask.ok_or_else(|| Error::no_field(self.class(), name))?;
                    return Ok(Val::object(Request {
                        chat: Arc::clone(&self.chat),
                        ask,
                    }));
                }
            };
            Ok(Val::object(Self {
                chat: Arc::clone(&self.chat),
                path: part,
            }))
        })
    }
}

/// What a request asks for.
enum Ask {
    Create {
        parent: String,
        body: Value,
        more: Vec<(String, String)>,
    },
    Patch {
        name: String,
        mask: String,
        body: Value,
    },
    Delete(String),
    Space(String),
    Members {
        parent: String,
        count: Option<i128>,
    },
    Upload {
        parent: String,
        file: Arc<Upload>,
        name: String,
    },
    Download(String),
}

impl Ask {
    fn new(path: &str, name: &str, args: &Args) -> Result<Option<Self>> {
        let text = |name: &str| args.text(usize::MAX, name).map(str::to_owned);
        let parent = || {
            space("parent", args.text(usize::MAX, "parent")?).map_err(raised)?;
            text("parent")
        };
        let message = || {
            message(args.text(usize::MAX, "name")?).map_err(raised)?;
            text("name")
        };
        let body = || {
            let body = args.need(usize::MAX, "body")?.to_json();
            body.ok_or_else(|| wrong_type("the body is no JSON"))
        };
        Ok(Some(match (path, name) {
            ("messages", "create") => {
                let more = args
                    .named
                    .iter()
                    .filter(|(name, _)| name != "parent" && name != "body");
                let more = more
                    .map(|(name, value)| (name.clone(), value.to_text()))
                    .collect();
                Self::Create {
                    parent: parent()?,
                    body: body()?,
                    more,
                }
            }
            ("messages", "patch") => Self::Patch {
                name: message()?,
                mask: text("updateMask")?,
                body: body()?,
            },
            ("messages", "delete") => Self::Delete(message()?),
            ("spaces", "get") => {
                space("name", args.text(usize::MAX, "name")?).map_err(raised)?;
                Self::Space(text("name")?)
            }
            ("members", "list") => Self::Members {
                parent: parent()?,
                count: args.named("pageSize").and_then(Val::int),
            },
            ("media", "upload") => {
                let file = args.need(usize::MAX, "media_body")?.as_object::<Upload>();
                let file = file.ok_or_else(|| wrong_type("this is no file"))?;
                let name = body()?["filename"].as_str().unwrap_or_default().to_owned();
                Self::Upload {
                    parent: parent()?,
                    file,
                    name,
                }
            }
            ("media", "download_media") => Self::Download(text("resourceName")?),
            _ => return Ok(None),
        }))
    }
}

/// A request that nobody sent yet.
struct Request {
    chat: Arc<Chat>,
    ask: Ask,
}

impl Object for Request {
    fn class(&self) -> &'static str {
        "googleapiclient.http:HttpRequest"
    }

    fn has(&self, name: &str) -> bool {
        name == "execute"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "execute" {
                return Err(Error::no_field(self.class(), name));
            }
            let http = args.get(0, "http").and_then(Val::as_object::<Http>);
            let http = http.as_ref().and_then(|http| http.0.as_ref());
            let chat = http.unwrap_or(&self.chat);
            let done = match &self.ask {
                Ask::Create { parent, body, more } => {
                    let more: Vec<_> = more.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                    chat.create_message(parent, body, &more).await
                }
                Ask::Patch { name, mask, body } => chat.patch_message(name, mask, body).await,
                Ask::Delete(name) => chat.delete_message(name).await,
                Ask::Space(name) => chat.get_space(name).await,
                Ask::Members { parent, count } => chat.list_members(parent, *count).await,
                Ask::Upload { parent, file, name } => {
                    let (name, mime) = (name.clone(), file.mime.clone());
                    let file = File {
                        name,
                        mime,
                        content: file.content.clone(),
                    };
                    chat.upload(parent, file).await
                }
                Ask::Download(_) => return Err(wrong_type("load it with MediaIoBaseDownload")),
            };
            done.map(Val::from_json).map_err(raised)
        })
    }
}

/// A file that the bot sends.
struct Upload {
    mime: String,
    content: Vec<u8>,
}

impl Object for Upload {
    fn class(&self) -> &'static str {
        "googleapiclient.http:MediaFileUpload"
    }
}

/// `MediaFileUpload(path, mimetype=, resumable=False)`.
async fn file(args: &Args) -> Result {
    let path = args.text(0, "filename")?;
    let content = fs::read(Path::new(path)).await;
    let content =
        content.map_err(|error| Error::new("builtins:OSError", format!("{path}: {error}")))?;
    let mime = args.get(1, "mimetype").and_then(Val::text);
    let mime = mime.unwrap_or("application/octet-stream").to_owned();
    Ok(Val::object(Upload { mime, content }))
}

/// Loads a file that a person sent, part by part, into another object.
struct Loader {
    to: Val,
    request: Arc<Request>,
    place: Mutex<usize>,
}

impl Object for Loader {
    fn class(&self) -> &'static str {
        "googleapiclient.http:MediaIoBaseDownload"
    }

    fn has(&self, name: &str) -> bool {
        name == "next_chunk"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let ("next_chunk", Ask::Download(resource)) = (name, &self.request.ask) else {
                return Err(Error::no_field(self.class(), name));
            };
            let place = *self.place.lock().unwrap_or_else(PoisonError::into_inner);
            let part = self.request.chat.download(resource, place).await;
            let (content, is_end) = part.map_err(raised)?;
            *self.place.lock().unwrap_or_else(PoisonError::into_inner) += content.len();
            world
                .call(&self.to, "write", Args::new([content.into()]))
                .await?;
            Ok(Val::tuple([Val::None, is_end.into()]))
        })
    }
}

/// Requests with a login to other addresses of Google.
struct Session(Arc<Chat>);

impl Object for Session {
    fn class(&self) -> &'static str {
        "google.auth.transport.requests:AuthorizedSession"
    }

    fn has(&self, name: &str) -> bool {
        name == "get"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "get" {
                return Err(Error::no_field(self.class(), name));
            }
            let address = args.text(0, "url")?.to_owned();
            let (status, content) = self.0.get(&address).await.map_err(raised)?;
            let status = status.as_u16();
            Ok(Val::object(Answer {
                status,
                content,
                address,
            }))
        })
    }
}

struct Answer {
    status: u16,
    content: Vec<u8>,
    address: String,
}

impl Object for Answer {
    fn class(&self) -> &'static str {
        "requests.models:Response"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "status_code" => Some(self.status.into()),
            "content" => Some(self.content.clone().into()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "raise_for_status"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let who = match (name, self.status) {
                ("raise_for_status", 400..500) => "Client",
                ("raise_for_status", 500..600) => "Server",
                ("raise_for_status", _) => return Ok(Val::None),
                _ => return Err(Error::no_field(self.class(), name)),
            };
            let text = format!(
                "{} {who} Error: {} for url: {}",
                self.status,
                words(self.status),
                self.address
            );
            Err(Error::new("requests.exceptions:HTTPError", text)
                .with("response", Val::Object(self)))
        })
    }
}
