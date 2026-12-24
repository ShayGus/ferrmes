//! `collections`. An `OrderedDict` is a normal dictionary of the store, because that one keeps its order too.

use std::collections::VecDeque;

use ferrmes_objects::{Dict, Key};
use futures_util::future::BoxFuture;

use crate::{
    any::Generic,
    arguments::class_name,
    iterate::{Source, iterator, over},
    operator,
    prelude::*,
};

/// `collections.deque`.
pub(crate) struct Deque {
    items: Mutex<VecDeque<Val>>,
    most: Option<usize>,
}

impl Object for Deque {
    fn class(&self) -> &'static str {
        "collections:deque"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "maxlen").then(|| self.most.into())
    }

    fn repr(&self) -> Option<String> {
        let items: Val = self.all().into_iter().collect();
        let most = self.most.map_or_default(|most| format!(", maxlen={most}"));
        Some(format!("deque({}{most})", items.repr()))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple([
            "collections:deque".into(),
            Val::tuple(self.all()),
        ]))
    }

    fn is_true(&self) -> bool {
        !lock(&self.items).is_empty()
    }
}

impl Deque {
    fn new(items: Vec<Val>, most: Option<usize>) -> Self {
        let queue = Self {
            items: Mutex::default(),
            most,
        };
        for item in items {
            queue.push(item, false);
        }
        queue
    }

    fn all(&self) -> Vec<Val> {
        lock(&self.items).iter().cloned().collect()
    }

    /// Adds a thing, and drops one at the other end when there are too many.
    fn push(&self, item: Val, at_left: bool) {
        let mut items = lock(&self.items);
        if at_left {
            items.push_front(item);
        } else {
            items.push_back(item);
        }
        if self.most.is_some_and(|most| items.len() > most) {
            if at_left {
                items.pop_back()
            } else {
                items.pop_front()
            };
        }
    }

    fn place(&self, index: &Val) -> Result<usize> {
        let count = lock(&self.items).len() as i128;
        let index = int_of(index).ok_or_else(|| {
            type_error(format!(
                "sequence index must be integer, not '{}'",
                class_name(index)
            ))
        })?;
        let place = if index < 0 { index + count } else { index };
        let place = usize::try_from(place)
            .ok()
            .filter(|place| (*place as i128) < count);
        place.ok_or_else(|| Error::new("builtins:IndexError", "deque index out of range"))
    }
}

async fn deque(args: Args, world: &World) -> Result {
    let items = match args.get(0, "iterable") {
        Some(items) => world.items(items).await?,
        None => Vec::new(),
    };
    let most = args.whole(1, "maxlen")?.map(usize::try_from).transpose();
    let most = most.map_err(|_| value_error("maxlen must be non-negative"))?;
    Ok(Val::object(Deque::new(items, most)))
}

fn empty(what: &str) -> Error {
    Error::new("builtins:IndexError", what)
}

fn pop(args: &Args, at_left: bool) -> Result<Val> {
    let own = args.me::<Deque>()?;
    let mut items = lock(&own.items);
    let item = if at_left {
        items.pop_front()
    } else {
        items.pop_back()
    };
    item.ok_or_else(|| empty("pop from an empty deque"))
}

fn push(args: &Args, at_left: bool) -> Result<()> {
    args.me::<Deque>()?
        .push(args.given(1, "x").cloned().unwrap_or_default(), at_left);
    Ok(())
}

async fn extend(args: Args, world: &World, at_left: bool) -> Result<()> {
    let own = args.me::<Deque>()?;
    for item in world.items(args.need(1, "iterable")?).await? {
        own.push(item, at_left);
    }
    Ok(())
}

fn rotate(args: &Args) -> Result<()> {
    let own = args.me::<Deque>()?;
    let steps = args.whole(1, "n")?.unwrap_or(1);
    let mut items = lock(&own.items);
    if !items.is_empty() {
        let steps = steps.rem_euclid(i64::try_from(items.len()).unwrap_or(i64::MAX));
        items.rotate_right(usize::try_from(steps).unwrap_or_default());
    }
    Ok(())
}

