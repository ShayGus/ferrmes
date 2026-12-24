//! `contextvars`: values that belong to one task.

use std::sync::{
    Arc, LazyLock, Mutex, Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use futures_util::future::BoxFuture;
use indexmap::IndexMap;

use crate::{Args, Error, Names, Native, Object, Result, Val, World, value::lock};

tokio::task_local! {
    static CURRENT: Arc<Context>;
}

/// The context of all work that has no own one.
static FIRST: LazyLock<Arc<Context>> = LazyLock::new(Arc::default);

/// The values of one task. A new task gets a copy of the values of the one that starts it.
#[derive(Default)]
pub struct Context {
    values: Mutex<Arc<IndexMap<u64, (Val, Val)>>>,
    is_entered: AtomicBool,
}

impl Context {
    /// The context of the work that runs here.
    pub fn current() -> Arc<Self> {
        CURRENT
            .try_with(Arc::clone)
            .unwrap_or_else(|_| Arc::clone(&FIRST))
    }

    /// `contextvars.copy_context()`. The copy is made when one of the two changes.
    #[must_use]
    pub fn copy() -> Arc<Self> {
        let values = Arc::clone(&lock(&Self::current().values));
        Arc::new(Self {
            values: Mutex::new(values),
            is_entered: AtomicBool::new(false),
        })
    }

    /// Does the work with these values. For a task, take a [`Context::copy`].
    pub async fn scope<T>(self: Arc<Self>, work: impl Future<Output = T>) -> T {
        CURRENT.scope(self, work).await
    }

    /// The same for work on a thread of its own.
    pub fn sync_scope<T>(self: Arc<Self>, work: impl FnOnce() -> T) -> T {
        CURRENT.sync_scope(self, work)
    }

    /// The names and the values of all variables that have a value here.
    pub fn all(&self) -> Vec<(String, Val)> {
        let values = Arc::clone(&lock(&self.values));
        let named = |(variable, value): &(Val, Val)| {
            Some((
                variable.as_object::<Variable>()?.name.clone(),
                value.clone(),
            ))
        };
        values.values().filter_map(named).collect()
    }

    fn value(&self, variable: u64) -> Option<Val> {
        lock(&self.values)
            .get(&variable)
            .map(|(_, value)| value.clone())
    }

    fn set(&self, variable: u64, value: Option<(Val, Val)>) {
        let mut values = lock(&self.values);
        let values = Arc::make_mut(&mut values);
        match value {
            Some(value) => drop(values.insert(variable, value)),
            None => drop(values.shift_remove(&variable)),
        }
    }
}

impl Object for Context {
    fn class(&self) -> &'static str {
        "contextvars:Context"
    }

    fn has(&self, name: &str) -> bool {
        const NAMES: [&str; 9] = [
            "run",
            "copy",
            "get",
            "keys",
            "values",
            "items",
            "__getitem__",
            "__contains__",
            "__len__",
        ];
        NAMES.contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let all = Arc::clone(&lock(&self.values));
            let known = |value: &Val| {
                let number = value.as_object::<Variable>()?.number;
                self.value(number)
            };
            Ok(match name {
                "run" => {
                    if args.items.is_empty() {
                        return Err(Error::new(
                            "builtins:TypeError",
                            "run() missing 1 required positional argument",
                        ));
                    }
                    let function = args.items.remove(0);
                    if self.is_entered.swap(true, Ordering::AcqRel) {
                        let context = Val::Object(self).repr();
                        return Err(Error::new(
                            "builtins:RuntimeError",
                            format!("cannot enter context: {context} is already entered"),
                        ));
                    }
                    let entered = Entered(Arc::clone(&self));
                    let result = self.scope(world.call(&function, "__call__", args)).await;
                    drop(entered);
                    return result;
                }
                "copy" => Val::object(Self {
                    values: Mutex::new(all),
                    is_entered: AtomicBool::new(false),
                }),
                "get" => match known(args.need(0, "key")?) {
                    Some(value) => value,
                    None => args.get(1, "default").cloned().unwrap_or_default(),
                },
                "__getitem__" => {
                    let variable = args.need(0, "key")?;
                    known(variable)
                        .ok_or_else(|| Error::new("builtins:KeyError", variable.clone()))?
                }
                "__contains__" => known(args.need(0, "key")?).is_some().into(),
                "__len__" => all.len().into(),
                "keys" => all.values().map(|(variable, _)| variable.clone()).collect(),
                "values" => all.values().map(|(_, value)| value.clone()).collect(),
                "items" => all
                    .values()
                    .map(|(variable, value)| Val::tuple([variable.clone(), value.clone()]))
                    .collect(),
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }

    fn is_true(&self) -> bool {
        !lock(&self.values).is_empty()
    }
}

/// Marks a context as entered, also when nobody waits for its work any more.
struct Entered(Arc<Context>);

impl Drop for Entered {
    fn drop(&mut self) {
        self.0.is_entered.store(false, Ordering::Release);
    }
}

/// `contextvars.ContextVar`.
pub struct Variable {
    number: u64,
    name: String,
    default: Option<Val>,
}

/// All variables, for [`Variable::find`]. A module makes them, so they stay as long as the program runs.
static ALL: Mutex<Vec<Weak<Variable>>> = Mutex::new(Vec::new());

impl Variable {
    pub fn named(name: &str, default: Option<Val>) -> Val {
        Val::Object(Self::new(name, default))
    }

    pub fn new(name: &str, default: Option<Val>) -> Arc<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let variable = Arc::new(Self {
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            name: name.to_owned(),
            default,
        });
        lock(&ALL).push(Arc::downgrade(&variable));
        variable
    }

    /// The variable with this name, for values that come from the Python program.
    pub fn find(name: &str) -> Option<Arc<Self>> {
        let all = lock(&ALL);
        all.iter()
            .filter_map(Weak::upgrade)
            .find(|variable| variable.name == name)
    }

    /// The value in the context of the work that runs here.
    pub fn value(&self) -> Option<Val> {
        let value = Context::current().value(self.number);
        value.or_else(|| self.default.clone())
    }

    /// `variable.set(value)`. The answer is the token for `reset`.
    pub fn set(self: &Arc<Self>, value: Val) -> Val {
        let context = Context::current();
        let old = context.value(self.number);
        let own = Val::Object(Arc::clone(self) as _);
        context.set(self.number, Some((own, value)));
        Val::object(Token {
            variable: Arc::clone(self),
            context,
            old,
            is_used: AtomicBool::new(false),
        })
    }

    /// Takes the value away, so that only the default is left.
    pub fn clear(&self) {
        Context::current().set(self.number, None);
    }

    fn reset(self: &Arc<Self>, token: &Val) -> Result<()> {
        let Some(token) = token.as_object::<Token>() else {
            let text = format!("expected an instance of Token, got {}", token.repr());
            return Err(Error::new("builtins:TypeError", text));
        };
        let refuse = |text: &str| {
            let token = Val::Object(Arc::clone(&token) as _);
            Err(Error::new(
                "builtins:ValueError",
                format!("{} {text}", token.repr()),
            ))
        };
        if token.is_used.load(Ordering::Acquire) {
            let token = Val::Object(token as _).repr();
            let text = format!("{token} has already been used once");
            return Err(Error::new("builtins:RuntimeError", text));
        }
        if !Arc::ptr_eq(&token.variable, self) {
            return refuse("was created by a different ContextVar");
        }
        if !Arc::ptr_eq(&token.context, &Context::current()) {
            return refuse("was created in a different Context");
        }
        token.is_used.store(true, Ordering::Release);
        let own = Val::Object(Arc::clone(self) as _);
        let old = token.old.clone().map(|old| (own, old));
        token.context.set(self.number, old);
        Ok(())
    }
}

impl Object for Variable {
    fn class(&self) -> &'static str {
        "contextvars:ContextVar"
    }

    fn repr(&self) -> Option<String> {
        let name = Val::from(self.name.as_str()).repr();
        let default = self.default.as_ref();
        let default = default.map_or_default(|value| format!(" default={}", value.repr()));
        Some(format!("<ContextVar name={name}{default} at {self:p}>"))
    }

    fn get(&self, name: &str) -> Option<Val> {
        (name == "name").then(|| self.name.as_str().into())
    }

    fn has(&self, name: &str) -> bool {
        ["get", "set", "reset"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let first = args.items.first();
            match name {
                "get" => {
                    let value = Context::current().value(self.number);
                    let value = value
                        .or_else(|| first.cloned())
                        .or_else(|| self.default.clone());
                    let own = Val::Object(self as _);
                    value.ok_or_else(|| Error::new("builtins:LookupError", own))
                }
                "set" => Ok(self.set(first.cloned().unwrap_or_default())),
                "reset" => {
                    let token = args.need(0, "token")?;
                    self.reset(token).map(Val::from)
                }
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// What [`Variable::set`] gives. It is also a scope that ends with a `reset`.
struct Token {
    variable: Arc<Variable>,
    context: Arc<Context>,
    old: Option<Val>,
    is_used: AtomicBool,
}

impl Object for Token {
    fn class(&self) -> &'static str {
        "contextvars:Token"
    }

    fn repr(&self) -> Option<String> {
        let used = if self.is_used.load(Ordering::Acquire) {
            " used"
        } else {
            ""
        };
        let variable = Val::Object(Arc::clone(&self.variable) as _).repr();
        Some(format!("<Token{used} var={variable} at {self:p}>"))
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "var" => Some(Val::Object(Arc::clone(&self.variable) as _)),
            "old_value" => Some(self.old.clone().unwrap_or_else(missing)),
            "MISSING" => Some(missing()),
            _ => None,
        }
    }

    fn has(&self, name: &str) -> bool {
        ["__enter__", "__exit__"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, _: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "__enter__" => Ok(Val::Object(self)),
                "__exit__" => {
                    let variable = Arc::clone(&self.variable);
                    variable.reset(&Val::Object(self)).map(Val::from)
                }
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

/// `Token.MISSING`.
struct Missing;

impl Object for Missing {
    fn class(&self) -> &'static str {
        "contextvars:Token.MISSING"
    }

    fn repr(&self) -> Option<String> {
        Some("<Token.MISSING>".to_owned())
    }
}

fn missing() -> Val {
    static MISSING: LazyLock<Val> = LazyLock::new(|| Val::object(Missing));
    MISSING.clone()
}

/// The names of `contextvars`.
pub const NAMES: Names = &[
    (
        "contextvars:ContextVar",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    // `default=None` is a default too.
                    let mut named = args.named.iter();
                    let default = named.find(|(name, _)| name == "default");
                    let default = default.map(|(_, value)| value.clone());
                    Ok(Variable::named(args.text(0, "name")?, default))
                })
            },
        },
    ),
    (
        "contextvars:Context",
        Native::Class {
            bases: &["collections.abc:Mapping"],
            make: |_, _| Box::pin(async { Ok(Val::object(Context::default())) }),
        },
    ),
    (
        "contextvars:copy_context",
        Native::Function(|_, _| Box::pin(async { Ok(Val::Object(Context::copy())) })),
    ),
    (
        "contextvars:Token",
        Native::Class {
            bases: &[],
            make: |_, _| {
                Box::pin(async {
                    Err(Error::new(
                        "builtins:RuntimeError",
                        "Tokens can only be created by ContextVars",
                    ))
                })
            },
        },
    ),
    ("contextvars:Token.MISSING", Native::Value(missing)),
    // The classes say these names of themselves.
    (
        "_contextvars:Context",
        Native::Same("contextvars:Context"),
    ),
    (
        "_contextvars:ContextVar",
        Native::Same("contextvars:ContextVar"),
    ),
    ("_contextvars:Token", Native::Same("contextvars:Token")),
    (
        "_contextvars:copy_context",
        Native::Same("contextvars:copy_context"),
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_task_has_its_own_values() {
        let variable = Variable::named("chat", None);
        let own = variable.as_object::<Variable>().unwrap();
        let world = World::new([NAMES]);
        let ask = async || world.call(&variable, "get", Args::default()).await;
        assert_eq!(ask().await.err().unwrap().class(), "builtins:LookupError");
        Context::copy()
            .scope(async {
                let token = own.set("a".into());
                let copy = Context::copy();
                own.set("b".into());
                assert_eq!(ask().await.unwrap().to_text(), "b");
                assert_eq!(copy.scope(ask()).await.unwrap().to_text(), "a");
                own.reset(&token).unwrap();
                assert!(ask().await.is_err());
                assert_eq!(
                    own.reset(&token).unwrap_err().class(),
                    "builtins:RuntimeError"
                );
            })
            .await;
        assert!(ask().await.is_err());
    }
}
