//! Classes of a piece, with the parts that the tests of Hermes use.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use ferrmes_objects::{Args, Error, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;

use super::{Function, Scope, block, eval, lines};

/// A class. Its scope has the methods and the values.
struct Class {
    name: String,
    module: String,
    bases: Vec<Arc<Self>>,
    names: Arc<Scope>,
}

/// `property(f)`, `staticmethod(f)` and `classmethod(f)`.
struct Wrapped {
    kind: String,
    function: Val,
}

impl Object for Wrapped {
    fn class(&self) -> &'static str {
        "builtins:object"
    }
}

/// `class Name(Base): ...`. A class of errors without a body is its base.
pub(super) async fn make(tree: &Value, scope: &Arc<Scope>) -> Result {
    let mut bases = Vec::new();
    for base in lines(&tree["bases"]) {
        let base = eval(base, scope).await?;
        if let Some(own) = base.as_object::<Class>() {
            bases.push(own);
            continue;
        }
        let name = super::WORLD.name_of(&base).unwrap_or_else(|| base.repr());
        if super::WORLD.comes_from(&name, "builtins:BaseException") {
            return Ok(base);
        }
        if name != "builtins:object" {
            let text = format!("the runner has no class of {name}");
            return Err(Error::new("test:NotInTheRunner", text));
        }
    }
    let names = Scope::new(Some(Arc::clone(scope)));
    for line in lines(&tree["body"]) {
        let kind = ["property", "staticmethod", "classmethod"]
            .into_iter()
            .find(|kind| {
                lines(&line["decorator_list"])
                    .iter()
                    .any(|one| one["id"] == *kind)
            });
        let Some(kind) = kind else {
            block(std::slice::from_ref(line), &names).await?;
            continue;
        };
        let function = super::make_function(line, &names).await?;
        let kind = kind.to_owned();
        let name = line["name"].as_str().unwrap();
        names.put(name, Val::object(Wrapped { kind, function }));
    }
    Ok(Val::object(Class {
        name: tree["name"].as_str().unwrap().to_owned(),
        module: "test".to_owned(),
        bases,
        names,
    }))
}

impl Class {
    fn find(&self, name: &str) -> Option<Val> {
        let own = self.names.names.lock().unwrap().get(name).cloned();
        own.or_else(|| self.bases.iter().find_map(|base| base.find(name)))
    }

    /// A name of the class, for the class itself or for one of its objects.
    async fn field(
        self: &Arc<Self>,
        name: &str,
        own: Option<Val>,
        world: &World,
    ) -> Result<Option<Val>> {
        let Some(value) = self.find(name) else {
            return Ok(None);
        };
        if let Some(wrapped) = value.as_object::<Wrapped>() {
            let function = wrapped.function.clone();
            return Ok(Some(match (wrapped.kind.as_str(), own) {
                ("staticmethod", _) => function,
                ("property", Some(own)) => {
                    world.call(&function, "__call__", Args::new([own])).await?
                }
                ("classmethod", _) => {
                    let own = Val::Object(Arc::clone(self) as _);
                    Val::object(Bound { own, function })
                }
                _ => value,
            }));
        }
        Ok(Some(match own {
            Some(own) if value.as_object::<Function>().is_some() => Val::object(Bound {
                own,
                function: value,
            }),
            _ => value,
        }))
    }
}

impl Object for Class {
    fn class(&self) -> &'static str {
        "builtins:type"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "__name__" | "__qualname__" => Some(self.name.as_str().into()),
            "__module__" => Some(self.module.as_str().into()),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.names.put(name, value);
        true
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            match self.get(name) {
                Some(value) => Ok(Some(value)),
                None => self.field(name, None, world).await,
            }
        })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                let function = self.field(name, None, world).await?;
                let function = function.ok_or_else(|| Error::no_field(&self.name, name))?;
                return world.call(&function, "__call__", args).await;
            }
            let start = self.find("__init__");
            let own = Val::object(Instance {
                class: self,
                fields: Mutex::default(),
            });
            if let Some(start) = start {
                args.items.insert(0, own.clone());
                world.call(&start, "__call__", args).await?;
            }
            Ok(own)
        })
    }
}

struct Instance {
    class: Arc<Class>,
    fields: Mutex<HashMap<String, Val>>,
}

impl Object for Instance {
    fn class(&self) -> &str {
        &self.class.name
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "__class__" => Some(Val::Object(Arc::clone(&self.class) as _)),
            "__dict__" => {
                let fields = self.fields.lock().unwrap();
                let all = fields.iter();
                Some(
                    all.map(|(name, value)| (name.clone(), value.clone()))
                        .collect(),
                )
            }
            _ => self.fields.lock().unwrap().get(name).cloned(),
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.fields.lock().unwrap().insert(name.to_owned(), value);
        true
    }

    fn remove(&self, name: &str) -> bool {
        self.fields.lock().unwrap().remove(name).is_some()
    }

    fn has(&self, name: &str) -> bool {
        self.class.find(name).is_some()
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            if let Some(value) = self.get(name) {
                return Ok(Some(value));
            }
            let own = Val::Object(Arc::clone(&self) as _);
            if let Some(value) = self.class.field(name, Some(own.clone()), world).await? {
                return Ok(Some(value));
            }
            let Some(other) = self
                .class
                .find("__getattr__")
                .filter(|_| !name.starts_with("__"))
            else {
                return Ok(None);
            };
            let args = Args::new([own, name.into()]);
            world.call(&other, "__call__", args).await.map(Some)
        })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match Arc::clone(&self).look(name, world).await? {
                Some(function) => world.call(&function, "__call__", args).await,
                None => Err(Error::no_field(&self.class.name, name)),
            }
        })
    }
}

/// A method with its object.
struct Bound {
    own: Val,
    function: Val,
}

impl Object for Bound {
    fn class(&self) -> &'static str {
        "types:MethodType"
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            args.items.insert(0, self.own.clone());
            world.call(&self.function, "__call__", args).await
        })
    }
}
