//! The bot, the messages and the rest as objects of the store, with the names of the Python library.

mod app;
mod bot;
mod build;
mod claims;
mod handlers;
mod lanes;
mod made;
mod names;
mod queue;
mod request;
#[cfg(test)]
mod tests;
mod thing;
mod updater;

use bytes::Bytes;
use ferrmes_objects::{Args, DateTime, Error, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;

use crate::{
    bot::Failure,
    error::{Kind, TelegramError},
    form::{Field, Upload},
    methods::{self, Wrong},
    things::Part,
};

pub use names::NAMES;

use bot::BotObject;
use made::Made;
use thing::ThingObject;

/// The error object for an error of Telegram.
fn error_of(error: &TelegramError) -> Error {
    let class = format!("telegram.error:{}", error.kind.class());
    let text = error.to_string();
    let object = Error::new(&class, text.as_str()).with("message", text);
    let object = match error.kind {
        Kind::RetryAfter(seconds) => object.with("retry_after", seconds),
        Kind::ChatMigrated(chat) => object.with("new_chat_id", chat),
        _ => object,
    };
    let Some(cause) = &error.cause else {
        return object;
    };
    let cause = Error::new(
        &format!("httpx:{}", cause.kind.class()),
        cause.text.as_str(),
    );
    object.with("__cause__", cause)
}

fn wrong(wrong: Wrong) -> Error {
    match wrong {
        Wrong::Type(text) => Error::new("builtins:TypeError", text),
        Wrong::Value(text) => Error::new("builtins:ValueError", text),
    }
}

fn failure(failure: Failure) -> Error {
    match failure {
        Failure::Wrong(fault) => wrong(fault),
        Failure::Telegram(error) => error_of(&error),
    }
}

fn no_method(class: &str, name: &str) -> Error {
    let class = class.rsplit([':', '.']).next().unwrap_or(class);
    let text = format!("'{class}' object has no attribute '{name}'");
    Error::new("builtins:AttributeError", text)
}

/// A value of an answer as an object. A list of the library never changes.
fn value(part: Part, bot: &BotObject) -> Val {
    match part {
        Part::Plain(value) => Val::from_json(value),
        Part::Date(seconds) =>
        {
            #[expect(
                clippy::cast_precision_loss,
                reason = "the seconds of a date are far below the limit"
            )]
            DateTime::utc(seconds as f64)
        }
        Part::Thing(thing) => ThingObject::val(thing, bot),
        Part::List(items) => Val::tuple(items.into_iter().map(|item| value(item, bot))),
    }
}

/// A value of Hermes as a field of a request.
fn field<'a>(value: &'a Val, world: &'a World) -> BoxFuture<'a, Result<Field>> {
    Box::pin(async move {
        Ok(match value {
            Val::Bytes(bytes) => Field::File(Upload::new(None, Bytes::copy_from_slice(bytes))),
            Val::Tuple(items) => list(items, world).await?,
            Val::List(items) => {
                let items = items.items().clone();
                list(&items, world).await?
            }
            Val::Dict(dict) => {
                let items: Vec<_> = dict
                    .items()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                let mut fields = Vec::new();
                for (name, value) in &items {
                    let name = name.text().ok_or_else(|| no_json(&name.0))?;
                    fields.push((name.to_owned(), field(value, world).await?));
                }
                whole(fields)
            }
            Val::Object(object) => {
                if let Some(thing) = value.as_object::<ThingObject>() {
                    return Ok(Value::Object(thing.data().clone()).into());
                }
                if let Some(made) = value.as_object::<Made>() {
                    return made.field(world).await;
                }
                if world.has(value, "read").await {
                    return Ok(Field::File(upload(value, world).await?));
                }
                match object.key() {
                    Some(Val::Text(text)) => Value::from(&*text).into(),
                    Some(key) => key.to_json().ok_or_else(|| no_json(value))?.into(),
                    None if object.class().starts_with("pathlib:") => {
                        Value::from(value.to_text()).into()
                    }
                    None => return Err(no_json(value)),
                }
            }
            _ => value.to_json().ok_or_else(|| no_json(value))?.into(),
        })
    })
}

fn no_json(value: &Val) -> Error {
    let text = format!("Object of type {} is not JSON serializable", value.repr());
    Error::new("builtins:TypeError", text)
}

async fn list(items: &[Val], world: &World) -> Result<Field> {
    let mut fields = Vec::new();
    for item in items {
        fields.push(field(item, world).await?);
    }
    let plain = |field: &Field| match field {
        Field::Plain(value) => Some(value.clone()),
        _ => None,
    };
    let all: Option<Vec<Value>> = fields.iter().map(plain).collect();
    Ok(all.map_or(Field::List(fields), |all| Value::Array(all).into()))
}

/// Fields without a file are plain JSON.
fn whole(fields: Vec<(String, Field)>) -> Field {
    let plain = |(name, field): &(String, Field)| match field {
        Field::Plain(value) => Some((name.clone(), value.clone())),
        _ => None,
    };
    let all: Option<serde_json::Map<_, _>> = fields.iter().map(plain).collect();
    all.map_or(Field::Fields(fields), |all| Value::Object(all).into())
}

/// The content of an open file.
async fn upload(file: &Val, world: &World) -> Result<Upload> {
    let content = world
        .wait(world.call(file, "read", Args::default()).await?)
        .await?;
    let name = match file {
        Val::Object(object) => object.get("name").filter(|name| name.text().is_some()),
        _ => None,
    };
    let name = name.map(|name| name.to_text());
    let name = name
        .as_deref()
        .map(|name| name.rsplit('/').next().unwrap_or(name));
    let content = match &content {
        Val::Text(text) => Bytes::copy_from_slice(text.as_bytes()),
        content => Bytes::copy_from_slice(content.bytes().unwrap_or_default()),
    };
    Ok(Upload::new(name, content))
}

/// The arguments of a call as fields.
async fn fields(args: &Args, world: &World) -> Result<(Vec<Field>, Vec<(String, Field)>)> {
    let (mut items, mut named) = (Vec::new(), Vec::new());
    for item in &args.items {
        items.push(field(item, world).await?);
    }
    for (name, value) in &args.named {
        named.push((name.clone(), field(value, world).await?));
    }
    Ok((items, named))
}

/// A field that can be the path of a file.
async fn file(value: &Val, world: &World) -> Result<Field> {
    let field = field(value, world).await?;
    methods::file(field, None, true).await.map_err(wrong)
}
