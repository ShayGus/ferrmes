//! What the tests of Hermes take from pytest.

use std::sync::{Arc, Mutex};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use ferrmes_stdlib::{environ, sys};
use futures_util::future::BoxFuture;

use crate::run::{Named, WORLD, field, put_field};

pub(crate) const NAMES: Names = &[
    (
        "pytest:raises",
        Native::Function(|args, _| {
            Box::pin(async move {
                Ok(Val::object(Raises {
                    class: args.items.first().cloned().unwrap_or_default(),
                    rule: args.get(9, "match").cloned(),
                    error: Mutex::default(),
                }))
            })
        }),
    ),
    (
        "pytest:fail",
        Native::Function(|args, _| Box::pin(async move { Err(outcome("Failed", &args)) })),
    ),
    (
        "pytest:skip",
        Native::Function(|args, _| Box::pin(async move { Err(outcome("Skipped", &args)) })),
    ),
    (
        "pytest:param",
        Native::Function(|args, _| Box::pin(async move { Ok(Val::object(Param(args.items))) })),
    ),
    // Each test has its own folders and variables, so a module needs no new start.
    (
        "importlib:reload",
        Native::Function(|args, _| Box::pin(async move { args.need(0, "module").cloned() })),
    ),
    ("pytest:mark", Native::Value(|| Val::object(Mark))),
    (
        "pytest:MonkeyPatch.context",
        Native::Function(|_, _| Box::pin(async { Ok(Val::object(MonkeyPatch::default())) })),
    ),
    (
        "_pytest.outcomes:Failed",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "_pytest.outcomes:Skipped",
        Native::Error(&["builtins:Exception"]),
    ),
];

fn outcome(kind: &str, args: &Args) -> Error {
    let text = args.items.first().map(Val::to_text).unwrap_or_default();
    Error::new(&format!("_pytest.outcomes:{kind}"), text)
}

/// `pytest.param(...)`.
pub(crate) struct Param(pub(crate) Vec<Val>);

impl Object for Param {
    fn class(&self) -> &'static str {
        "builtins:object"
    }
}

/// `pytest.mark`, which only the file as a whole uses.
struct Mark;

impl Object for Mark {
    fn class(&self) -> &'static str {
        "builtins:object"
    }

    fn get(&self, _: &str) -> Option<Val> {
        Some(Val::object(Self))
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move { Ok(Val::Object(self)) })
    }
}

/// `with pytest.raises(Class, match=...) as found`.
struct Raises {
    class: Val,
    rule: Option<Val>,
    error: Mutex<Option<Error>>,
}

impl Object for Raises {
    fn class(&self) -> &'static str {
        "_pytest._code:ExceptionInfo"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let error = self.error.lock().unwrap().clone()?;
        match name {
            "value" => Some(error.into()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        matches!(name, "__enter__" | "__exit__" | "match")
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "__enter__" {
                return Ok(Val::Object(self));
            }
            if name == "match" {
                let error = self.error.lock().unwrap().clone().unwrap();
                let rule = args.items.first().cloned().unwrap_or_default();
                return fits(&rule, &error, world).await.map(|()| true.into());
            }
            let error = args.items.get(1).and_then(Error::of);
            let Some(error) = error else {
                return Err(Error::new("_pytest.outcomes:Failed", "DID NOT RAISE"));
            };
            let value: Val = error.clone().into();
            if !world.is_instance(&value, &self.class).await? {
                return Ok(false.into());
            }
            if let Some(rule) = &self.rule {
                fits(rule, &error, world).await?;
            }
            *self.error.lock().unwrap() = Some(error);
            Ok(true.into())
        })
    }
}

async fn fits(rule: &Val, error: &Error, world: &World) -> Result<()> {
    let search = world.look_up("re:search").await?;
    let text = world.text(&error.clone().into()).await?;
    let args = Args::new([rule.clone(), text.as_str().into()]);
    if world.call(&search, "__call__", args).await?.is_none() {
        let text = format!("{} does not match {}", text, rule.to_text());
        return Err(Error::new("builtins:AssertionError", text));
    }
    Ok(())
}

/// `request`.
pub(crate) struct Request {
    pub(crate) marks: Vec<String>,
    pub(crate) param: Val,
}

