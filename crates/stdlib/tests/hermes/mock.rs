//! The parts of `unittest.mock` and of `caplog` that the tests of Hermes use.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;

use crate::{
    pytest::{MonkeyPatch, named},
    run::{field, put_field},
};

pub(crate) const NAMES: Names = &[
    ("unittest.mock:MagicMock", Native::Function(make)),
    ("unittest.mock:Mock", Native::Function(make)),
    ("unittest.mock:AsyncMock", Native::Function(make_async)),
    ("unittest.mock:patch", Native::Value(|| Val::object(Patch))),
];

fn make(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move { Ok(Val::object(Mock::new(args, false))) })
}

fn make_async(args: Args, _: &World) -> BoxFuture<'_, Result> {
    Box::pin(async move { Ok(Val::object(Mock::new(args, true))) })
}

#[derive(Default)]
struct Mock {
    fields: Mutex<HashMap<String, Val>>,
    calls: Mutex<Vec<Args>>,
    is_async: bool,
}

impl Mock {
    fn new(args: Args, is_async: bool) -> Self {
        Self {
            fields: Mutex::new(args.named.into_iter().collect()),
            calls: Mutex::default(),
            is_async,
        }
    }

    fn own(&self, name: &str) -> Option<Val> {
        self.fields.lock().unwrap().get(name).cloned()
    }

    async fn answer(self: Arc<Self>, args: Args, world: &World) -> Result {
        self.calls.lock().unwrap().push(args.clone());
        if let Some(effect) = self.own("side_effect").filter(|effect| !effect.is_none()) {
            if let Some(error) = Error::of(&effect) {
                return Err(error);
            }
            if world.comes_from(
                &world.name_of(&effect).unwrap_or_default(),
                "builtins:BaseException",
            ) {
                return Err(Error::from_value(&effect, world).await?);
            }
            if matches!(effect, Val::List(_)) {
                let steps = world.iterator(&effect).await?;
                self.set("side_effect", steps);
                return Box::pin(self.next(world)).await;
            }
            if world.has(&effect, "__next__").await {
                return self.next(world).await;
            }
            return world.call(&effect, "__call__", args).await;
        }
        Ok(self.get("return_value").unwrap_or_default())
    }

    async fn next(self: Arc<Self>, world: &World) -> Result {
        let steps = self.own("side_effect").unwrap_or_default();
        let value = world.next(&steps).await?;
        let value = value.ok_or_else(|| Error::new("builtins:StopIteration", ""))?;
        Error::of(&value).map_or(Ok(value), Err)
    }
}

/// The arguments of a call, as a tuple of a tuple and a dictionary.
struct Call(Args);

impl Object for Call {
    fn class(&self) -> &'static str {
        "unittest.mock:_Call"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "args" => Some(Val::tuple(self.0.items.clone())),
            "kwargs" => Some(self.0.named.iter().cloned().collect()),
            _ => None,
        }
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if !matches!(name, "__getitem__" | "__iter__") {
                return Err(Error::no_field(self.class(), name));
            }
            let both = Val::tuple(
                ["args", "kwargs"]
                    .into_iter()
                    .filter_map(|name| self.get(name)),
            );
            world.call(&both, name, args).await
        })
    }
}

impl Object for Mock {
    fn class(&self) -> &'static str {
        "unittest.mock:MagicMock"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let calls = self.calls.lock().unwrap();
        let call = |args: &Args| Val::object(Call(args.clone()));
        Some(match name {
            "called" => (!calls.is_empty()).into(),
            "call_count" => i64::try_from(calls.len()).unwrap().into(),
            "call_args" => calls.last().map(call).unwrap_or_default(),
            "call_args_list" | "mock_calls" => calls.iter().map(call).collect(),
            name if name.starts_with("__") || name.starts_with("assert_") => return self.own(name),
            // The store sees a member of an enumeration by these names, and a value of this one is a mock too.
            "_name_" | "_value_" => return None,
            name => {
                let mut fields = self.fields.lock().unwrap();
                let new = || Val::object(Self::default());
                fields.entry(name.to_owned()).or_insert_with(new).clone()
            }
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.fields.lock().unwrap().insert(name.to_owned(), value);
        true
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__" || name == "__enter__" || name.starts_with("assert_")
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let count = self.calls.lock().unwrap().len();
            let is_right = match name {
                "__call__" if self.is_async => {
                    let own = world.clone();
                    return Ok(world.later(async move { self.answer(args, &own).await }));
                }
                "__call__" => return self.answer(args, world).await,
                "__enter__" => return Ok(Val::Object(self)),
                "__exit__" => return Ok(false.into()),
                "assert_called_once" => count == 1,
                "assert_called" => count > 0,
                "assert_not_called" => count == 0,
                "assert_called_once_with" | "assert_called_with" | "assert_any_call" => {
                    let same = |call: &Args| {
                        let is_there = |(name, value): &(String, Val)| {
                            let mut named = call.named.iter();
                            named.any(|(known, own)| known == name && own.is_equal(value))
                        };
                        Val::tuple(call.items.clone()).is_equal(&Val::tuple(args.items.clone()))
                            && call.named.len() == args.named.len()
                            && args.named.iter().all(is_there)
                    };
                    let calls = self.calls.lock().unwrap();
                    (name != "assert_called_once_with" || count == 1)
                        && if name == "assert_any_call" {
                            calls.iter().any(same)
                        } else {
                            calls.last().is_some_and(same)
                        }
                }
                _ => {
                    let field = self.get(name).unwrap_or_default();
                    return world.call(&field, "__call__", args).await;
                }
            };
            if is_right {
                Ok(Val::None)
            } else {
                let text = format!("{name}: there are {count} calls");
                Err(Error::new("builtins:AssertionError", text))
            }
        })
    }
}

