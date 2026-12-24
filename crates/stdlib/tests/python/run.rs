//! A small interpreter for the trees of `test-kit/stdlib.py`. Every function that a piece calls comes from the lists of
//! names.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    panic::AssertUnwindSafe,
    path::Path,
    sync::{Arc, LazyLock, Mutex, OnceLock},
};

use ferrmes_objects::{Args, CONTEXT_NAMES, Error, Names, Native, Object, Result, Val, World};
use futures_util::{FutureExt, future::BoxFuture};
use serde_json::Value;

#[path = "classes.rs"]
mod classes;
#[path = "steps.rs"]
mod steps;

type Later<'a, T = Val> = BoxFuture<'a, Result<T>>;

pub(crate) static WORLD: LazyLock<World> = LazyLock::new(|| {
    let world = super::world(names());
    world.set_root(HERMES);
    world
});

pub(crate) const HERMES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../test-kit/hermes");

fn names() -> impl Iterator<Item = Names> {
    let own = [CONTEXT_NAMES, steps::NAMES].into_iter();
    let library = ferrmes_stdlib::NAMES.iter().copied();
    own.chain(library).chain(super::names())
}

/// `repr(value)`. A value that has objects of the Python program in it goes there for it.
async fn represented(value: &Val) -> Result<String> {
    let own = value.repr();
    if !own.contains(" object at 0x") {
        return Ok(own);
    }
    let Ok(call) = WORLD.look_up("_operator:call").await else {
        return Ok(own);
    };
    let args = Args::new([WORLD.name("builtins:repr")?, value.clone()]);
    Ok(WORLD.call(&call, "__call__", args).await?.to_text())
}

/// The classes that a class comes from.
static BASES: LazyLock<HashMap<&str, &[&str]>> = LazyLock::new(|| {
    super::names()
        .flatten()
        .filter_map(|(name, native)| match native {
            Native::Class { bases, .. } | Native::Error(bases) => Some((*name, *bases)),
            _ => None,
        })
        .collect()
});

/// The names of a piece or of a function in it.
pub(crate) struct Scope {
    names: Mutex<HashMap<String, Val>>,
    /// The names of `nonlocal` and `global`.
    far: Mutex<HashSet<String>>,
    outside: Option<Arc<Self>>,
}

impl Scope {
    pub(crate) fn new(outside: Option<Arc<Self>>) -> Arc<Self> {
        Arc::new(Self {
            names: Mutex::default(),
            far: Mutex::default(),
            outside,
        })
    }

    pub(crate) fn get(&self, name: &str) -> Option<Val> {
        let own = self.names.lock().unwrap().get(name).cloned();
        own.or_else(|| self.outside.as_ref()?.get(name))
    }

    pub(crate) fn put(&self, name: &str, value: Val) {
        if self.far.lock().unwrap().contains(name)
            && let Some(outside) = &self.outside
        {
            return outside.change(name, value);
        }
        self.names.lock().unwrap().insert(name.to_owned(), value);
    }

    /// Gives a name of this scope or of one outside another value.
    fn change(&self, name: &str, value: Val) {
        match &self.outside {
            Some(outside) if !self.names.lock().unwrap().contains_key(name) => {
                outside.change(name, value);
            }
            _ => self.put(name, value),
        }
    }
}

/// A module, a class or a function by its name.
pub(crate) struct Named {
    pub(crate) name: String,
    is_module: bool,
}

impl Named {
    pub(crate) fn module(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            is_module: true,
        }
    }
}

impl Object for Named {
    fn class(&self) -> &'static str {
        if self.is_module {
            "builtins:module"
        } else {
            "builtins:function"
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn key(&self) -> Option<Val> {
        Some(self.name.as_str().into())
    }

    fn repr(&self) -> Option<String> {
        let (module, name) = self.name.split_once(':').unwrap_or_default();
        let module = if module == "builtins" {
            String::new()
        } else {
            format!("{module}.")
        };
        let is_class = BASES.contains_key(self.name.as_str());
        Some(if is_class {
            format!("<class '{module}{name}'>")
        } else {
            format!("<function {name}>")
        })
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move { world.call(&world.name(&self.name)?, "__call__", args).await })
    }
}

/// Whether the store has a class of Hermes with this name.
fn is_class_of_hermes(name: &str) -> bool {
    let module = name.split(':').next().unwrap_or_default();
    Path::new(HERMES)
        .join(module.replace('.', "/"))
        .with_extension("py")
        .is_file()
}

fn named(name: String, is_module: bool) -> Val {
    Val::object(Named { name, is_module })
}

