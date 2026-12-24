//! `dataclasses` and `enum`.

use std::sync::Arc;

use futures_util::future::BoxFuture;

use crate::{
    Args, Error, Names, Native, Object, Result, Val, World,
    builtins::{class, work},
    classes::{Class, ClassObject, Instance},
};

fn first(args: &Args) -> Val {
    args.items.first().cloned().unwrap_or_default()
}

/// `dataclasses.Field`.
struct Field {
    name: String,
    is_init: bool,
    is_shown: bool,
    is_compared: bool,
    is_only_named: bool,
    kind: Val,
    default: Val,
    make: Val,
}

impl Object for Field {
    fn class(&self) -> &'static str {
        "dataclasses:Field"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.as_str().into()),
            "init" => Some(self.is_init.into()),
            "repr" => Some(self.is_shown.into()),
            "compare" => Some(self.is_compared.into()),
            "kw_only" => Some(self.is_only_named.into()),
            "type" => Some(self.kind.clone()),
            "default" => Some(self.default.clone()),
            "default_factory" => Some(self.make.clone()),
            _ => None,
        }
    }
}

/// `dataclasses.MISSING`.
struct Missing;

impl Object for Missing {
    fn class(&self) -> &'static str {
        "dataclasses:_MISSING_TYPE"
    }
}

fn record_of(value: &Val) -> Option<Arc<Class>> {
    let class = value
        .as_object::<Instance>()
        .map(|object| Arc::clone(&object.class));
    let class = class.or_else(|| {
        value
            .as_object::<ClassObject>()
            .map(|class| Arc::clone(&class.0))
    });
    class.filter(|class| class.is_record())
}

/// The names and the `dataclasses.Field` of a class.
pub(crate) fn fields_of(class: &Class, world: &World) -> Vec<(String, Val)> {
    let fields = class.fields().iter().filter(|field| !field.is_only_init);
    fields
        .map(|field| {
            let read = |value: &Option<_>| {
                let missing = || world.name("dataclasses:MISSING").unwrap_or_default();
                value
                    .as_ref()
                    .map_or_else(missing, |value| world.read(value))
            };
            let value = Field {
                name: field.name.clone(),
                is_init: field.init,
                is_shown: field.repr,
                is_compared: field.compare,
                is_only_named: field.named,
                kind: world.read(&field.kind),
                default: read(&field.default),
                make: read(&field.make),
            };
            (field.name.clone(), Val::object(value))
        })
        .collect()
}

fn no_record(function: &str) -> Error {
    Error::new(
        "builtins:TypeError",
        format!("{function}() should be called on dataclass instances"),
    )
}

/// `dataclasses.asdict(value)`: all values in it are copies.
fn plain<'a>(value: &'a Val, factory: Option<&'a Val>, world: &'a World) -> BoxFuture<'a, Result> {
    Box::pin(async move {
        Ok(match value {
            Val::Object(_) => {
                if let Some(object) = value
                    .as_object::<Instance>()
                    .filter(|object| object.class.is_record())
                {
                    let mut pairs = Vec::new();
                    for (name, value) in object.record() {
                        pairs.push((name, plain(&value, factory, world).await?));
                    }
                    return match factory {
                        Some(factory) => {
                            let pairs: Val = pairs
                                .into_iter()
                                .map(|(name, value)| Val::tuple([name.into(), value]))
                                .collect();
                            world.call(factory, "__call__", Args::new([pairs])).await
                        }
                        None => Ok(pairs.into_iter().collect()),
                    };
                }
                let is_member = value
                    .as_object::<Instance>()
                    .is_some_and(|object| object.class.is_enumeration());
                if is_member {
                    return Ok(value.clone());
                }
                world
                    .call(
                        &world.look_up("copy:deepcopy").await?,
                        "__call__",
                        Args::new([value.clone()]),
                    )
                    .await?
            }
            Val::List(_) | Val::Tuple(_) => {
                let mut items = Vec::new();
                for item in world.items(value).await? {
                    items.push(plain(&item, factory, world).await?);
                }
                if matches!(value, Val::List(_)) {
                    items.into_iter().collect()
                } else {
                    Val::tuple(items)
                }
            }
            Val::Dict(dict) => {
                let mut pairs = Vec::new();
                let items = dict.items().clone();
                for (key, value) in &items {
                    pairs.push((
                        plain(&key.0, factory, world).await?,
                        plain(value, factory, world).await?,
                    ));
                }
                pairs.into_iter().collect()
            }
            other => other.clone(),
        })
    })
}

pub(crate) const NAMES: Names = &[
    (
        "dataclasses:MISSING",
        Native::Value(|| Val::object(Missing)),
    ),
    (
        "dataclasses:is_dataclass",
        work!(|args, _| Ok(record_of(&first(&args)).is_some().into())),
    ),
    (
        "dataclasses:fields",
        work!(|args, world| {
            let class = record_of(&first(&args)).ok_or_else(|| {
                Error::new(
                    "builtins:TypeError",
                    "must be called with a dataclass type or instance",
                )
            })?;
            Ok(Val::tuple(
                fields_of(&class, world).into_iter().map(|(_, field)| field),
            ))
        }),
    ),
    (
        "dataclasses:asdict",
        work!(|args, world| {
            let value = first(&args);
            if value
                .as_object::<Instance>()
                .is_none_or(|object| !object.class.is_record())
            {
                return Err(no_record("asdict"));
            }
            plain(&value, args.named("dict_factory"), world).await
        }),
    ),
    (
        "dataclasses:astuple",
        work!(|args, world| {
            let Some(object) = first(&args)
                .as_object::<Instance>()
                .filter(|object| object.class.is_record())
            else {
                return Err(no_record("astuple"));
            };
            let mut values = Vec::new();
            for (_, value) in object.record() {
                values.push(plain(&value, None, world).await?);
            }
            Ok(Val::tuple(values))
        }),
    ),
    (
        "dataclasses:replace",
        work!(|args, world| {
            let value = first(&args);
            let Some(object) = value
                .as_object::<Instance>()
                .filter(|object| object.class.is_record())
            else {
                return Err(no_record("replace"));
            };
            let mut all = Args {
                items: Vec::new(),
                named: args.named,
            };
            for field in object.class.fields() {
                let is_given = all.named.iter().any(|(name, _)| *name == field.name);
                if !field.init && is_given {
                    let text = format!(
                        "field {} is declared with init=False, it cannot be specified with replace()",
                        field.name
                    );
                    return Err(Error::new("builtins:TypeError", text));
                }
                if field.init
                    && !is_given
                    && let Some(value) = object.field(&field.name)
                {
                    all.named.push((field.name.clone(), value));
                }
            }
            world
                .call(
                    &Val::object(ClassObject(Arc::clone(&object.class))),
                    "__call__",
                    all,
                )
                .await
        }),
    ),
    ("copy:replace", Native::Same("dataclasses:replace")),
    ("enum:Enum", class!([], |_, _| Ok(Val::None))),
    ("enum:ReprEnum", class!(["enum:Enum"], |_, _| Ok(Val::None))),
    (
        "enum:StrEnum",
        class!(["builtins:str", "enum:ReprEnum"], |_, _| Ok(Val::None)),
    ),
    (
        "enum:IntEnum",
        class!(["builtins:int", "enum:ReprEnum"], |_, _| Ok(Val::None)),
    ),
    ("enum:Flag", class!(["enum:Enum"], |_, _| Ok(Val::None))),
];