fn find(own: &Deque, thing: &Val) -> Option<usize> {
    own.all().iter().position(|item| item.is_equal(thing))
}

/// The things of a queue that nobody may change while they are read.
struct Reader {
    own: Arc<Deque>,
    next: usize,
    count: usize,
}

impl Source for Reader {
    fn next<'a>(&'a mut self, _: &'a World) -> BoxFuture<'a, Result<Option<Val>>> {
        let items = lock(&self.own.items);
        let next = if items.len() == self.count {
            Ok(items.get(self.next).cloned())
        } else {
            Err(Error::new(
                "builtins:RuntimeError",
                "deque mutated during iteration",
            ))
        };
        drop(items);
        self.next += 1;
        Box::pin(async { next })
    }
}

/// The methods of a dictionary that `Counter` and `defaultdict` have too.
const DICTIONARY: &[&str] = &[
    "__contains__",
    "__delitem__",
    "__getitem__",
    "__iter__",
    "__len__",
    "__setitem__",
    "clear",
    "copy",
    "get",
    "items",
    "keys",
    "pop",
    "popitem",
    "setdefault",
    "update",
    "values",
];

/// `collections.Counter`: a dictionary of numbers, where a missing key has the number 0.
struct Counter(Arc<Dict>);

impl Counter {
    fn count(&self, key: &Val) -> Val {
        let known = self.0.items().get(&Key(key.clone())).cloned();
        known.unwrap_or_else(|| 0.into())
    }

    /// The pairs with the largest number first. Equal numbers keep their order.
    fn most_common(&self) -> Vec<(Val, Val)> {
        let items = self.0.items().clone();
        let mut items: Vec<_> = items
            .into_iter()
            .map(|(key, count)| (key.0, count))
            .collect();
        items.sort_by(|a, b| {
            b.1.number()
                .partial_cmp(&a.1.number())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        items
    }

    async fn add(&self, given: &Val, sign: i128, world: &World) -> Result<()> {
        let other = match given {
            Val::Dict(other) => Some(Arc::clone(other)),
            given => given.as_object::<Self>().map(|other| Arc::clone(&other.0)),
        };
        let more: Vec<_> = match other {
            Some(other) => other
                .items()
                .clone()
                .into_iter()
                .map(|(key, count)| (key.0, count))
                .collect(),
            None => world
                .items(given)
                .await?
                .into_iter()
                .map(|key| (key, 1.into()))
                .collect(),
        };
        for (key, count) in more {
            let old = self.count(&key);
            let new = match (old.int(), count.int()) {
                (Some(old), Some(count)) => Val::Int(old + sign * count),
                #[expect(clippy::cast_precision_loss, reason = "the sign is 1 or -1")]
                _ => (old.number().unwrap_or_default()
                    + sign as f64 * count.number().unwrap_or_default())
                .into(),
            };
            self.0.items().insert(key.into(), new);
        }
        Ok(())
    }
}

impl Object for Counter {
    fn class(&self) -> &'static str {
        "collections:Counter"
    }

    fn repr(&self) -> Option<String> {
        let items = self.most_common();
        if items.is_empty() {
            return Some("Counter()".to_owned());
        }
        Some(format!(
            "Counter({})",
            items.into_iter().collect::<Val>().repr()
        ))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::Dict(Arc::clone(&self.0)))
    }

    fn is_true(&self) -> bool {
        !self.0.items().is_empty()
    }

