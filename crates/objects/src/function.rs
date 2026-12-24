//! Functions as values, and what a call of a function of Hermes does.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use futures_util::future::BoxFuture;
use indexmap::IndexMap;

use crate::{
    Args, Body, Error, Key, Object, Result, Table, Val, World,
    classes::short,
    code::Own,
    frame,
    hermes::{FunctionText, Param},
    steps::{AsyncSteps, Scope, Steps},
    value::lock,
};

/// The first parameter of a function that Rust made, when the function takes all arguments.
const ALL: &str = "*args";

/// A function or a class with its name: of Hermes, of a library or of Python.
pub(crate) struct Function {
    pub(crate) name: String,
    pub(crate) is_class: bool,
    /// The module whose names the function sees.
    pub(crate) home: String,
    /// The code around it gave these to a function in a function.
    pub(crate) known: Vec<(String, Val)>,
    /// How many of the decorators around it ran already.
    pub(crate) depth: usize,
    /// The names of the arguments, for a function that Rust made.
    pub(crate) parameters: Option<Vec<String>>,
    /// What such a function is, with the words of [`FunctionText::kinds`].
    pub(crate) kinds: &'static [&'static str],
    /// The code of a function that another function made.
    own: Option<Own>,
    fields: Mutex<Table>,
}

impl Function {
    pub(crate) fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            is_class: false,
            home: name
                .split_once(':')
                .map_or(name, |(module, _)| module)
                .to_owned(),
            known: Vec::new(),
            depth: 0,
            parameters: None,
            kinds: &[],
            own: None,
            fields: Mutex::default(),
        }
    }

    pub(crate) fn of_class(name: &str) -> Self {
        Self {
            is_class: true,
            ..Self::new(name)
        }
    }

    pub(crate) fn inner(
        name: &str,
        home: String,
        known: Vec<(String, Val)>,
        parameters: Vec<String>,
        kinds: &'static [&'static str],
    ) -> Self {
        Self {
            home,
            known,
            kinds,
            parameters: Some(parameters),
            ..Self::new(name)
        }
    }

    /// A function in a function, with the names that both use.
    pub(crate) fn with_code(
        name: &str,
        kinds: &'static [&'static str],
        own: Own,
        known: Vec<(String, Val)>,
    ) -> Self {
        Self {
            known,
            kinds,
            own: Some(own),
            ..Self::new(name)
        }
    }

    /// The code of the function, when it has no rule. The code of a function with a rule runs when the rule has no answer.
    pub(crate) fn body(&self, world: &World) -> Option<Body> {
        match &self.own {
            Some(own) => Some(own.body),
            None if world.rule(&self.name).is_some() => None,
            None => world.code(&self.name),
        }
    }

    /// Whether another function made it.
    pub(crate) fn is_made(&self) -> bool {
        self.parameters.is_some() || self.own.is_some()
    }

    /// Whether only its name says what the function is.
    pub(crate) fn is_plain(&self) -> bool {
        self.parameters.is_none() && self.known.is_empty() && self.own.is_none()
    }

    /// A function of a module that has values of the code around it.
    pub(crate) fn with_cells(name: &str, known: Vec<(String, Val)>) -> Self {
        Self {
            known,
            ..Self::new(name)
        }
    }

    /// The function without its next decorator.
    pub(crate) fn inside(&self) -> Self {
        Self {
            depth: self.depth + 1,
            known: self.known.clone(),
            ..Self::new(&self.name)
        }
    }
}

