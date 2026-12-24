//! Modules as values: `import x`, `vars(x)` and `sys.modules`.

use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use serde_json::{Map, Value};

use crate::{
    Args, Error, Key, Names, Native, Object, Result, Table, Val, World, types, value::lock,
    world::Form,
};

/// A module of Hermes. The store makes a name of it when somebody needs it.
pub(crate) struct Module {
    pub(crate) name: String,
    pub(crate) text: Map<String, Value>,
    pub(crate) names: Mutex<Table>,
}

impl Module {
    pub(crate) fn get(&self, name: &str, world: &World) -> Option<Val> {
        if let Some(value) = lock(&self.names).get(&Key::from(name)) {
            return Some(value.clone());
        }
        let value = world.read(self.text.get(name)?);
        lock(&self.names).insert(name.into(), value.clone());
        Some(value)
    }
}

/// A module as a value.
pub(crate) struct ModuleObject(pub(crate) Arc<Module>);

impl Object for ModuleObject {
    fn class(&self) -> &'static str {
        "builtins:module"
    }

    fn set(&self, name: &str, value: Val) -> bool {
        lock(&self.0.names).insert(name.into(), value);
        true
    }

    fn remove(&self, name: &str) -> bool {
        lock(&self.0.names).shift_remove(&Key::from(name)).is_some()
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            Ok(match self.0.get(name, world) {
                None if name == "__name__" => Some(self.0.name.as_str().into()),
                None if name == "__dict__" => Some(Val::object(ModuleNames(Val::Object(self)))),
                None if name == "__file__" => {
                    let name = format!("{}:__file__", self.0.name);
                    match (world.file_of(&self.0.name), world.python()) {
                        (Some(file), _) => Some(file.into()),
                        (None, Some(outside)) => {
                            Some(outside.ask(None, &name, None, Form::Value, world).await?)
                        }
                        (None, None) => None,
                    }
                }
                None if !name.starts_with("__") => {
                    let own = self.0.get("__getattr__", world);
                    let Some(own) = own.filter(|own| world.has_code(own)) else {
                        return Ok(None);
                    };
                    match world.call(&own, "__call__", Args::new([name.into()])).await {
                        Err(error) if error.class() == "builtins:AttributeError" => None,
                        value => Some(value?),
                    }
                }
                value => value,
            })
        })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match self.0.get(name, world) {
                Some(function) => world.call(&function, "__call__", args).await,
                None => world.common(&Val::Object(self), name, args).await,
            }
        })
    }
}

/// The dictionary with the names of a module (`globals()`, `vars(module)`).
struct ModuleNames(Val);

impl Object for ModuleNames {
    fn class(&self) -> &'static str {
        "builtins:dict"
    }

    fn has(&self, name: &str) -> bool {
        types::has(&Val::Dict(Arc::default()), name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let module = self.0.clone();
            let own = Val::Object(self);
            if let ("update", Some(Val::Dict(new))) = (name, args.items.first()) {
                let new = new.items().clone();
                for (key, value) in new {
                    world.set(&module, &key.0.to_text(), value).await?;
                }
                return Ok(Val::None);
            }
            let all = world.common(&own, name, args.clone());
            let Some(key) = args.items.first().and_then(Val::text) else {
                return all.await;
            };
            let value = async {
                if world.has(&module, key).await {
                    world.get(&module, key).await.map(Some)
                } else {
                    Ok(None)
                }
            };
            match name {
                "__getitem__" => value
                    .await?
                    .ok_or_else(|| Error::with_args("builtins:KeyError", vec![key.into()])),
                "get" => Ok(value
                    .await?
                    .or_else(|| args.items.get(1).cloned())
                    .unwrap_or_default()),
                "__contains__" => Ok(world.has(&module, key).await.into()),
                "__setitem__" => {
                    let value = args.items.get(1).cloned().unwrap_or_default();
                    world.set(&module, key, value).await?;
                    Ok(Val::None)
                }
                _ => all.await,
            }
        })
    }
}

/// A module of a library, or of a part of Hermes that is not the gateway.
pub(crate) struct Library(pub(crate) String);

impl Library {
    async fn find(&self, name: &str, world: &World) -> Result<Option<Val>> {
        let whole = format!("{}:{name}", self.0);
        if let Ok(value) = world.name(&whole) {
            return Ok(Some(value));
        }
        let part = format!("{}.{name}", self.0);
        let is_of_part = |known: &&&str| {
            let rest = known.strip_prefix(part.as_str());
            rest.is_some_and(|rest| rest.starts_with(['.', ':']))
        };
        if world.has_module(&part) || world.natives().any(|known| is_of_part(&known)) {
            return world.name(&part).map(Some);
        }
        match world.python() {
            Some(outside) => match outside.ask(None, &whole, None, Form::Value, world).await {
                Err(error) if error.class() == "builtins:AttributeError" => Ok(None),
                value => value.map(Some),
            },
            None => Ok(None),
        }
    }
}

impl Object for Library {
    fn class(&self) -> &'static str {
        "builtins:module"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "__name__").then(|| self.0.as_str().into())
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            match self.get(name) {
                Some(value) => Ok(Some(value)),
                None => self.find(name, world).await,
            }
        })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match self.find(name, world).await? {
                Some(function) => world.call(&function, "__call__", args).await,
                None => world.common(&Val::Object(self), name, args).await,
            }
        })
    }
}

/// `sys.modules`. All modules of the gateway count as loaded, because an untouched one has its first values. Python
/// knows which of the others are loaded.
struct Modules;

impl Object for Modules {
    fn class(&self) -> &'static str {
        "builtins:dict"
    }

    fn has(&self, name: &str) -> bool {
        types::has(&Val::Dict(Arc::default()), name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let module = async {
                let module = args.text(0, "key")?;
                if world.has_module(module) || world.has_library(module) {
                    return world.name(module);
                }
                let Some(outside) = world.python() else {
                    return Ok(Val::None);
                };
                let args = Args::new([module.into()]);
                let get = "sys:modules.get";
                outside
                    .ask(None, get, Some(args), Form::Object, world)
                    .await
            };
            match name {
                "get" => {
                    let module = module.await?;
                    let default = args.items.get(1).filter(|_| module.is_none()).cloned();
                    Ok(default.unwrap_or(module))
                }
                "__contains__" => Ok((!module.await?.is_none()).into()),
                "__getitem__" => {
                    let module = module.await?;
                    if module.is_none() {
                        return Err(Error::with_args("builtins:KeyError", args.items));
                    }
                    Ok(module)
                }
                _ => match world.python() {
                    Some(outside) => {
                        let path = format!("sys:modules.{name}");
                        let args = Some(args.clone());
                        outside.ask(None, &path, args, Form::Value, world).await
                    }
                    None => Err(Error::no_field(self.class(), name)),
                },
            }
        })
    }
}

pub(crate) const NAMES: Names = &[("sys:modules", Native::Value(|| Val::object(Modules)))];
