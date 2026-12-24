//! `weakref`. An object of the store goes away with its last user, as in Python, so a weak pointer of Rust is a weak
//! reference.
//!
//! The dictionaries and the set look at one thing after the other: the ones of the gateway have a few things. (The
//! crate `weak-table` compares places only, and it does not keep the order.)

use std::sync::{
    Weak,
    atomic::{AtomicBool, Ordering},
};

use ferrmes_objects::Set;
use futures_util::future::BoxFuture;
use tokio::runtime::Handle;

use crate::{arguments::class_name, forms::place, iterate::over, prelude::*};

const REFERENCE: &str = "weakref:ReferenceType";
const FINALIZE: &str = "weakref:finalize";
/// The field of an object that ends with it.
const AT_END: &str = "__weakref_finalize__";

/// A thing that does not live longer because of this.
#[derive(Clone)]
enum Held {
    Object(Weak<dyn Object>),
    Set(Weak<Set>),
    /// The store makes a new object each time that somebody names a class or a function. They never go away.
    Forever(Val),
}

impl Held {
    fn of(value: &Val) -> Result<Self> {
        Ok(match value {
            Val::Object(object)
                if ["builtins:function", "builtins:type"].contains(&object.class()) =>
            {
                Self::Forever(value.clone())
            }
            Val::Object(object) => Self::Object(Arc::downgrade(object)),
            Val::Set(set) => Self::Set(Arc::downgrade(set)),
            value => {
                let class = class_name(value);
                return Err(type_error(format!(
                    "cannot create weak reference to '{class}' object"
                )));
            }
        })
    }

    fn value(&self) -> Option<Val> {
        match self {
            Self::Object(object) => object.upgrade().map(Val::Object),
            Self::Set(set) => set.upgrade().map(Val::Set),
            Self::Forever(value) => Some(value.clone()),
        }
    }

    fn is_alive(&self) -> bool {
        match self {
            Self::Object(object) => object.strong_count() > 0,
            Self::Set(set) => set.strong_count() > 0,
            Self::Forever(_) => true,
        }
    }
}

/// `weakref.ref(thing)`.
struct Reference(Held);

impl Object for Reference {
    fn class(&self) -> &'static str {
        REFERENCE
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__call__" => Ok(self.0.value().unwrap_or_default()),
                _ => Err(Error::no_field(REFERENCE, name)),
            }
        })
    }

    /// Two references to equal things are equal, as long as the things are there.
    fn key(&self) -> Option<Val> {
        Some(Val::tuple([REFERENCE.into(), self.0.value()?]))
    }
}

async fn reference(args: Args, world: &World) -> Result {
    let thing = args.items.first().cloned().unwrap_or_default();
    let own: Arc<dyn Object> = Arc::new(Reference(Held::of(&thing)?));
    let own = Val::Object(own);
    if let Some(callback) = args.get(1, "callback") {
        finalize(
            &thing,
            callback.clone(),
            Args::new([own.clone()]),
            false,
            world,
        )?;
    }
    Ok(own)
}

/// `weakref.finalize(thing, function, ...)`: it calls the function when the thing goes away.
struct Finalize {
    thing: Held,
    work: Mutex<Option<(Val, Args)>>,
    /// Whether the function also runs at the end of the program.
    is_at_exit: AtomicBool,
}

impl Object for Finalize {
    fn class(&self) -> &'static str {
        FINALIZE
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "alive" => Some(lock(&self.work).is_some().into()),
            "atexit" => Some(self.is_at_exit.load(Ordering::Relaxed).into()),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        if name == "atexit" {
            self.is_at_exit.store(value.is_true(), Ordering::Relaxed);
        }
        name == "atexit"
    }

    fn has(&self, name: &str) -> bool {
        ["__call__", "detach", "peek"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "__call__" {
                return self.run(world).await;
            }
            let mut work = lock(&self.work);
            let known = if name == "peek" {
                work.clone()
            } else {
                work.take()
            };
            drop(work);
            let (Some(thing), Some((function, args))) = (self.thing.value(), known) else {
                return Ok(Val::None);
            };
            let named = args.named.into_iter().collect();
            Ok(Val::tuple([thing, function, Val::tuple(args.items), named]))
        })
    }
}

impl Finalize {
    async fn run(&self, world: &World) -> Result {
        let work = lock(&self.work).take();
        match work {
            Some((function, args)) => world.call(&function, "__call__", args).await,
            None => Ok(Val::None),
        }
    }
}

/// The part of a thing that sees its end. A thing can have several.
struct AtEnd {
    finalize: Arc<Finalize>,
    /// The one before.
    _other: Val,
    world: World,
}

impl Object for AtEnd {
    fn class(&self) -> &'static str {
        FINALIZE
    }
}

