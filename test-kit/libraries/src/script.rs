//! The steps of a script: calls, fields and values, as `libraries.py` reads them from Python.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use ferrmes_objects::{Args, Error, Key, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tokio::time::sleep;

pub struct Script {
    world: World,
    known: HashMap<String, Val>,
}

impl Script {
    pub fn new(world: World) -> Self {
        let known = HashMap::new();
        Self { world, known }
    }

    /// Does one step. Returns its value or its error.
    pub async fn step(&mut self, step: &Value) -> Value {
        let done = self.value(&step["do"]).await;
        match (done, step["set"].as_str()) {
            (Err(error), _) => json!({"error": error.class(), "text": error.text()}),
            (Ok(value), Some(name)) => {
                self.known.insert(name.to_owned(), value);
                Value::Null
            }
            (Ok(value), None) => shown(&value),
        }
    }

    fn value<'a>(&'a self, from: &'a Value) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let Some((kind, part)) = from.as_object().and_then(|from| from.iter().next()) else {
                return Err(wrong("this is no step"));
            };
            match kind.as_str() {
                "value" => Ok(Val::from_json(part.clone())),
                "bytes" => {
                    let codes = part
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_u64);
                    let bytes: Vec<_> = codes.filter_map(|code| u8::try_from(code).ok()).collect();
                    Ok(bytes.into())
                }
                "list" => Ok(self.values(part).await?.into_iter().collect()),
                "tuple" => Ok(Val::tuple(self.values(part).await?)),
                "dict" => {
                    let pairs = self.values(part).await?;
                    let pairs = pairs.as_chunks().0.iter();
                    Ok(pairs
                        .map(|[key, value]| (key.clone(), value.clone()))
                        .collect())
                }
                "var" => {
                    let name = part.as_str().unwrap_or_default();
                    let text = || format!("name '{name}' is not defined");
                    let missing = || Error::new("builtins:NameError", text());
                    self.known.get(name).cloned().ok_or_else(missing)
                }
                "name" => self.world.name(part.as_str().unwrap_or_default()),
                "wait" => self.world.wait(self.value(part).await?).await,
                "field" => {
                    let (from, name) = (self.value(&part[0]).await?, text(&part[1]));
                    match &from {
                        Val::Object(object) => object.get(name).ok_or_else(|| {
                            wrong(&format!("no field {name} in {}", object.class()))
                        }),
                        _ => Err(wrong(name)),
                    }
                }
                "item" => {
                    let (from, key) = (self.value(&part[0]).await?, self.value(&part[1]).await?);
                    let place = key.int().and_then(|place| usize::try_from(place).ok());
                    let found = match (&from, place) {
                        (Val::Dict(dict), _) => dict.items().get(&Key(key.clone())).cloned(),
                        (Val::Tuple(items), Some(place)) => items.get(place).cloned(),
                        (Val::List(items), Some(place)) => items.items().get(place).cloned(),
                        _ => None,
                    };
                    found.ok_or_else(|| wrong(&key.to_text()))
                }
                "call" => {
                    let items = self.values(&part[1]).await?;
                    let mut args = Args::new(items);
                    for (name, value) in part[2].as_object().into_iter().flatten() {
                        args = args.with(name, self.value(value).await?);
                    }
                    if let Some(method) = part[0].get("field") {
                        let from = self.value(&method[0]).await?;
                        return self.world.call(&from, text(&method[1]), args).await;
                    }
                    let function = self.value(&part[0]).await?;
                    self.world.call(&function, "__call__", args).await
                }
                other => Err(wrong(other)),
            }
        })
    }

    async fn values(&self, from: &Value) -> Result<Vec<Val>> {
        let mut values = Vec::new();
        for from in from.as_array().into_iter().flatten() {
            values.push(self.value(from).await?);
        }
        Ok(values)
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn wrong(text: &str) -> Error {
    Error::new("script:Error", text)
}

/// A value for the comparison. An object shows only its class.
fn shown(value: &Val) -> Value {
    match value {
        Val::Bytes(bytes) => json!({"bytes": String::from_utf8_lossy(bytes)}),
        Val::Tuple(items) => json!({"tuple": items.iter().map(shown).collect::<Vec<_>>()}),
        Val::List(items) => items.items().iter().map(shown).collect(),
        Val::Dict(items) => {
            let items = items.items().clone();
            let items = items
                .iter()
                .map(|(key, value)| (key.0.to_text(), shown(value)));
            items.collect::<serde_json::Map<_, _>>().into()
        }
        Val::Object(object) => json!({"object": object.class()}),
        other => other.to_json().unwrap_or_default(),
    }
}

/// What a script has and no library: a function that remembers its calls, and a store for bytes.
pub const NAMES: Names = &[
    (
        "script:Listener",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    let methods = args.items.iter().map(Val::to_text).collect();
                    Ok(Val::object(Listener {
                        methods,
                        calls: Mutex::default(),
                    }))
                })
            },
        },
    ),
    (
        "script:Answers",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    Ok(Val::object(Answers {
                        answer: args.get(0, "answer").cloned(),
                        calls: Mutex::default(),
                    }))
                })
            },
        },
    ),
    (
        "script:wait_all",
        Native::Function(|args, world| {
            Box::pin(async move {
                let (tasks, near) = (args.need(0, "tasks")?.clone(), world.clone());
                Ok(world.later(async move {
                    let tasks = match &tasks {
                        Val::List(tasks) => tasks.items().clone(),
                        _ => Vec::new(),
                    };
                    for task in tasks {
                        near.wait(task).await?;
                    }
                    sleep(Duration::from_millis(200)).await;
                    Ok(Val::None)
                }))
            })
        }),
    ),
    // Hermes gives the encryption an object around the rooms. Rust asks the client.
    (
        "script:rooms_of",
        Native::Function(|args, _| Box::pin(async move { args.need(0, "rooms").cloned() })),
    ),
    (
        "script:Routes",
        Native::Function(|_, _| Box::pin(async { Ok(Val::object(Routes)) })),
    ),
    (
        "io:BytesIO",
        Native::Class {
            bases: &[],
            make: |_, _| Box::pin(async { Ok(Val::object(Bytes::default())) }),
        },
    ),
];