/// The modules that a piece imported.
static IMPORTED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn is_module(name: &str) -> bool {
    let place = Path::new(HERMES).join(name.replace('.', "/"));
    if place.is_dir() || place.with_extension("py").is_file() {
        return true;
    }
    let is_one = |module: &str| {
        let rest = module.strip_prefix(name);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    let mut all = names()
        .flatten()
        .map(|(name, _)| name.split_once(':').unwrap_or_default().0);
    let file = Path::new(HERMES).join(name.replace('.', "/"));
    name == "builtins"
        || IMPORTED.lock().unwrap().iter().any(|module| is_one(module))
        || file.is_dir()
        || file.with_extension("py").is_file()
        || all.any(is_one)
}

/// `value.name`: a field, a part of a module, or a method.
pub(crate) async fn field(value: &Val, name: &str) -> Result {
    if let Some(own) = value.as_object::<Named>() {
        if own.is_module {
            let module = format!("{}.{name}", own.name);
            if is_module(&module) {
                return Ok(named(module, true));
            }
            let name = format!("{}:{name}", own.name);
            return module_value(&name).await;
        }
        let mut classes = vec![own.name.clone()];
        while let Some(class) = classes.pop() {
            let whole = format!("{class}.{name}");
            if WORLD.name(&whole).is_ok() {
                return module_value(&whole).await;
            }
            classes.extend(
                BASES
                    .get(class.as_str())
                    .copied()
                    .unwrap_or_default()
                    .iter()
                    .map(|base| (*base).to_owned()),
            );
        }
        if name == "__name__" {
            return Ok(own
                .name
                .rsplit([':', '.'])
                .next()
                .unwrap_or_default()
                .into());
        }
    }
    match WORLD.get(value, name).await {
        Err(error) if error.class() == "builtins:AttributeError" => {}
        field => return field,
    }
    if name == "__class__" {
        return Ok(named(value.class().to_owned(), false));
    }
    if name == "__dataclass_fields__" {
        let all = function("dataclasses:fields", [value.clone()]).await?;
        let fields = ferrmes_objects::Dict::default();
        for field in WORLD.items(&all).await? {
            fields.put(WORLD.get(&field, "name").await?, field);
        }
        return Ok(Val::Dict(Arc::new(fields)));
    }
    if !WORLD.has(value, name).await && value.as_object::<Named>().is_none() {
        return Err(Error::no_field(value.class(), name));
    }
    Ok(Val::object(Method {
        own: value.clone(),
        name: name.to_owned(),
    }))
}

async fn module_value(name: &str) -> Result {
    WORLD.look_up(name).await
}

/// `object.name` for a method.
struct Method {
    own: Val,
    name: String,
}

impl Object for Method {
    fn class(&self) -> &'static str {
        "types:MethodType"
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move { world.call(&self.own, &self.name, args).await })
    }
}

/// A function or a `lambda` of a piece.
struct Function {
    tree: Value,
    scope: Arc<Scope>,
    defaults: Vec<Val>,
    /// The values of the parameters after `*`.
    named_defaults: HashMap<String, Val>,
    fields: Mutex<HashMap<String, Val>>,
    has_yield: bool,
}

