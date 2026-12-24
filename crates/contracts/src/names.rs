//! The names of `pydantic` that the gateway uses.

use std::sync::Arc;

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;

use crate::{
    check::{BASE, Source, Wrong, end, fill, model, short},
    dump::{Form, dump},
    problem::{CLASS, PROBLEMS, Problem, error},
    shape::shape,
};

/// A method of a class, such as `ModelParams.model_validate`.
struct OfClass {
    class: String,
    is_json: bool,
}

impl Object for OfClass {
    fn class(&self) -> &'static str {
        "builtins:method"
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if name != "__call__" {
                return Err(Error::no_field(self.class(), name));
            }
            let place = if self.is_json { "json_data" } else { "obj" };
            let input = args.get(0, place).cloned().unwrap_or_default();
            let input = if self.is_json {
                json(&self.class, &input, world)?
            } else {
                input
            };
            let done = model(&self.class, &input, world).await;
            let done = done.map_err(|wrong| raised(&self.class, wrong, world))?;
            Ok(done.value)
        })
    }
}

fn json(class: &str, input: &Val, world: &World) -> Result {
    let read = match input {
        Val::Bytes(bytes) => serde_json::from_slice::<Value>(bytes),
        _ => serde_json::from_str(input.text().unwrap_or_default()),
    };
    read.map(Val::from_json).map_err(|wrong| {
        let text = format!("Invalid JSON: {wrong}");
        let problem = Problem::new("json_invalid", text, input);
        raised(
            class,
            problem.with("error", wrong.to_string()).into(),
            world,
        )
    })
}

fn raised(class: &str, wrong: Wrong, world: &World) -> Error {
    match wrong {
        Wrong::Problems(problems) => error(short(class), &problems, |value| world.class_of(value)),
        Wrong::Error(error) => error,
    }
}

/// The name of the class, for the class itself and for an object of it.
fn class_of(value: &Val, world: &World) -> String {
    world
        .name_of(value)
        .unwrap_or_else(|| world.class_of(value))
}

fn first(args: &Args) -> Val {
    args.items.first().cloned().unwrap_or_default()
}

/// `Model(name=value)`.
async fn start(args: Args, world: &World) -> Result {
    let object = first(&args);
    let class = world.class_of(&object);
    let shape = shape(&class).ok_or_else(|| {
        let text = format!("{class} has no shape");
        Error::new("builtins:NotImplementedError", text)
    })?;
    let given = args.named.into_iter();
    let given: Val = given
        .map(|(name, value)| (Val::from(name), value))
        .collect();
    let Val::Dict(table) = &given else {
        return Ok(Val::None);
    };
    let source = Source::Table(table.items().clone());
    let work = async {
        fill(&object, shape, &source, world).await?;
        end(object.clone(), shape, &given, world).await
    };
    let done = work.await;
    done.map_err(|wrong| raised(&class, wrong, world))?;
    Ok(Val::None)
}

fn rows(args: &Args) -> Val {
    let error = Error::of(&first(args));
    error
        .and_then(|error| error.field(PROBLEMS))
        .unwrap_or_default()
}

pub const NAMES: Names = &[
    (
        BASE,
        Native::Class {
            bases: &[],
            make: |_, _| {
                Box::pin(async {
                    let text = "a message has a class of its own";
                    Err(Error::new("builtins:TypeError", text))
                })
            },
        },
    ),
    ("pydantic:BaseModel", Native::Same(BASE)),
    (
        "pydantic.main:BaseModel.__init__",
        Native::Function(|args, world| Box::pin(start(args, world))),
    ),
    (
        "pydantic.main:BaseModel.model_validate",
        Native::Field(|value, world| {
            let class = class_of(value, world);
            let is_json = false;
            Ok(Val::object(OfClass { class, is_json }))
        }),
    ),
    (
        "pydantic.main:BaseModel.model_validate_json",
        Native::Field(|value, world| {
            let class = class_of(value, world);
            let is_json = true;
            Ok(Val::object(OfClass { class, is_json }))
        }),
    ),
    (
        // Hermes only looks which names are in it.
        "pydantic.main:BaseModel.model_fields",
        Native::Field(|value, world| {
            let shape = shape(&class_of(value, world));
            let fields = shape.iter().flat_map(|shape| &shape.fields);
            let names = fields.map(|field| (field.name.as_str(), Val::None));
            Ok(names.collect())
        }),
    ),
    (
        "pydantic.main:BaseModel.model_dump",
        Native::Function(|args, world| {
            Box::pin(async move { dump(&first(&args), Form::of(&args, false), world).await })
        }),
    ),
    (
        "pydantic.main:BaseModel.model_dump_json",
        Native::Function(|args, world| {
            Box::pin(async move {
                let plain = dump(&first(&args), Form::of(&args, true), world).await?;
                let text = plain.to_json().map(|value| value.to_string());
                text.map(Val::from).ok_or_else(|| {
                    let text = "a value of the message is not a value of JSON";
                    Error::new("builtins:TypeError", text)
                })
            })
        }),
    ),
    (CLASS, Native::Error(&["builtins:ValueError"])),
    ("pydantic:ValidationError", Native::Same(CLASS)),
    ("pydantic_core:ValidationError", Native::Same(CLASS)),
    (
        "pydantic_core._pydantic_core:ValidationError.errors",
        Native::Function(|args, _| Box::pin(async move { Ok(rows(&args)) })),
    ),
    (
        "pydantic_core._pydantic_core:ValidationError.error_count",
        Native::Function(|args, _| {
            Box::pin(async move {
                Ok(match rows(&args) {
                    Val::List(rows) => rows.items().len().into(),
                    _ => 0_usize.into(),
                })
            })
        }),
    ),
];
