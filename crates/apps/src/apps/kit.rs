//! What the code of more than one chat app uses.

use std::{fs, io, path::Path};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::{
    commands::step::{self, Step},
    python::repr,
    rules::{
        Answer, Call,
        live::Live,
        macros::answer,
        values::{Dict, NEW, Set, Tuple, is_true, to_text},
    },
};

/// `str(value or "")`.
pub fn text_of(value: Option<&Value>) -> String {
    let value = value.filter(|value| is_true(value));
    value.map_or_else(String::new, |value| {
        to_text(value).unwrap_or_else(|| repr(value))
    })
}

/// `str(map.get(key) or "").strip()`.
pub fn word_of(map: &Map<String, Value>, key: &str) -> String {
    crate::python::strip(&text_of(map.get(key))).to_owned()
}

/// `bool(map.get(key))`.
pub fn is_set(map: &Map<String, Value>, key: &str) -> bool {
    map.get(key).is_some_and(is_true)
}

/// `SendResult(...)`: what happened to a message.
pub fn sent(fields: &Value) -> Value {
    json!({(NEW.as_str()): "gateway.platforms.base:SendResult", "args": [], "named": fields})
}

/// `SendResult(success=False, error=...)`.
pub fn failed(problem: impl Serialize) -> Value {
    sent(&json!({"success": false, "error": problem}))
}

/// `print(text)`.
pub async fn say(any: &Live<'_>, text: &str) -> Step<()> {
    any.function("builtins:print", [text]).await
}

/// `print(text, flush=True)`.
pub async fn say_now(any: &Live<'_>, text: &str) -> Step<()> {
    let print = any.other("builtins:print");
    print.call_named("", [text], json!({"flush": true})).await
}

/// `path.read_text(encoding="utf-8-sig")`.
pub fn read_text(path: &Path) -> io::Result<String> {
    let text = fs::read_to_string(path)?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// These letters stay in an address, as with `quote(text, safe="")`.
const IN_ADDRESS: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'_')
    .remove(b'.')
    .remove(b'-')
    .remove(b'~');

/// `quote(text, safe="")`.
pub fn quote(text: &str) -> String {
    utf8_percent_encode(text, IN_ADDRESS).to_string()
}

/// `Path(name).suffix`: the ending of a file with its dot, or an empty text.
pub fn ending(name: &str) -> String {
    let name = Path::new(name).file_name().unwrap_or_default();
    let name = name.to_string_lossy();
    let name = name.trim_start_matches('.');
    name.rfind('.')
        .map_or_else(String::new, |dot| name[dot..].to_owned())
}

/// The kind of a file for its name, such as `image/png`.
pub async fn mime_of(any: &Live<'_>, name: &str) -> Step<Option<String>> {
    let guess = any.function("mimetypes:guess_type", [name]).await?;
    let Tuple { items: (kind, _) }: Tuple<(Option<String>, Value)> = guess;
    Ok(kind.filter(|kind| !kind.is_empty()))
}

/// A new object of this class without arguments, such as `asyncio:Event`.
pub fn new(class: &str) -> Value {
    step::new(class, (), json!({}))
}

/// `set(items)`.
pub fn set_of(items: impl IntoIterator<Item = Value>) -> Value {
    json!(Set {
        items: items.into_iter().collect::<Vec<_>>(),
        is_frozen: false,
    })
}

/// `Platform(name)`, for an app that is a plugin.
pub fn platform(name: &str) -> Value {
    step::new("gateway.config:Platform", [name], json!({}))
}

/// `getattr(config, "extra", {}) or {}`: the settings of a person for the app.
pub async fn extra_of(config: &Live<'_>) -> Step<Map<String, Value>> {
    let extra: Option<Option<Dict>> = config.known_field("extra").await?;
    Ok(extra.flatten().unwrap_or_default().0)
}

/// The settings of an app. A variable of the environment wins over the same setting in the file.
pub struct Settings<'a> {
    pub near: Live<'a>,
    /// The function that reads a variable of the profile, such as `plugins.platforms.line.adapter:_get_scoped_secret`.
    pub read: &'static str,
    pub extra: Map<String, Value>,
}

