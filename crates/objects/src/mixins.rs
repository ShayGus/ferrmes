//! The methods that `collections.abc` gives to a class of Hermes. The class has only `__getitem__`, `__iter__`,
//! `__len__`, and for one that can change `__setitem__` and `__delitem__` too.

use crate::{Args, Dict, Error, Result, Val, World, classes::Class, types};

const READ: &[&str] = &["__contains__", "__eq__", "get", "items", "keys", "values"];
const CHANGE: &[&str] = &["clear", "pop", "popitem", "setdefault", "update"];

pub(crate) fn has(class: &Class, name: &str) -> bool {
    READ.contains(&name) && class.comes_from("collections.abc:Mapping")
        || CHANGE.contains(&name) && class.comes_from("collections.abc:MutableMapping")
}

/// `object[key]`, with `None` for a key that is not there.
async fn find(object: &Val, key: &Val, world: &World) -> Result<Option<Val>> {
    match world
        .call(object, "__getitem__", Args::new([key.clone()]))
        .await
    {
        Ok(value) => Ok(Some(value)),
        Err(error) if world.comes_from(error.class(), "builtins:KeyError") => Ok(None),
        Err(error) => Err(error),
    }
}

/// The keys and the values of now.
async fn pairs(object: &Val, world: &World) -> Result<Vec<(Val, Val)>> {
    let mut pairs = Vec::new();
    for key in world.items(object).await? {
        let value = world.call(object, "__getitem__", Args::new([key.clone()]));
        pairs.push((key, value.await?));
    }
    Ok(pairs)
}

async fn put(object: &Val, key: Val, value: Val, world: &World) -> Result {
    world
        .call(object, "__setitem__", Args::new([key, value]))
        .await
}

async fn remove(object: &Val, key: Val, world: &World) -> Result {
    world.call(object, "__delitem__", Args::new([key])).await
}

pub(crate) async fn call(object: &Val, name: &str, args: Args, world: &World) -> Result {
    let default = || args.items.get(1).cloned().unwrap_or_default();
    Ok(match name {
        "keys" => world.items(object).await?.into_iter().collect(),
        "values" => pairs(object, world)
            .await?
            .into_iter()
            .map(|(_, value)| value)
            .collect(),
        "items" => pairs(object, world)
            .await?
            .into_iter()
            .map(|(key, value)| Val::tuple([key, value]))
            .collect(),
        "__contains__" => find(object, args.need(0, "key")?, world)
            .await?
            .is_some()
            .into(),
        "__eq__" => {
            let own: Val = pairs(object, world).await?.into_iter().collect();
            let other = args.items.first().cloned().unwrap_or_default();
            if !matches!(other, Val::Dict(_)) && !world.has(&other, "keys").await {
                return Ok(false.into());
            }
            let content = Dict::default();
            types::update(&content, Args::new([other]), world).await?;
            own.is_equal(&Val::Dict(content.into())).into()
        }
        "get" => find(object, args.need(0, "key")?, world)
            .await?
            .or_else(|| args.get(1, "default").cloned())
            .unwrap_or_default(),
        "setdefault" => {
            let key = args.need(0, "key")?;
            if let Some(value) = find(object, key, world).await? {
                return Ok(value);
            }
            put(object, key.clone(), default(), world).await?;
            default()
        }
        "pop" => {
            let key = args.need(0, "key")?;
            match find(object, key, world).await? {
                Some(value) => {
                    remove(object, key.clone(), world).await?;
                    value
                }
                None if args.items.len() > 1 => default(),
                None => return Err(Error::with_args("builtins:KeyError", vec![key.clone()])),
            }
        }
        "popitem" => {
            let Some(key) = world.items(object).await?.into_iter().next() else {
                return Err(Error::with_args("builtins:KeyError", Vec::new()));
            };
            let value = world.call(object, "__getitem__", Args::new([key.clone()]));
            let value = value.await?;
            remove(object, key.clone(), world).await?;
            Val::tuple([key, value])
        }
        "clear" => {
            for key in world.items(object).await? {
                remove(object, key, world).await?;
            }
            Val::None
        }
        // "update"
        _ => {
            let more = Dict::default();
            types::update(&more, args, world).await?;
            let more = more.items().clone();
            for (key, value) in more {
                put(object, key.0, value, world).await?;
            }
            Val::None
        }
    })
}
