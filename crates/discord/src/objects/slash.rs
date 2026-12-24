//! Slash commands as Hermes makes them: from a function, its parameters, and what the decorators of
//! `discord.app_commands` put on it.

use super::{no_method, same, text_of};
use crate::{
    commands::{Command, Parameter, Tree},
    interaction::Interaction,
};
use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::{Map, Value};
use std::sync::Arc;

/// The names under which `discord.py` keeps on the function what the decorators say.
const TEXTS: &str = "__discord_app_commands_param_description__";
const CHOICES: &str = "__discord_app_commands_param_choices__";
const COMPLETE: &str = "__discord_app_commands_param_autocomplete__";
/// The text of a parameter without one.
const NO_TEXT: &str = "…";
/// The class that stands for "no default" in `inspect`.
const EMPTY: &str = "inspect:_empty";

pub const NAMES: Names = &[
    (
        "discord.app_commands:Command",
        Native::Class {
            bases: &[],
            make: |args, world| {
                Box::pin(async move {
                    let function = args.need(usize::MAX, "callback")?;
                    let (name, about) = (args.named("name"), args.named("description"));
                    Ok(Val::Object(command(name, about, function, world).await?))
                })
            },
        },
    ),
    (
        "discord.app_commands:Choice",
        Native::Class {
            bases: &[],
            make: |args, _| {
                Box::pin(async move {
                    Ok(Val::object(Choice {
                        name: args.need(usize::MAX, "name")?.to_text(),
                        value: args.need(usize::MAX, "value")?.clone(),
                    }))
                })
            },
        },
    ),
    (
        "discord.app_commands:describe",
        Native::Function(|args, _| Decorator::of(TEXTS, args)),
    ),
    (
        "discord.app_commands:choices",
        Native::Function(|args, _| Decorator::of(CHOICES, args)),
    ),
    (
        "discord.app_commands:autocomplete",
        Native::Function(|args, _| Decorator::of(COMPLETE, args)),
    ),
    (
        "inspect:Parameter",
        Native::Class {
            bases: &[],
            make: |args, world| {
                Box::pin(async move {
                    let or_empty = |name| {
                        super::given(&args, name)
                            .cloned()
                            .map_or_else(|| world.name(EMPTY), Ok)
                    };
                    Ok(Val::object(Argument {
                        name: args.text(0, "name")?.to_owned(),
                        kind: args.need(1, "kind")?.clone(),
                        default: or_empty("default")?,
                        annotation: or_empty("annotation")?,
                    }))
                })
            },
        },
    ),
    (
        "inspect:Parameter.POSITIONAL_OR_KEYWORD",
        Native::Value(|| 1.into()),
    ),
    ("inspect:Parameter.empty", Native::Same(EMPTY)),
    (
        EMPTY,
        Native::Class {
            bases: &[],
            make: super::not_made,
        },
    ),
    (
        "inspect:Signature",
        Native::Class {
            bases: &[],
            make: |args, world| {
                Box::pin(async move {
                    let all = match args.get(0, "parameters") {
                        Some(all) => world.items(all).await?,
                        None => Vec::new(),
                    };
                    Ok(Val::object(Signature(all)))
                })
            },
        },
    ),
];

fn wrong(text: impl Into<Val>) -> Error {
    Error::new("builtins:TypeError", text)
}

/// `inspect.Parameter`
struct Argument {
    name: String,
    kind: Val,
    default: Val,
    annotation: Val,
}

impl Object for Argument {
    fn class(&self) -> &'static str {
        "inspect:Parameter"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.as_str().into()),
            "kind" => Some(self.kind.clone()),
            "default" => Some(self.default.clone()),
            "annotation" => Some(self.annotation.clone()),
            _ => None,
        }
    }
}

/// `inspect.Signature`
struct Signature(Vec<Val>);

impl Object for Signature {
    fn class(&self) -> &'static str {
        "inspect:Signature"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let entry = |argument: &Val| {
            let own = argument.as_object::<Argument>()?;
            Some((own.name.clone(), argument.clone()))
        };
        (name == "parameters").then(|| self.0.iter().filter_map(entry).collect())
    }
}

/// `discord.app_commands.Choice`
struct Choice {
    name: String,
    value: Val,
}

impl Object for Choice {
    fn class(&self) -> &'static str {
        "discord.app_commands:Choice"
    }

    fn get(&self, name: &str) -> Option<Val> {
        match name {
            "name" => Some(self.name.as_str().into()),
            "value" => Some(self.value.clone()),
            _ => None,
        }
    }
}

/// `discord.app_commands.describe(..)` and those like it: puts what it got on the function.
struct Decorator {
    field: &'static str,
    named: Vec<(String, Val)>,
}