    fn has(&self, name: &str) -> bool {
        DICTIONARY.contains(&name)
            || [
                "most_common",
                "subtract",
                "total",
                "elements",
                "__add__",
                "__sub__",
            ]
            .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let first = || args.need(0, "key");
            let pairs = |items: Vec<(Val, Val)>| {
                items
                    .into_iter()
                    .map(|(key, count)| Val::tuple([key, count]))
                    .collect::<Val>()
            };
            Ok(match name {
                "__getitem__" => self.count(first()?),
                "__contains__" => self.0.items().contains_key(&Key(first()?.clone())).into(),
                "__delitem__" => {
                    self.0.items().shift_remove(&Key(first()?.clone()));
                    Val::None
                }
                "__len__" => self.0.items().len().into(),
                "most_common" => {
                    let count = args.whole(0, "n")?.map_or(usize::MAX, |count| {
                        usize::try_from(count).unwrap_or_default()
                    });
                    pairs(self.most_common().into_iter().take(count).collect())
                }
                "total" => {
                    let items = self.0.items().clone();
                    items.values().filter_map(Val::int).sum::<i128>().into()
                }
                "elements" => {
                    let items = self.0.items().clone();
                    let all = items.into_iter().flat_map(|(key, count)| {
                        let count =
                            usize::try_from(count.int().unwrap_or_default()).unwrap_or_default();
                        std::iter::repeat_n(key.0, count)
                    });
                    over(all.collect())
                }
                "update" | "subtract" => {
                    let sign = if name == "update" { 1 } else { -1 };
                    if let Some(given) = args.get(0, "iterable") {
                        self.add(given, sign, world).await?;
                    }
                    if !args.named.is_empty() {
                        self.add(&args.named.iter().cloned().collect(), sign, world)
                            .await?;
                    }
                    Val::None
                }
                "copy" => Val::object(Self(copied(&self.0))),
                "__add__" | "__sub__" => {
                    let sum = Self(copied(&self.0));
                    sum.add(first()?, if name == "__add__" { 1 } else { -1 }, world)
                        .await?;
                    sum.0
                        .items()
                        .retain(|_, count| count.number().is_some_and(|count| count > 0.0));
                    Val::object(sum)
                }
                name => {
                    world
                        .call(&Val::Dict(Arc::clone(&self.0)), name, args)
                        .await?
                }
            })
        })
    }
}

fn copied(dict: &Dict) -> Arc<Dict> {
    let copy = Dict::default();
    copy.items().extend(dict.items().clone());
    Arc::new(copy)
}

async fn counter(args: Args, world: &World) -> Result {
    let own = Counter(Arc::default());
    if let Some(given) = args.get(0, "iterable") {
        own.add(given, 1, world).await?;
    }
    if !args.named.is_empty() {
        own.add(&args.named.into_iter().collect(), 1, world).await?;
    }
    Ok(Val::object(own))
}

/// A new dictionary from another one or from pairs, and from named values.
pub(crate) async fn dictionary(args: Args, world: &World) -> Result {
    let own = Dict::default();
    if let Some(given) = args.items.first() {
        match given {
            Val::Dict(given) => {
                let items = given.items().clone();
                own.items().extend(items);
            }
            Val::Object(_) if world.has(given, "keys") => {
                for key in world
                    .items(&world.call(given, "keys", Args::default()).await?)
                    .await?
                {
                    let value = operator::item(given, &key, world).await?;
                    own.put(key, value);
                }
            }
            given => {
                for (place, pair) in world.items(given).await?.into_iter().enumerate() {
                    let pair = world.items(&pair).await?;
                    let [key, value] = <[Val; 2]>::try_from(pair).map_err(|pair| {
                        let count = pair.len();
                        value_error(format!(
                            "dictionary update sequence element #{place} has length {count}; 2 is required"
                        ))
                    })?;
                    own.put(key, value);
                }
            }
        }
    }
    for (name, value) in args.named {
        own.put(name, value);
    }
    Ok(Val::Dict(Arc::new(own)))
}

/// `defaultdict(factory)`: it makes the value of a missing key.
struct Defaults {
    items: Arc<Dict>,
    factory: Val,
}

