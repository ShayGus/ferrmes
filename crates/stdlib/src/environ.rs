//! `os.environ`. A safe Rust program cannot change its own environment, so this table is the environment of the
//! gateway: its functions read it, and the programs that it starts get it.

use std::{
    env,
    ffi::OsString,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val};
use indexmap::IndexMap;

use crate::prelude::*;

static ALL: LazyLock<Mutex<IndexMap<String, String>>> = LazyLock::new(|| {
    let text = |text: OsString| text.to_string_lossy().into_owned();
    Mutex::new(
        env::vars_os()
            .map(|(name, value)| (text(name), text(value)))
            .collect(),
    )
});

/// How many times something changed it.
static CHANGES: AtomicU64 = AtomicU64::new(0);

/// A number that is another one after each change.
pub fn changes() -> u64 {
    CHANGES.load(Ordering::Acquire)
}

/// `os.environ.get(name)`.
pub fn get(name: &str) -> Option<String> {
    lock(&ALL).get(name).cloned()
}

/// `os.environ[name] = value`, or `os.environ.pop(name, None)`.
pub fn set(name: &str, value: Option<&str>) {
    let mut all = lock(&ALL);
    match value {
        Some(value) => drop(all.insert(name.to_owned(), value.to_owned())),
        None => drop(all.shift_remove(name)),
    }
    CHANGES.fetch_add(1, Ordering::Release);
}

/// All variables, for a program that starts now.
pub fn all() -> Vec<(String, String)> {
    let all = lock(&ALL);
    all.iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// The one object `os.environ`.
struct Environ;

impl Object for Environ {
    fn class(&self) -> &'static str {
        "os:_Environ"
    }

    fn repr(&self) -> Option<String> {
        Some(format!("environ({})", copy_all().repr()))
    }

    fn is_true(&self) -> bool {
        !lock(&ALL).is_empty()
    }
}

fn environ() -> Val {
    static ENVIRON: LazyLock<Arc<Environ>> = LazyLock::new(|| Arc::new(Environ));
    Val::Object(Arc::clone(&ENVIRON) as _)
}

fn copy_all() -> Val {
    all().into_iter().collect()
}

fn name_of(args: &Args, place: usize) -> Result<String> {
    checked(args.need(place, "key")?)
}

fn checked(value: &Val) -> Result<String> {
    text_of(value).ok_or_else(|| {
        let class = crate::arguments::class_name(value);
        type_error(format!("str expected, not {class}"))
    })
}

fn no_key(name: &str) -> Error {
    Error::new("builtins:KeyError", name)
}

fn put(name: &str, value: &Val) -> Result<()> {
    let value = checked(value)?;
    if name.is_empty() || name.contains('=') {
        return Err(os_error(22, &[]));
    }
    if name.contains('\0') || value.contains('\0') {
        return Err(value_error("embedded null byte"));
    }
    set(name, Some(&value));
    Ok(())
}

fn find(args: &Args) -> Result<Val> {
    let value = get(&name_of(args, 1)?);
    Ok(value.map_or_else(
        || args.given(2, "default").cloned().unwrap_or_default(),
        Val::from,
    ))
}

/// `os.getenv`, without the object as the first argument.
fn getenv(args: &Args) -> Result<Val> {
    let value = get(&name_of(args, 0)?);
    Ok(value.map_or_else(
        || args.given(1, "default").cloned().unwrap_or_default(),
        Val::from,
    ))
}

fn item(args: &Args) -> Result<String> {
    let name = name_of(args, 1)?;
    get(&name).ok_or_else(|| no_key(&name))
}

fn set_item(args: &Args) -> Result<()> {
    put(
        &name_of(args, 1)?,
        args.given(2, "value").unwrap_or(&Val::None),
    )
}

fn set_default(args: &Args) -> Result<Val> {
    let name = name_of(args, 1)?;
    if let Some(known) = get(&name) {
        return Ok(known.into());
    }
    let value = args.given(2, "value").cloned().unwrap_or_default();
    put(&name, &value)?;
    Ok(value)
}

fn delete(args: &Args) -> Result<()> {
    let name = name_of(args, 1)?;
    let old = lock(&ALL).shift_remove(&name);
    old.map(drop).ok_or_else(|| no_key(&name))
}

fn pop(args: &Args) -> Result<Val> {
    let name = name_of(args, 1)?;
    match lock(&ALL).shift_remove(&name) {
        Some(value) => Ok(value.into()),
        None => args
            .given(2, "default")
            .cloned()
            .ok_or_else(|| no_key(&name)),
    }
}

async fn update(args: Args, world: &World) -> Result<()> {
    if let Some(more) = args.items.get(1) {
        let more = match more {
            Val::Object(_) => world.call(more, "items", Args::default()).await?,
            more => more.clone(),
        };
        let pairs: Vec<(Val, Val)> = match &more {
            Val::Dict(more) => {
                let more = more.items();
                more.iter()
                    .map(|(name, value)| (name.0.clone(), value.clone()))
                    .collect()
            }
            more => {
                let mut pairs = Vec::new();
                for pair in world.items(more).await? {
                    let mut pair = world.items(&pair).await?.into_iter();
                    if let (Some(name), Some(value)) = (pair.next(), pair.next()) {
                        pairs.push((name, value));
                    }
                }
                pairs
            }
        };
        for (name, value) in pairs {
            put(&checked(&name)?, &value)?;
        }
    }
    for (name, value) in &args.named {
        put(name, value)?;
    }
    Ok(())
}

pub(crate) static NAMES: Names = &[
    ("os:environ", Native::Value(environ)),
    ("os:getenv", quick!(getenv)),
    (
        "os:_Environ",
        class!(
            &["collections.abc:MutableMapping"],
            quickly!(|_: &Args| Ok(environ()))
        ),
    ),
    ("os:_Environ.get", quick!(find)),
    ("os:_Environ.__getitem__", quick!(item)),
    ("os:_Environ.__setitem__", quick!(set_item)),
    ("os:_Environ.__delitem__", quick!(delete)),
    (
        "os:_Environ.__contains__",
        quick!(|args: &Args| Ok(get(&name_of(args, 1)?).is_some())),
    ),
    (
        "os:_Environ.__len__",
        quick!(|_: &Args| Ok(lock(&ALL).len())),
    ),
    (
        "os:_Environ.__iter__",
        quick!(|_: &Args| Ok(crate::iterate::over(keys()))),
    ),
    (
        "os:_Environ.keys",
        quick!(|_: &Args| Ok(keys().into_iter().collect::<Val>())),
    ),
    (
        "os:_Environ.values",
        quick!(|_: &Args| Ok(all().into_iter().map(|(_, value)| value).collect::<Val>())),
    ),
    (
        "os:_Environ.items",
        quick!(|_: &Args| Ok(all().into_iter().map(pair).collect::<Val>())),
    ),
    ("os:_Environ.copy", quick!(|_: &Args| Ok(copy_all()))),
    ("os:_Environ.pop", quick!(pop)),
    ("os:_Environ.setdefault", quick!(set_default)),
    ("os:_Environ.update", calls!(update)),
];

fn keys() -> Vec<Val> {
    all().into_iter().map(|(name, _)| name.into()).collect()
}

fn pair((name, value): (String, String)) -> Val {
    Val::tuple([name.into(), value.into()])
}
