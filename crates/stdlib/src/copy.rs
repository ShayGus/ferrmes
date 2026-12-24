//! `copy`. An object that has fields of its own answers `__copy__` and `__deepcopy__`, as in Python. An object without
//! them never changes, and is its own copy.

use std::collections::HashMap;

use ferrmes_objects::{Dict, Set, Table};
use futures_util::future::BoxFuture;

use crate::{collections::Deque, prelude::*, types::Fields};

/// The copies that are made, by the place of the old object. An object that is twice in a value is one object in its
/// copy too.
type Done = HashMap<usize, Val>;

fn place(value: &Val) -> Option<usize> {
    Some(match value {
        Val::List(list) => Arc::as_ptr(list).addr(),
        Val::Dict(dict) => Arc::as_ptr(dict).addr(),
        Val::Object(object) => Arc::as_ptr(object).cast::<()>().addr(),
        _ => return None,
    })
}

async fn own_copy(value: &Val, name: &str, args: Args, world: &World) -> Result {
    match world.call(value, name, args).await {
        Err(error) if error.class() == "builtins:AttributeError" && error.text().contains(name) => {
            Ok(value.clone())
        }
        copy => copy,
    }
}

async fn copy(args: Args, world: &World) -> Result {
    let value = args.given(0, "x").unwrap_or(&Val::None);
    Ok(match value {
        Val::List(list) => list.items().clone().into_iter().collect(),
        Val::Dict(dict) => {
            let copy = Dict::default();
            copy.items().extend(dict.items().clone());
            Val::Dict(Arc::new(copy))
        }
        Val::Set(set) if !set.is_frozen => Val::Set(Arc::new(Set::new(set.items().clone(), false))),
        Val::Object(_) => {
            if let Some(own) = value.as_object::<Fields>() {
                let copy = Dict::default();
                copy.items().extend(own.fields.items().clone());
                return Ok(Val::object(Fields::new("types:SimpleNamespace", copy)));
            }
            let method = if value.as_object::<Deque>().is_some() {
                "copy"
            } else {
                "__copy__"
            };
            own_copy(value, method, Args::default(), world).await?
        }
        value => value.clone(),
    })
}

fn deep<'a>(value: &'a Val, done: &'a mut Done, world: &'a World) -> BoxFuture<'a, Result> {
    Box::pin(async move {
        if let Some(copy) = place(value).and_then(|place| done.get(&place)) {
            return Ok(copy.clone());
        }
        let place = place(value).unwrap_or_default();
        Ok(match value {
            Val::List(list) => {
                // The copy is known before its things, because a list can be in itself.
                let copy: Val = Val::from_iter::<[Val; 0]>([]);
                done.insert(place, copy.clone());
                let items = list.items().clone();
                for item in &items {
                    let item = deep(item, done, world).await?;
                    if let Val::List(copy) = &copy {
                        copy.items().push(item);
                    }
                }
                copy
            }
            Val::Tuple(items) => {
                let mut copy = Vec::new();
                for item in items.iter() {
                    copy.push(deep(item, done, world).await?);
                }
                Val::tuple(copy)
            }
            Val::Dict(dict) => {
                let copy = Arc::new(Dict::default());
                done.insert(place, Val::Dict(Arc::clone(&copy)));
                let items = dict.items().clone();
                for (key, item) in &items {
                    let key = deep(&key.0, done, world).await?;
                    let item = deep(item, done, world).await?;
                    copy.put(key, item);
                }
                Val::Dict(copy)
            }
            Val::Set(set) => {
                let items = set.items().clone();
                let mut copy = Table::new();
                for key in items.keys() {
                    copy.insert(deep(&key.0, done, world).await?.into(), Val::None);
                }
                Val::Set(Arc::new(Set::new(copy, set.is_frozen)))
            }
            Val::Object(_) => {
                if let Some(own) = value.as_object::<Fields>() {
                    let fields = Val::Dict(Arc::clone(&own.fields));
                    let copy = Dict::default();
                    if let Val::Dict(fields) = deep(&fields, done, world).await? {
                        copy.items().extend(fields.items().clone());
                    }
                    return Ok(Val::object(Fields::new("types:SimpleNamespace", copy)));
                }
                if value.as_object::<Deque>().is_some() {
                    let copy = world.call(value, "copy", Args::default()).await?;
                    let items = crate::any::Generic::items(world, value).await?;
                    world.call(&copy, "clear", Args::default()).await?;
                    for item in &items {
                        let item = deep(item, done, world).await?;
                        world.call(&copy, "append", Args::new([item])).await?;
                    }
                    return Ok(copy);
                }
                // The object makes its own copy, and needs the ones that are made for the things that it shares.
                let known: Val = done
                    .iter()
                    .map(|(place, copy)| (*place, copy.clone()))
                    .collect();
                let copy = own_copy(value, "__deepcopy__", Args::new([known]), world).await?;
                done.insert(place, copy.clone());
                copy
            }
            value => value.clone(),
        })
    })
}

async fn deepcopy(args: Args, world: &World) -> Result {
    let mut done = Done::new();
    if let Some(Val::Dict(known)) = args.get(1, "memo") {
        for (place, copy) in known.items().iter() {
            if let Some(place) = place.0.int().and_then(|place| usize::try_from(place).ok()) {
                done.insert(place, copy.clone());
            }
        }
    }
    let value = args.given(0, "x").unwrap_or(&Val::None);
    let copy = deep(value, &mut done, world).await?;
    if let Some(Val::Dict(known)) = args.get(1, "memo") {
        for (place, copy) in done {
            known.put(place, copy);
        }
    }
    Ok(copy)
}

pub(crate) static NAMES: Names = &[
    ("copy:copy", calls!(copy)),
    ("copy:deepcopy", calls!(deepcopy)),
    ("copy:Error", Native::Error(&["builtins:Exception"])),
];