impl Object for Defaults {
    fn class(&self) -> &'static str {
        "collections:defaultdict"
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "default_factory").then(|| self.factory.clone())
    }

    fn key(&self) -> Option<Val> {
        Some(Val::Dict(Arc::clone(&self.items)))
    }

    fn repr(&self) -> Option<String> {
        let items = Val::Dict(Arc::clone(&self.items)).repr();
        Some(format!("defaultdict({}, {items})", self.factory.repr()))
    }

    fn is_true(&self) -> bool {
        !self.items.items().is_empty()
    }

    fn has(&self, name: &str) -> bool {
        DICTIONARY.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let items = Val::Dict(Arc::clone(&self.items));
            if name != "__getitem__" {
                return world.call(&items, name, args).await;
            }
            let key = args.need(0, "key")?;
            match operator::item(&items, key, world).await {
                Err(error) if error.class() == "builtins:KeyError" && !self.factory.is_none() => {
                    let value = world
                        .call(&self.factory, "__call__", Args::default())
                        .await?;
                    self.items.put(key.clone(), value.clone());
                    Ok(value)
                }
                answer => answer,
            }
        })
    }
}

async fn defaultdict(mut args: Args, world: &World) -> Result {
    let factory = if args.items.is_empty() {
        Val::None
    } else {
        args.items.remove(0)
    };
    let Val::Dict(items) = dictionary(args, world).await? else {
        return Err(type_error("no dictionary"));
    };
    Ok(Val::object(Defaults { items, factory }))
}

/// The classes of `collections.abc` are only for `isinstance`.
fn abstract_class(_: &Args) -> Result<Val> {
    Err(type_error("Can't instantiate abstract class"))
}

macro_rules! abstracts {
    ($bases:expr) => {
        class!($bases, quickly!(abstract_class))
    };
}