impl Object for Function {
    fn class(&self) -> &'static str {
        "types:FunctionType"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "__name__" => Some(self.tree["name"].as_str().unwrap_or("<lambda>").into()),
            "__is_async__" => Some((self.tree["_"] == "AsyncFunctionDef").into()),
            "__signature__" => {
                let names = |kind: &str| -> Vec<Val> {
                    let all = self.tree["args"][kind]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    all.iter()
                        .map(|arg| arg["arg"].as_str().unwrap().into())
                        .collect()
                };
                let one = |kind: &str| Val::from(self.tree["args"][kind]["arg"].as_str());
                let parts = [
                    ("args", names("args").into_iter().collect()),
                    ("defaults", self.defaults.iter().cloned().collect()),
                    ("vararg", one("vararg")),
                    ("kwonly", names("kwonlyargs").into_iter().collect()),
                    ("kwarg", one("kwarg")),
                ];
                Some(parts.into_iter().collect())
            }
            name => self.fields.lock().unwrap().get(name).cloned(),
        }
    }

    fn has(&self, name: &str) -> bool {
        name == "__call__"
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.fields.lock().unwrap().insert(name.to_owned(), value);
        true
    }

    fn call<'a>(
        self: Arc<Self>,
        _: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let scope = Scope::new(Some(Arc::clone(&self.scope)));
            let mut params = lines(&self.tree["args"]["posonlyargs"]).to_vec();
            params.extend_from_slice(lines(&self.tree["args"]["args"]));
            let first_default = params.len() - self.defaults.len();
            let mut given = args.items.into_iter();
            for (place, param) in params.iter().enumerate() {
                let name = param["arg"].as_str().unwrap();
                let named = args
                    .named
                    .iter()
                    .find(|(known, _)| known == name)
                    .map(|(_, value)| value.clone());
                let default = || {
                    self.defaults
                        .get(place.checked_sub(first_default)?)
                        .cloned()
                };
                let value = given.next().or(named).or_else(default);
                let value = value.ok_or_else(|| {
                    Error::new("builtins:TypeError", format!("missing argument {name}"))
                })?;
                scope.put(name, value);
            }
            if let Some(name) = self.tree["args"]["vararg"]["arg"].as_str() {
                scope.put(name, Val::tuple(given));
            }
            let after = lines(&self.tree["args"]["kwonlyargs"]);
            for param in after {
                let name = param["arg"].as_str().unwrap();
                let named = args.named.iter().find(|(known, _)| known == name);
                let value = named
                    .map(|(_, value)| value.clone())
                    .or_else(|| self.named_defaults.get(name).cloned());
                let value = value.ok_or_else(|| {
                    Error::new("builtins:TypeError", format!("missing argument {name}"))
                })?;
                scope.put(name, value);
            }
            let is_param = |name: &String| {
                params
                    .iter()
                    .chain(after)
                    .any(|param| param["arg"] == name.as_str())
            };
            if let Some(name) = self.tree["args"]["kwarg"]["arg"].as_str() {
                let rest = args
                    .named
                    .iter()
                    .filter(|(name, _)| !is_param(name))
                    .cloned();
                scope.put(name, rest.collect());
            }
            if self.tree["_"] == "Lambda" {
                return eval(&self.tree["body"], &scope).await;
            }
            let is_async = self.tree["_"] == "AsyncFunctionDef";
            if self.has_yield {
                let gate = Arc::new(steps::Gate::default());
                scope.put(steps::GATE, Val::Object(Arc::clone(&gate) as _));
                let work = async move {
                    match block(lines(&self.tree["body"]), &scope).await? {
                        Flow::Return(value) => Ok(value),
                        _ => Ok(Val::None),
                    }
                };
                return Ok(Val::object(steps::Steps::new(gate, Box::pin(work))));
            }
            let work = async move {
                let body = self.tree["body"].as_array().unwrap();
                match block(body, &scope).await? {
                    Flow::Return(value) | Flow::Keep(value) => Ok(value),
                    _ => Ok(Val::None),
                }
            };
            if is_async {
                Ok(world.later(work))
            } else {
                work.await
            }
        })
    }
}

enum Flow {
    Next,
    Return(Val),
    /// The `yield` of a fixture: what is open stays open.
    Keep(Val),
    Break,
    Continue,
}

pub(crate) async fn run(tree: &[Value], folder: &str) -> Option<String> {
    let scope = Scope::new(None);
    scope.put("T", folder.into());
    scope.put("at", named("fixed:at".to_owned(), false));
    let done = async {
        let (last, body) = tree.split_last().unwrap();
        block(body, &scope).await?;
        if last["_"] == "Expr" {
            let value = eval(&last["value"], &scope).await?;
            return repr_of(&value).await.map(Some);
        }
        statement(last, &scope).await.map(|_| None)
    };
    done.await
        .unwrap_or_else(|error: Error| Some(format!("{}: {}", error.class(), error.text())))
}

/// The files with Python code that the pieces import, as trees.
pub(crate) static SOURCES: OnceLock<HashMap<String, Vec<Value>>> = OnceLock::new();

/// What went wrong in the lines of these files. Such a line, for example the import of a library, only leaves its names
/// out.
pub(crate) static LEFT_OUT: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The names of a module of [`SOURCES`].
pub(crate) async fn source(module: Option<&str>) -> Option<Arc<Scope>> {
    static LOADED: Mutex<Option<HashMap<String, Arc<Scope>>>> = Mutex::new(None);
    let place = module?.replace('.', "/");
    let files = SOURCES.get()?;
    let file = [format!("{place}.py"), format!("{place}/__init__.py")];
    let file = file.into_iter().find(|file| files.contains_key(file))?;
    let known = LOADED
        .lock()
        .unwrap()
        .get_or_insert_default()
        .get(&file)
        .cloned();
    if known.is_some() {
        return known;
    }
    let scope = Scope::new(None);
    scope.put("__file__", format!("{HERMES}/{file}").into());
    scope.put("__name__", module?.into());
    LOADED
        .lock()
        .unwrap()
        .get_or_insert_default()
        .insert(file.clone(), Arc::clone(&scope));
    for line in &files[&file] {
        let work = AssertUnwindSafe(statement(line, &scope)).catch_unwind();
        let problem = match Box::pin(work).await {
            Ok(Ok(_)) => continue,
            Ok(Err(error)) => error.text(),
            Err(_) => "not in the runner".to_owned(),
        };
        let problem = format!("{file}:{}: {problem}", line["line"]);
        LEFT_OUT.lock().unwrap().push(problem);
    }
    Some(scope)
}

