//! The store itself: all names of Hermes, and what a call does.

use std::{collections::HashMap, sync::Arc};

use futures_util::future::BoxFuture;

use crate::{Args, Error, Names, Native, Object, Result, Val, task};

/// All live objects of one gateway. A clone is the same store.
#[derive(Clone)]
pub struct World(Arc<Inner>);

struct Inner {
    natives: HashMap<&'static str, &'static Native>,
}

impl World {
    pub fn new(names: impl IntoIterator<Item = Names>) -> Self {
        let natives = names
            .into_iter()
            .flatten()
            .map(|(name, native)| (*name, native));
        Self(Arc::new(Inner {
            natives: natives.collect(),
        }))
    }

    /// What an `async` function gives before somebody waits for it: work that did not start yet.
    pub fn later(&self, work: impl Future<Output = Result> + Send + 'static) -> Val {
        task::Coroutine::of(work)
    }

    /// Starts work in the background, as `asyncio.create_task` does. The value is the task.
    pub fn start(&self, work: impl Future<Output = Result> + Send + 'static) -> Val {
        task::Task::start(self, work)
    }

    /// `await value`. A value that is no work of an `async` function comes back as it is.
    pub async fn wait(&self, value: Val) -> Result {
        task::wait(value).await
    }

    /// Calls a function that Hermes gave, for example the one for a new message, and waits for its work.
    pub async fn run(&self, function: &Val, args: Args) -> Result {
        self.wait(self.call(function, "__call__", args).await?)
            .await
    }

    /// `object.name(...)`. The value of an `async` function is its work, see [`World::later`].
    ///
    /// A method of a library can also be a name of its list, such as `pathlib:Path.exists`. It gets the object as its
    /// first argument. A method that the object has itself ([`Object::has`]) comes first.
    pub async fn call(&self, object: &Val, name: &str, mut args: Args) -> Result {
        if let Val::Object(own) = object
            && own.has(name)
        {
            return Arc::clone(own).call(name, args, self).await;
        }
        if let Some(Native::Function(method)) = self.find(object.class(), name) {
            args.items.insert(0, object.clone());
            return method(args, self).await;
        }
        match object {
            Val::Object(object) => Arc::clone(object).call(name, args, self).await,
            _ => Err(Error::no_field(object.class(), name)),
        }
    }

    /// `hasattr(object, name)`.
    pub fn has(&self, object: &Val, name: &str) -> bool {
        let own = match object {
            Val::Object(own) => own.has(name) || own.get(name).is_some(),
            _ => false,
        };
        own || self.find(object.class(), name).is_some()
    }

    /// A method or a field of a class, or of a class that it comes from.
    fn find(&self, class: &str, name: &str) -> Option<&'static Native> {
        let own = self.0.natives.get(format!("{class}.{name}").as_str());
        if let Some(own) = own {
            return Some(own);
        }
        let Some(Native::Class { bases, .. }) = self.0.natives.get(class) else {
            return None;
        };
        bases.iter().find_map(|base| self.find(base, name))
    }

    /// `object.name`: a field of the object, or one that a library works out ([`Native::Field`]).
    pub fn get(&self, object: &Val, name: &str) -> Result {
        let own = match object {
            Val::Object(own) => own.get(name),
            _ => None,
        };
        if let Some(value) = own {
            return Ok(value);
        }
        match self.find(object.class(), name) {
            Some(Native::Field(read)) => read(object, self),
            _ => Err(Error::no_field(object.class(), name)),
        }
    }

    /// The value of a name of a module, such as `gateway.config:Platform.SLACK`.
    pub fn name(&self, name: &str) -> Result {
        match self.0.natives.get(name) {
            Some(Native::Value(make)) => Ok(make()),
            Some(_) => Ok(Val::object(Name(name.to_owned()))),
            None => Err(Error::new(
                "builtins:AttributeError",
                format!("there is no {name}"),
            )),
        }
    }

    /// `isinstance(value, class)`, for a class such as `discord:Thread`.
    pub fn is_a(&self, value: &Val, class: &str) -> bool {
        self.comes_from(value.class(), class)
    }

    /// `issubclass(class, base)`.
    pub fn comes_from(&self, class: &str, base: &str) -> bool {
        class == base
            || base == "builtins:object"
            || match self.0.natives.get(class) {
                Some(Native::Class { bases, .. } | Native::Error(bases)) => {
                    bases.iter().any(|class| self.comes_from(class, base))
                }
                _ => false,
            }
    }
}

/// A function or a class of a library.
struct Name(String);

impl Object for Name {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match world.0.natives.get(self.0.as_str()) {
                Some(Native::Function(make) | Native::Class { make, .. }) if name == "__call__" => {
                    make(args, world).await
                }
                Some(Native::Error(_)) if name == "__call__" => {
                    Ok(Error::with_args(&self.0, args.items).into())
                }
                _ => Err(Error::no_field(&self.0, name)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::value::lock;

    /// The example for a library: a bot with a field, an `async` method and a function for each new message.
    struct Bot {
        token: String,
        listener: Mutex<Val>,
    }

    impl Object for Bot {
        fn class(&self) -> &'static str {
            "small:Bot"
        }

        fn get(&self, name: &str) -> Option<Val> {
            (name == "token").then(|| self.token.as_str().into())
        }

        fn has(&self, name: &str) -> bool {
            ["send_message", "on_message"].contains(&name)
        }

        fn call<'a>(
            self: Arc<Self>,
            name: &'a str,
            args: Args,
            world: &'a World,
        ) -> BoxFuture<'a, Result> {
            Box::pin(async move {
                match name {
                    "send_message" => {
                        let text = args.text(1, "text")?.to_owned();
                        // The real one sends it here with the client.
                        Ok(world.later(async move { Ok([("sent", text)].into_iter().collect()) }))
                    }
                    "on_message" => {
                        *lock(&self.listener) = args.need(0, "listener")?.clone();
                        Ok(Val::None)
                    }
                    _ => Err(Error::no_field(self.class(), name)),
                }
            })
        }
    }

    const NAMES: Names = &[
        (
            "small:Bot",
            Native::Class {
                bases: &["small:Client"],
                make: |args, _| {
                    Box::pin(async move {
                        let token = args.text(0, "token")?.to_owned();
                        let listener = Mutex::default();
                        Ok(Val::object(Bot { token, listener }))
                    })
                },
            },
        ),
        (
            "small:Client",
            Native::Class {
                bases: &[],
                make: |_, _| Box::pin(async { Ok(Val::None) }),
            },
        ),
        ("small.error:Late", Native::Error(&["small.error:Refused"])),
        (
            "small.error:Refused",
            Native::Error(&["builtins:Exception"]),
        ),
    ];

    #[tokio::test]
    async fn a_rust_type_is_an_object_of_hermes() {
        let world = World::new([NAMES]);
        let class = world.name("small:Bot").unwrap();
        let bot = world
            .run(&class, Args::default().with("token", "t"))
            .await
            .unwrap();
        assert!(world.is_a(&bot, "small:Client"));
        let work = world
            .call(&bot, "send_message", Args::new([Val::None, "hi".into()]))
            .await;
        let sent = world.wait(work.unwrap()).await.unwrap();
        assert_eq!(sent.to_json().unwrap()["sent"], "hi");
        let late = world.name("small.error:Late").unwrap();
        let late = world.run(&late, Args::new(["no".into()])).await.unwrap();
        assert!(world.is_a(&late, "small.error:Refused"));
        assert_eq!(late.to_text(), "no");
    }
}
