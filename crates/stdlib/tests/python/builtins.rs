//! The built-in functions that the pieces use, only as far as they need them. The real ones belong to the store.

use std::sync::{Arc, Mutex};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Set, Val, World};
use futures_util::future::BoxFuture;

use crate::run::{Named, field};

pub(crate) async fn iterator(value: &Val, world: &World) -> Result {
    if let Val::Object(_) = value {
        return world.call(value, "__iter__", Args::default()).await;
    }
    Ok(Val::object(Items(Mutex::new(
        items(value, world).await?.into_iter(),
    ))))
}

pub(crate) async fn next(all: &Val, world: &World) -> Result<Option<Val>> {
    match world.call(all, "__next__", Args::default()).await {
        Ok(item) => Ok(Some(item)),
        Err(error) if error.class() == "builtins:StopIteration" => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) async fn items(value: &Val, world: &World) -> Result<Vec<Val>> {
    Ok(match value {
        Val::List(list) => list.items().clone(),
        Val::Tuple(items) => items.to_vec(),
        Val::Dict(dict) => dict.items().keys().map(|key| key.0.clone()).collect(),
        Val::Set(set) => set.items().keys().map(|key| key.0.clone()).collect(),
        Val::Text(text) => text
            .chars()
            .map(|letter| letter.to_string().into())
            .collect(),
        Val::Bytes(bytes) => bytes.iter().map(|byte| (*byte).into()).collect(),
        Val::Object(_) => {
            let all = world.call(value, "__iter__", Args::default()).await?;
            let mut items = Vec::new();
            while let Some(item) = next(&all, world).await? {
                items.push(item);
            }
            items
        }
        _ => {
            return Err(Error::new(
                "builtins:TypeError",
                format!("{} is not iterable", value.class()),
            ));
        }
    })
}

struct Items(Mutex<std::vec::IntoIter<Val>>);

impl Object for Items {
    fn class(&self) -> &'static str {
        "builtins:list_iterator"
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "__iter__" {
                return Ok(Val::Object(self));
            }
            let next = self.0.lock().unwrap().next();
            next.ok_or_else(|| Error::with_args("builtins:StopIteration", Vec::new()))
        })
    }
}

/// The error in a value. A new error with the same class, text and fields is good enough here.
pub(crate) fn error_of(value: &Val) -> Error {
    let Val::Object(object) = value else {
        panic!("{} is no error", value.repr());
    };
    let args = match object.get("args") {
        Some(Val::Tuple(args)) => args.to_vec(),
        _ => Vec::new(),
    };
    let error = Error::with_args(object.class(), args);
    if let Val::Object(new) = Val::from(error.clone()) {
        for name in ["errno", "strerror", "filename", "code"] {
            if let Some(field) = object.get(name) {
                new.set(name, field);
            }
        }
    }
    error
}

pub(crate) fn is_instance(value: &Val, class: &Val, world: &World) -> bool {
    match class {
        Val::Tuple(classes) => classes.iter().any(|class| is_instance(value, class, world)),
        class => {
            let class = class
                .as_object::<Named>()
                .map_or_else(String::new, |class| class.name.clone());
            world.is_a(value, &class)
        }
    }
}

struct Slice([Val; 3]);

impl Object for Slice {
    fn class(&self) -> &'static str {
        "builtins:slice"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let place = ["start", "stop", "step"]
            .iter()
            .position(|known| *known == name)?;
        Some(self.0[place].clone())
    }
}

macro_rules! function {
    ($work:expr) => {
        Native::Function(|args, world| {
            let work = $work;
            Box::pin(async move { work(args, world).await.map(Val::from) })
        })
    };
}

macro_rules! class {
    ($bases:expr, $work:expr) => {
        Native::Class {
            bases: $bases,
            make: |args, world| {
                let work = $work;
                Box::pin(async move { work(args, world).await.map(Val::from) })
            },
        }
    };
}

fn first(args: &Args) -> &Val {
    args.items.first().unwrap_or(&Val::None)
}