/// `repr(value)`. A value that has objects of the Python program in it goes there for it.
async fn repr_of(value: &Val) -> Result<String> {
    let own = value.repr();
    if !own.contains(" object at 0x") {
        return Ok(own);
    }
    let Ok(call) = WORLD.look_up("_operator:call").await else {
        return Ok(own);
    };
    let args = Args::new([WORLD.name("builtins:repr")?, value.clone()]);
    Ok(WORLD.call(&call, "__call__", args).await?.to_text())
}

/// Runs these lines. The runner of the tests of Hermes needs only their names.
pub(crate) async fn run_lines(tree: &[Value], scope: &Arc<Scope>) -> Result<()> {
    block(tree, scope).await.map(drop)
}

fn block<'a>(tree: &'a [Value], scope: &'a Arc<Scope>) -> Later<'a, Flow> {
    Box::pin(async move {
        for line in tree {
            match statement(line, scope).await? {
                Flow::Next => {}
                flow => return Ok(flow),
            }
        }
        Ok(Flow::Next)
    })
}

pub(crate) fn lines(tree: &Value) -> &[Value] {
    tree.as_array().map_or(&[], Vec::as_slice)
}

fn statement<'a>(tree: &'a Value, scope: &'a Arc<Scope>) -> Later<'a, Flow> {
    Box::pin(async move {
        match tree["_"].as_str().unwrap() {
            "Expr" => drop(eval(&tree["value"], scope).await?),
            "Assert" => check(tree, scope).await?,
            "AnnAssign" => {
                if !tree["value"].is_null() {
                    let value = eval(&tree["value"], scope).await?;
                    assign(&tree["target"], value, scope).await?;
                }
            }
            "Nonlocal" | "Global" => {
                let names = lines(&tree["names"]).iter();
                let names = names.map(|name| name.as_str().unwrap().to_owned());
                scope.far.lock().unwrap().extend(names);
            }
            "ClassDef" => {
                let value = classes::make(tree, scope).await?;
                scope.put(tree["name"].as_str().unwrap(), value);
            }
            "Keep" => {
                return Ok(Flow::Keep(match &tree["value"] {
                    Value::Null => Val::None,
                    value => eval(value, scope).await?,
                }));
            }
            "Import" => {
                for name in lines(&tree["names"]) {
                    let module = name["name"].as_str().unwrap();
                    let first = module.split('.').next().unwrap();
                    IMPORTED.lock().unwrap().insert(module.to_owned());
                    let (own, module) = name["asname"]
                        .as_str()
                        .map_or((first, first), |own| (own, module));
                    scope.put(own, named(module.to_owned(), true));
                }
            }
            "ImportFrom" if tree["module"] == "__future__" => {}
            "ImportFrom" if let Some(module) = source(tree["module"].as_str()).await => {
                for name in lines(&tree["names"]) {
                    let thing = name["name"].as_str().unwrap();
                    let value = module
                        .get(thing)
                        .ok_or_else(|| Error::new("builtins:ImportError", format!("no {thing}")))?;
                    scope.put(name["asname"].as_str().unwrap_or(thing), value);
                }
            }
            "ImportFrom" => {
                for name in lines(&tree["names"]) {
                    let module = named(tree["module"].as_str().unwrap().to_owned(), true);
                    let thing = name["name"].as_str().unwrap();
                    scope.put(
                        name["asname"].as_str().unwrap_or(thing),
                        field(&module, thing).await?,
                    );
                }
            }
            "Assign" => {
                let value = eval(&tree["value"], scope).await?;
                for target in lines(&tree["targets"]) {
                    assign(target, value.clone(), scope).await?;
                }
            }
            "AugAssign" => {
                let a = eval(&tree["target"], scope).await?;
                let b = eval(&tree["value"], scope).await?;
                assign(&tree["target"], binary(&tree["op"], a, b).await?, scope).await?;
            }
            "Delete" => {
                for target in lines(&tree["targets"]) {
                    if target["_"] == "Name" {
                        let name = target["id"].as_str().unwrap();
                        scope.names.lock().unwrap().remove(name);
                        continue;
                    }
                    let own = eval(&target["value"], scope).await?;
                    if target["_"] == "Attribute" {
                        let name = target["attr"].as_str().unwrap();
                        WORLD
                            .call(&own, "__delattr__", Args::new([name.into()]))
                            .await?;
                    } else {
                        let index = eval(&target["slice"], scope).await?;
                        function("operator:delitem", [own, index]).await?;
                    }
                }
            }
            "If" => {
                let is_true = eval(&tree["test"], scope).await?.is_true();
                return block(lines(&tree[if is_true { "body" } else { "orelse" }]), scope).await;
            }
            "While" => {
                while eval(&tree["test"], scope).await?.is_true() {
                    match block(lines(&tree["body"]), scope).await? {
                        Flow::Break => break,
                        flow @ (Flow::Return(_) | Flow::Keep(_)) => return Ok(flow),
                        _ => {}
                    }
                }
            }
            "For" => {
                let all = WORLD.iterator(&eval(&tree["iter"], scope).await?).await?;
                while let Some(item) = WORLD.next(&all).await? {
                    assign(&tree["target"], item, scope).await?;
                    match block(lines(&tree["body"]), scope).await? {
                        Flow::Break => break,
                        flow @ (Flow::Return(_) | Flow::Keep(_)) => return Ok(flow),
                        _ => {}
                    }
                }
            }
            "FunctionDef" | "AsyncFunctionDef" => {
                let mut value = make_function(tree, scope).await?;
                for decorator in lines(&tree["decorator_list"]).iter().rev() {
                    let decorator = eval(decorator, scope).await?;
                    value = WORLD
                        .call(&decorator, "__call__", Args::new([value]))
                        .await?;
                }
                scope.put(tree["name"].as_str().unwrap(), value);
            }
            "Return" => {
                let value = match &tree["value"] {
                    Value::Null => Val::None,
                    value => eval(value, scope).await?,
                };
                return Ok(Flow::Return(value));
            }
            "Break" => return Ok(Flow::Break),
            "Continue" => return Ok(Flow::Continue),
            "Pass" => {}
            "Raise" if tree["exc"].is_null() => {
                let error = scope.get(NOW).and_then(|error| Error::of(&error));
                return Err(error.unwrap());
            }
            "Raise" => {
                let error = eval(&tree["exc"], scope).await?;
                let is_class = error.as_object::<Named>().is_some();
                let error = if is_class || WORLD.class_of(&error) == "builtins:type" {
                    WORLD.call(&error, "__call__", Args::default()).await?
                } else {
                    error
                };
                return Err(Error::from_value(&error, &WORLD).await?);
            }
            "With" | "AsyncWith" => {
                let items = lines(&tree["items"]);
                return with(items, tree, scope).await;
            }
            "Try" => return try_block(tree, scope).await,
            other => return Err(Error::new("no statement", other)),
        }
        Ok(Flow::Next)
    })
}