impl Decorator {
    fn of(field: &'static str, args: Args) -> BoxFuture<'static, Result> {
        let named = args.named;
        Box::pin(async move { Ok(Val::object(Self { field, named })) })
    }
}

impl Object for Decorator {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return no_method("function", name);
            }
            let function = args.need(0, "inner")?;
            let named = self.named.iter().cloned().collect();
            world.set(function, self.field, named).await?;
            Ok(function.clone())
        })
    }
}

/// What a decorator said about a parameter.
async fn said(function: &Val, field: &str, name: &str, world: &World) -> Result<Option<Val>> {
    if !world.has(function, field).await {
        return Ok(None);
    }
    match world.get(function, field).await? {
        Val::Dict(all) => Ok(all.get(name)),
        _ => Ok(None),
    }
}

async fn choices(all: &Val, world: &World) -> Result<Vec<(String, Value)>> {
    let all = world.items(all).await?;
    let choice = |choice: &Val| {
        let choice = choice.as_object::<Choice>();
        let choice = choice.ok_or_else(|| wrong("a choice is no Choice"))?;
        Ok((
            choice.name.clone(),
            choice.value.to_json().unwrap_or_default(),
        ))
    };
    all.iter().map(choice).collect()
}

async fn parameter(function: &Val, argument: &Val, world: &World) -> Result<Parameter> {
    let name = world.get(argument, "name").await?.to_text();
    let default = world.get(argument, "default").await?;
    let kind = world.get(argument, "annotation").await?;
    let kind = match world.get(&kind, "__name__").await?.text() {
        Some("int") => true,
        Some("str") => false,
        other => return Err(wrong(format!("unsupported type annotation {other:?}"))),
    };
    let text = said(function, TEXTS, &name, world).await?;
    let given = match said(function, CHOICES, &name, world).await? {
        Some(all) => choices(&all, world).await?,
        None => Vec::new(),
    };
    let complete = said(function, COMPLETE, &name, world).await?;
    let complete = complete.map(|function| -> crate::commands::Complete {
        let world = world.clone();
        Arc::new(move |interaction: Arc<Interaction>, written| {
            let (function, world) = (function.clone(), world.clone());
            Box::pin(async move {
                let args = Args::new([same(&interaction), written.into()]);
                choices(&world.run(&function, args).await?, &world).await
            })
        })
    });
    Ok(Parameter {
        name,
        description: text.map_or_else(|| NO_TEXT.to_owned(), |text| text.to_text()),
        is_number: kind,
        default: (!default.is_equal(&world.name(EMPTY)?))
            .then(|| default.to_json().unwrap_or_default()),
        choices: given,
        complete,
    })
}

/// The command that calls this function. Its parameters come from the signature, after the interaction.
async fn command(
    name: Option<&Val>,
    about: Option<&Val>,
    function: &Val,
    world: &World,
) -> Result<Arc<Command>> {
    let name = match name {
        Some(name) => name.to_text(),
        None => world.get(function, "__name__").await?.to_text(),
    };
    let shape = world.get(function, "__signature__").await?;
    let Val::Dict(arguments) = world.get(&shape, "parameters").await? else {
        return Err(wrong(format!("the signature of {name} has no parameters")));
    };
    let arguments: Vec<_> = arguments.items().values().skip(1).cloned().collect();
    let mut parameters = Vec::new();
    for argument in &arguments {
        parameters.push(parameter(function, argument, world).await?);
    }
    let about = text_of(about).unwrap_or_else(|| NO_TEXT.to_owned());
    let (callback, world) = (function.clone(), world.clone());
    let run = move |interaction: Arc<Interaction>,
                    values: Map<String, Value>|
          -> BoxFuture<'static, Result<()>> {
        let mut args = Args::new([same(&interaction)]);
        for (name, value) in values {
            args = args.with(&name, Val::from_json(value));
        }
        let (callback, world) = (callback.clone(), world.clone());
        Box::pin(async move { world.run(&callback, args).await.map(drop) })
    };
    Command::new(&name, &about, parameters, Arc::new(run))
}

/// `tree.command(name=.., description=..)`: makes a command of the next function.
pub(super) struct Adder {
    pub tree: Arc<Tree>,
    pub args: Args,
}

impl Object for Adder {
    fn class(&self) -> &'static str {
        "builtins:function"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return no_method("function", name);
            }
            let (named, about) = (self.args.named("name"), self.args.named("description"));
            let made = command(named, about, args.need(0, "func")?, world).await?;
            self.tree.add(Arc::clone(&made))?;
            Ok(Val::Object(made))
        })
    }
}