async fn set(args: Args, is_frozen: bool, world: &World) -> Result {
    let items = if args.items.is_empty() {
        Vec::new()
    } else {
        items(first(&args), world).await?
    };
    let items = items
        .into_iter()
        .map(|item| (item.into(), Val::None))
        .collect();
    Ok(Val::Set(Arc::new(Set::new(items, is_frozen))))
}

async fn sorted(args: Args, world: &World) -> Result {
    let mut pairs = Vec::new();
    for item in items(first(&args), world).await? {
        let key = match args.named("key") {
            Some(key) => {
                world
                    .call(key, "__call__", Args::new([item.clone()]))
                    .await?
            }
            None => item.clone(),
        };
        pairs.push((key, item));
    }
    let less = world.name("operator:lt")?;
    // Sorts by insertion, because the comparison waits.
    let mut done: Vec<(Val, Val)> = Vec::new();
    for pair in pairs {
        let mut place = done.len();
        while place > 0 {
            let given = Args::new([pair.0.clone(), done[place - 1].0.clone()]);
            if !world.call(&less, "__call__", given).await?.is_true() {
                break;
            }
            place -= 1;
        }
        done.insert(place, pair);
    }
    if args.named("reverse").is_some_and(Val::is_true) {
        done.reverse();
    }
    Ok(done.into_iter().map(|(_, item)| item).collect())
}

async fn length(args: Args, world: &World) -> Result {
    Ok(match first(&args) {
        value @ Val::Object(_) => world.call(value, "__len__", Args::default()).await?,
        value => items(value, world).await?.len().into(),
    })
}

async fn get(args: Args, _: &World) -> Result {
    let name = args.text(1, "name")?;
    let value = match field(first(&args), name).await {
        Err(error) if error.class() == "builtins:AttributeError" => {
            return args.items.get(2).cloned().ok_or(error);
        }
        value => value?,
    };
    let is_method = matches!(&value, Val::Object(object) if object.class() == "types:MethodType");
    if is_method {
        // There is no such field. A piece uses `getattr` only for fields.
        let missing = Error::new("builtins:AttributeError", name);
        return args.items.get(2).cloned().ok_or(missing);
    }
    Ok(value)
}

const fn errors() -> Native {
    Native::Error(&["builtins:Exception"])
}

const OS: Native = Native::Error(&["builtins:OSError"]);