fn with<'a>(items: &'a [Value], tree: &'a Value, scope: &'a Arc<Scope>) -> Later<'a, Flow> {
    Box::pin(async move {
        let Some((first, rest)) = items.split_first() else {
            return block(lines(&tree["body"]), scope).await;
        };
        let is_async = tree["_"] == "AsyncWith";
        let [enter, exit] = if is_async {
            ["__aenter__", "__aexit__"]
        } else {
            ["__enter__", "__exit__"]
        };
        let own = eval(&first["context_expr"], scope).await?;
        let value = WORLD
            .wait(WORLD.call(&own, enter, Args::default()).await?)
            .await?;
        if !first["optional_vars"].is_null() {
            assign(&first["optional_vars"], value, scope).await?;
        }
        let done = with(rest, tree, scope).await;
        if matches!(done, Ok(Flow::Keep(_))) {
            return done;
        }
        let args = match &done {
            Ok(_) => Args::new([Val::None, Val::None, Val::None]),
            Err(error) => Args::new([
                named(error.class().to_owned(), false),
                error.clone().into(),
                Val::None,
            ]),
        };
        let is_over = WORLD
            .wait(WORLD.call(&own, exit, args).await?)
            .await?
            .is_true();
        if done.is_err() && is_over {
            Ok(Flow::Next)
        } else {
            done
        }
    })
}

async fn try_block(tree: &Value, scope: &Arc<Scope>) -> Result<Flow> {
    let mut done = block(lines(&tree["body"]), scope).await;
    if let Err(error) = &done {
        for handler in lines(&tree["handlers"]) {
            let fits = match &handler["type"] {
                Value::Null => true,
                class => {
                    let class = eval(class, scope).await?;
                    WORLD.is_instance(&error.clone().into(), &class).await?
                }
            };
            if fits {
                scope.put(NOW, error.clone().into());
                if let Some(name) = handler["name"].as_str() {
                    scope.put(name, error.clone().into());
                }
                done = block(lines(&handler["body"]), scope).await;
                break;
            }
        }
    } else if let Ok(Flow::Next) = done {
        done = block(lines(&tree["orelse"]), scope).await;
    }
    if matches!(done, Ok(Flow::Keep(_))) {
        return Ok(done?);
    }
    match block(lines(&tree["finalbody"]), scope).await? {
        Flow::Next => done,
        flow => Ok(flow),
    }
}

/// The name for the error of the `except` around.
const NOW: &str = "the error now";

