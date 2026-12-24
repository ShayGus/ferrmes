//! The names of the module `builtins` of Python.

use std::{
    collections::hash_map::DefaultHasher,
    hash::Hasher,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use crate::{
    Args, Error, Names, Native, Object, Result, Val, World,
    above::Above,
    asyncio,
    bytearray::ByteArray,
    classes::{ClassObject, Instance, class_name, short},
    codec::Codec,
    error::ErrorObject,
    format,
    frame::number_of,
    function::Function,
    records,
    steps::{Answers, Items},
    threads,
    types::{self, Lazy, Slice},
    value::Set,
};

/// `object.__setattr__(value, name, new)`: a property or a descriptor of the class counts first.
async fn set_field(args: Args, world: &World) -> Result {
    let name = args.text(1, "name")?;
    let new = args.items.get(2).cloned().unwrap_or_default();
    let object = first(&args);
    if world.set_through_class(&object, name, &new).await? {
        return Ok(Val::None);
    }
    match object {
        Val::Object(object) if object.set(name, new) => Ok(Val::None),
        _ => Err(Error::no_field("builtins:object", name)),
    }
}

/// All names of this package.
pub(crate) const NAMES: &[Names] = &[
    OWN,
    ERRORS,
    asyncio::NAMES,
    threads::NAMES,
    records::NAMES,
    crate::modules::NAMES,
    crate::CONTEXT_NAMES,
];

/// A function of the list, written as a closure that gives a future.
macro_rules! work {
    (|$args:pat_param, $world:pat_param| $body:expr) => {
        $crate::Native::Function(|$args, $world| Box::pin(async move { $body }))
    };
}
pub(crate) use work;

macro_rules! class {
    ([$($base:literal),*], |$args:pat_param, $world:pat_param| $body:expr) => {
        $crate::Native::Class { bases: &[$($base),*], make: |$args, $world| Box::pin(async move { $body }) }
    };
}
pub(crate) use class;

fn wrong(class: &str, text: impl Into<Val>) -> Error {
    Error::new(&format!("builtins:{class}"), text)
}

fn first(args: &Args) -> Val {
    args.items.first().cloned().unwrap_or_default()
}

/// An argument that can be `None`.
fn given(args: &Args, place: usize, name: &str) -> Option<Val> {
    let named = args
        .named
        .iter()
        .find(|(known, _)| known == name)
        .map(|(_, value)| value);
    args.items.get(place).or(named).cloned()
}

async fn all_items(args: &Args, world: &World) -> Result<Vec<Val>> {
    match args.items.first() {
        Some(value) => world.items(value).await,
        None => Ok(Vec::new()),
    }
}

/// `hash(value)`.
pub(crate) fn hash(value: &Val) -> i64 {
    let key = match value {
        Val::Object(object) => object.key(),
        _ => None,
    };
    if let Some(number) = key.as_ref().unwrap_or(value).int() {
        return i64::try_from(number).unwrap_or_default();
    }
    let mut state = DefaultHasher::new();
    value.add_to(&mut state);
    state.finish().cast_signed() >> 3
}

const OWN: Names = &[
    ("builtins:None", Native::Value(|| Val::None)),
    ("builtins:True", Native::Value(|| true.into())),
    ("builtins:False", Native::Value(|| false.into())),
    ("builtins:Ellipsis", Native::Value(|| Val::object(Plain))),
    (
        "builtins:NotImplemented",
        Native::Value(|| Val::object(Plain)),
    ),
    ("builtins:object", class!([], |_, _| Ok(Val::object(Plain)))),
    (
        "builtins:object.__new__",
        work!(|args, world| Ok(empty(&first(&args), world))),
    ),
    ("builtins:object.__init__", work!(|_, _| Ok(Val::None))),
    (
        "builtins:object.__setattr__",
        Native::Function(|args, world| Box::pin(set_field(args, world))),
    ),
    (
        "builtins:super",
        class!([], |args, world| Above::of(
            args.need(0, "type")?,
            args.need(1, "object")?,
            world
        )),
    ),
    (
        "builtins:type",
        class!([], |args, world| Ok(world.type_of(&first(&args)))),
    ),
    (
        "builtins:bool",
        class!(["builtins:int"], |args, world| Ok(world
            .is_true(&first(&args))
            .await?
            .into())),
    ),
    (
        "builtins:int",
        class!([], |args, world| int(&args, world).await),
    ),
    (
        "builtins:int.from_bytes",
        work!(|args, _| {
            let value = first(&args);
            let mut bytes = value.bytes().unwrap_or_default().to_vec();
            if args
                .get(1, "byteorder")
                .is_some_and(|order| order.to_text() == "little")
            {
                bytes.reverse();
            }
            Ok(bytes
                .iter()
                .fold(0_i128, |number, byte| number << 8 | i128::from(*byte))
                .into())
        }),
    ),
    (
        "builtins:float",
        class!([], |args, world| float(&args, world).await),
    ),
    (
        "builtins:str",
        class!([], |args, world| {
            let value = first(&args);
            if let (Some(bytes), true) = (
                value.bytes(),
                args.items.len() > 1 || !args.named.is_empty(),
            ) {
                let more = Args {
                    items: args.items[1..].to_vec(),
                    named: args.named.clone(),
                };
                return types::call(&Val::from(bytes.to_vec()), "decode", more, world).await;
            }
            Ok(if args.items.is_empty() {
                "".into()
            } else {
                world.text(&value).await?.into()
            })
        }),
    ),
    (
        "builtins:str.__new__",
        work!(|args, world| crate::classes::new_text(args, world).await),
    ),
    (
        "builtins:bytes",
        class!([], |args, world| bytes(&args, world).await),
    ),
    (
        "builtins:bytearray",
        class!(["collections.abc:MutableSequence"], |args, world| {
            ByteArray::make(&args, world).await
        }),
    ),
    ("builtins:memoryview", Native::Same("builtins:bytes")),
    (
        "builtins:bytes.fromhex",
        work!(|args, _| {
            let text: String = args.text(0, "string")?.split_ascii_whitespace().collect();
            let pairs = text
                .as_bytes()
                .chunks(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap_or_default(), 16));
            let bytes = pairs.collect::<std::result::Result<Vec<_>, _>>();
            bytes.map(Val::from).map_err(|_| {
                wrong(
                    "ValueError",
                    "non-hexadecimal number found in fromhex() arg",
                )
            })
        }),
    ),
    (
        "builtins:list",
        class!(["collections.abc:MutableSequence"], |args, world| Ok(
            all_items(&args, world).await?.into_iter().collect()
        )),
    ),
    (
        "builtins:tuple",
        class!(["collections.abc:Sequence"], |args, world| Ok(Val::tuple(
            all_items(&args, world).await?
        ))),
    ),
    (
        "builtins:set",
        class!(["collections.abc:MutableSet"], |args, world| {
            Ok(Val::Set(Arc::new(Set::new(
                types::keys(all_items(&args, world).await?)?,
                false,
            ))))
        }),
    ),
    (
        "builtins:frozenset",
        class!(["collections.abc:Set"], |args, world| {
            Ok(Val::Set(Arc::new(Set::new(
                types::keys(all_items(&args, world).await?)?,
                true,
            ))))
        }),
    ),
    (
        "builtins:dict",
        class!(["collections.abc:MutableMapping"], |args, world| {
            let dict = crate::Dict::default();
            types::update(&dict, args, world).await?;
            Ok(Val::Dict(Arc::new(dict)))
        }),
    ),
    (
        "builtins:dict.fromkeys",
        work!(|args, world| {
            let value = args.items.get(1).cloned().unwrap_or_default();
            Ok(all_items(&args, world)
                .await?
                .into_iter()
                .map(|key| (key, value.clone()))
                .collect())
        }),
    ),
    (
        "builtins:slice",
        class!([], |args, _| {
            let part = |place: usize| args.items.get(place).and_then(Val::int);
            let one = args.items.len() == 1;
            Ok(Val::object(Slice {
                start: if one { None } else { part(0) },
                stop: part(usize::from(!one)),
                step: part(2),
            }))
        }),
    ),
    (
        "builtins:range",
        class!([], |args, _| {
            let part = |place: usize| args.items.get(place).and_then(Val::int);
            let (start, stop) = if args.items.len() == 1 {
                (0, part(0))
            } else {
                (part(0).unwrap_or_default(), part(1))
            };
            let (stop, step) = (stop.unwrap_or_default(), part(2).unwrap_or(1));
            let mut all = Vec::new();
            let mut at = start;
            while step != 0 && if step > 0 { at < stop } else { at > stop } {
                all.push(at.into());
                at += step;
            }
            Ok(Items::of(all))
        }),
    ),
    ("builtins:property", class!([], |args, _| Ok(first(&args)))),
    (
        "builtins:staticmethod",
        class!([], |args, _| Ok(first(&args))),
    ),
    (
        "builtins:classmethod",
        class!([], |args, _| Ok(first(&args))),
    ),
    (
        "builtins:map",
        class!(["collections.abc:Iterator"], |mut args, world| {
            let function = args.items.remove(0);
            Lazy::of("map", function, &args.items, 0, world).await
        }),
    ),
    (
        "builtins:filter",
        class!(["collections.abc:Iterator"], |mut args, world| {
            let function = args.items.remove(0);
            Lazy::of("filter", function, &args.items, 0, world).await
        }),
    ),
    (
        "builtins:zip",
        class!(["collections.abc:Iterator"], |args, world| {
            if args.named("strict").is_some_and(Val::is_true) {
                let mut lengths = Vec::new();
                for source in &args.items {
                    lengths.push(world.items(source).await?);
                }
                if let Some(place) = lengths
                    .iter()
                    .position(|items| items.len() != lengths[0].len())
                {
                    let is_shorter = lengths[place].len() < lengths[0].len();
                    let how = if is_shorter { "shorter" } else { "longer" };
                    return Err(wrong(
                        "ValueError",
                        format!(
                            "zip() argument {} is {how} than argument {place}",
                            place + 1
                        ),
                    ));
                }
                let sources: Vec<Val> = lengths
                    .into_iter()
                    .map(|items| items.into_iter().collect())
                    .collect();
                return Lazy::of("zip", Val::None, &sources, 0, world).await;
            }
            Lazy::of("zip", Val::None, &args.items, 0, world).await
        }),
    ),
    (
        "builtins:enumerate",
        class!(["collections.abc:Iterator"], |args, world| {
            let start = args.get(1, "start").and_then(Val::int).unwrap_or_default();
            Lazy::of("enumerate", Val::None, &args.items[..1], start, world).await
        }),
    ),
    (
        "builtins:getattr",
        work!(|args, world| {
            let value = first(&args);
            let name = args.text(1, "name")?;
            match world.look(&value, name).await {
                Ok(Some(found)) => Ok(found),
                Ok(None) => args
                    .items
                    .get(2)
                    .cloned()
                    .ok_or_else(|| Error::no_field(&world.class_of(&value), name)),
                Err(error) if world.comes_from(error.class(), "builtins:AttributeError") => {
                    args.items.get(2).cloned().ok_or(error)
                }
                Err(error) => Err(error),
            }
        }),
    ),
    (
        "builtins:setattr",
        work!(|args, world| {
            world
                .set(
                    &first(&args),
                    args.text(1, "name")?,
                    args.items.get(2).cloned().unwrap_or_default(),
                )
                .await?;
            Ok(Val::None)
        }),
    ),
    (
        "builtins:delattr",
        work!(|args, world| world
            .call(
                &first(&args),
                "__delattr__",
                Args::new([args.need(1, "name")?.clone()])
            )
            .await),
    ),
    (
        "builtins:hasattr",
        work!(|args, world| {
            let found = world.look(&first(&args), args.text(1, "name")?).await;
            match found {
                Ok(found) => Ok(found.is_some().into()),
                Err(error) if world.comes_from(error.class(), "builtins:AttributeError") => {
                    Ok(false.into())
                }
                Err(error) => Err(error),
            }
        }),
    ),
    (
        "builtins:isinstance",
        work!(
            |args, world| Ok(is_instance(&first(&args), args.need(1, "class")?, world)
                .await?
                .into())
        ),
    ),
    (
        "builtins:issubclass",
        work!(|args, world| {
            let class = class_name(&first(&args))
                .ok_or_else(|| wrong("TypeError", "issubclass() arg 1 must be a class"))?;
            let bases = match args.need(1, "class")? {
                Val::Tuple(items) => items.to_vec(),
                other => vec![other.clone()],
            };
            Ok(bases
                .iter()
                .filter_map(class_name)
                .any(|base| world.comes_from(&class, &base))
                .into())
        }),
    ),
    (
        "builtins:callable",
        work!(|args, world| Ok(can_call(&first(&args), world).into())),
    ),
    (
        "builtins:id",
        work!(|args, _| Ok(number_of(&first(&args)).into())),
    ),
    (
        "builtins:hash",
        work!(|args, world| world.call(&first(&args), "__hash__", Args::default()).await),
    ),
    (
        "builtins:len",
        work!(|args, world| {
            let value = first(&args);
            match &value {
                Val::Object(_) => {
                    if let Some(content) = value
                        .as_object::<Instance>()
                        .and_then(|object| object.content())
                        && !world.has(&value, "__len__").await
                    {
                        return Ok(types::length(&content).into());
                    }
                    world.call(&value, "__len__", Args::default()).await
                }
                Val::None | Val::Bool(_) | Val::Int(_) | Val::Float(_) => Err(wrong(
                    "TypeError",
                    format!(
                        "object of type '{}' has no len()",
                        short(types::class(&value))
                    ),
                )),
                other => Ok(types::length(other).into()),
            }
        }),
    ),
    (
        "builtins:iter",
        work!(|args, world| match args.items.get(1) {
            Some(end) => Ok(Val::object(Answers {
                function: first(&args),
                end: end.clone(),
            })),
            None => world.iterator(&first(&args)).await,
        }),
    ),
    (
        "builtins:reversed",
        work!(|args, world| {
            let mut items = world.items(&first(&args)).await?;
            items.reverse();
            Ok(Items::of(items))
        }),
    ),
    (
        "builtins:next",
        work!(|args, world| {
            let steps = first(&args);
            match (world.next(&steps).await?, args.items.get(1)) {
                (Some(value), _) => Ok(value),
                (None, Some(default)) => Ok(default.clone()),
                (None, None) => Err(Error::with_args("builtins:StopIteration", Vec::new())),
            }
        }),
    ),
    (
        "builtins:aiter",
        work!(|args, world| world
            .call(&first(&args), "__aiter__", Args::default())
            .await),
    ),
    (
        "builtins:anext",
        work!(|args, world| world
            .call(&first(&args), "__anext__", Args::default())
            .await),
    ),
    (
        "builtins:any",
        work!(|args, world| {
            let steps = world.iterator(&first(&args)).await?;
            while let Some(value) = world.next(&steps).await? {
                if world.is_true(&value).await? {
                    return Ok(true.into());
                }
            }
            Ok(false.into())
        }),
    ),
    (
        "builtins:all",
        work!(|args, world| {
            let steps = world.iterator(&first(&args)).await?;
            while let Some(value) = world.next(&steps).await? {
                if !world.is_true(&value).await? {
                    return Ok(false.into());
                }
            }
            Ok(true.into())
        }),
    ),
    (
        "builtins:sum",
        work!(|args, world| {
            let mut sum = given(&args, 1, "start").unwrap_or_else(|| 0.into());
            for item in world.items(&first(&args)).await? {
                // A number does not know how to add an amount, but the amount does.
                let is_turned =
                    !matches!(sum, Val::Object(_)) && has_method(&item, "__radd__", world).await;
                sum = if is_turned {
                    world.call(&item, "__radd__", Args::new([sum])).await?
                } else {
                    world.call(&sum, "__add__", Args::new([item])).await?
                };
            }
            Ok(sum)
        }),
    ),
    (
        "builtins:min",
        work!(|args, world| best(args, false, world).await),
    ),
    (
        "builtins:max",
        work!(|args, world| best(args, true, world).await),
    ),
    (
        "builtins:sorted",
        work!(|args, world| {
            let items = world.items(&first(&args)).await?;
            let is_reverse = args.named("reverse").is_some_and(Val::is_true);
            Ok(types::sorted(items, args.named("key"), is_reverse, world)
                .await?
                .into_iter()
                .collect())
        }),
    ),
    (
        "builtins:abs",
        work!(|args, world| world.call(&first(&args), "__abs__", Args::default()).await),
    ),
    (
        "builtins:round",
        work!(|args, world| {
            let value = first(&args);
            if has_method(&value, "__round__", world).await {
                let places = args.get(1, "ndigits").cloned();
                return world.call(&value, "__round__", Args::new(places)).await;
            }
            round(&args)
        }),
    ),
    (
        "builtins:divmod",
        work!(|args, world| {
            let other = Args::new([args.need(1, "other")?.clone()]);
            let whole = world
                .call(&first(&args), "__floordiv__", other.clone())
                .await?;
            Ok(Val::tuple([
                whole,
                world.call(&first(&args), "__mod__", other).await?,
            ]))
        }),
    ),
    (
        "builtins:pow",
        work!(|args, world| world
            .call(
                &first(&args),
                "__pow__",
                Args::new([args.need(1, "exp")?.clone()])
            )
            .await),
    ),
    (
        "builtins:chr",
        work!(|args, _| {
            let letter = args
                .need(0, "i")?
                .int()
                .and_then(|code| u32::try_from(code).ok())
                .and_then(char::from_u32);
            letter
                .map(|letter| letter.to_string().into())
                .ok_or_else(|| wrong("ValueError", "chr() arg not in range(0x110000)"))
        }),
    ),
    (
        "builtins:ord",
        work!(|args, _| Ok(args.text(0, "c")?.chars().next().map(u32::from).into())),
    ),
    (
        "builtins:repr",
        work!(|args, world| {
            let value = first(&args);
            if matches!(value, Val::Object(_)) {
                world.call(&value, "__repr__", Args::default()).await
            } else {
                Ok(value.repr().into())
            }
        }),
    ),
    (
        "builtins:ascii",
        work!(|args, _| {
            let shown = first(&args).repr();
            let shown = Codec::Ascii.encode(&shown, "backslashreplace")?;
            Ok(String::from_utf8_lossy(&shown).into_owned().into())
        }),
    ),
    (
        "builtins:hex",
        work!(|args, _| {
            let number = args.need(0, "number")?.int().unwrap_or_default();
            Ok(format!(
                "{}0x{:x}",
                if number < 0 { "-" } else { "" },
                number.unsigned_abs()
            )
            .into())
        }),
    ),
    (
        "builtins:format",
        work!(|args, world| {
            let rule = args
                .get(1, "format_spec")
                .and_then(Val::text)
                .unwrap_or_default();
            Ok(format::format(&first(&args), rule, world).await?.into())
        }),
    ),
    (
        "builtins:vars",
        work!(|args, world| world.get(&first(&args), "__dict__").await),
    ),
    (
        "builtins:dir",
        work!(|args, world| {
            let fields = world.get(&first(&args), "__dict__").await?;
            Ok(world.items(&fields).await?.into_iter().collect())
        }),
    ),
    (
        "builtins:__import__",
        work!(|args, world| {
            let name = args.text(0, "name")?;
            let is_whole = given(&args, 3, "fromlist").is_some_and(|names| names.is_true());
            world.name(if is_whole {
                name
            } else {
                name.split('.').next().unwrap_or_default()
            })
        }),
    ),
    (
        "importlib:import_module",
        work!(|args, world| world.name(args.text(0, "name")?)),
    ),
    (
        "builtins:print",
        work!(|args, world| print(&args, world).await),
    ),
];

