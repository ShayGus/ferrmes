//! `logging`: Hermes writes its lines with the loggers of its modules. The lines go to [`crate::Outside::log`].

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicI64, Ordering},
};

use futures_util::future::BoxFuture;

use crate::{
    Args, Error, Names, Native, Object, Result, Val, World, percent::percent, value::lock,
};

const LEVELS: [(&str, i64); 6] = [
    ("critical", 50),
    ("error", 40),
    ("exception", 40),
    ("warning", 30),
    ("info", 20),
    ("debug", 10),
];

/// `logging.Logger`. Each name has one.
struct Logger {
    name: String,
    /// 0 means the level of the program.
    level: AtomicI64,
    propagate: AtomicBool,
    is_off: AtomicBool,
    handlers: Mutex<Vec<Val>>,
}

impl Logger {
    /// The level of the first logger on the way up that has one. Without one it is `INFO`, as Hermes sets it.
    fn limit(&self) -> i64 {
        match self.level.load(Ordering::Acquire) {
            0 => 20,
            level => level,
        }
    }

    async fn write(&self, level: i64, mut args: Args, world: &World) -> Result<()> {
        if self.is_off.load(Ordering::Acquire) || level < self.limit() || args.items.is_empty() {
            return Ok(());
        }
        let text = args.items.remove(0);
        let mut text = if args.items.is_empty() {
            world.text(&text).await?
        } else {
            let values = match args.items.as_slice() {
                [one @ Val::Dict(all)] if !all.items().is_empty() => one.clone(),
                _ => Val::tuple(args.items),
            };
            percent(&world.text(&text).await?, &values, world).await?
        };
        if let Some(error) = args
            .named
            .iter()
            .find(|(name, _)| name == "exc_info")
            .map(|(_, value)| value)
            && let Some(error) = error.as_object::<crate::error::ErrorObject>()
        {
            text.push('\n');
            text += &Error(error).to_string();
        }
        let shown = LEVELS
            .iter()
            .find(|(name, known)| *known <= level && *name != "exception");
        world.log(&self.name, shown.map_or("debug", |(name, _)| name), &text);
        Ok(())
    }
}

impl Object for Logger {
    fn class(&self) -> &'static str {
        "logging:Logger"
    }

    fn get(&self, name: &str) -> Option<Val> {
        Some(match name {
            "name" => self.name.as_str().into(),
            "level" => self.level.load(Ordering::Acquire).into(),
            "propagate" => self.propagate.load(Ordering::Acquire).into(),
            "disabled" => self.is_off.load(Ordering::Acquire).into(),
            "handlers" => lock(&self.handlers).iter().cloned().collect(),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        match name {
            "level" => self.level.store(number(&value), Ordering::Release),
            "propagate" => self.propagate.store(value.is_true(), Ordering::Release),
            "disabled" => self.is_off.store(value.is_true(), Ordering::Release),
            _ => return false,
        }
        true
    }

    fn has(&self, name: &str) -> bool {
        LEVELS.iter().any(|(word, _)| *word == name)
            || [
                "log",
                "warn",
                "isEnabledFor",
                "setLevel",
                "getEffectiveLevel",
                "hasHandlers",
                "getChild",
                "addHandler",
                "removeHandler",
                "addFilter",
                "removeFilter",
            ]
            .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if let Some((_, level)) = LEVELS.iter().find(|(word, _)| *word == name) {
                self.write(*level, args, world).await?;
                return Ok(Val::None);
            }
            Ok(match name {
                "warn" => {
                    self.write(30, args, world).await?;
                    Val::None
                }
                "log" => {
                    let level = number(args.need(0, "level")?);
                    args.items.remove(0);
                    self.write(level, args, world).await?;
                    Val::None
                }
                "isEnabledFor" => (number(args.need(0, "level")?) >= self.limit()).into(),
                "setLevel" => {
                    self.level
                        .store(number(args.need(0, "level")?), Ordering::Release);
                    Val::None
                }
                "getEffectiveLevel" => self.limit().into(),
                "hasHandlers" => (!lock(&self.handlers).is_empty()).into(),
                "getChild" => {
                    let child = format!("{}.{}", self.name, args.text(0, "suffix")?);
                    let make = world.name("logging:getLogger")?;
                    world
                        .call(&make, "__call__", Args::new([child.into()]))
                        .await?
                }
                "addHandler" => {
                    lock(&self.handlers).push(args.need(0, "hdlr")?.clone());
                    Val::None
                }
                "removeHandler" => {
                    let gone = args.need(0, "hdlr")?;
                    lock(&self.handlers).retain(|known| !known.is_equal(gone));
                    Val::None
                }
                "addFilter" | "removeFilter" => Val::None,
                _ => return Err(Error::no_field(self.class(), name)),
            })
        })
    }

    fn repr(&self) -> Option<String> {
        Some(format!("<Logger {}>", self.name))
    }
}

fn number(level: &Val) -> i64 {
    let named = |text: &str| {
        let text = text.to_lowercase();
        LEVELS
            .iter()
            .find(|(word, _)| *word == text)
            .map(|(_, level)| *level)
    };
    let number = level.int().and_then(|level| i64::try_from(level).ok());
    number
        .or_else(|| level.text().and_then(named))
        .unwrap_or_default()
}

/// The loggers by their name.
static ALL: Mutex<Vec<(String, Val)>> = Mutex::new(Vec::new());

pub(crate) const NAMES: Names = &[
    (
        "logging:getLogger",
        Native::Function(|args, _| {
            Box::pin(async move {
                let name = args
                    .get(0, "name")
                    .map_or_else(|| "root".to_owned(), Val::to_text);
                let mut all = lock(&ALL);
                if let Some((_, logger)) = all.iter().find(|(known, _)| *known == name) {
                    return Ok(logger.clone());
                }
                let logger = Val::object(Logger {
                    name: name.clone(),
                    level: AtomicI64::default(),
                    propagate: AtomicBool::new(true),
                    is_off: AtomicBool::default(),
                    handlers: Mutex::default(),
                });
                all.push((name, logger.clone()));
                Ok(logger)
            })
        }),
    ),
    ("logging:NOTSET", Native::Value(|| 0.into())),
    ("logging:DEBUG", Native::Value(|| 10.into())),
    ("logging:INFO", Native::Value(|| 20.into())),
    ("logging:WARNING", Native::Value(|| 30.into())),
    ("logging:ERROR", Native::Value(|| 40.into())),
    ("logging:CRITICAL", Native::Value(|| 50.into())),
];