/// `assert`. The error says what the two sides are.
async fn check(tree: &Value, scope: &Arc<Scope>) -> Result<()> {
    if WORLD.is_true(&eval(&tree["test"], scope).await?).await? {
        return Ok(());
    }
    let mut text = tree["text"].as_str().unwrap_or("assert").to_owned();
    let test = &tree["test"];
    let sides = [&test["left"], &test["comparators"][0]];
    if test["_"] == "Compare" {
        for side in sides {
            text.push_str(&format!("\n    {}", eval(side, scope).await?.repr()));
        }
    }
    Err(Error::new("builtins:AssertionError", text))
}

fn assign<'a>(target: &'a Value, value: Val, scope: &'a Arc<Scope>) -> Later<'a, ()> {
    Box::pin(async move {
        match target["_"].as_str().unwrap() {
            "Name" => scope.put(target["id"].as_str().unwrap(), value),
            "Tuple" | "List" => {
                let targets = lines(&target["elts"]);
                let mut values = WORLD.items(&value).await?;
                if let Some(place) = targets.iter().position(|one| one["_"] == "Starred") {
                    let count = values.len() + 1 - targets.len();
                    let rest: Val = values.drain(place..place + count).collect();
                    values.insert(place, rest);
                }
                if values.len() != targets.len() {
                    return Err(Error::new(
                        "builtins:ValueError",
                        "wrong number of values to unpack",
                    ));
                }
                for (target, value) in targets.iter().zip(values) {
                    let target = match &target["_"] {
                        kind if kind == "Starred" => &target["value"],
                        _ => target,
                    };
                    assign(target, value, scope).await?;
                }
            }
            "Subscript" => {
                let own = eval(&target["value"], scope).await?;
                let index = eval(&target["slice"], scope).await?;
                function("operator:setitem", [own, index, value]).await?;
            }
            "Attribute" => {
                let own = eval(&target["value"], scope).await?;
                let name = target["attr"].as_str().unwrap();
                put_field(&own, name, value).await?;
            }
            other => return Err(Error::new("no target", other)),
        }
        Ok(())
    })
}

/// `own.name = value`.
pub(crate) async fn put_field(own: &Val, name: &str, value: Val) -> Result<()> {
    if let Some(named) = own.as_object::<Named>() {
        let whole = format!("{}.{name}", named.name);
        if whole
            .strip_prefix("sys.")
            .is_some_and(|name| ferrmes_stdlib::sys::set(name, value.clone()))
        {
            return Ok(());
        }
        // A module or a class of the store, which holds the value itself.
        let own = WORLD.look_up(&named.name).await?;
        let is_set = WORLD.set(&own, name, value.clone()).await;
        return match WORLD.look_up("_operator:call").await {
            // A module that only the Python program has.
            Ok(call) if is_set.is_err() => {
                let set = WORLD.name("builtins:setattr")?;
                let args = Args::new([set, own, name.into(), value]);
                WORLD.call(&call, "__call__", args).await.map(drop)
            }
            _ => is_set,
        };
    }
    if let Some(done) = classes::set(own, name, &value, &WORLD).await {
        return done.map(drop);
    }
    if let Val::Object(object) = own
        && !object.set(name, value.clone())
    {
        WORLD.set(own, name, value).await?;
    }
    Ok(())
}

async fn make_function(tree: &Value, scope: &Arc<Scope>) -> Result {
    let mut defaults = Vec::new();
    for value in lines(&tree["args"]["defaults"]) {
        defaults.push(eval(value, scope).await?);
    }
    let mut named_defaults = HashMap::new();
    let args = &tree["args"];
    for (param, value) in lines(&args["kwonlyargs"])
        .iter()
        .zip(lines(&args["kw_defaults"]))
    {
        if !value.is_null() {
            let name = param["arg"].as_str().unwrap().to_owned();
            named_defaults.insert(name, eval(value, scope).await?);
        }
    }
    Ok(Val::object(Function {
        tree: tree.clone(),
        scope: Arc::clone(scope),
        defaults,
        named_defaults,
        fields: Mutex::default(),
        has_yield: steps::has_yield(&tree["body"]),
    }))
}

async fn function<const N: usize>(name: &str, args: [Val; N]) -> Result {
    WORLD
        .call(&WORLD.name(name)?, "__call__", Args::new(args))
        .await
}

async fn binary(operator: &Value, a: Val, b: Val) -> Result {
    let name = match operator["_"].as_str().unwrap() {
        "Add" => "add",
        "Sub" => "sub",
        "Mult" => "mul",
        "Div" => "truediv",
        "FloorDiv" => "floordiv",
        "Mod" => "mod",
        "Pow" => "pow",
        "BitOr" => "or_",
        "BitAnd" => "and_",
        "BitXor" => "xor",
        "LShift" => "lshift",
        "RShift" => "rshift",
        other => return Err(Error::new("no operator", other)),
    };
    function(&format!("operator:{name}"), [a, b]).await
}