/// An object without any fields, for example to mark a place.
struct Plain;

impl Object for Plain {
    fn class(&self) -> &'static str {
        "builtins:object"
    }
}

/// `object.__new__(class)`.
fn empty(class: &Val, world: &World) -> Val {
    match class.as_object::<ClassObject>() {
        Some(class) if world.comes_from(&class.0.name, "builtins:BaseException") => {
            Error::with_args(&class.0.name, Vec::new()).into()
        }
        Some(class) => Val::Object(Instance::empty(&class.0)),
        None => Val::object(Plain),
    }
}

/// Whether `value(...)` works.
pub(crate) fn can_call(value: &Val, world: &World) -> bool {
    match value {
        Val::Object(object) => {
            const KNOWN: [&str; 6] = [
                "builtins:function",
                "builtins:method",
                "builtins:builtin_function_or_method",
                "builtins:type",
                "functools:partial",
                "builtins:proxy",
            ];
            let is_known = KNOWN.contains(&object.class()) || object.has("__call__");
            is_known
                || value
                    .as_object::<Instance>()
                    .is_some_and(|object| object.class.has("__call__", world))
        }
        _ => false,
    }
}

/// `isinstance(value, class)`, also with a tuple and with `A | B`.
pub(crate) async fn is_instance(value: &Val, class: &Val, world: &World) -> Result<bool> {
    let mut left = vec![class.clone()];
    while let Some(class) = left.pop() {
        if let Val::Tuple(items) = &class {
            left.extend(items.iter().cloned());
            continue;
        }
        let Some(name) = class_name(&class) else {
            if class.is_none() && value.is_none() {
                return Ok(true);
            }
            // `A | B`.
            if let Some(Val::Tuple(items)) = world.look(&class, "__args__").await? {
                left.extend(items.iter().cloned());
            }
            continue;
        };
        let is_it = match name.as_str() {
            "collections.abc:Callable" | "typing:Callable" => can_call(value, world),
            "collections.abc:Awaitable" | "collections.abc:Coroutine" | "types:CoroutineType" => {
                crate::task::can_wait(value)
                    && (name.ends_with("Awaitable")
                        || world.class_of(value) == "builtins:coroutine")
            }
            "collections.abc:Hashable" => !matches!(value, Val::List(_) | Val::Dict(_)),
            "types:NoneType" | "builtins:NoneType" => value.is_none(),
            "types:ModuleType" => world.is_a(value, "builtins:module"),
            "types:FunctionType" => world.is_a(value, "builtins:function"),
            "types:MethodType" => world.is_a(value, "builtins:method"),
            _ => world.is_a(value, &name),
        };
        if is_it {
            return Ok(true);
        }
        // A class with `typing.Protocol` takes each object that has its names.
        if let Some(class) = world.class(&name).filter(|class| class.is_protocol()) {
            let mut has_all = matches!(value, Val::Object(_));
            for name in class.own_names() {
                has_all = has_all && world.has(value, name).await;
            }
            if has_all {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

async fn int(args: &Args, world: &World) -> Result {
    let value = first(args);
    let plain = match &value {
        Val::Object(object) => object.key().filter(|key| !matches!(key, Val::Tuple(_))),
        other => Some(other.clone()),
    };
    match plain {
        Some(Val::None) if args.items.is_empty() => Ok(0.into()),
        Some(Val::Text(text)) => {
            let base = args
                .get(1, "base")
                .and_then(Val::int)
                .and_then(|base| u32::try_from(base).ok())
                .unwrap_or(10);
            let digits = ferrmes_base::python::strip(&text).replace('_', "");
            let small = digits.to_ascii_lowercase();
            let cut = |prefix: &str| small.strip_prefix(prefix).map(str::to_owned);
            let (digits, base) = match base {
                16 => (cut("0x").unwrap_or(digits), 16),
                8 => (cut("0o").unwrap_or(digits), 8),
                2 => (cut("0b").unwrap_or(digits), 2),
                base => (digits, base),
            };
            let digits: String = digits
                .chars()
                .map(|letter| digit(letter).unwrap_or(letter))
                .collect();
            let number = i128::from_str_radix(&digits, base).ok();
            number.map(Val::from).ok_or_else(|| {
                wrong(
                    "ValueError",
                    format!(
                        "invalid literal for int() with base {base}: {}",
                        value.repr()
                    ),
                )
            })
        }
        Some(Val::Bytes(bytes)) => {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let base = args.get(1, "base").and_then(Val::int).unwrap_or(10);
            let number = u32::try_from(base)
                .ok()
                .and_then(|base| i128::from_str_radix(text.trim(), base).ok());
            number.map(Val::from).ok_or_else(|| {
                wrong(
                    "ValueError",
                    format!(
                        "invalid literal for int() with base {base}: {}",
                        value.repr()
                    ),
                )
            })
        }
        Some(number) if number.number().is_some() => format::whole(&number),
        _ => {
            for name in ["__int__", "__index__"] {
                if world.has(&value, name).await {
                    return world.call(&value, name, Args::default()).await;
                }
            }
            let class = short(&world.class_of(&value)).to_owned();
            Err(wrong(
                "TypeError",
                format!(
                    "int() argument must be a string, a bytes-like object or a real number, not '{class}'"
                ),
            ))
        }
    }
}

/// The digits of other languages count too.
fn digit(letter: char) -> Option<char> {
    if letter.is_ascii() {
        return None;
    }
    // Each language has its ten digits in one row, and the first one is a zero.
    let is_digit = letter.is_numeric();
    let start = (0..10)
        .take_while(|back| char::from_u32(u32::from(letter) - back).is_some_and(char::is_numeric))
        .last()?;
    is_digit.then(|| char::from_digit(start, 10)).flatten()
}

async fn float(args: &Args, world: &World) -> Result {
    let value = first(args);
    if args.items.is_empty() {
        return Ok(0.0.into());
    }
    if let Some(text) = value.text() {
        let text = ferrmes_base::python::strip(text).replace('_', "");
        let is_good = !text.is_empty() && !text.to_ascii_lowercase().contains("infinit")
            || text.to_ascii_lowercase().ends_with("infinity");
        return text
            .parse::<f64>()
            .ok()
            .filter(|_| is_good)
            .map(Val::from)
            .ok_or_else(|| {
                wrong(
                    "ValueError",
                    format!("could not convert string to float: {}", value.repr()),
                )
            });
    }
    if let Some(number) = value.number() {
        return Ok(number.into());
    }
    if world.has(&value, "__float__").await {
        return world.call(&value, "__float__", Args::default()).await;
    }
    let class = short(&world.class_of(&value)).to_owned();
    Err(wrong(
        "TypeError",
        format!("float() argument must be a string or a real number, not '{class}'"),
    ))
}

pub(crate) async fn bytes(args: &Args, world: &World) -> Result {
    let value = first(args);
    match &value {
        Val::Bytes(_) => Ok(value),
        Val::Text(_) => {
            let more = Args {
                items: args.items[1..].to_vec(),
                named: args.named.clone(),
            };
            types::call(&value, "encode", more, world).await
        }
        Val::Int(count) => Ok(vec![0_u8; usize::try_from(*count).unwrap_or_default()].into()),
        Val::None if args.items.is_empty() => Ok(Vec::new().into()),
        Val::Object(_) if world.has(&value, "__bytes__").await => {
            world.call(&value, "__bytes__", Args::default()).await
        }
        _ => {
            let items = world.items(&value).await?;
            let bytes: Option<Vec<u8>> = items
                .iter()
                .map(|item| u8::try_from(item.int()?).ok())
                .collect();
            bytes
                .map(Val::from)
                .ok_or_else(|| wrong("ValueError", "bytes must be in range(0, 256)"))
        }
    }
}

async fn best(args: Args, is_max: bool, world: &World) -> Result {
    let items = if args.items.len() == 1 {
        world.items(&args.items[0]).await?
    } else {
        args.items.clone()
    };
    let key = args.named("key").cloned();
    let mut found: Option<(Val, Val)> = None;
    for item in items {
        let own = match &key {
            Some(function) => {
                world
                    .call(function, "__call__", Args::new([item.clone()]))
                    .await?
            }
            None => item.clone(),
        };
        let is_better = match &found {
            Some((best, _)) if is_max => world.compare(&own, best).await?.is_gt(),
            Some((best, _)) => world.compare(&own, best).await?.is_lt(),
            None => true,
        };
        if is_better {
            found = Some((own, item));
        }
    }
    let default = args
        .named
        .into_iter()
        .find(|(name, _)| name == "default")
        .map(|(_, value)| value);
    let empty = || {
        wrong(
            "ValueError",
            format!(
                "{}() iterable argument is empty",
                if is_max { "max" } else { "min" }
            ),
        )
    };
    found.map(|(_, item)| item).or(default).ok_or_else(empty)
}

/// Whether this is an object with its own way to do it, such as an amount of money.
async fn has_method(value: &Val, name: &str, world: &World) -> bool {
    matches!(value, Val::Object(_)) && world.has(value, name).await
}

fn round(args: &Args) -> Result {
    let value = first(args);
    let digits = args.get(1, "ndigits").and_then(Val::int);
    if let (Some(number), None | Some(0..)) = (value.int(), digits) {
        return Ok(number.into());
    }
    let number = value.number().unwrap_or_default();
    let Some(digits) = digits else {
        return format::whole(&number.round_ties_even().into());
    };
    // The text of a number is rounded from its exact value, as Python does it.
    if let Ok(digits) = usize::try_from(digits) {
        let text = format!("{number:.digits$}");
        return Ok(text.parse::<f64>().unwrap_or(number).into());
    }
    let unit = 10_f64.powi(i32::try_from(-digits).unwrap_or_default());
    Ok(((number / unit).round_ties_even() * unit).into())
}

async fn print(args: &Args, world: &World) -> Result {
    let mut parts = Vec::with_capacity(args.items.len());
    for item in &args.items {
        parts.push(world.text(item).await?);
    }
    let sign = args
        .named("sep")
        .map_or_else(|| " ".to_owned(), Val::to_text);
    let end = args
        .named("end")
        .map_or_else(|| "\n".to_owned(), Val::to_text);
    let text = parts.join(&sign) + &end;
    let to = match args.named("file") {
        Some(file) => file.clone(),
        None => world.name("sys:stdout")?,
    };
    let value = world.call(&to, "write", Args::new([text.into()])).await?;
    world.wait(value).await?;
    if args.named("flush").is_some_and(Val::is_true) {
        world.call(&to, "flush", Args::default()).await?;
    }
    Ok(Val::None)
}

/// The classes that a class of `collections.abc` comes from.
pub(crate) fn abstract_bases(class: &str) -> &'static [&'static str] {
    match class {
        "collections.abc:MutableMapping" => &["collections.abc:Mapping"],
        "collections.abc:MutableSequence" | "builtins:str" | "builtins:bytes" => {
            &["collections.abc:Sequence"]
        }
        "collections.abc:MutableSet" => &["collections.abc:Set"],
        "collections.abc:Mapping" | "collections.abc:Set" => &["collections.abc:Collection"],
        "collections.abc:Sequence" => &["collections.abc:Reversible", "collections.abc:Collection"],
        "collections.abc:Collection" => &[
            "collections.abc:Sized",
            "collections.abc:Iterable",
            "collections.abc:Container",
        ],
        "collections.abc:Generator" | "builtins:iterator" => &["collections.abc:Iterator"],
        "collections.abc:Iterator" | "collections.abc:Reversible" => &["collections.abc:Iterable"],
        "builtins:generator" => &["collections.abc:Generator"],
        "builtins:float" => &["numbers:Real"],
        _ => &[],
    }
}

/// The parts of an error that its class gives besides the arguments.
pub(crate) fn complete(error: &ErrorObject, args: &[Val]) {
    let class = error.class().to_owned();
    match (class.as_str(), args) {
        (
            "builtins:UnicodeDecodeError" | "builtins:UnicodeEncodeError",
            [encoding, object, start, end, reason],
        ) => {
            for (name, value) in [
                ("encoding", encoding),
                ("object", object),
                ("start", start),
                ("end", end),
                ("reason", reason),
            ] {
                error.set(name, value.clone());
            }
        }
        (_, [number, text, rest @ ..])
            if number.int().is_some() && OS_ERRORS.contains(&class.as_str()) =>
        {
            error.set("errno", number.clone());
            error.set("strerror", text.clone());
            if let Some(file) = rest.first() {
                error.set("filename", file.clone());
            }
        }
        ("builtins:SystemExit", args) => {
            error.set("code", args.first().cloned().unwrap_or_default());
        }
        ("builtins:StopIteration", args) => {
            error.set("value", args.first().cloned().unwrap_or_default());
        }
        _ => {}
    }
}

const OS_ERRORS: [&str; 16] = [
    "builtins:OSError",
    "builtins:PermissionError",
    "builtins:FileNotFoundError",
    "builtins:FileExistsError",
    "builtins:NotADirectoryError",
    "builtins:IsADirectoryError",
    "builtins:ProcessLookupError",
    "builtins:TimeoutError",
    "builtins:ConnectionError",
    "builtins:BrokenPipeError",
    "builtins:ConnectionResetError",
    "builtins:ConnectionRefusedError",
    "builtins:ConnectionAbortedError",
    "builtins:InterruptedError",
    "builtins:BlockingIOError",
    "builtins:ChildProcessError",
];

/// The class that `OSError(number, text)` gives.
pub(crate) fn class_of_number(number: i128) -> &'static str {
    match number {
        1 | 13 => "builtins:PermissionError",
        2 => "builtins:FileNotFoundError",
        3 => "builtins:ProcessLookupError",
        4 => "builtins:InterruptedError",
        10 => "builtins:ChildProcessError",
        11 | 114 | 115 => "builtins:BlockingIOError",
        17 => "builtins:FileExistsError",
        20 => "builtins:NotADirectoryError",
        21 => "builtins:IsADirectoryError",
        32 | 108 => "builtins:BrokenPipeError",
        103 => "builtins:ConnectionAbortedError",
        104 => "builtins:ConnectionResetError",
        110 => "builtins:TimeoutError",
        111 => "builtins:ConnectionRefusedError",
        _ => "builtins:OSError",
    }
}

const ERRORS: Names = &[
    ("builtins:BaseException", Native::Error(&[])),
    (
        "builtins:BaseException.add_note",
        work!(|args, world| {
            let error = args.need(0, "self")?;
            let note = args.need(1, "note")?.clone();
            let notes = if let Some(notes) = world.look(error, "__notes__").await? {
                notes
            } else {
                let notes = Val::List(Arc::default());
                world.set(error, "__notes__", notes.clone()).await?;
                notes
            };
            world.call(&notes, "append", Args::new([note])).await
        }),
    ),
    (
        "builtins:Exception",
        Native::Error(&["builtins:BaseException"]),
    ),
    (
        "builtins:KeyboardInterrupt",
        Native::Error(&["builtins:BaseException"]),
    ),
    (
        "builtins:SystemExit",
        Native::Error(&["builtins:BaseException"]),
    ),
    (
        "builtins:GeneratorExit",
        Native::Error(&["builtins:BaseException"]),
    ),
    (
        "builtins:BaseExceptionGroup",
        Native::Error(&["builtins:BaseException"]),
    ),
    (
        "builtins:ExceptionGroup",
        Native::Error(&["builtins:BaseExceptionGroup", "builtins:Exception"]),
    ),
    (
        "builtins:StopIteration",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "builtins:StopAsyncIteration",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "builtins:ArithmeticError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "builtins:ZeroDivisionError",
        Native::Error(&["builtins:ArithmeticError"]),
    ),
    (
        "builtins:OverflowError",
        Native::Error(&["builtins:ArithmeticError"]),
    ),
    (
        "builtins:AssertionError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "builtins:AttributeError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "builtins:BufferError",
        Native::Error(&["builtins:Exception"]),
    ),
    ("builtins:EOFError", Native::Error(&["builtins:Exception"])),
    (
        "builtins:ImportError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "builtins:ModuleNotFoundError",
        Native::Error(&["builtins:ImportError"]),
    ),
    (
        "builtins:LookupError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "builtins:IndexError",
        Native::Error(&["builtins:LookupError"]),
    ),
    (
        "builtins:KeyError",
        Native::Error(&["builtins:LookupError"]),
    ),
    (
        "builtins:MemoryError",
        Native::Error(&["builtins:Exception"]),
    ),
    ("builtins:NameError", Native::Error(&["builtins:Exception"])),
    (
        "builtins:RuntimeError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "builtins:NotImplementedError",
        Native::Error(&["builtins:RuntimeError"]),
    ),
    (
        "builtins:RecursionError",
        Native::Error(&["builtins:RuntimeError"]),
    ),
    (
        "builtins:SyntaxError",
        Native::Error(&["builtins:Exception"]),
    ),
    ("builtins:TypeError", Native::Error(&["builtins:Exception"])),
    (
        "builtins:ValueError",
        Native::Error(&["builtins:Exception"]),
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
    ("builtins:OSError", Native::Error(&["builtins:Exception"])),
    ("builtins:IOError", Native::Same("builtins:OSError")),
    (
        "builtins:BlockingIOError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:ChildProcessError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:ConnectionError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:BrokenPipeError",
        Native::Error(&["builtins:ConnectionError"]),
    ),
    (
        "builtins:ConnectionAbortedError",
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
        "builtins:FileExistsError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:FileNotFoundError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:InterruptedError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:IsADirectoryError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:NotADirectoryError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:PermissionError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:ProcessLookupError",
        Native::Error(&["builtins:OSError"]),
    ),
    (
        "builtins:TimeoutError",
        Native::Error(&["builtins:OSError"]),
    ),
    ("builtins:Warning", Native::Error(&["builtins:Exception"])),
    ("builtins:UserWarning", Native::Error(&["builtins:Warning"])),
    (
        "builtins:DeprecationWarning",
        Native::Error(&["builtins:Warning"]),
    ),
    (
        "builtins:RuntimeWarning",
        Native::Error(&["builtins:Warning"]),
    ),
    (
        "asyncio.exceptions:CancelledError",
        Native::Error(&["builtins:BaseException"]),
    ),
    (
        "asyncio:CancelledError",
        Native::Same("asyncio.exceptions:CancelledError"),
    ),
    (
        "asyncio.exceptions:InvalidStateError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "asyncio:InvalidStateError",
        Native::Same("asyncio.exceptions:InvalidStateError"),
    ),
    (
        "asyncio:TimeoutError",
        Native::Same("builtins:TimeoutError"),
    ),
    (
        "asyncio.exceptions:TimeoutError",
        Native::Same("builtins:TimeoutError"),
    ),
    (
        "asyncio.exceptions:IncompleteReadError",
        Native::Error(&["builtins:EOFError"]),
    ),
    (
        "asyncio:IncompleteReadError",
        Native::Same("asyncio.exceptions:IncompleteReadError"),
    ),
    (
        "asyncio.exceptions:LimitOverrunError",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "asyncio:LimitOverrunError",
        Native::Same("asyncio.exceptions:LimitOverrunError"),
    ),
    (
        "asyncio.queues:QueueEmpty",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "asyncio:QueueEmpty",
        Native::Same("asyncio.queues:QueueEmpty"),
    ),
    (
        "asyncio.queues:QueueFull",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "asyncio:QueueFull",
        Native::Same("asyncio.queues:QueueFull"),
    ),
    (
        "concurrent.futures._base:Error",
        Native::Error(&["builtins:Exception"]),
    ),
    (
        "concurrent.futures._base:CancelledError",
        Native::Error(&["concurrent.futures._base:Error"]),
    ),
    (
        "concurrent.futures:CancelledError",
        Native::Same("concurrent.futures._base:CancelledError"),
    ),
    (
        "concurrent.futures:TimeoutError",
        Native::Same("builtins:TimeoutError"),
    ),
    (
        "concurrent.futures:InvalidStateError",
        Native::Error(&["concurrent.futures._base:Error"]),
    ),
    (
        "dataclasses:FrozenInstanceError",
        Native::Error(&["builtins:AttributeError"]),
    ),
];

/// Two objects without a class of Hermes get different numbers here.
pub(crate) fn next_number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The class value of a name, when it is one of this package.
pub(crate) fn is_class_value(value: &Val) -> bool {
    value
        .as_object::<Function>()
        .is_some_and(|function| function.is_class)
        || value.as_object::<ClassObject>().is_some()
}
