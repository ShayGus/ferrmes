//! `inspect`: the parameters of a function, and what a value is.

use ferrmes_objects::Dict;

use crate::{member::Member, prelude::*};

const PARAMETER: &str = "inspect:Parameter";
const KINDS: [&str; 5] = [
    "POSITIONAL_ONLY",
    "POSITIONAL_OR_KEYWORD",
    "VAR_POSITIONAL",
    "KEYWORD_ONLY",
    "VAR_KEYWORD",
];

fn kind(number: usize) -> Val {
    Val::object(Member {
        class: "inspect:_ParameterKind",
        name: KINDS[number],
        value: i32::try_from(number).unwrap_or_default(),
    })
}

struct Parameter {
    name: Val,
    kind: usize,
    default: Option<Val>,
}

impl Object for Parameter {
    fn class(&self) -> &str {
        PARAMETER
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.clone()),
            "kind" => Some(kind(self.kind)),
            "default" => Some(self.default.clone().unwrap_or_else(empty)),
            "annotation" => Some(empty()),
            _ => None,
        }
    }

    fn text(&self) -> Option<String> {
        Some(self.shown())
    }

    fn repr(&self) -> Option<String> {
        Some(format!("<Parameter \"{}\">", self.shown()))
    }

    fn key(&self) -> Option<Val> {
        let default = self.default.clone();
        Some(Val::tuple([
            PARAMETER.into(),
            self.name.clone(),
            self.kind.into(),
            default.into(),
        ]))
    }
}

impl Parameter {
    fn shown(&self) -> String {
        let stars = ["", "", "*", "", "**"][self.kind];
        let default = self
            .default
            .as_ref()
            .map(|value| format!("={}", value.repr()));
        format!(
            "{stars}{}{}",
            self.name.to_text(),
            default.unwrap_or_default()
        )
    }
}

/// `inspect.Parameter.empty`: there is no such value.
struct Empty;

impl Object for Empty {
    fn class(&self) -> &'static str {
        "builtins:type"
    }

    fn repr(&self) -> Option<String> {
        Some("<class 'inspect._empty'>".to_owned())
    }

    fn key(&self) -> Option<Val> {
        Some("inspect:_empty".into())
    }
}

fn empty() -> Val {
    Val::object(Empty)
}

/// `inspect.Signature`.
struct Signature(Arc<Dict>);

impl Object for Signature {
    fn class(&self) -> &'static str {
        "inspect:Signature"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "parameters" => Some(Val::Dict(Arc::clone(&self.0))),
            "return_annotation" => Some(empty()),
            _ => None,
        }
    }

    fn text(&self) -> Option<String> {
        let all = self.0.items().clone();
        let all: Vec<_> = all
            .values()
            .filter_map(Val::as_object::<Parameter>)
            .collect();
        let (mut parts, mut has_star) = (Vec::new(), false);
        for (place, one) in all.iter().enumerate() {
            if one.kind == 3 && !has_star {
                parts.push("*".to_owned());
            }
            has_star |= matches!(one.kind, 2 | 3);
            parts.push(one.shown());
            if one.kind == 0 && all.get(place + 1).is_none_or(|next| next.kind != 0) {
                parts.push("/".to_owned());
            }
        }
        Some(format!("({})", parts.join(", ")))
    }

    fn repr(&self) -> Option<String> {
        self.text().map(|text| format!("<Signature {text}>"))
    }
}

fn parameter(args: &Args) -> Result<Val> {
    let kind = args.need_whole(1, "kind")?;
    let kind = usize::try_from(kind)
        .ok()
        .filter(|kind| *kind < KINDS.len());
    let default = args
        .given(2, "default")
        .filter(|value| value.as_object::<Empty>().is_none());
    Ok(Val::object(Parameter {
        name: args.need(0, "name")?.clone(),
        kind: kind.ok_or_else(|| value_error("this kind is not a valid Parameter.kind"))?,
        default: default.cloned(),
    }))
}

fn signature_of(all: impl IntoIterator<Item = Val>) -> Result<Val> {
    let known = Dict::default();
    for one in all {
        let parameter = one.as_object::<Parameter>();
        let parameter = parameter.ok_or_else(|| type_error("a Parameter is needed"))?;
        known.put(parameter.name.to_text(), one);
    }
    Ok(Val::object(Signature(Arc::new(known))))
}

/// `inspect.signature(function)`. The store gives a tuple for each parameter.
async fn signature(args: Args, world: &World) -> Result {
    let function = args.given(0, "obj").unwrap_or(&Val::None);
    if !world.has(function, "__call__").await && world.class_of(function) != "builtins:type" {
        let shown = function.repr();
        return Err(type_error(format!("{shown} is not a callable object")));
    }
    let known = match world.get(function, "__signature__").await {
        Ok(known) if known.as_object::<Signature>().is_some() => return Ok(known),
        Ok(Val::List(known)) => known.items().clone(),
        Err(error) if error.class() != "builtins:AttributeError" => return Err(error),
        _ => {
            let shown = function.repr();
            return Err(value_error(format!("no signature found for {shown}")));
        }
    };
    signature_of(known.iter().filter_map(|known| {
        let Val::Tuple(parts) = known else {
            return None;
        };
        Some(Val::object(Parameter {
            name: parts.first()?.clone(),
            kind: usize::try_from(parts.get(1)?.int()?).ok()?,
            default: parts.get(2).cloned(),
        }))
    }))
}

/// Whether `await` takes the value.
async fn is_awaitable(args: Args, world: &World) -> Result<bool> {
    let value = args.given(0, "object").unwrap_or(&Val::None);
    let is_future = world.name("asyncio:isfuture")?;
    let is_future = world.run(&is_future, Args::new([value.clone()])).await?;
    Ok(world.class_of(value) == "builtins:coroutine"
        || is_future.is_true()
        || world.has(value, "__await__").await)
}

macro_rules! is_of {
    ($class:literal) => {
        calls!(async |args: Args, world: &World| {
            Ok::<_, Error>(world.class_of(args.given(0, "object").unwrap_or(&Val::None)) == $class)
        })
    };
}

pub(crate) static NAMES: Names = &[
    ("inspect:Parameter", class!(&[], quickly!(parameter))),
    ("inspect:Parameter.empty", Native::Value(empty)),
    ("inspect:_empty", Native::Value(empty)),
    ("inspect:Signature.empty", Native::Value(empty)),
    ("inspect:Parameter.POSITIONAL_ONLY", value!(kind(0))),
    ("inspect:Parameter.POSITIONAL_OR_KEYWORD", value!(kind(1))),
    ("inspect:Parameter.VAR_POSITIONAL", value!(kind(2))),
    ("inspect:Parameter.KEYWORD_ONLY", value!(kind(3))),
    ("inspect:Parameter.VAR_KEYWORD", value!(kind(4))),
    (
        "inspect:Signature",
        class!(
            &[],
            calling!(async |args: Args, world: &World| {
                match args.given(0, "parameters").filter(|given| !given.is_none()) {
                    Some(given) => signature_of(world.items(given).await?),
                    None => signature_of([]),
                }
            })
        ),
    ),
    ("inspect:signature", calls!(signature)),
    ("inspect:isawaitable", calls!(is_awaitable)),
    ("inspect:iscoroutine", is_of!("builtins:coroutine")),
    ("inspect:isgenerator", is_of!("builtins:generator")),
    ("inspect:isasyncgen", is_of!("builtins:async_generator")),
    ("inspect:isclass", is_of!("builtins:type")),
    (
        "inspect:iscoroutinefunction",
        Native::Same("asyncio:iscoroutinefunction"),
    ),
];
