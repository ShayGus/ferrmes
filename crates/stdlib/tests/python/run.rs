//! A small interpreter for the trees of `test-kit/stdlib.py`. Every function that a piece calls comes from the lists of
//! names.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use ferrmes_objects::{Args, Error, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Piece {
    file: String,
    #[serde(rename = "piece")]
    text: String,
    result: Option<String>,
    tree: Vec<Value>,
}

/// The same text without what is another one in each run: the place of an object in the memory, and the order of the things
/// in a `frozenset`.
fn sorted(text: &str) -> String {
    static PLACES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<(?:builtins\.)?([\w.]+) object(?: [\w.<>]+)? at 0x[0-9a-f]+>").unwrap()
    });
    let text = PLACES.replace_all(text, "<$1 object>");
    let mut parts = text.split("frozenset({");
    let mut all = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (inside, after) = part.split_once("})").unwrap_or((part, ""));
        let mut things: Vec<_> = inside.split(", ").collect();
        things.sort_unstable();
        all.extend(["frozenset({", &things.join(", "), "})", after]);
    }
    all
}

/// Runs the pieces of this folder, or only the ones with the name in `STDLIB_CASES`. `STDLIB_FOLDER` has other pieces, such
/// as the ones of `test-kit/record_store.py`.
pub(crate) async fn compare(folder: &Path) {
    let filter = tracing_subscriber::EnvFilter::from_env("FERRMES_LOG");
    let log = tracing_subscriber::fmt().with_env_filter(filter);
    log.with_writer(std::io::stderr).init();
    let other = std::env::var_os("STDLIB_FOLDER").map(PathBuf::from);
    let results = other.as_deref().unwrap_or(folder).join("results.json");
    let pieces: Vec<Piece> = serde_json::from_slice(&fs::read(results).unwrap()).unwrap();
    let only = std::env::var("STDLIB_CASES")
        .ok()
        .filter(|only| !only.is_empty());
    let (mut count, mut bad) = (0, Vec::new());
    for (name, _) in ferrmes_stdlib::environ::all() {
        ferrmes_stdlib::environ::set(&name, None);
    }
    for (name, value) in [
        ("HOME", "/home/somebody"),
        ("PATH", "/usr/bin:/bin"),
        ("TZ", "UTC"),
        ("LANG", "C.UTF-8"),
    ] {
        ferrmes_stdlib::environ::set(name, Some(value));
    }
    let before = ferrmes_stdlib::environ::all();
    for piece in pieces {
        if only.as_ref().is_some_and(|only| *only != piece.file) {
            continue;
        }
        count += 1;
        if only.is_some() {
            eprintln!("{}", piece.text);
        }
        let folder = tempfile::Builder::new()
            .prefix("stdlib-")
            .tempdir()
            .unwrap();
        let place = fs::canonicalize(folder.path())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        std::env::set_current_dir(&place).unwrap();
        fixed::end();
        let result = run(&piece.tree, &place)
            .await
            .map(|text| sorted(&text.replace(&place, "$T")));
        let python = piece.result.as_deref().map(sorted);
        std::env::set_current_dir("/").unwrap();
        for (name, _) in ferrmes_stdlib::environ::all() {
            ferrmes_stdlib::environ::set(&name, None);
        }
        for (name, value) in &before {
            ferrmes_stdlib::environ::set(name, Some(value));
        }
        if result != python {
            let (file, text, right) = (&piece.file, &piece.text, python.as_deref());
            bad.push(format!(
                "--- {file}\n{text}\nPython: {right:?}\nRust:   {:?}\n",
                result.as_deref()
            ));
        }
    }
    assert!(count > 0, "no pieces");
    assert!(
        bad.is_empty(),
        "{} of {count} results differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

#[path = "fixed.rs"]
pub(crate) mod fixed;

type Later<'a, T = Val> = BoxFuture<'a, Result<T>>;

static WORLD: LazyLock<World> = LazyLock::new(super::world);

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
struct Scope {
    names: Mutex<HashMap<String, Val>>,
    outside: Option<Arc<Self>>,
}

impl Scope {
    fn new(outside: Option<Arc<Self>>) -> Arc<Self> {
        Arc::new(Self {
            names: Mutex::default(),
            outside,
        })
    }

    fn get(&self, name: &str) -> Option<Val> {
        let own = self.names.lock().unwrap().get(name).cloned();
        own.or_else(|| self.outside.as_ref()?.get(name))
    }

    fn put(&self, name: &str, value: Val) {
        self.names.lock().unwrap().insert(name.to_owned(), value);
    }
}

/// A module, a class or a function by its name.
pub(crate) struct Named {
    pub(crate) name: String,
    is_module: bool,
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

fn named(name: String, is_module: bool) -> Val {
    Val::object(Named { name, is_module })
}

/// The modules that a piece imported.
static IMPORTED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn is_module(name: &str) -> bool {
    let is_one = |module: &str| {
        let rest = module.strip_prefix(name);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    let mut all = super::names()
        .flatten()
        .map(|(name, _)| name.split_once(':').unwrap_or_default().0);
    let file = Path::new(super::HERMES).join(name.replace('.', "/"));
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
            _ => None,
        }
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
        Box::pin(async move {
            let scope = Scope::new(Some(Arc::clone(&self.scope)));
            let params = self.tree["args"]["args"]
                .as_array()
                .cloned()
                .unwrap_or_default();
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
            let is_param = |name: &String| params.iter().any(|param| param["arg"] == name.as_str());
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
            let work = async move {
                let body = self.tree["body"].as_array().unwrap();
                match block(body, &scope).await? {
                    Flow::Return(value) => Ok(value),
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
    Break,
    Continue,
}

async fn run(tree: &[Value], folder: &str) -> Option<String> {
    let scope = Scope::new(None);
    scope.put("T", folder.into());
    scope.put("at", named("fixed:at".to_owned(), false));
    let done = async {
        let (last, body) = tree.split_last().unwrap();
        block(body, &scope).await?;
        if last["_"] == "Expr" {
            return eval(&last["value"], &scope)
                .await
                .map(|value| Some(value.repr()));
        }
        statement(last, &scope).await.map(|_| None)
    };
    done.await
        .unwrap_or_else(|error: Error| Some(format!("{}: {}", error.class(), error.text())))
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

fn lines(tree: &Value) -> &[Value] {
    tree.as_array().map_or(&[], Vec::as_slice)
}

fn statement<'a>(tree: &'a Value, scope: &'a Arc<Scope>) -> Later<'a, Flow> {
    Box::pin(async move {
        match tree["_"].as_str().unwrap() {
            "Expr" => drop(eval(&tree["value"], scope).await?),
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
                        flow @ Flow::Return(_) => return Ok(flow),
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
                        flow @ Flow::Return(_) => return Ok(flow),
                        _ => {}
                    }
                }
            }
            "FunctionDef" | "AsyncFunctionDef" => {
                let value = make_function(tree, scope).await?;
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
            "Raise" => {
                let error = eval(&tree["exc"], scope).await?;
                let error = if error.as_object::<Named>().is_some() {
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
            other => panic!("no statement {other}"),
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
    match block(lines(&tree["finalbody"]), scope).await? {
        Flow::Next => done,
        flow => Ok(flow),
    }
}

fn assign<'a>(target: &'a Value, value: Val, scope: &'a Arc<Scope>) -> Later<'a, ()> {
    Box::pin(async move {
        match target["_"].as_str().unwrap() {
            "Name" => scope.put(target["id"].as_str().unwrap(), value),
            "Tuple" | "List" => {
                let values = WORLD.items(&value).await?;
                for (target, value) in lines(&target["elts"]).iter().zip(values) {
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
                if let Some(module) = own.as_object::<Named>() {
                    let name = format!("{}.{name}", module.name);
                    assert!(
                        name.strip_prefix("sys.")
                            .is_some_and(|name| ferrmes_stdlib::sys::set(name, value)),
                        "{name}"
                    );
                    return Ok(());
                }
                if let Val::Object(object) = &own
                    && !object.set(name, value.clone())
                {
                    let given = Args::new([name.into(), value]);
                    WORLD.call(&own, "__setattr__", given).await?;
                }
            }
            other => panic!("no target {other}"),
        }
        Ok(())
    })
}

async fn make_function(tree: &Value, scope: &Arc<Scope>) -> Result {
    let mut defaults = Vec::new();
    for value in lines(&tree["args"]["defaults"]) {
        defaults.push(eval(value, scope).await?);
    }
    Ok(Val::object(Function {
        tree: tree.clone(),
        scope: Arc::clone(scope),
        defaults,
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
        other => panic!("no operator {other}"),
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

fn eval<'a>(tree: &'a Value, scope: &'a Arc<Scope>) -> Later<'a> {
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
                        _ => panic!("no dictionary"),
                    }
                }
                WORLD.call(&function, "__call__", args).await?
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
                    other => panic!("no operator {other}"),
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
                        other => panic!("no operator {other}"),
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
                    text += &match part["_"].as_str().unwrap() {
                        "Constant" => constant(part).to_text(),
                        _ => eval(&part["value"], scope).await?.to_text(),
                    };
                }
                text.into()
            }
            other => panic!("no expression {other}"),
        })
    })
}

fn constant(tree: &Value) -> Val {
    let text = tree["value"].as_str().unwrap_or_default();
    match tree["kind"].as_str().unwrap() {
        "str" => text.into(),
        "int" => text.parse::<i128>().unwrap().into(),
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