pub(crate) static NAMES: Names = &[
    (
        "collections:OrderedDict",
        class!(&["builtins:dict"], calling!(dictionary)),
    ),
    (
        "collections:defaultdict",
        class!(&["builtins:dict"], calling!(defaultdict)),
    ),
    (
        "collections:Counter",
        class!(&["builtins:dict"], calling!(counter)),
    ),
    (
        "collections:deque",
        class!(&["collections.abc:MutableSequence"], calling!(deque)),
    ),
    (
        "collections:deque.append",
        quick!(|args: &Args| push(args, false)),
    ),
    (
        "collections:deque.appendleft",
        quick!(|args: &Args| push(args, true)),
    ),
    (
        "collections:deque.pop",
        quick!(|args: &Args| pop(args, false)),
    ),
    (
        "collections:deque.popleft",
        quick!(|args: &Args| pop(args, true)),
    ),
    (
        "collections:deque.extend",
        calls!(async |args: Args, world: &World| extend(args, world, false).await),
    ),
    (
        "collections:deque.extendleft",
        calls!(async |args: Args, world: &World| extend(args, world, true).await),
    ),
    (
        "collections:deque.clear",
        quick!(|args: &Args| {
            lock(&args.me::<Deque>()?.items).clear();
            Ok(())
        }),
    ),
    ("collections:deque.rotate", quick!(rotate)),
    (
        "collections:deque.copy",
        quick!(|args: &Args| {
            let own = args.me::<Deque>()?;
            Ok(Val::object(Deque::new(own.all(), own.most)))
        }),
    ),
    (
        "collections:deque.count",
        quick!(|args: &Args| {
            let (own, thing) = (
                args.me::<Deque>()?,
                args.given(1, "x").unwrap_or(&Val::None),
            );
            Ok(own.all().iter().filter(|item| item.is_equal(thing)).count())
        }),
    ),
    (
        "collections:deque.index",
        quick!(|args: &Args| {
            let thing = args.given(1, "x").unwrap_or(&Val::None);
            find(&*args.me::<Deque>()?, thing)
                .ok_or_else(|| value_error("deque.index(x): x not in deque"))
        }),
    ),
    (
        "collections:deque.remove",
        quick!(|args: &Args| {
            let (own, thing) = (
                args.me::<Deque>()?,
                args.given(1, "value").unwrap_or(&Val::None),
            );
            let place =
                find(&own, thing).ok_or_else(|| value_error("deque.remove(x): x not in deque"))?;
            lock(&own.items).remove(place);
            Ok(())
        }),
    ),
    (
        "collections:deque.insert",
        quick!(|args: &Args| {
            let own = args.me::<Deque>()?;
            let mut items = lock(&own.items);
            if own.most.is_some_and(|most| items.len() >= most) {
                return Err(empty("deque already at its maximum size"));
            }
            let (count, place) = (items.len() as i128, i128::from(args.need_whole(1, "i")?));
            let place = if place < 0 {
                (place + count).max(0)
            } else {
                place.min(count)
            };
            items.insert(
                usize::try_from(place).unwrap_or_default(),
                args.given(2, "x").cloned().unwrap_or_default(),
            );
            Ok(())
        }),
    ),
    (
        "collections:deque.reverse",
        quick!(|args: &Args| {
            lock(&args.me::<Deque>()?.items).make_contiguous().reverse();
            Ok(())
        }),
    ),
    (
        "collections:deque.__len__",
        quick!(|args: &Args| Ok(lock(&args.me::<Deque>()?.items).len())),
    ),
    (
        "collections:deque.__contains__",
        quick!(|args: &Args| {
            Ok(find(
                &*args.me::<Deque>()?,
                args.given(1, "x").unwrap_or(&Val::None),
            )
            .is_some())
        }),
    ),
    (
        "collections:deque.__getitem__",
        quick!(|args: &Args| {
            let own = args.me::<Deque>()?;
            let place = own.place(args.need(1, "index")?)?;
            Ok(lock(&own.items).get(place).cloned())
        }),
    ),
    (
        "collections:deque.__setitem__",
        quick!(|args: &Args| {
            let own = args.me::<Deque>()?;
            let place = own.place(args.need(1, "index")?)?;
            lock(&own.items)[place] = args.given(2, "value").cloned().unwrap_or_default();
            Ok(())
        }),
    ),
    (
        "collections:deque.__delitem__",
        quick!(|args: &Args| {
            let own = args.me::<Deque>()?;
            let place = own.place(args.need(1, "index")?)?;
            lock(&own.items).remove(place);
            Ok(())
        }),
    ),
    (
        "collections:deque.__iter__",
        quick!(|args: &Args| {
            let own = args.me::<Deque>()?;
            let count = lock(&own.items).len();
            Ok(iterator(
                "collections:_deque_iterator",
                Reader {
                    own,
                    next: 0,
                    count,
                },
            ))
        }),
    ),
    (
        "collections:deque.__reversed__",
        quick!(|args: &Args| {
            let mut items = args.me::<Deque>()?.all();
            items.reverse();
            Ok(over(items))
        }),
    ),
    ("collections.abc:Container", abstracts!(&[])),
    ("collections.abc:Hashable", abstracts!(&[])),
    ("collections.abc:Iterable", abstracts!(&[])),
    (
        "collections.abc:Iterator",
        abstracts!(&["collections.abc:Iterable"]),
    ),
    (
        "collections.abc:Generator",
        abstracts!(&["collections.abc:Iterator"]),
    ),
    ("collections.abc:AsyncIterable", abstracts!(&[])),
    (
        "collections.abc:AsyncIterator",
        abstracts!(&["collections.abc:AsyncIterable"]),
    ),
    ("collections.abc:Awaitable", abstracts!(&[])),
    (
        "collections.abc:Coroutine",
        abstracts!(&["collections.abc:Awaitable"]),
    ),
    ("collections.abc:Callable", abstracts!(&[])),
    ("collections.abc:Sized", abstracts!(&[])),
    (
        "collections.abc:Collection",
        abstracts!(&[
            "collections.abc:Sized",
            "collections.abc:Iterable",
            "collections.abc:Container"
        ]),
    ),
    (
        "collections.abc:Sequence",
        abstracts!(&["collections.abc:Collection"]),
    ),
    (
        "collections.abc:MutableSequence",
        abstracts!(&["collections.abc:Sequence"]),
    ),
    (
        "collections.abc:Set",
        abstracts!(&["collections.abc:Collection"]),
    ),
    (
        "collections.abc:MutableSet",
        abstracts!(&["collections.abc:Set"]),
    ),
    (
        "collections.abc:Mapping",
        abstracts!(&["collections.abc:Collection"]),
    ),
    (
        "collections.abc:MutableMapping",
        abstracts!(&["collections.abc:Mapping"]),
    ),
];