/// `patch(...)`, `patch.object(...)` and `patch.dict(...)`.
struct Patch;

impl Object for Patch {
    fn class(&self) -> &'static str {
        "unittest.mock:patch"
    }

    fn has(&self, name: &str) -> bool {
        matches!(name, "__call__" | "object" | "dict")
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        _: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let mut change = Change::default();
            if name == "dict" {
                let own = args.items.remove(0);
                change.own = match own.text() {
                    Some(path) => named(path).await?,
                    None => own,
                };
                change.items = args.items.pop();
                return Ok(Val::object(change));
            }
            if name == "__call__" {
                let path = args.items.remove(0).to_text();
                let (own, name) = path.rsplit_once('.').unwrap_or_default();
                change.own = named(own).await?;
                name.clone_into(&mut change.name);
            } else {
                change.own = args.items.remove(0);
                change.name = args.items.remove(0).to_text();
            }
            args.named
                .retain(|(name, _)| !matches!(name.as_str(), "autospec" | "create"));
            let place = args.named.iter().position(|(name, _)| name == "new");
            let new = place.map(|place| args.named.remove(place).1);
            let new = new.or_else(|| args.items.pop());
            change.new = new.unwrap_or_else(|| Val::object(Mock::new(args, false)));
            Ok(Val::object(change))
        })
    }
}

#[derive(Default)]
struct Change {
    own: Val,
    name: String,
    new: Val,
    items: Option<Val>,
    before: MonkeyPatch,
}

impl Change {
    async fn start(&self, world: &World) -> Result {
        if let Some(items) = &self.items {
            for item in world
                .items(&world.call(items, "items", Args::default()).await?)
                .await?
            {
                let mut args = Args::new([self.own.clone()]);
                args.items.extend(world.items(&item).await?);
                self.before.put_item(args, world).await?;
            }
            return Ok(self.own.clone());
        }
        field(&self.own, &self.name).await?;
        self.before.remember_field(&self.own, &self.name).await;
        put_field(&self.own, &self.name, self.new.clone()).await?;
        Ok(self.new.clone())
    }
}

impl Object for Change {
    fn class(&self) -> &'static str {
        "unittest.mock:_patch"
    }

    fn has(&self, name: &str) -> bool {
        matches!(name, "__enter__" | "__exit__" | "start" | "stop")
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__enter__" | "start" => self.start(world).await,
                "__exit__" | "stop" => {
                    self.before.undo().await;
                    Ok(false.into())
                }
                _ => Err(Error::new("test:NotInTheRunner", "patch as a decorator")),
            }
        })
    }
}

/// `caplog`, which is a handler of the root logger.
#[derive(Default)]
pub(crate) struct Caplog(Mutex<Vec<Val>>);

impl Caplog {
    pub(crate) async fn start(self: &Arc<Self>, world: &World) -> Result<()> {
        let root = world.look_up("logging:getLogger").await?;
        let root = world.call(&root, "__call__", Args::default()).await?;
        let own = Args::new([Val::Object(Arc::clone(self) as _)]);
        world.call(&root, "addHandler", own).await.map(drop)
    }

    pub(crate) async fn end(self: &Arc<Self>, world: &World) -> Result<()> {
        let root = world.look_up("logging:getLogger").await?;
        let root = world.call(&root, "__call__", Args::default()).await?;
        let own = Args::new([Val::Object(Arc::clone(self) as _)]);
        world.call(&root, "removeHandler", own).await.map(drop)
    }
}

impl Object for Caplog {
    fn class(&self) -> &'static str {
        "_pytest.logging:LogCaptureFixture"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "level" => Some(0.into()),
            "records" => Some(self.0.lock().unwrap().iter().cloned().collect()),
            "filters" => Some(Val::default()),
            _ => None,
        }
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            if !matches!(name, "text" | "messages") {
                return Ok(self.get(name));
            }
            let records = self.0.lock().unwrap().clone();
            let mut all = Vec::new();
            for record in records {
                all.push(world.call(&record, "getMessage", Args::default()).await?);
            }
            Ok(Some(if name == "text" {
                let all: Vec<String> = all.iter().map(Val::to_text).collect();
                all.join("\n").as_str().into()
            } else {
                all.into_iter().collect()
            }))
        })
    }

    fn has(&self, name: &str) -> bool {
        matches!(
            name,
            "handle" | "at_level" | "set_level" | "clear" | "acquire" | "release"
        )
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "handle" => self.0.lock().unwrap().push(args.items[0].clone()),
                "clear" => self.0.lock().unwrap().clear(),
                "at_level" | "set_level" => {
                    let logger = args.get(1, "logger").cloned();
                    let find = world.look_up("logging:getLogger").await?;
                    let logger = world.call(&find, "__call__", Args::new(logger)).await?;
                    let before = world.get(&logger, "level").await?;
                    let level = Args::new([args.items[0].clone()]);
                    world.call(&logger, "setLevel", level).await?;
                    return Ok(Val::object(Level(logger, before)));
                }
                _ => {}
            }
            Ok(Val::None)
        })
    }
}

/// `with caplog.at_level(...)`.
struct Level(Val, Val);

impl Object for Level {
    fn class(&self) -> &'static str {
        "_pytest.logging:level"
    }

    fn has(&self, name: &str) -> bool {
        matches!(name, "__enter__" | "__exit__")
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "__exit__" {
                world
                    .call(&self.0, "setLevel", Args::new([self.1.clone()]))
                    .await?;
            }
            Ok(false.into())
        })
    }
}