impl Object for Function {
    fn class(&self) -> &'static str {
        if self.is_class {
            "builtins:type"
        } else {
            "builtins:function"
        }
    }

    fn get(&self, name: &str) -> Option<Val> {
        if let Some(value) = lock(&self.fields).get(&Key::from(name)) {
            return Some(value.clone());
        }
        let (module, path) = self.name.split_once(':').unwrap_or(("", &self.name));
        match name {
            "__name__" => Some(short(&self.name).into()),
            "__qualname__" => Some(path.into()),
            "__module__" => Some(module.into()),
            _ => None,
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        lock(&self.fields).insert(name.into(), value);
        true
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            if let Some(value) = self.get(name) {
                return Ok(Some(value));
            }
            if name == "__is_async__" {
                let text = world.function_text(&self.name);
                let is_async = self.kinds.contains(&"async")
                    || text.is_some_and(|text| text.kinds.iter().any(|kind| kind == "async"));
                return Ok(Some(is_async.into()));
            }
            if name == "__signature__" {
                return Ok(signature(&self, world));
            }
            if name == "__get__" && !self.is_class {
                return Ok(Some(Val::object(Method {
                    of: Val::Object(self),
                    name: name.to_owned(),
                })));
            }
            if name == "__mro__" && self.is_class {
                let object = "builtins:object";
                let mut all = world.all_bases(&self.name);
                // `dict` only says that it is one of these: they are not its bases.
                all.retain(|base| {
                    !base.starts_with("collections.abc:") && !base.starts_with("numbers:")
                });
                all.retain(|base| base != object && *base != self.name);
                let end = (self.name != object).then_some(object);
                let bases = all.iter().map(String::as_str).chain(end);
                let bases: Vec<_> = bases.map(|base| world.class_value(base)).collect();
                return Ok(Some(Val::tuple(
                    [Val::Object(self)].into_iter().chain(bases),
                )));
            }
            if name == "__globals__" {
                let module = self.name.split(':').next().unwrap_or_default();
                return world.look_up(&format!("{module}:__dict__")).await.map(Some);
            }
            Ok(
                if self.is_class || world.is_native(&format!("{}.{name}", self.name)) {
                    world.name(&format!("{}.{name}", self.name)).ok()
                } else {
                    None
                },
            )
        })
    }

    fn key(&self) -> Option<Val> {
        self.is_plain()
            .then(|| Val::tuple(["function".into(), self.name.as_str().into()]))
    }

    fn repr(&self) -> Option<String> {
        let name = self.name.replace(':', ".");
        Some(if self.is_class {
            format!("<class '{name}'>")
        } else {
            format!("<function {name}>")
        })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "__call__" {
                return world.call_function(&self, args).await;
            }
            if name == "cache_clear" {
                world.forget(&self.name);
                return Ok(Val::None);
            }
            if name == "__get__" && !self.is_class {
                let function = Val::Object(self);
                return Ok(match args.get(0, "instance") {
                    Some(of) if !of.is_none() => Val::object(Bound {
                        of: of.clone(),
                        function,
                    }),
                    _ => function,
                });
            }
            match world.name(&format!("{}.{name}", self.name)) {
                Ok(function) => world.call(&function, "__call__", args).await,
                Err(_) => world.common(&Val::Object(self), name, args).await,
            }
        })
    }
}

/// A method with its object, or a class method with its class.
pub(crate) struct Bound {
    pub(crate) of: Val,
    pub(crate) function: Val,
}

impl Object for Bound {
    fn class(&self) -> &'static str {
        "builtins:method"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match (name, &self.function) {
            ("__self__", _) => Some(self.of.clone()),
            ("__func__", function) => Some(function.clone()),
            (_, Val::Object(function)) => function.get(name),
            _ => None,
        }
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            if let Some(value) = self.get(name) {
                return Ok(Some(value));
            }
            if name == "__call__" {
                return Ok(None); // the one of the method, not the one of the function
            }
            let value = world.look(&self.function, name).await?;
            // The object is the first argument, and the caller does not give it.
            Ok(match (name, value) {
                ("__signature__", Some(Val::List(params))) => {
                    Some(params.items().iter().skip(1).cloned().collect())
                }
                (_, value) => value,
            })
        })
    }

    fn key(&self) -> Option<Val> {
        // Two uses of `object.method` are equal, but they are not the same object.
        let of = match &self.of {
            Val::Object(object) => format!("{:p}", Arc::as_ptr(object)).into(),
            other => other.clone(),
        };
        Some(Val::tuple(["method".into(), of, self.function.clone()]))
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return world.common(&Val::Object(self), name, args).await;
            }
            args.items.insert(0, self.of.clone());
            world.call(&self.function, "__call__", args).await
        })
    }
}

/// `object.name` of a value whose methods are Rust.
pub(crate) struct Method {
    pub(crate) of: Val,
    pub(crate) name: String,
}

impl Object for Method {
    fn class(&self) -> &'static str {
        "builtins:builtin_function_or_method"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "__self__" => Some(self.of.clone()),
            "__name__" | "__qualname__" => Some(self.name.as_str().into()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn key(&self) -> Option<Val> {
        let Val::Object(object) = &self.of else {
            return None;
        };
        Some(Val::tuple([
            format!("{:p}", Arc::as_ptr(object)).into(),
            self.name.as_str().into(),
        ]))
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name == "__call__" {
                world.call(&self.of, &self.name, args).await
            } else {
                world.common(&Val::Object(self), name, args).await
            }
        })
    }
}

/// Gives each argument its name, as the call of a Python function does.
pub(crate) fn bind(
    name: &str,
    params: &[Param],
    args: Args,
    world: &World,
) -> Result<IndexMap<String, Val>> {
    let params = params.iter().map(|param| Bind {
        name: &param.name,
        kind: &param.kind,
        default: param.default.as_ref().map(|value| world.read(value)),
    });
    bind_to(name, &params.collect::<Vec<_>>(), args)
}

/// A parameter with the value of its default.
struct Bind<'a> {
    name: &'a str,
    kind: &'a str,
    default: Option<Val>,
}

