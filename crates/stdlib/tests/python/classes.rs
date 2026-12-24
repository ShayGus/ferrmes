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
    /// The class of Hermes that it comes from.
    of_hermes: Option<String>,
    names: Arc<Scope>,
}

/// Classes that give nothing to the ones that come from them, or only a form.
const EMPTY: &[&str] = &[
    "builtins:object",
    "os:PathLike",
    "typing:Protocol",
    "typing:Generic",
];

/// `property(f)`, `staticmethod(f)` and `classmethod(f)`.
struct Wrapped {
    kind: String,
    function: Val,
    /// `@name.setter`.
    setter: Option<Val>,
}

impl Object for Wrapped {
    fn class(&self) -> &'static str {
        "builtins:object"
    }
}

/// `class Name(Base): ...`. A class of errors without a body is its base.
pub(super) async fn make(tree: &Value, scope: &Arc<Scope>) -> Result {
    let (mut bases, mut of_hermes) = (Vec::new(), None);
    for base in lines(&tree["bases"]) {
        // `PathLike[str]` is `PathLike` here.
        let base = match &base["_"] {
            kind if kind == "Subscript" => &base["value"],
            _ => base,
        };
        let base = eval(base, scope).await?;
        if let Some(own) = base.as_object::<Class>() {
            bases.push(own);
            continue;
        }
        let name = super::WORLD.name_of(&base).unwrap_or_else(|| base.repr());
        if super::WORLD.comes_from(&name, "builtins:BaseException") {
            return Ok(base);
        }
        if super::is_class_of_hermes(&name) || name == "datetime:datetime" {
            of_hermes = Some(name);
        } else if !EMPTY.contains(&name.as_str()) {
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
        let is_setter = |one: &Value| one["attr"] == "setter";
        if let Some(name) = line["name"].as_str()
            && lines(&line["decorator_list"]).iter().any(is_setter)
        {
            let function = super::make_function(line, &names).await?;
            let own = names.get(name);
            if let Some(own) = own.and_then(|own| own.as_object::<Wrapped>()) {
                let wrapped = Wrapped {
                    kind: own.kind.clone(),
                    function: own.function.clone(),
                    setter: Some(function),
                };
                names.put(name, Val::object(wrapped));
            }
            continue;
        }
        let Some(kind) = kind else {
            block(std::slice::from_ref(line), &names).await?;
            continue;
        };
        let function = super::make_function(line, &names).await?;
        let kind = kind.to_owned();
        let name = line["name"].as_str().unwrap();
        names.put(
            name,
            Val::object(Wrapped {
                kind,
                function,
                setter: None,
            }),
        );
    }
    let own = Val::object(Class {
        name: tree["name"].as_str().unwrap().to_owned(),
        module: "test".to_owned(),
        bases,
        of_hermes,
        names: Arc::clone(&names),
    });
    // For `super()`.
    names.put(OWN, own.clone());
    Ok(own)
}

/// `type(name, bases, names)`.
pub(super) fn of_parts(name: &str, names: &Val) -> Val {
    let own = Scope::new(None);
    if let Val::Dict(names) = names {
        for (name, value) in names.items().iter() {
            own.put(&name.0.to_text(), value.clone());
        }
    }
    Val::object(Class {
        name: name.to_owned(),
        module: "test".to_owned(),
        bases: Vec::new(),
        of_hermes: None,
        names: own,
    })
}

/// The name of the class in the scope of its methods.
const OWN: &str = "__class__";

/// `super()` in a method: the names of the classes that the class of the method comes from.
pub(super) fn above(scope: &Scope) -> Option<Val> {
    let class = scope.get(OWN)?.as_object::<Class>()?;
    let own = scope.get("self").or_else(|| scope.get("cls"))?;
    Some(Val::object(Above { class, own }))
}

struct Above {
    class: Arc<Class>,
    own: Val,
}

impl Object for Above {
    fn class(&self) -> &'static str {
        "builtins:super"
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move { self.class.above(name, Some(self.own.clone()), world).await })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match self
                .class
                .above(name, Some(self.own.clone()), world)
                .await?
            {
                Some(function) => world.call(&function, "__call__", args).await,
                None if name == "__init__" => Ok(Val::None),
                None => Err(Error::no_field("builtins:super", name)),
            }
        })
    }
}

/// `own.name = value`, when the class of the object has a function for it.
pub(super) async fn set(own: &Val, name: &str, value: &Val, world: &World) -> Option<Result> {
    let object = own.as_object::<Instance>()?;
    let wrapped = object.class.find(name)?.as_object::<Wrapped>()?;
    let args = Args::new([own.clone(), value.clone()]);
    Some(world.call(wrapped.setter.as_ref()?, "__call__", args).await)
}

impl Class {
    fn find(&self, name: &str) -> Option<Val> {
        let own = self.names.names.lock().unwrap().get(name).cloned();
        own.or_else(|| self.bases.iter().find_map(|base| base.find(name)))
    }

    /// The same as [`Self::field`], for the classes that this one comes from.
    fn above<'a>(
        self: &'a Arc<Self>,
        name: &'a str,
        own: Option<Val>,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            for base in &self.bases {
                if let Some(value) = base.field(name, own.clone(), world).await? {
                    return Ok(Some(value));
                }
            }
            let Some(base) = &self.of_hermes else {
                return Ok(None);
            };
            let Ok(function) = world.look_up(&format!("{base}.{name}")).await else {
                return Ok(None);
            };
            let is_method = world.has(&function, "__call__").await;
            Ok(Some(match own.filter(|_| is_method) {
                Some(own) => Val::object(Bound { own, function }),
                None => function,
            }))
        })
    }

    /// A name of the class, for the class itself or for one of its objects.
    async fn field(
        self: &Arc<Self>,
        name: &str,
        own: Option<Val>,
        world: &World,
    ) -> Result<Option<Val>> {
        let names = self.names.names.lock().unwrap().get(name).cloned();
        let Some(value) = names else {
            return self.above(name, own, world).await;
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
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                let function = self.field(name, None, world).await?;
                let function = function.ok_or_else(|| Error::no_field(&self.name, name))?;
                return world.call(&function, "__call__", args).await;
            }
            let class = Arc::clone(&self);
            let own = Val::object(Instance {
                class: self,
                fields: Mutex::default(),
            });
            if let Some(start) = class.field("__init__", Some(own.clone()), world).await? {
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
