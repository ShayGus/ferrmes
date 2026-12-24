//! `super()`: the names of the classes above the one whose method runs.

use std::sync::Arc;

use futures_util::future::BoxFuture;

use crate::{
    Args, Error, Object, Result, Val, World,
    classes::{Class, ClassObject},
    function::Bound,
    hermes::Kind,
};

pub(crate) struct Above {
    /// The name of the class whose method runs.
    class: String,
    /// The class of the object, or the class itself in a class method.
    of: Arc<Class>,
    object: Val,
}

impl Above {
    /// `super(class, object)`.
    pub(crate) fn of(class: &Val, object: &Val, world: &World) -> Result {
        let Some(class) = class.as_object::<ClassObject>() else {
            return Err(Error::new(
                "builtins:TypeError",
                "super() argument 1 must be a type",
            ));
        };
        let of = match object.as_object::<ClassObject>() {
            Some(own) => Some(Arc::clone(&own.0)),
            None => world.class(&world.class_of(object)),
        };
        let of = of
            .filter(|of| of.comes_from(&class.0.name))
            .ok_or_else(|| {
                let text = "super(type, obj): obj must be an instance or subtype of type";
                Error::new("builtins:TypeError", text)
            })?;
        Ok(Val::object(Self {
            class: class.0.name.clone(),
            of,
            object: object.clone(),
        }))
    }

    /// The names of the classes above, the nearest first. Python has `object` as the last one of each class.
    fn line(&self) -> impl Iterator<Item = &str> {
        let bases = self.of.bases().iter().map(String::as_str);
        std::iter::once(self.of.name.as_str())
            .chain(bases)
            .skip_while(|name| *name != self.class)
            .skip(1)
            .chain(["builtins:object"])
    }
}

impl Object for Above {
    fn class(&self) -> &'static str {
        "builtins:super"
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move { find(self.line(), &self.of, &self.object, name, world).await })
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match Arc::clone(&self).look(name, world).await? {
                Some(function) => world.call(&function, "__call__", args).await,
                None => Err(Error::no_field("builtins:super", name)),
            }
        })
    }
}

/// The value of a name in the first of these classes that has it, for an object of the class `of`.
pub(crate) async fn find<'a>(
    line: impl Iterator<Item = &'a str>,
    of: &Arc<Class>,
    object: &Val,
    name: &str,
    world: &World,
) -> Result<Option<Val>> {
    let bound = |of, function| Some(Val::object(Bound { of, function }));
    for base in line {
        let Some(class) = world.class(base) else {
            // A member of an enumeration of texts looks like one of `Enum`, not like a text.
            if of.is_enumeration() && ["__repr__", "__str__"].contains(&name) {
                continue;
            }
            // A class of a library.
            let function = format!("{base}.{name}");
            let is_class = world.is_native(base) && !base.starts_with("abc:");
            if world.is_native(&function) || is_class && base != "builtins:object" {
                let function = world.name(&function)?;
                // `__new__` gets the class as a usual argument.
                return Ok(if name == "__new__" {
                    Some(function)
                } else {
                    bound(object.clone(), function)
                });
            }
            continue;
        };
        let Some(text) = class.own_name(name) else {
            continue;
        };
        let function = world.read(&text.function);
        return Ok(match text.kind {
            Kind::Method => bound(object.clone(), function),
            Kind::Class => bound(Val::object(ClassObject(Arc::clone(of))), function),
            Kind::Static => Some(function),
            Kind::Property | Kind::Cached => {
                let args = Args::new([object.clone()]);
                Some(world.call(&function, "__call__", args).await?)
            }
            Kind::Value => Some(world.read(&text.value)),
        });
    }
    Ok(None)
}