fn bind_to(name: &str, params: &[Bind<'_>], args: Args) -> Result<IndexMap<String, Val>> {
    let wrong =
        |text: String| Error::new("builtins:TypeError", format!("{}() {text}", short(name)));
    let mut given = args.items.into_iter();
    let mut named: Vec<(String, Val)> = Vec::new();
    for (name, value) in args.named {
        if named.iter().any(|(known, _)| *known == name) {
            return Err(wrong(format!(
                "got multiple values for keyword argument '{name}'"
            )));
        }
        named.push((name, value));
    }
    let mut bound = IndexMap::new();
    let mut rest = None;
    if let Some(text) = too_many(params, given.len()) {
        return Err(wrong(text));
    }
    let mut missing = Vec::new();
    for param in params {
        let mut take = || {
            named
                .iter()
                .position(|(name, _)| *name == param.name)
                .map(|place| named.remove(place).1)
        };
        let value = match param.kind {
            "*" => Some(Val::tuple(given.by_ref())),
            "**" => {
                rest = Some(param.name.to_owned());
                continue;
            }
            "=" => take(),
            "/" => given.next(),
            _ => match given.next() {
                Some(_) if take().is_some() => {
                    return Err(wrong(format!(
                        "got multiple values for argument '{}'",
                        param.name
                    )));
                }
                Some(value) => Some(value),
                None => take(),
            },
        };
        let value = value.or_else(|| param.default.clone());
        match value {
            Some(value) => drop(bound.insert(param.name.to_owned(), value)),
            None => missing.push(param),
        }
    }
    match (rest, named.first()) {
        (Some(rest), _) => {
            bound.insert(rest, named.into_iter().collect());
        }
        (None, Some((name, _))) => {
            return Err(wrong(format!(
                "got an unexpected keyword argument '{name}'"
            )));
        }
        (None, None) => {}
    }
    if let Some(first) = missing.first() {
        // Python names the positional ones first, and the others only when none of those is missing.
        let kind = |param: &Bind<'_>| param.kind == "=";
        let is_named = missing.iter().all(|param| kind(param));
        let quoted = missing
            .iter()
            .filter(|param| kind(param) == is_named)
            .map(|param| format!("'{}'", param.name))
            .collect::<Vec<_>>();
        let kind = if is_named {
            "keyword-only"
        } else {
            "positional"
        };
        let list = match quoted.as_slice() {
            [] => format!("'{}'", first.name),
            [one] => one.clone(),
            [one, two] => format!("{one} and {two}"),
            [some @ .., last] => format!("{}, and {last}", some.join(", ")),
        };
        let count = missing
            .iter()
            .filter(|param| (param.kind == "=") == is_named)
            .count();
        let end = if count == 1 { "" } else { "s" };
        return Err(wrong(format!(
            "missing {count} required {kind} argument{end}: {list}"
        )));
    }
    Ok(bound)
}

/// What Python says when a call has more values than the function has places.
fn too_many(params: &[Bind<'_>], given: usize) -> Option<String> {
    if params.iter().any(|param| param.kind == "*") {
        return None;
    }
    let places = params
        .iter()
        .filter(|param| ["", "/"].contains(&param.kind));
    let (all, least) = places.fold((0, 0), |(all, least), param| {
        (all + 1, least + usize::from(param.default.is_none()))
    });
    (given > all).then(|| {
        let takes = if least < all {
            format!("from {least} to {all}")
        } else {
            all.to_string()
        };
        let end = if all == 1 { "" } else { "s" };
        let were = if given == 1 { "was" } else { "were" };
        format!("takes {takes} positional argument{end} but {given} {were} given")
    })
}

/// What a call of a function gives at once.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// The value.
    Plain,
    /// Work that somebody waits for.
    Async,
    Steps,
    AsyncSteps,
    /// A scope for `with`, and for `async with`.
    Scope,
    AsyncScope,
}

fn way(kinds: &[&str], text: &FunctionText) -> Way {
    let has = |kind: &str| kinds.contains(&kind) || text.kinds.iter().any(|known| known == kind);
    match (has("steps"), has("async steps"), has("scope")) {
        (true, _, true) => Way::Scope,
        (true, _, false) => Way::Steps,
        (_, true, true) => Way::AsyncScope,
        (_, true, false) => Way::AsyncSteps,
        _ if has("async") => Way::Async,
        _ => Way::Plain,
    }
}

/// Runs a function of Hermes that has a rule.
pub(crate) async fn run(
    function: &Arc<Function>,
    text: &FunctionText,
    args: Args,
    world: &World,
) -> Result {
    let mut bound: IndexMap<_, _> = function.known.iter().cloned().collect();
    if let Some(own) = &function.own {
        let params = own.params.iter().map(|param| Bind {
            name: param.name,
            kind: param.kind,
            default: param.default.clone(),
        });
        bound.extend(bind_to(&function.name, &params.collect::<Vec<_>>(), args)?);
    } else if let Some(parameters) = &function.parameters {
        if parameters.first().is_some_and(|name| name == ALL) {
            let named = args.named.into_iter().collect::<Val>();
            bound.insert("args".to_owned(), Val::tuple(args.items));
            bound.insert("kwargs".to_owned(), named);
        } else {
            bound.extend(parameters.iter().cloned().zip(args.items));
            bound.extend(args.named);
        }
    } else {
        if bound.is_empty() {
            let around = text.around.iter();
            bound.extend(around.map(|(name, value)| (name.clone(), world.read(value))));
        }
        bound.extend(bind(&function.name, &text.params, args, world)?);
    }
    let is_kept =
        text.kinds.iter().any(|kind| kind == "cache") || function.kinds.contains(&"cache");
    let key = is_kept.then(|| Key(Val::tuple(bound.values().cloned())));
    if let Some(key) = &key
        && let Some(value) = world.remembered(&function.name, key)
    {
        return Ok(value);
    }
    let way = way(function.kinds, text);
    let is_async = matches!(way, Way::Async | Way::AsyncSteps | Way::AsyncScope);
    let work = frame::Work::new(world, function, bound, is_async)?;
    let value = match way {
        Way::Plain => world.at_once(work.run()).await?,
        Way::Async if work.has_code() => world.later_to_its_end(work.run()),
        Way::Async => world.later(work.run()),
        Way::Steps => Val::object(Steps::new(work)),
        Way::AsyncSteps => Val::object(AsyncSteps::new(work)),
        Way::Scope => Val::object(Scope::new(work, false)),
        Way::AsyncScope => Val::object(Scope::new(work, true)),
    };
    if let Some(key) = key {
        world.remember(&function.name, key, value.clone());
    }
    Ok(value)
}

/// What `inspect.signature` reads: a tuple for each parameter, with its name, the number of its kind as in
/// `inspect.Parameter`, and its default, when it has one.
fn signature(function: &Function, world: &World) -> Option<Val> {
    let kind_of = |kind: &str| match kind {
        "/" => 0_i64,
        "*" => 2,
        "=" => 3,
        "**" => 4,
        _ => 1,
    };
    if let Some(own) = &function.own {
        let params = own.params.iter().map(|param| {
            let kind = kind_of(param.kind);
            let parts = [param.name.into(), kind.into()].into_iter();
            Val::tuple(parts.chain(param.default.clone()))
        });
        return Some(params.collect());
    }
    if let Some(names) = &function.parameters {
        if names.first().is_some_and(|name| name == ALL) {
            return Some(Val::from_iter([
                Val::tuple(["args".into(), 2_i64.into()]),
                Val::tuple(["kwargs".into(), 4_i64.into()]),
            ]));
        }
        let names = names
            .iter()
            .map(|name| Val::tuple([name.as_str().into(), 1_i64.into()]));
        return Some(names.collect());
    }
    let text = world.function_text(&function.name)?;
    let params = text.params.iter().map(|param| {
        let kind = kind_of(&param.kind);
        let default = param.default.as_ref().map(|value| world.read(value));
        Val::tuple(
            [param.name.as_str().into(), kind.into()]
                .into_iter()
                .chain(default),
        )
    });
    Some(params.collect())
}

/// The parameters that a caller can give, as Python writes them: `event`, `*args`, `**named`. A single `*` is before the
/// ones that need their name.
pub(crate) fn parameters(function: &Function, world: &World) -> Option<Vec<String>> {
    if let Some(parameters) = &function.parameters {
        let mut names = parameters.clone();
        // A callback with `*args` gets the named ones too, also when its rule does not say so.
        let has_named = names.iter().any(|name| name.starts_with("**"));
        if !has_named && names.first().is_some_and(|name| name == ALL) {
            names.push("**kwargs".to_owned());
        }
        return Some(names);
    }
    if let Some(own) = &function.own {
        let params = own.params.iter().map(|param| (param.name, param.kind));
        return Some(as_written(params));
    }
    let text = world.function_text(&function.name)?;
    // The code around the function gave these already.
    let is_known = |name: &str| {
        text.around.contains_key(name) || function.known.iter().any(|(known, _)| known == name)
    };
    let params = text.params.iter();
    let params = params.map(|param| (param.name.as_str(), param.kind.as_str()));
    Some(as_written(params.filter(|(name, _)| !is_known(name))))
}

fn as_written<'a>(params: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (name, kind) in params {
        if kind == "=" && !names.iter().any(|name| name.starts_with('*')) {
            names.push("*".to_owned());
        }
        let stars = if kind.starts_with('*') { kind } else { "" };
        names.push(format!("{stars}{name}"));
    }
    names
}

/// The values of the functions with `functools.cache`.
pub(crate) type Remembered = Mutex<HashMap<String, Table>>;