impl Drop for AtEnd {
    fn drop(&mut self) {
        let (finalize, world) = (Arc::clone(&self.finalize), self.world.clone());
        if lock(&finalize.work).is_none() {
            return;
        }
        if let Ok(threads) = Handle::try_current() {
            threads.spawn(async move {
                if let Err(error) = finalize.run(&world).await {
                    tracing::warn!(%error, "a function for the end of an object failed");
                }
            });
        }
    }
}

fn finalize(
    thing: &Val,
    function: Val,
    args: Args,
    is_at_exit: bool,
    world: &World,
) -> Result<Arc<Finalize>> {
    let own = Arc::new(Finalize {
        thing: Held::of(thing)?,
        work: Mutex::new(Some((function, args))),
        is_at_exit: is_at_exit.into(),
    });
    if let Val::Object(thing) = thing {
        let at_end = Val::object(AtEnd {
            finalize: Arc::clone(&own),
            _other: thing.get(AT_END).unwrap_or_default(),
            world: world.clone(),
        });
        if !thing.set(AT_END, at_end) && thing.class() != "builtins:function" {
            let class = thing.class();
            return Err(Error::new(
                "builtins:NotImplementedError",
                format!("the store does not see the end of a '{class}' object"),
            ));
        }
    }
    Ok(own)
}

fn finalizer(mut args: Args, world: &World) -> Result {
    if args.items.len() < 2 {
        return Err(type_error("finalize expected at least 2 arguments"));
    }
    let (thing, function) = (args.items.remove(0), args.items.remove(0));
    let own = finalize(&thing, function, args, true, world)?;
    lock(&crate::atexit::FINALIZERS).push(Arc::downgrade(&own) as Weak<dyn Object>);
    Ok(Val::Object(own))
}

/// Which of the two sides goes away.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Keys,
    Values,
    Set,
}

impl Kind {
    const fn class(self) -> &'static str {
        match self {
            Self::Keys => "weakref:WeakKeyDictionary",
            Self::Values => "weakref:WeakValueDictionary",
            Self::Set => "_weakrefset:WeakSet",
        }
    }
}

/// `WeakKeyDictionary`, `WeakValueDictionary` and `WeakSet`. The set has `None` for each value.
struct Collection {
    kind: Kind,
    pairs: Mutex<Vec<(Held, Held)>>,
}

impl Collection {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            pairs: Mutex::default(),
        }
    }

    /// The pairs that are still there.
    fn all(&self) -> Vec<(Val, Val)> {
        let mut pairs = lock(&self.pairs);
        let gone = pairs.extract_if(.., |(key, value)| !(key.is_alive() && value.is_alive()));
        let gone: Vec<_> = gone.collect();
        let all = pairs.iter();
        let all = all.filter_map(|(key, value)| Some((key.value()?, value.value()?)));
        let all = all.collect();
        // What goes away can call a function that looks in here.
        drop(pairs);
        drop(gone);
        all
    }

    fn find(&self, key: &Val) -> Option<(Val, Val)> {
        self.all()
            .into_iter()
            .find(|(known, _)| known.is_equal(key))
    }

    fn put(&self, key: &Val, value: &Val) -> Result<()> {
        let is_weak = |side| self.kind == side || self.kind == Kind::Set && side == Kind::Keys;
        let side = |value: &Val, side| {
            if is_weak(side) {
                Held::of(value)
            } else {
                Ok(Held::Forever(value.clone()))
            }
        };
        let pair = (side(key, Kind::Keys)?, side(value, Kind::Values)?);
        let mut pairs = lock(&self.pairs);
        let known = pairs
            .iter_mut()
            .find(|(known, _)| known.value().is_some_and(|known| known.is_equal(key)));
        let old = if let Some(known) = known {
            Some(std::mem::replace(&mut known.1, pair.1))
        } else {
            pairs.push(pair);
            None
        };
        drop(pairs);
        drop(old);
        Ok(())
    }

    fn take(&self, key: &Val) -> Option<Val> {
        let (_, value) = self.find(key)?;
        let mut pairs = lock(&self.pairs);
        let is_other =
            |(known, _): &(Held, Held)| known.value().is_none_or(|known| !known.is_equal(key));
        pairs.retain(is_other);
        Some(value)
    }

    /// Adds the things or the pairs of another object.
    async fn add_all(&self, other: &Val, world: &World) -> Result<()> {
        if self.kind == Kind::Set {
            for item in world.items(other).await? {
                self.put(&item, &Val::None)?;
            }
            return Ok(());
        }
        let pairs = if let Some(other) = other.as_object::<Self>() {
            other.all()
        } else {
            let other = crate::collections::dictionary(Args::new([other.clone()]), world);
            let Val::Dict(other) = other.await? else {
                return Ok(());
            };
            let pairs = other.items().clone().into_iter();
            pairs.map(|(key, value)| (key.0, value)).collect()
        };
        for (key, value) in pairs {
            self.put(&key, &value)?;
        }
        Ok(())
    }
}