async fn many(tree: &Value, scope: &Arc<Scope>) -> Result<Vec<Val>> {
    let mut all = Vec::new();
    for item in lines(tree) {
        if item["_"] == "Starred" {
            all.extend(WORLD.items(&eval(&item["value"], scope).await?).await?);
        } else {
            all.push(eval(item, scope).await?);
        }
    }
    Ok(all)
}

/// The things of `[f(x) for x in all if x]`.
fn comprehend<'a>(
    tree: &'a Value,
    loops: &'a [Value],
    scope: Arc<Scope>,
    all: &'a mut Vec<Val>,
) -> Later<'a, ()> {
    Box::pin(async move {
        let Some((first, rest)) = loops.split_first() else {
            all.push(if tree["_"] == "DictComp" {
                Val::tuple([
                    eval(&tree["key"], &scope).await?,
                    eval(&tree["value"], &scope).await?,
                ])
            } else {
                eval(&tree["elt"], &scope).await?
            });
            return Ok(());
        };
        for item in WORLD.items(&eval(&first["iter"], &scope).await?).await? {
            let scope = Scope::new(Some(Arc::clone(&scope)));
            assign(&first["target"], item, &scope).await?;
            let mut fits = true;
            for test in lines(&first["ifs"]) {
                fits &= eval(test, &scope).await?.is_true();
            }
            if fits {
                comprehend(tree, rest, scope, all).await?;
            }
        }
        Ok(())
    })
}

