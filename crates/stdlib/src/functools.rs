//! `functools`.

use ferrmes_objects::Key;
use futures_util::future::BoxFuture;

use crate::prelude::*;

/// `functools.partial`: a function with some of its arguments.
struct Partial {
    function: Val,
    args: Args,
}

impl Object for Partial {
    fn class(&self) -> &'static str {
        "functools:partial"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "func" => self.function.clone(),
            "args" => Val::tuple(self.args.items.clone()),
            "keywords" => {
                let named = self.args.named.iter();
                named
                    .map(|(name, value)| (name.as_str(), value.clone()))
                    .collect()
            }
            "__is_async__" => match &self.function {
                Val::Object(function) => function.get(name)?,
                _ => return None,
            },
            _ => return None,
        })
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn repr(&self) -> Option<String> {
        let items = self.args.items.iter().map(Val::repr);
        let named = self
            .args
            .named
            .iter()
            .map(|(name, value)| format!("{name}={}", value.repr()));
        let all: Vec<_> = std::iter::once(self.function.repr())
            .chain(items)
            .chain(named)
            .collect();
        Some(format!("functools.partial({})", all.join(", ")))
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                let text = format!("'functools.partial' object has no attribute '{name}'");
                return Err(Error::new("builtins:AttributeError", text));
            }
            world
                .call(&self.function, "__call__", joined(&self.args, args))
                .await
        })
    }
}

/// The function that gives its argument back.
struct Same;

impl Object for Same {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move { args.need(0, "wrapper").cloned() })
    }
}

/// The arguments that are known, and the new ones. A new one with the same name wins.
fn joined(known: &Args, new: Args) -> Args {
    let mut all = known.clone();
    all.items.extend(new.items);
    for (name, value) in new.named {
        match all.named.iter_mut().find(|(known, _)| *known == name) {
            Some((_, old)) => *old = value,
            None => all.named.push((name, value)),
        }
    }
    all
}

fn partial(args: &Args) -> Result<Val> {
    let mut args = args.clone();
    if args.items.is_empty() {
        return Err(type_error("type 'partial' takes at least one argument"));
    }
    let function = args.items.remove(0);
    let Val::Object(object) = &function else {
        return Err(type_error("the first argument must be callable"));
    };
    if object.class() == "functools:partial"
        && let Some(inner) = function.as_object::<Partial>()
    {
        let function = inner.function.clone();
        return Ok(Val::object(Partial {
            function,
            args: joined(&inner.args, args),
        }));
    }
    Ok(Val::object(Partial { function, args }))
}

/// A function that keeps its answers: `functools.lru_cache` and `functools.cache`.
struct Cached {
    function: Val,
    most: Option<usize>,
    answers: Mutex<ferrmes_objects::Table>,
    counts: Mutex<[u64; 2]>,
}

impl Object for Cached {
    fn class(&self) -> &'static str {
        "functools:_lru_cache_wrapper"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match (name, &self.function) {
            ("__wrapped__", function) => Some(function.clone()),
            (_, Val::Object(function)) => function.get(name),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        ["__call__", "cache_clear", "cache_info"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "cache_clear" => {
                    lock(&self.answers).clear();
                    *lock(&self.counts) = [0; 2];
                    Ok(Val::None)
                }
                "cache_info" => {
                    let [hits, misses] = *lock(&self.counts);
                    let size = lock(&self.answers).len();
                    Ok(Val::tuple([
                        hits.into(),
                        misses.into(),
                        self.most.into(),
                        size.into(),
                    ]))
                }
                "__call__" => {
                    let named = args.named.iter();
                    let named = named
                        .map(|(name, value)| Val::tuple([name.as_str().into(), value.clone()]));
                    let key = Val::tuple([Val::tuple(args.items.clone()), Val::tuple(named)]);
                    if self.most != Some(0) {
                        let mut answers = lock(&self.answers);
                        if let Some((_, key, answer)) = answers.shift_remove_full(&Key(key.clone()))
                        {
                            // The last one that was asked for stays the longest.
                            answers.insert(key, answer.clone());
                            lock(&self.counts)[0] += 1;
                            return Ok(answer);
                        }
                    }
                    lock(&self.counts)[1] += 1;
                    let answer = world.call(&self.function, "__call__", args).await?;
                    if self.most != Some(0) {
                        let mut answers = lock(&self.answers);
                        answers.insert(key.into(), answer.clone());
                        if self.most.is_some_and(|most| answers.len() > most) {
                            answers.shift_remove_index(0);
                        }
                    }
                    Ok(answer)
                }
                _ => {
                    let text =
                        format!("'functools._lru_cache_wrapper' object has no attribute '{name}'");
                    Err(Error::new("builtins:AttributeError", text))
                }
            }
        })
    }
}

fn cached(function: Val, most: Option<usize>) -> Val {
    Val::object(Cached {
        function,
        most,
        answers: Mutex::default(),
        counts: Mutex::default(),
    })
}

/// `lru_cache(maxsize)`: it gives a function that takes the function.
struct Cache(Option<usize>);

impl Object for Cache {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn call<'a>(self: Arc<Self>, _: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        let done = args
            .need(0, "user_function")
            .map(|function| cached(function.clone(), self.0));
        Box::pin(std::future::ready(done))
    }
}

fn lru_cache(args: &Args) -> Result<Val> {
    const USUAL: usize = 128;
    let most = match args.given(0, "maxsize") {
        Some(function @ Val::Object(_)) => return Ok(cached(function.clone(), Some(USUAL))),
        Some(Val::None) => None,
        Some(_) => args
            .whole(0, "maxsize")?
            .map(|most| usize::try_from(most).unwrap_or_default()),
        None => Some(USUAL),
    };
    Ok(Val::object(Cache(most)))
}

async fn reduce(args: Args, world: &World) -> Result {
    let mut items = world.items(args.need(1, "iterable")?).await?.into_iter();
    let first = args.given(2, "initial").cloned().or_else(|| items.next());
    let mut all =
        first.ok_or_else(|| type_error("reduce() of empty iterable with no initial value"))?;
    for item in items {
        all = world
            .call(
                args.need(0, "function")?,
                "__call__",
                Args::new([all, item]),
            )
            .await?;
    }
    Ok(all)
}

pub(crate) static NAMES: Names = &[
    ("functools:partial", class!(&[], quickly!(partial))),
    ("functools:lru_cache", quick!(lru_cache)),
    (
        "functools:cache",
        quick!(|args: &Args| Ok(cached(args.need(0, "user_function")?.clone(), None))),
    ),
    ("functools:reduce", calls!(reduce)),
    // The names and the text that `wraps` copies are not in the store.
    (
        "functools:wraps",
        quick!(|args: &Args| {
            args.need(0, "wrapped")?;
            Ok::<_, Error>(Val::object(Partial {
                function: Val::object(Same),
                args: Args::default(),
            }))
        }),
    ),
];
