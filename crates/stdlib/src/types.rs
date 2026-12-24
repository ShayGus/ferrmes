//! `types`.

use ferrmes_objects::{Dict, Key};
use futures_util::future::BoxFuture;

use crate::prelude::*;

/// `types.SimpleNamespace` and a module that Hermes makes itself: an object that is only its fields.
pub(crate) struct Fields {
    class: &'static str,
    pub(crate) fields: Arc<Dict>,
}

impl Fields {
    pub(crate) fn new(class: &'static str, fields: Dict) -> Self {
        Self {
            class,
            fields: Arc::new(fields),
        }
    }
}

impl Object for Fields {
    fn class(&self) -> &str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "__dict__" => Some(Val::Dict(Arc::clone(&self.fields))),
            name => self.fields.get(name),
        }
    }

    fn set(&self, name: &str, value: Val) -> bool {
        self.fields.put(name, value);
        true
    }

    /// A field can be a function: `SimpleNamespace(poll=...).poll()`.
    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let field = self.get(name);
            let field = field.ok_or_else(|| Error::no_field(self.class, name))?;
            world.call(&field, "__call__", args).await
        })
    }

    fn repr(&self) -> Option<String> {
        if self.class == "builtins:module" {
            let name = self.fields.get("__name__").unwrap_or_default();
            return Some(format!("<module {}>", name.repr()));
        }
        let fields = self.fields.items().clone();
        let fields = fields
            .iter()
            .map(|(name, value)| format!("{}={}", name.0.to_text(), value.repr()));
        Some(format!(
            "namespace({})",
            fields.collect::<Vec<_>>().join(", ")
        ))
    }

    fn key(&self) -> Option<Val> {
        (self.class == "types:SimpleNamespace")
            .then(|| Val::tuple([self.class.into(), Val::Dict(Arc::clone(&self.fields))]))
    }
}

fn namespace(args: &Args) -> Val {
    let fields = Dict::default();
    if let Some(Val::Dict(given)) = args.items.first() {
        fields.items().extend(given.items().clone());
    }
    for (name, value) in &args.named {
        fields.put(name.as_str(), value.clone());
    }
    Val::object(Fields::new("types:SimpleNamespace", fields))
}

fn module(args: &Args) -> Result<Val> {
    let fields = Dict::default();
    fields.put("__name__", args.text(0, "name")?);
    fields.put("__doc__", args.get(1, "doc").cloned());
    Ok(Val::object(Fields::new("builtins:module", fields)))
}

fn remove(args: &Args) -> Result<()> {
    let (own, name) = (args.me::<Fields>()?, args.text(1, "name")?);
    let old = own.fields.items().shift_remove(&Key::from(name));
    old.map(drop)
        .ok_or_else(|| Error::no_field(own.class, name))
}

/// `types.new_class(name, bases)`. Hermes makes only an empty class below one other, so that one does the
/// same.
fn new_class(args: &Args) -> Result<Val> {
    let bases = args.given(1, "bases").and_then(crate::record::items_of);
    match bases.as_deref() {
        Some([base]) => Ok(base.clone()),
        _ => Err(Error::new(
            "builtins:NotImplementedError",
            "the gateway makes a class only from one other class",
        )),
    }
}

/// A class that Hermes only compares with.
fn not_made(_: &Args) -> Result<Val> {
    Err(type_error("cannot create such an object"))
}

macro_rules! only_compared {
    () => {
        class!(&[], quickly!(not_made))
    };
}

pub(crate) static NAMES: Names = &[
    (
        "types:SimpleNamespace",
        class!(&[], quickly!(|args: &Args| Ok::<_, Error>(namespace(args)))),
    ),
    ("types:SimpleNamespace.__delattr__", quick!(remove)),
    ("types:new_class", quick!(new_class)),
    ("types:ModuleType", class!(&[], quickly!(module))),
    (
        "builtins:module",
        class!(&["types:ModuleType"], quickly!(module)),
    ),
    ("builtins:module.__delattr__", quick!(remove)),
    // Hermes only reads through it, so the dictionary itself is enough.
    (
        "types:MappingProxyType",
        class!(
            &["collections.abc:Mapping"],
            quickly!(|args: &Args| args.need(0, "mapping").cloned())
        ),
    ),
    // The name that the class has itself.
    (
        "builtins:mappingproxy",
        Native::Same("types:MappingProxyType"),
    ),
    ("builtins:NoneType", Native::Same("types:NoneType")),
    ("builtins:traceback", Native::Same("types:TracebackType")),
    ("types:NoneType", class!(&[], quickly!(|_: &Args| Ok(())))),
    ("types:FunctionType", only_compared!()),
    ("types:LambdaType", only_compared!()),
    ("types:MethodType", only_compared!()),
    ("types:BuiltinFunctionType", only_compared!()),
    ("types:CoroutineType", only_compared!()),
    ("types:GeneratorType", only_compared!()),
    ("types:TracebackType", only_compared!()),
    ("types:CellType", only_compared!()),
];
