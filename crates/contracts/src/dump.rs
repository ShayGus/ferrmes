//! `model_dump` of `pydantic`: a message as plain values.

use ferrmes_objects::{Args, RecordKind, Result, Val, World};
use futures_util::future::BoxFuture;

use crate::{check::EXTRA, shape::shape};

#[derive(Clone, Copy)]
pub struct Form {
    /// Whether only values of JSON may be in it.
    is_json: bool,
    by_alias: bool,
    without_none: bool,
}

impl Form {
    pub fn of(args: &Args, is_json: bool) -> Self {
        let is_on = |name| args.named(name).is_some_and(Val::is_true);
        let mode = args.named("mode").and_then(Val::text);
        Self {
            is_json: is_json || mode == Some("json"),
            by_alias: is_on("by_alias"),
            without_none: is_on("exclude_none"),
        }
    }
}

pub fn dump<'a>(value: &'a Val, form: Form, world: &'a World) -> BoxFuture<'a, Result> {
    Box::pin(async move {
        Ok(match value {
            Val::List(list) => {
                let items = list.items().clone();
                all(&items, form, world).await?.into_iter().collect()
            }
            Val::Tuple(items) => {
                let items = all(items, form, world).await?;
                if form.is_json {
                    items.into_iter().collect()
                } else {
                    Val::tuple(items)
                }
            }
            Val::Dict(dict) => {
                let items = dict.items().clone();
                let mut pairs = Vec::with_capacity(items.len());
                for (key, value) in &items {
                    let value = dump(value, form, world).await?;
                    let key = dump(&key.0, form, world).await?;
                    pairs.push((key, value));
                }
                pairs.into_iter().collect()
            }
            Val::Object(_) => object(value, form, world).await?,
            _ => value.clone(),
        })
    })
}

async fn all(items: &[Val], form: Form, world: &World) -> Result<Vec<Val>> {
    let mut done = Vec::with_capacity(items.len());
    for item in items {
        done.push(dump(item, form, world).await?);
    }
    Ok(done)
}

async fn object(value: &Val, form: Form, world: &World) -> Result {
    let Some(shape) = shape(&world.class_of(value)) else {
        let member = world.record(value).filter(|_| form.is_json);
        return match member {
            Some(member) if member.kind == RecordKind::Member => world.get(value, "value").await,
            _ => Ok(value.clone()),
        };
    };
    if shape.root.is_some() {
        return dump(&world.get(value, "root").await?, form, world).await;
    }
    let mut pairs = Vec::new();
    for field in shape.fields.iter().filter(|field| !field.hidden) {
        let own = world.get(value, &field.name).await?;
        let name = if form.by_alias {
            field.outside()
        } else {
            &field.name
        };
        pairs.push((Val::from(name), dump(&own, form, world).await?));
    }
    if !shape.record
        && let Val::Dict(extra) = world.get(value, EXTRA).await?
    {
        let extra = extra.items().clone();
        for (name, value) in &extra {
            pairs.push((name.0.clone(), dump(value, form, world).await?));
        }
    }
    pairs.retain(|(_, value)| !(form.without_none && value.is_none()));
    Ok(pairs.into_iter().collect())
}