impl Object for Request {
    fn class(&self) -> &'static str {
        "_pytest.fixtures:FixtureRequest"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "param" => Some(self.param.clone()),
            "node" => Some(Val::object(Self {
                marks: self.marks.clone(),
                param: Val::None,
            })),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "get_closest_marker"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let name = args.text(0, "name")?;
            let is_there = self.marks.iter().any(|mark| mark == name);
            Ok(if is_there { true.into() } else { Val::None })
        })
    }
}

enum Before {
    Field(Val, String, Option<Val>),
    Item(Val, Val, Option<Val>),
    /// A name of a module of the Python program.
    Python(Val, String, Val),
    Variable(String, Option<String>),
    Folder(std::path::PathBuf),
}

#[derive(Default)]
pub(crate) struct MonkeyPatch(Mutex<Vec<Before>>);

impl MonkeyPatch {
    fn remember(&self, before: Before) {
        self.0.lock().unwrap().push(before);
    }

    pub(crate) async fn undo(&self) {
        let all = std::mem::take(&mut *self.0.lock().unwrap());
        for before in all.into_iter().rev() {
            match before {
                Before::Field(own, name, Some(value)) => {
                    put_field(&own, &name, value).await.unwrap_or_default()
                }
                Before::Field(own, name, None) => {
                    let args = Args::new([name.as_str().into()]);
                    WORLD.call(&own, "__delattr__", args).await.ok();
                }
                Before::Item(own, key, value) => {
                    let (name, more) = if value.is_some() {
                        ("__setitem__", value)
                    } else {
                        ("__delitem__", None)
                    };
                    let args = Args::new([key].into_iter().chain(more));
                    WORLD.call(&own, name, args).await.ok();
                }
                Before::Python(own, name, value) => {
                    set_in_python(&own, &name, value).await.ok();
                }
                Before::Variable(name, value) => environ::set(&name, value.as_deref()),
                Before::Folder(folder) => std::env::set_current_dir(folder).unwrap(),
            }
        }
    }

    pub(crate) async fn remember_field(&self, own: &Val, name: &str) {
        let before = field(own, name).await.ok();
        self.remember(Before::Field(own.clone(), name.to_owned(), before));
    }

    /// `own.name = value`. The Python program gets the value too, as it does some functions of the timed jobs, and they
    /// read the names of its own modules.
    pub(crate) async fn put_field(&self, own: &Val, name: &str, value: Val) -> Result<()> {
        self.remember_field(own, name).await;
        put_field(own, name, value.clone()).await?;
        let own = own.as_object::<Named>().map(|own| own.name.clone());
        if let Some(module) = own.filter(|own| is_in_both(own)) {
            let import = WORLD.name("importlib:import_module")?;
            let module = in_python([import, module.into()]).await?;
            let get = WORLD.name("builtins:getattr")?;
            if let Ok(before) = in_python([get, module.clone(), name.into()]).await {
                set_in_python(&module, name, value).await?;
                self.remember(Before::Python(module, name.to_owned(), before));
            }
        }
        Ok(())
    }

    /// `setitem(own, key, value)`, or `delitem` without a value.
    pub(crate) async fn put_item(&self, args: Args, world: &World) -> Result<()> {
        let (mut own, key) = (args.items[0].clone(), args.items[1].clone());
        // Only Python can put a module into `sys.modules`.
        if is_modules(&own, world) {
            let import = world.name("importlib:import_module")?;
            let python = in_python([import, "sys".into()]).await?;
            own = world.get(&python, "modules").await?;
        }
        let get = Args::new([key.clone()]);
        let before = world.call(&own, "__getitem__", get).await.ok();
        self.remember(Before::Item(own.clone(), key.clone(), before));
        let more = args.items.get(2).cloned();
        let name = if more.is_some() {
            "__setitem__"
        } else {
            "__delitem__"
        };
        let args = Args::new([key].into_iter().chain(more));
        world.call(&own, name, args).await.map(drop)
    }

    /// `setattr(own, name, value)` or `setattr("module.name", value)`.
    async fn put(&self, args: &Args) -> Result<()> {
        let mut items = args.items.clone();
        if let Some(path) = items.first().and_then(Val::text).map(str::to_owned) {
            let (own, name) = path.rsplit_once('.').unwrap_or_default();
            let own = named(own).await?;
            items.splice(0..1, [own, name.into()]);
        }
        let own = items[0].clone();
        let name = items[1].to_text();
        let value = args
            .get(2, "value")
            .cloned()
            .or_else(|| items.get(2).cloned())
            .unwrap_or_default();
        if own
            .as_object::<Named>()
            .is_some_and(|own| own.name == "pathlib:Path")
            && name == "home"
        {
            let home = WORLD
                .call(&value, "__call__", Args::default())
                .await?
                .to_text();
            self.remember(Before::Variable("HOME".to_owned(), environ::get("HOME")));
            environ::set("HOME", Some(&home));
            return Ok(());
        }
        self.put_field(&own, &name, value).await
    }
}