pub(crate) fn eval<'a>(tree: &'a Value, scope: &'a Arc<Scope>) -> Later<'a> {
    Box::pin(async move {
        Ok(match tree["_"].as_str().unwrap() {
            "Constant" => constant(tree),
            "Name" => {
                let name = tree["id"].as_str().unwrap();
                match scope.get(name) {
                    Some(value) => value,
                    None => module_value(&format!("builtins:{name}")).await?,
                }
            }
            "Attribute" => {
                field(
                    &eval(&tree["value"], scope).await?,
                    tree["attr"].as_str().unwrap(),
                )
                .await?
            }
            "NamedExpr" => {
                let value = eval(&tree["value"], scope).await?;
                assign(&tree["target"], value.clone(), scope).await?;
                value
            }
            "Subscript" => {
                let own = eval(&tree["value"], scope).await?;
                let index = eval(&tree["slice"], scope).await?;
                function("operator:getitem", [own, index]).await?
            }
            "Slice" => {
                let mut parts = Vec::new();
                for name in ["lower", "upper", "step"] {
                    parts.push(match &tree[name] {
                        Value::Null => Val::None,
                        value => eval(value, scope).await?,
                    });
                }
                WORLD
                    .call(&WORLD.name("builtins:slice")?, "__call__", Args::new(parts))
                    .await?
            }
            "Call" if tree["func"]["id"] == "super" && lines(&tree["args"]).is_empty() => {
                classes::above(scope).unwrap()
            }
            "Call" if tree["func"]["id"] == "type" && lines(&tree["args"]).len() == 3 => {
                let args = many(&tree["args"], scope).await?;
                classes::of_parts(&args[0].to_text(), &args[2])
            }
            "Call" => {
                let function = eval(&tree["func"], scope).await?;
                let mut args = Args::new(many(&tree["args"], scope).await?);
                for named in lines(&tree["keywords"]) {
                    let value = eval(&named["value"], scope).await?;
                    match (named["arg"].as_str(), &value) {
                        (Some(name), _) => args.named.push((name.to_owned(), value)),
                        (None, Val::Dict(more)) => {
                            let more = more.items().clone();
                            args.named.extend(
                                more.into_iter()
                                    .map(|(name, value)| (name.0.to_text(), value)),
                            );
                        }
                        _ => return Err(Error::new("no dictionary", "")),
                    }
                }
                WORLD.call(&function, "__call__", args).await?
            }
            "Yield" => {
                let value = match &tree["value"] {
                    Value::Null => Val::None,
                    value => eval(value, scope).await?,
                };
                let gate = scope
                    .get(steps::GATE)
                    .and_then(|gate| gate.as_object::<steps::Gate>());
                gate.unwrap().give(value).await?
            }
            "Await" => WORLD.wait(eval(&tree["value"], scope).await?).await?,
            "Lambda" => make_function(tree, scope).await?,
            "List" => many(&tree["elts"], scope).await?.into_iter().collect(),
            "Tuple" => Val::tuple(many(&tree["elts"], scope).await?),
            "Set" => {
                let items: Val = many(&tree["elts"], scope).await?.into_iter().collect();
                function("builtins:set", [items]).await?
            }
            "Dict" => {
                let all = ferrmes_objects::Dict::default();
                for (key, value) in lines(&tree["keys"]).iter().zip(lines(&tree["values"])) {
                    let value = eval(value, scope).await?;
                    if key.is_null() {
                        if let Val::Dict(more) = value {
                            all.items().extend(more.items().clone());
                        }
                    } else {
                        all.put(eval(key, scope).await?, value);
                    }
                }
                Val::Dict(Arc::new(all))
            }
            "ListComp" | "GeneratorExp" | "SetComp" | "DictComp" => {
                let mut all = Vec::new();
                comprehend(
                    tree,
                    lines(&tree["generators"]),
                    Arc::clone(scope),
                    &mut all,
                )
                .await?;
                let all: Val = all.into_iter().collect();
                match tree["_"].as_str().unwrap() {
                    "DictComp" => function("builtins:dict", [all]).await?,
                    "SetComp" => function("builtins:set", [all]).await?,
                    "GeneratorExp" => WORLD.iterator(&all).await?,
                    _ => all,
                }
            }
            "BinOp" => {
                let (a, b) = (
                    eval(&tree["left"], scope).await?,
                    eval(&tree["right"], scope).await?,
                );
                binary(&tree["op"], a, b).await?
            }
            "UnaryOp" => {
                let value = eval(&tree["operand"], scope).await?;
                match tree["op"]["_"].as_str().unwrap() {
                    "Not" => (!value.is_true()).into(),
                    "USub" => match &value {
                        Val::Object(_) => WORLD.call(&value, "__neg__", Args::default()).await?,
                        _ => function("operator:neg", [value]).await?,
                    },
                    other => return Err(Error::new("no operator", other)),
                }
            }
            "BoolOp" => {
                let is_or = tree["op"]["_"] == "Or";
                let mut last = Val::None;
                for value in lines(&tree["values"]) {
                    last = eval(value, scope).await?;
                    if last.is_true() == is_or {
                        break;
                    }
                }
                last
            }
            "IfExp" => {
                let is_true = eval(&tree["test"], scope).await?.is_true();
                eval(&tree[if is_true { "body" } else { "orelse" }], scope).await?
            }
            "Compare" => {
                let mut a = eval(&tree["left"], scope).await?;
                for (operator, b) in lines(&tree["ops"]).iter().zip(lines(&tree["comparators"])) {
                    let b = eval(b, scope).await?;
                    let kind = operator["_"].as_str().unwrap();
                    let pair = [a, b.clone()];
                    let answer = match kind {
                        "Eq" => function("operator:eq", pair).await?,
                        "NotEq" => function("operator:ne", pair).await?,
                        "Lt" => function("operator:lt", pair).await?,
                        "LtE" => function("operator:le", pair).await?,
                        "Gt" => function("operator:gt", pair).await?,
                        "GtE" => function("operator:ge", pair).await?,
                        "Is" => function("operator:is_", pair).await?,
                        "IsNot" => function("operator:is_not", pair).await?,
                        "In" | "NotIn" => {
                            let [a, b] = pair;
                            let is_in = function("operator:contains", [b, a]).await?.is_true();
                            (is_in == (kind == "In")).into()
                        }
                        other => return Err(Error::new("no operator", other)),
                    };
                    if !answer.is_true() {
                        return Ok(answer);
                    }
                    a = b;
                }
                true.into()
            }
            "JoinedStr" => {
                let mut text = String::new();
                for part in lines(&tree["values"]) {
                    text.push_str(&match part["_"].as_str().unwrap() {
                        "Constant" => constant(part).to_text(),
                        _ => shown(part, scope).await?,
                    });
                }
                text.into()
            }
            other => return Err(Error::new("no expression", other)),
        })
    })
}

/// A value in an f-string.
async fn shown(part: &Value, scope: &Arc<Scope>) -> Result<String> {
    let value = eval(&part["value"], scope).await?;
    let form = part["conversion"]
        .as_i64()
        .and_then(|code| u32::try_from(code).ok());
    let rule = match &part["format_spec"] {
        Value::Null => String::new(),
        rule => eval(rule, scope).await?.to_text(),
    };
    let form = form.and_then(char::from_u32).unwrap_or(' ');
    ferrmes_stdlib::code::shown(&WORLD, &value, form, &rule).await
}

fn constant(tree: &Value) -> Val {
    let text = tree["value"].as_str().unwrap_or_default();
    match tree["kind"].as_str().unwrap() {
        "str" => text.into(),
        // The store has no larger numbers.
        "int" => text.parse::<i128>().unwrap_or(i128::MAX).into(),
        "float" => text.parse::<f64>().unwrap().into(),
        "bool" => tree["value"].as_bool().unwrap().into(),
        "bytes" => {
            let digits = |place| u8::from_str_radix(&text[place..place + 2], 16).unwrap();
            (0..text.len())
                .step_by(2)
                .map(digits)
                .collect::<Vec<u8>>()
                .into()
        }
        _ => Val::None,
    }
}