const COMMON: &[&str] = &[
    "__contains__",
    "__iter__",
    "__len__",
    "clear",
    "copy",
    "pop",
    "update",
];
const OF_A_SET: &[&str] = &["add", "discard", "remove"];
const OF_A_DICTIONARY: &[&str] = &[
    "__delitem__",
    "__getitem__",
    "__setitem__",
    "get",
    "items",
    "keys",
    "setdefault",
    "values",
];

impl Object for Collection {
    fn class(&self) -> &'static str {
        self.kind.class()
    }

    fn is_true(&self) -> bool {
        !self.all().is_empty()
    }

    fn has(&self, name: &str) -> bool {
        let own = if self.kind == Kind::Set {
            OF_A_SET
        } else {
            OF_A_DICTIONARY
        };
        COMMON.contains(&name) || own.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if !self.has(name) {
                return Err(Error::no_field(self.class(), name));
            }
            let key = args.items.first().cloned().unwrap_or_default();
            let default = args.given(1, "default").cloned();
            let missing = || Error::with_args("builtins:KeyError", vec![key.clone()]);
            let keys = || self.all().into_iter().map(|(key, _)| key).collect();
            Ok(match name {
                "__len__" => self.all().len().into(),
                "__iter__" | "keys" => over(keys()),
                "values" => over(self.all().into_iter().map(|(_, value)| value).collect()),
                "items" => {
                    let pairs = self.all().into_iter();
                    over(pairs.map(|(key, value)| Val::tuple([key, value])).collect())
                }
                "__contains__" => self.find(&key).is_some().into(),
                "clear" => {
                    let old = std::mem::take(&mut *lock(&self.pairs));
                    drop(old);
                    Val::None
                }
                "copy" => {
                    let copy = Self::new(self.kind);
                    for (key, value) in self.all() {
                        copy.put(&key, &value)?;
                    }
                    Val::object(copy)
                }
                "update" => {
                    for other in &args.items {
                        self.add_all(other, world).await?;
                    }
                    Val::None
                }
                "add" => {
                    self.put(&key, &Val::None)?;
                    Val::None
                }
                "discard" => {
                    self.take(&key);
                    Val::None
                }
                "remove" | "__delitem__" => {
                    self.take(&key).ok_or_else(missing)?;
                    Val::None
                }
                "pop" if self.kind == Kind::Set => {
                    let last = self.all().pop().map(|(key, _)| key);
                    let last = last
                        .ok_or_else(|| Error::new("builtins:KeyError", "pop from empty WeakSet"))?;
                    self.take(&last);
                    last
                }
                "pop" => {
                    let value = self.take(&key).or(default);
                    value.ok_or_else(missing)?
                }
                "__getitem__" => self.find(&key).ok_or_else(missing)?.1,
                "get" => match self.find(&key) {
                    Some((_, value)) => value,
                    None => default.unwrap_or_default(),
                },
                "setdefault" => {
                    if let Some((_, value)) = self.find(&key) {
                        return Ok(value);
                    }
                    let value = default.unwrap_or_default();
                    self.put(&key, &value)?;
                    value
                }
                _ => {
                    self.put(&key, &default.unwrap_or_default())?;
                    Val::None
                }
            })
        })
    }

    fn repr(&self) -> Option<String> {
        if self.kind != Kind::Set {
            return None;
        }
        let keys = self.all().into_iter().map(|(key, _)| {
            let class = crate::arguments::class_name(&key).to_owned();
            match &key {
                Val::Object(object) => format!("<weakref at {}; to '{class}'>", place(object)),
                key => key.repr(),
            }
        });
        let keys: Vec<_> = keys.collect();
        Some(format!("{{{}}}", keys.join(", ")))
    }
}

async fn collection(kind: Kind, args: Args, world: &World) -> Result {
    let own = Collection::new(kind);
    if let Some(given) = args.items.first().filter(|given| !given.is_none()) {
        own.add_all(given, world).await?;
    }
    Ok(Val::object(own))
}

macro_rules! collection {
    ($bases:expr, $kind:expr) => {
        class!(
            $bases,
            calling!(async |args: Args, world: &World| collection($kind, args, world).await)
        )
    };
}

pub(crate) static NAMES: Names = &[
    (REFERENCE, class!(&[], calling!(reference))),
    ("weakref:ref", Native::Same(REFERENCE)),
    (
        FINALIZE,
        class!(
            &[],
            calling!(async |args: Args, world: &World| finalizer(args, world))
        ),
    ),
    (
        "weakref:WeakKeyDictionary",
        collection!(&["collections.abc:MutableMapping"], Kind::Keys),
    ),
    (
        "weakref:WeakValueDictionary",
        collection!(&["collections.abc:MutableMapping"], Kind::Values),
    ),
    ("_weakrefset:WeakSet", collection!(&[], Kind::Set)),
    ("weakref:WeakSet", Native::Same("_weakrefset:WeakSet")),
];