pub(crate) const NAMES: Names = &[
    ("builtins:len", function!(length)),
    (
        "builtins:list",
        class!(
            &["collections.abc:MutableSequence"],
            async |args: Args, world: &World| {
                let all = if args.items.is_empty() {
                    Vec::new()
                } else {
                    items(first(&args), world).await?
                };
                Ok::<Val, Error>(all.into_iter().collect())
            }
        ),
    ),
    (
        "builtins:tuple",
        class!(
            &["collections.abc:Sequence"],
            async |args: Args, world: &World| {
                let all = if args.items.is_empty() {
                    Vec::new()
                } else {
                    items(first(&args), world).await?
                };
                Ok::<Val, Error>(Val::tuple(all))
            }
        ),
    ),
    (
        "builtins:dict",
        class!(
            &["collections.abc:MutableMapping"],
            async |args: Args, world: &World| {
                world
                    .call(&world.name("collections:OrderedDict")?, "__call__", args)
                    .await
            }
        ),
    ),
    (
        "builtins:set",
        class!(
            &["collections.abc:MutableSet"],
            async |args: Args, world: &World| set(args, false, world).await
        ),
    ),
    (
        "builtins:frozenset",
        class!(
            &["collections.abc:Set"],
            async |args: Args, world: &World| set(args, true, world).await
        ),
    ),
    (
        "builtins:str",
        class!(
            &["collections.abc:Sequence"],
            async |args: Args, _: &World| Ok::<_, Error>(first(&args).to_text())
        ),
    ),
    (
        "builtins:int",
        class!(&[], async |args: Args, _: &World| {
            let value = first(&args);
            let number = match value {
                Val::Text(text) => text.parse().ok(),
                Val::Object(object) => object.key().and_then(|key| key.int()),
                value => value
                    .int()
                    .or_else(|| value.number().map(|number| number.trunc() as i128)),
            };
            Ok::<_, Error>(number)
        }),
    ),
    (
        "builtins:float",
        class!(&[], async |args: Args, _: &World| {
            let value = first(&args);
            Ok::<_, Error>(value.number().or_else(|| value.text()?.parse().ok()))
        }),
    ),
    (
        "builtins:bool",
        class!(&["builtins:int"], async |args: Args, _: &World| Ok::<
            _,
            Error,
        >(
            first(&args).is_true()
        )),
    ),
    (
        "builtins:bytes",
        class!(
            &["collections.abc:Sequence"],
            async |args: Args, world: &World| {
                let all = items(first(&args), world).await?;
                Ok::<_, Error>(
                    all.iter()
                        .filter_map(|byte| u8::try_from(byte.int()?).ok())
                        .collect::<Vec<_>>(),
                )
            }
        ),
    ),
    (
        "builtins:object",
        class!(&[], async |_: Args, _: &World| Ok::<_, Error>(())),
    ),
    (
        "builtins:repr",
        function!(async |args: Args, _: &World| Ok::<_, Error>(first(&args).repr())),
    ),
    (
        "builtins:id",
        function!(async |args: Args, _: &World| Ok::<_, Error>(format!("{:p}", first(&args)))),
    ),
    (
        "builtins:type",
        class!(&[], async |args: Args, _: &World| field(
            first(&args),
            "__class__"
        )
        .await),
    ),
    (
        "builtins:isinstance",
        function!(async |args: Args, world: &World| {
            Ok::<_, Error>(is_instance(first(&args), args.need(1, "class")?, world))
        }),
    ),
    ("builtins:sorted", function!(sorted)),
    ("builtins:getattr", function!(get)),
    (
        "builtins:hasattr",
        function!(async |args: Args, world: &World| Ok::<_, Error>(get(args, world).await.is_ok())),
    ),
    (
        "builtins:iter",
        function!(async |args: Args, world: &World| iterator(first(&args), world).await),
    ),
    (
        "builtins:next",
        function!(async |args: Args, world: &World| {
            let item = next(first(&args), world)
                .await?
                .or_else(|| args.items.get(1).cloned());
            item.ok_or_else(|| Error::with_args("builtins:StopIteration", Vec::new()))
        }),
    ),
    (
        "builtins:range",
        function!(async |args: Args, _: &World| {
            let numbers: Vec<_> = args.items.iter().filter_map(Val::int).collect();
            let (from, to) = if numbers.len() > 1 {
                (numbers[0], numbers[1])
            } else {
                (0, numbers[0])
            };
            Ok::<Val, Error>((from..to).collect())
        }),
    ),
    (
        "builtins:enumerate",
        function!(async |args: Args, world: &World| {
            let all = items(first(&args), world).await?.into_iter().enumerate();
            Ok::<Val, Error>(
                all.map(|(place, item)| Val::tuple([place.into(), item]))
                    .collect(),
            )
        }),
    ),
    (
        "builtins:abs",
        function!(async |args: Args, world: &World| match first(&args) {
            value @ Val::Object(_) => world.call(value, "__abs__", Args::default()).await,
            value => Ok(value.number().map(f64::abs).into()),
        }),
    ),
    (
        "builtins:sum",
        function!(async |args: Args, world: &World| {
            Ok::<_, Error>(
                items(first(&args), world)
                    .await?
                    .iter()
                    .filter_map(Val::int)
                    .sum::<i128>(),
            )
        }),
    ),
    (
        "builtins:max",
        function!(async |args: Args, _: &World| Ok::<_, Error>(
            args.items.iter().filter_map(Val::int).max()
        )),
    ),
    (
        "builtins:pow",
        function!(async |args: Args, world: &World| {
            world
                .call(&world.name("operator:pow")?, "__call__", args)
                .await
        }),
    ),
    (
        "builtins:reversed",
        function!(async |args: Args, world: &World| {
            let mut all = items(first(&args), world).await?;
            all.reverse();
            Ok::<Val, Error>(all.into_iter().collect())
        }),
    ),
    ("builtins:dict.__len__", function!(length)),
    (
        "builtins:all",
        function!(async |args: Args, world: &World| Ok::<_, Error>(
            items(first(&args), world).await?.iter().all(Val::is_true)
        )),
    ),
    (
        "builtins:any",
        function!(async |args: Args, world: &World| Ok::<_, Error>(
            items(first(&args), world).await?.iter().any(Val::is_true)
        )),
    ),
    (
        "builtins:hash",
        function!(async |args: Args, _: &World| Ok::<_, Error>(first(&args).repr())),
    ),
    (
        "builtins:slice",
        class!(&[], async |args: Args, _: &World| {
            let mut parts = args.items.into_iter();
            let mut part = || parts.next().unwrap_or_default();
            Ok::<_, Error>(Val::object(Slice([part(), part(), part()])))
        }),
    ),
    (
        "builtins:open",
        function!(async |args: Args, world: &World| {
            world.call(&world.name("io:open")?, "__call__", args).await
        }),
    ),
    (
        "builtins:chr",
        function!(async |args: Args, _: &World| {
            Ok::<_, Error>(
                first(&args)
                    .int()
                    .and_then(|code| char::from_u32(code.try_into().ok()?))
                    .map(String::from),
            )
        }),
    ),
    (
        "builtins:str.join",
        function!(async |args: Args, world: &World| {
            let all: Vec<_> = items(&args.items[1], world)
                .await?
                .iter()
                .map(Val::to_text)
                .collect();
            Ok::<_, Error>(all.join(first(&args).text().unwrap_or_default()))
        }),
    ),
    (
        "builtins:str.encode",
        function!(async |args: Args, _: &World| Ok::<_, Error>(
            first(&args).to_text().into_bytes()
        )),
    ),
    (
        "builtins:str.replace",
        function!(async |args: Args, _: &World| {
            Ok::<_, Error>(
                first(&args)
                    .to_text()
                    .replace(&args.items[1].to_text(), &args.items[2].to_text()),
            )
        }),
    ),
    (
        "builtins:str.startswith",
        function!(async |args: Args, _: &World| {
            Ok::<_, Error>(first(&args).to_text().starts_with(&args.items[1].to_text()))
        }),
    ),
    (
        "builtins:str.endswith",
        function!(async |args: Args, _: &World| {
            Ok::<_, Error>(first(&args).to_text().ends_with(&args.items[1].to_text()))
        }),
    ),
    (
        "builtins:str.upper",
        function!(async |args: Args, _: &World| Ok::<_, Error>(
            first(&args).to_text().to_uppercase()
        )),
    ),
    (
        "builtins:str.strip",
        function!(async |args: Args, _: &World| Ok::<_, Error>(
            first(&args).to_text().trim().to_owned()
        )),
    ),
    (
        "builtins:bytes.decode",
        function!(async |args: Args, _: &World| {
            Ok::<_, Error>(
                String::from_utf8_lossy(first(&args).bytes().unwrap_or_default()).into_owned(),
            )
        }),
    ),
    (
        "builtins:bytes.hex",
        function!(async |args: Args, _: &World| {
            Ok::<_, Error>(
                first(&args)
                    .bytes()
                    .unwrap_or_default()
                    .iter()
                    .flat_map(|byte| format!("{byte:02x}").into_bytes())
                    .map(char::from)
                    .collect::<String>(),
            )
        }),
    ),
    (
        "builtins:list.append",
        function!(async |args: Args, _: &World| {
            if let Val::List(list) = first(&args) {
                list.items().push(args.items[1].clone());
            }
            Ok::<_, Error>(())
        }),
    ),
    (
        "builtins:dict.get",
        function!(async |args: Args, _: &World| {
            let Val::Dict(dict) = first(&args) else {
                panic!("no dictionary")
            };
            let found = dict
                .items()
                .get(&ferrmes_objects::Key(args.items[1].clone()))
                .cloned();
            Ok::<_, Error>(found.or_else(|| args.items.get(2).cloned()))
        }),
    ),
    (
        "builtins:dict.keys",
        function!(async |args: Args, world: &World| Ok::<Val, Error>(
            items(first(&args), world).await?.into_iter().collect()
        )),
    ),
    (
        "builtins:dict.values",
        function!(async |args: Args, _: &World| {
            let Val::Dict(dict) = first(&args) else {
                panic!("no dictionary")
            };
            Ok::<Val, Error>(dict.items().values().cloned().collect())
        }),
    ),
    (
        "builtins:dict.items",
        function!(async |args: Args, _: &World| {
            let Val::Dict(dict) = first(&args) else {
                panic!("no dictionary")
            };
            Ok::<Val, Error>(
                dict.items()
                    .iter()
                    .map(|(key, value)| Val::tuple([key.0.clone(), value.clone()]))
                    .collect(),
            )
        }),
    ),
    (
        "builtins:dict.__iter__",
        function!(async |args: Args, world: &World| iterator(first(&args), world).await),
    ),
    (
        "builtins:dict.__setitem__",
        function!(async |args: Args, world: &World| {
            world
                .call(&world.name("operator:setitem")?, "__call__", args)
                .await
        }),
    ),
    ("builtins:BaseException", Native::Error(&[])),
    (
        "builtins:Exception",
        Native::Error(&["builtins:BaseException"]),
    ),
    (
        "builtins:SystemExit",
        Native::Error(&["builtins:BaseException"]),
    ),
    (
        "builtins:KeyboardInterrupt",
        Native::Error(&["builtins:BaseException"]),
    ),
    ("builtins:ValueError", errors()),
    ("builtins:TypeError", errors()),
    ("builtins:RuntimeError", errors()),
    ("builtins:LookupError", errors()),
    ("builtins:ArithmeticError", errors()),
    ("builtins:AttributeError", errors()),
    ("builtins:StopIteration", errors()),
    ("builtins:OSError", errors()),
    ("builtins:EOFError", errors()),
    (
        "builtins:KeyError",
        Native::Error(&["builtins:LookupError"]),
    ),
    (
        "builtins:IndexError",
        Native::Error(&["builtins:LookupError"]),
    ),
    (
        "builtins:UnicodeError",
        Native::Error(&["builtins:ValueError"]),
    ),
    (
        "builtins:UnicodeDecodeError",
        Native::Error(&["builtins:UnicodeError"]),
    ),
    (
        "builtins:UnicodeEncodeError",
        Native::Error(&["builtins:UnicodeError"]),
    ),
    (
        "builtins:OverflowError",
        Native::Error(&["builtins:ArithmeticError"]),
    ),
    (
        "builtins:ZeroDivisionError",
        Native::Error(&["builtins:ArithmeticError"]),
    ),
    (
        "builtins:NotImplementedError",
        Native::Error(&["builtins:RuntimeError"]),
    ),
    ("builtins:FileNotFoundError", OS),
    ("builtins:FileExistsError", OS),
    ("builtins:PermissionError", OS),
    ("builtins:IsADirectoryError", OS),
    ("builtins:NotADirectoryError", OS),
    ("builtins:ProcessLookupError", OS),
    ("builtins:ChildProcessError", OS),
    ("builtins:TimeoutError", OS),
    ("builtins:BlockingIOError", OS),
    ("builtins:ConnectionError", OS),
    (
        "builtins:BrokenPipeError",
        Native::Error(&["builtins:ConnectionError"]),
    ),
    (
        "builtins:ConnectionRefusedError",
        Native::Error(&["builtins:ConnectionError"]),
    ),
    (
        "builtins:ConnectionResetError",
        Native::Error(&["builtins:ConnectionError"]),
    ),
    (
        "builtins:ConnectionAbortedError",
        Native::Error(&["builtins:ConnectionError"]),
    ),
];