/// A web server for the bot of Teams that serves nothing.
struct Routes;

impl Object for Routes {
    fn class(&self) -> &'static str {
        "script:Routes"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "register_route" => Ok(Val::None),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// A function that remembers what it gets, and then calls these methods of its first argument.
struct Listener {
    methods: Vec<String>,
    calls: Mutex<Vec<Val>>,
}

impl Object for Listener {
    fn class(&self) -> &'static str {
        "script:Listener"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let calls = || self.calls.lock().unwrap_or_else(PoisonError::into_inner);
            match name {
                "__call__" => {
                    let place = calls().len();
                    calls().push(Val::tuple(args.items.iter().cloned()));
                    // The first call gets the first method, and each later one the next.
                    let method = self.methods.get(place).or(self.methods.last());
                    if let (Some(method), Some(first)) = (method, args.items.first()) {
                        world.call(first, method, Args::default()).await?;
                    }
                    Ok(Val::None)
                }
                "calls" => {
                    let count = args.get(0, "count").and_then(Val::int).unwrap_or(1);
                    let start = Instant::now();
                    while i128::try_from(calls().len()).unwrap_or(i128::MAX) < count
                        && start.elapsed() < Duration::from_secs(20)
                    {
                        sleep(Duration::from_millis(10)).await;
                    }
                    Ok(calls().iter().cloned().collect())
                }
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// An `async` function that remembers what it gets, and always has the same answer. Without one it raises an error.
struct Answers {
    answer: Option<Val>,
    calls: Mutex<Vec<Val>>,
}

impl Object for Answers {
    fn class(&self) -> &'static str {
        "script:Answers"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__call__" => Ok(world.later(async move {
                    let calls = self.calls.lock();
                    let mut calls = calls.unwrap_or_else(PoisonError::into_inner);
                    calls.push(Val::tuple(args.items));
                    let answer = self.answer.clone();
                    answer.ok_or_else(|| Error::new("builtins:ValueError", "no answer"))
                })),
                "calls" => {
                    let calls = self.calls.lock();
                    let calls = calls.unwrap_or_else(PoisonError::into_inner);
                    Ok(calls.iter().cloned().collect())
                }
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

#[derive(Default)]
struct Bytes(Mutex<Vec<u8>>);

impl Object for Bytes {
    fn class(&self) -> &'static str {
        "io:BytesIO"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let mut bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            match name {
                "write" => {
                    bytes.extend(args.need(0, "bytes")?.bytes().unwrap_or_default());
                    Ok(Val::None)
                }
                "getvalue" => Ok(bytes.clone().into()),
                _ => Err(Error::no_field("io:BytesIO", name)),
            }
        })
    }
}