impl<'a> Settings<'a> {
    /// The settings in `config.extra` of an argument.
    pub async fn of(config: &Live<'a>, read: &'static str) -> Step<Self> {
        Ok(Self {
            extra: extra_of(config).await?,
            near: config.clone(),
            read,
        })
    }

    /// The variable of this profile. Another profile never sees it.
    pub async fn variable(&self, name: &str) -> Step<Value> {
        self.near.function(self.read, [name]).await
    }

    /// `variable or extra.get(key, usual)`.
    pub async fn get(&self, name: &str, key: &str, usual: impl Into<Value>) -> Step<Value> {
        let value = self.variable(name).await?;
        if is_true(&value) {
            return Ok(value);
        }
        let own = self.extra.get(key).cloned();
        Ok(own.unwrap_or_else(|| usual.into()))
    }
}

/// The first values of the fields of an adapter.
#[derive(Default)]
pub struct Fields(Vec<(&'static str, Value)>);

impl Fields {
    pub fn set(&mut self, name: &'static str, value: impl Into<Value>) {
        self.0.push((name, value.into()));
    }

    /// Each of these fields gets the same value.
    pub fn all<const COUNT: usize>(&mut self, names: [&'static str; COUNT], value: &Value) {
        self.0.extend(names.map(|name| (name, value.clone())));
    }
}

/// The constructor of an adapter: `super().__init__(config, platform)`, and then its own fields.
pub async fn construct(
    call: &Call,
    platform: impl Serialize,
    fields: impl Future<Output = Step<Fields>>,
) -> Option<Answer> {
    let near = Live::argument(call, "self");
    let work = async {
        let base = near.other("gateway.platforms.base:BasePlatformAdapter.__init__");
        base.call::<()>("", (&near, near.given("config"), platform))
            .await?;
        fields.await
    };
    match work.await {
        Ok(Fields(fields)) => {
            let fields = fields.into_iter();
            Some(
                fields.fold(Answer::of(&Value::Null)?, |answer, (name, value)| {
                    answer.changes(&format!("self.{name}"), value)
                }),
            )
        }
        Err(error) => answer(Err::<(), _>(error)),
    }
}

/// `ctx.register_platform(**named)`. `tables` are names of dictionaries with more arguments.
pub async fn register(gateway: &Live<'_>, mut named: Value, tables: &[&str]) -> Step<()> {
    for table in tables {
        let table = gateway.other(table);
        let names: Vec<String> = table.function("builtins:list", [&table]).await?;
        for name in names {
            let value = table.make("__getitem__", [&name]).await?;
            named[name] = json!(value);
        }
    }
    gateway
        .call_named::<Value>("register_platform", (), named)
        .await
        .map(drop)
}

/// `async with object.method(*args, **named) as thing:`. The work gives a [`Step`].
macro_rules! with {
    ($object:expr, $method:expr, $args:expr, $named:expr, |$thing:ident| $work:block) => {{
        let scope = $object.open($method, $args, $named).await?;
        let work = async {
            let $thing = scope.object()?;
            $work
        };
        let done = work.await;
        scope.leave(done).await
    }};
}

/// The entry for the constructor of an adapter. The work gives the [`Fields`].
macro_rules! constructor {
    ($name:expr, $platform:expr, |$call:ident| $work:expr) => {
        $crate::rules::Rule::flow($name, &[], |call| {
            Box::pin(async move {
                let $call = &call;
                $crate::apps::kit::construct($call, $platform, $work).await
            })
        })
        .in_step()
    };
}

/// The entry for `register(ctx)` of the module `$here`: what Hermes knows about the app before it starts. `$own` gives a
/// name of the module.
macro_rules! registers {
    ($here:literal, $tables:expr, |$own:ident| $named:tt) => {
        $crate::rules::macros::flow!(concat!($here, ":register"), |call| async {
            let $own = |name: &str| {
                $crate::rules::values::Object::name(&format!(concat!($here, ":{}"), name))
            };
            let named = serde_json::json!($named);
            let gateway = $crate::rules::live::Live::argument(call, "ctx");
            $crate::apps::kit::register(&gateway, named, $tables).await
        })
    };
}

pub(crate) use {constructor, registers, with};