/// Whether the store and the Python program each have this module.
fn is_in_both(name: &str) -> bool {
    let first = name.split('.').next().unwrap_or_default();
    !name.contains(':')
        && ["agent", "cron", "hermes_cli"].contains(&first)
        && !crate::is_left_out(name)
}

/// The Python program calls the first value with the others.
async fn in_python<const N: usize>(items: [Val; N]) -> Result {
    let call = WORLD.look_up("_operator:call").await?;
    WORLD.call(&call, "__call__", Args::new(items)).await
}

async fn set_in_python(own: &Val, name: &str, value: Val) -> Result<()> {
    let set = WORLD.name("builtins:setattr")?;
    in_python([set, own.clone(), name.into(), value])
        .await
        .map(drop)
}

/// Whether this is the `sys.modules` of the store.
fn is_modules(value: &Val, world: &World) -> bool {
    let modules = world.name("sys:modules");
    match (value, modules) {
        (Val::Object(value), Ok(Val::Object(modules))) => Arc::ptr_eq(value, &modules),
        _ => false,
    }
}

/// The module or the class with this name.
pub(crate) async fn named(path: &str) -> Result {
    let mut parts = path.split('.');
    let first = parts.next().unwrap_or_default();
    let mut value = Val::object(Named::module(first));
    for part in parts {
        value = field(&value, part).await?;
    }
    Ok(value)
}

impl Object for MonkeyPatch {
    fn class(&self) -> &'static str {
        "_pytest.monkeypatch:MonkeyPatch"
    }

    fn has(&self, name: &str) -> bool {
        !name.starts_with("__") || ["__enter__", "__exit__"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "setattr" => self.put(&args).await?,
                "delattr" => {
                    let own = args.items[0].clone();
                    let name = args.items[1].to_text();
                    self.remember_field(&own, &name).await;
                    world
                        .call(&own, "__delattr__", Args::new([name.as_str().into()]))
                        .await?;
                }
                "setenv" | "delenv" => {
                    let variable = args.text(0, "name")?;
                    self.remember(Before::Variable(
                        variable.to_owned(),
                        environ::get(variable),
                    ));
                    let value = args.get(1, "value").filter(|_| name == "setenv");
                    environ::set(variable, value.map(Val::to_text).as_deref());
                }
                "setitem" | "delitem" => self.put_item(args, world).await?,
                "chdir" => {
                    self.remember(Before::Folder(std::env::current_dir().unwrap()));
                    std::env::set_current_dir(world.text(&args.items[0]).await?).unwrap();
                }
                "undo" | "__exit__" => self.undo().await,
                "context" => return Ok(Val::object(Self::default())),
                "__enter__" => return Ok(Val::Object(self)),
                "syspath_prepend" => {}
                _ => return Err(Error::no_field(self.class(), name)),
            }
            Ok(Val::None)
        })
    }
}

/// `capsys`: what the test printed.
pub(crate) struct Output([Val; 2]);

impl Output {
    pub(crate) async fn start(world: &World) -> Self {
        let mut both = Vec::new();
        for name in ["stdout", "stderr"] {
            let class = world.look_up("io:StringIO").await.unwrap();
            let text = world
                .call(&class, "__call__", Args::default())
                .await
                .unwrap();
            sys::set(name, text.clone());
            both.push(text);
        }
        Self(both.try_into().unwrap_or_default())
    }

    pub(crate) fn end() {}
}

impl Object for Output {
    fn class(&self) -> &'static str {
        "_pytest.capture:CaptureFixture"
    }

    fn has(&self, name: &str) -> bool {
        name == "readouterr"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, _: Args, world: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let mut both = Args::default();
            for (name, text) in ["out", "err"].into_iter().zip(&self.0) {
                let all = world.call(text, "getvalue", Args::default()).await?;
                both.named.push((name.to_owned(), all));
                world.call(text, "seek", Args::new([0.into()])).await?;
                world.call(text, "truncate", Args::new([0.into()])).await?;
            }
            let class = world.look_up("types:SimpleNamespace").await?;
            world.call(&class, "__call__", both).await
        })
    }
}
