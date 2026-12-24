//! The classes of Hermes and their objects.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};

use futures_util::{FutureExt, future::BoxFuture};
use tokio::runtime::Handle;

use crate::{
    Args, Dict, Error, Object, Result, Table, Val, World,
    enumeration::{Members, not_valid},
    function::{Bound, Function},
    hermes::{self, ClassText, FieldText, Kind, NameText, RecordText},
    mixins,
    records::fields_of,
    steps::Items,
    table::of_name,
    value::lock,
    world::{Form, RecordKind},
};

/// A class of Hermes.
pub(crate) struct Class {
    pub(crate) name: String,
    text: ClassText,
    /// This class and those that it comes from, in the order in which Python looks for a name.
    line: OnceLock<Vec<Arc<Self>>>,
    /// The values of the class itself, such as a constant. Everybody can change them.
    values: Mutex<HashMap<String, Val>>,
    members: OnceLock<Members>,
    /// Whether only the Python program knows its methods.
    is_outside: bool,
}

/// Whether this function belongs to a class of Hermes whose objects are only their fields, or errors.
pub fn is_method_of_data(name: &str) -> bool {
    let class = name
        .rsplit_once('.')
        .and_then(|(class, _)| Class::read(class));
    class.is_some_and(|class| class.is_data())
}

impl Class {
    pub(crate) fn read(name: &str) -> Option<Arc<Self>> {
        Some(Arc::new(Self {
            name: name.to_owned(),
            text: hermes::class(name)?,
            line: OnceLock::new(),
            values: Mutex::default(),
            members: OnceLock::new(),
            is_outside: false,
        }))
    }

    /// A class of the Python program with the agent. Rust knows only its fields.
    pub(crate) fn outside(
        name: &str,
        kind: RecordKind,
        is_frozen: bool,
        fields: Vec<String>,
        bases: Vec<String>,
    ) -> Self {
        let mut text = ClassText {
            bases,
            ..ClassText::default()
        };
        match kind {
            RecordKind::Data => {
                text.record = Some(RecordText {
                    eq: true,
                    frozen: is_frozen,
                    of_base: false,
                });
                text.fields = fields.into_iter().map(FieldText::named).collect();
            }
            RecordKind::Tuple => text.tuple = fields,
            RecordKind::Member => text.is_enumeration = true,
        }
        Self {
            name: name.to_owned(),
            text,
            line: OnceLock::new(),
            values: Mutex::default(),
            members: OnceLock::new(),
            is_outside: true,
        }
    }

    /// The names of the classes that it comes from.
    pub(crate) fn bases(&self) -> &[String] {
        &self.text.bases
    }

    /// The names of the class and of those that it comes from.
    fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(&self.name)
            .chain(&self.text.bases)
            .map(String::as_str)
    }

    pub(crate) fn comes_from(&self, name: &str) -> bool {
        self.name == name || self.text.bases.iter().any(|base| base == name)
    }

    fn line(self: &Arc<Self>, world: &World) -> &[Arc<Self>] {
        self.line.get_or_init(|| {
            let bases = self.text.bases.iter().filter_map(|base| world.class(base));
            std::iter::once(Arc::clone(self)).chain(bases).collect()
        })
    }

    /// The first class that has this name itself, and what kind of name it is.
    fn owner(self: &Arc<Self>, name: &str, world: &World) -> Option<(Arc<Self>, Kind)> {
        self.line(world).iter().find_map(|class| {
            if lock(&class.values).contains_key(name) {
                return Some((Arc::clone(class), Kind::Value));
            }
            Some((Arc::clone(class), class.text.names.get(name)?.kind))
        })
    }

    /// The text of a name that the class has itself.
    pub(crate) fn own_name(&self, name: &str) -> Option<&NameText> {
        self.text.names.get(name)
    }

    pub(crate) fn has(self: &Arc<Self>, name: &str, world: &World) -> bool {
        self.owner(name, world).is_some()
    }

    /// The function with this name, for an object of the class.
    pub(crate) fn method(self: &Arc<Self>, name: &str, world: &World) -> Option<(Kind, Val)> {
        let (owner, kind) = self.owner(name, world)?;
        if kind == Kind::Value {
            return None;
        }
        Some((kind, world.read(&owner.text.names.get(name)?.function)))
    }

    /// The function that runs for `object.name = value`, when the class has one.
    pub(crate) fn setter(self: &Arc<Self>, name: &str, world: &World) -> Option<Val> {
        let (owner, kind) = self.owner(name, world)?;
        let function = &owner.text.names.get(name)?.set;
        (kind == Kind::Property && !function.is_null()).then(|| world.read(function))
    }

    /// An object in the class that reads and writes the field of its objects, see `__get__` in Python.
    pub(crate) fn descriptor(
        self: &Arc<Self>,
        name: &str,
        method: &str,
        world: &World,
    ) -> Option<Val> {
        let (_, kind) = self.owner(name, world)?;
        let value = (kind == Kind::Value).then(|| self.value(name, world))??;
        let has = value
            .as_object::<Instance>()
            .is_some_and(|value| value.class.has(method, world));
        has.then_some(value)
    }

    /// The value with this name in the class or in one that it comes from.
    fn value(self: &Arc<Self>, name: &str, world: &World) -> Option<Val> {
        let (owner, _) = self.owner(name, world)?;
        if let Some(value) = lock(&owner.values).get(name) {
            return Some(value.clone());
        }
        let value = world.read(&owner.text.names.get(name)?.value);
        lock(&owner.values).insert(name.to_owned(), value.clone());
        Some(value)
    }

    pub(crate) const fn is_enumeration(&self) -> bool {
        !self.text.members.is_empty() || self.text.is_enumeration
    }

    pub(crate) const fn is_named_tuple(&self) -> bool {
        !self.text.tuple.is_empty()
    }

    /// Whether nobody can change the fields of an object of this class.
    pub(crate) fn is_frozen(&self) -> bool {
        self.text.record.is_none_or(|record| record.frozen)
    }

    pub(crate) const fn is_record(&self) -> bool {
        self.text.record.is_some()
    }

    /// Whether its objects are only their fields, or errors.
    pub(crate) fn is_data(&self) -> bool {
        self.is_record()
            || self.is_named_tuple()
            || self.is_enumeration()
            || self.comes_from("builtins:BaseException")
    }

    /// Whether Python wrote `__init__` of this dataclass, and not only the one of a class that it comes from.
    fn has_record_code(&self) -> bool {
        self.text.record.is_some_and(|record| !record.of_base)
    }

    /// Whether it only says which names an object must have, see `typing.Protocol`.
    pub(crate) fn is_protocol(&self) -> bool {
        self.text
            .names
            .get("_is_protocol")
            .is_some_and(|name| name.value == true)
    }

    /// The methods that an object for a protocol must have.
    pub(crate) fn own_names(&self) -> impl Iterator<Item = &str> {
        self.text
            .names
            .keys()
            .map(String::as_str)
            .filter(|name| !name.starts_with('_') || *name == "__call__")
    }

    pub(crate) fn fields(&self) -> &[FieldText] {
        &self.text.fields
    }

    pub(crate) fn members(self: &Arc<Self>, world: &World) -> &Members {
        self.members
            .get_or_init(|| Members::read(self, &self.text.members, world))
    }

    /// The names of the fields of a dataclass or of a named tuple.
    pub(crate) fn field_names(&self) -> impl Iterator<Item = &str> {
        let fields = self.text.fields.iter().filter(|field| !field.is_only_init);
        fields
            .map(|field| field.name.as_str())
            .chain(self.text.tuple.iter().map(String::as_str))
    }

    fn compared(&self) -> impl Iterator<Item = &FieldText> {
        self.text
            .fields
            .iter()
            .filter(|field| field.compare && !field.is_only_init)
    }
}

/// An object of a class of Hermes.
pub(crate) struct Instance {
    pub(crate) class: Arc<Class>,
    /// `__dict__`, which Hermes changes too.
    fields: Arc<Dict>,
    /// The content of an object whose class comes from `dict`, `list` or a class of a library.
    pub(crate) content: Mutex<Option<Val>>,
    /// The store that runs `__del__`, for a class that has it.
    end: OnceLock<World>,
}

/// `__del__` runs when nobody has the object any more. A new object with the same fields does the work.
impl Drop for Instance {
    fn drop(&mut self) {
        let Some(world) = self.end.take() else {
            return;
        };
        let Some((_, function)) = self.class.method("__del__", &world) else {
            return;
        };
        let own = Self {
            class: Arc::clone(&self.class),
            fields: Arc::clone(&self.fields),
            content: Mutex::new(lock(&self.content).take()),
            end: OnceLock::new(),
        };
        let mut work = Box::pin(async move {
            let args = Args::new([Val::object(own)]);
            if let Err(error) = world.call(&function, "__call__", args).await {
                tracing::warn!("error in __del__: {}", error.text());
            }
        });
        if (&mut work).now_or_never().is_none()
            && let Ok(runtime) = Handle::try_current()
        {
            runtime.spawn(work);
        }
    }
}

impl Instance {
    pub(crate) fn empty(class: &Arc<Class>) -> Arc<Self> {
        Arc::new(Self {
            class: Arc::clone(class),
            fields: Arc::default(),
            content: Mutex::default(),
            end: OnceLock::new(),
        })
    }

    pub(crate) fn fields(&self) -> std::sync::MutexGuard<'_, Table> {
        self.fields.items()
    }

    pub(crate) fn field(&self, name: &str) -> Option<Val> {
        let name = match name {
            "name" if self.class.is_enumeration() => "_name_",
            "value" if self.class.is_enumeration() => "_value_",
            _ => name,
        };
        of_name(&self.fields(), name).cloned()
    }

    pub(crate) fn content(&self) -> Option<Val> {
        if self.class.is_enumeration() && self.class.comes_from("builtins:str") {
            return self.field("_value_");
        }
        lock(&self.content).clone()
    }

    /// The text of an object whose class comes from `str`.
    fn own_text(&self) -> Option<Val> {
        self.content().filter(|content| content.text().is_some())
    }

    /// Whether the content answers for this name. The class of a text says itself what it is and how it looks.
    fn has_content(&self, name: &str) -> bool {
        const OF_TEXT: &[&str] = &["__getitem__", "__len__", "__contains__", "__iter__"];
        !name.starts_with("__") || OF_TEXT.contains(&name) || self.own_text().is_none()
    }

    /// The fields in the order of the class, for a dataclass or a named tuple.
    pub(crate) fn record(&self) -> Vec<(String, Val)> {
        let fields = self.fields();
        self.class
            .field_names()
            .filter_map(|name| Some((name.to_owned(), of_name(&fields, name)?.clone())))
            .collect()
    }
}

impl Object for Instance {
    fn class(&self) -> &str {
        &self.class.name
    }

    fn get(&self, name: &str) -> Option<Val> {
        self.field(name)
    }

    fn set(&self, name: &str, value: Val) -> bool {
        // A field of the class of a library, such as `row_factory` of a connection.
        let is_of_content = matches!(
            self.content(),
            Some(Val::Object(content)) if content.get(name).is_some() && content.set(name, value.clone())
        );
        if !is_of_content {
            self.fields().insert(name.into(), value);
        }
        true
    }

    fn remove(&self, name: &str) -> bool {
        self.fields()
            .shift_remove(&crate::Key::from(name))
            .is_some()
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            let found = self.class.owner(name, world);
            if let Some((_, Kind::Property)) = &found
                && let Some((_, get)) = self.class.method(name, world)
            {
                return world
                    .call(&get, "__call__", Args::new([Val::Object(self)]))
                    .await
                    .map(Some);
            }
            if let Some(field) = self.class.descriptor(name, "__get__", world) {
                let class = Val::object(ClassObject(Arc::clone(&self.class)));
                let args = Args::new([Val::Object(self), class]);
                return world.call(&field, "__get__", args).await.map(Some);
            }
            if let Some(value) = self.field(name) {
                return Ok(Some(value));
            }
            if let Some((_, kind)) = found {
                if kind == Kind::Value {
                    return Ok(self.class.value(name, world));
                }
                let Some((_, function)) = self.class.method(name, world) else {
                    return Ok(None);
                };
                let class = || Val::object(ClassObject(Arc::clone(&self.class)));
                return Ok(Some(match kind {
                    Kind::Static => function,
                    Kind::Class => Val::object(Bound {
                        of: class(),
                        function,
                    }),
                    Kind::Cached => {
                        let args = Args::new([Val::Object(Arc::clone(&self) as _)]);
                        let value = world.call(&function, "__call__", args).await?;
                        self.set(name, value.clone());
                        value
                    }
                    _ => Val::object(Bound {
                        of: Val::Object(self),
                        function,
                    }),
                }));
            }
            match name {
                "__class__" => return Ok(Some(Val::object(ClassObject(Arc::clone(&self.class))))),
                "__dict__" => return Ok(Some(Val::Dict(Arc::clone(&self.fields)))),
                "_fields" => {
                    return Ok(Some(Val::tuple(
                        self.class
                            .text
                            .tuple
                            .iter()
                            .map(|name| name.as_str().into()),
                    )));
                }
                _ => {}
            }
            if let Some(content) = self.content().filter(|_| self.has_content(name))
                && let Some(value) = world.look(&content, name).await?
            {
                return Ok(Some(value));
            }
            if let Some((_, function)) = self.class.method("__getattr__", world) {
                return world
                    .call(
                        &function,
                        "__call__",
                        Args::new([Val::Object(self), name.into()]),
                    )
                    .await
                    .map(Some);
            }
            if self.class.is_outside
                && !name.starts_with("__")
                && let Some(python) = world.python()
            {
                let own = Val::Object(self);
                let value = python.ask(Some(&own), name, None, Form::Value, world);
                return match value.await {
                    Err(error) if error.class() == "builtins:AttributeError" => Ok(None),
                    value => value.map(Some),
                };
            }
            Ok(None)
        })
    }

    fn text(&self) -> Option<String> {
        if self.class.is_enumeration() {
            let is_text = self.class.comes_from("enum:StrEnum");
            let value = self
                .field(if is_text { "_value_" } else { "_name_" })?
                .to_text();
            return Some(if is_text {
                value
            } else {
                format!("{}.{value}", short(&self.class.name))
            });
        }
        self.own_text()
            .map(|text| text.to_text())
            .or_else(|| self.repr())
    }

    fn repr(&self) -> Option<String> {
        if self.class.is_enumeration() {
            let (name, value) = (
                self.field("_name_")?.to_text(),
                self.field("_value_")?.repr(),
            );
            return Some(format!("<{}.{name}: {value}>", short(&self.class.name)));
        }
        if !self.class.is_record() && !self.class.is_named_tuple() {
            return self.own_text().map(|text| text.repr());
        }
        let hidden = |name: &str| {
            self.class
                .text
                .fields
                .iter()
                .any(|field| field.name == name && !field.repr)
        };
        let fields: Vec<_> = self
            .record()
            .iter()
            .filter(|(name, _)| !hidden(name))
            .map(|(name, value)| format!("{name}={}", value.repr()))
            .collect();
        let name = self.class.name.split_once(':').map_or("", |(_, name)| name);
        Some(format!("{name}({})", fields.join(", ")))
    }

    fn key(&self) -> Option<Val> {
        if self.class.is_enumeration() {
            let value = self.field("_value_")?;
            let is_plain = ["builtins:str", "builtins:int"]
                .iter()
                .any(|base| self.class.comes_from(base));
            return Some(if is_plain {
                value
            } else {
                Val::tuple([self.class.name.as_str().into(), value])
            });
        }
        if self.class.is_named_tuple() {
            return Some(Val::tuple(
                self.record().into_iter().map(|(_, value)| value),
            ));
        }
        if let Some(text) = self.own_text() {
            return Some(text);
        }
        self.class.text.record.filter(|record| record.eq)?;
        let fields = self.fields();
        let values = self
            .class
            .compared()
            .map(|field| of_name(&fields, &field.name).cloned().unwrap_or_default());
        Some(Val::tuple(
            std::iter::once(self.class.name.as_str().into()).chain(values),
        ))
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        mut args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            // The usual case: a method of the class. A field with this name counts first, as in Python.
            if self.field(name).is_none()
                && let Some((Kind::Method, function)) = self.class.method(name, world)
            {
                args.items.insert(0, Val::Object(self));
                return world.call(&function, "__call__", args).await;
            }
            if name == "__getitem__"
                && let Some(content @ Val::Dict(_)) = self.content()
                && let Some((_, missing)) = self.class.method("__missing__", world)
                && !self.class.has(name, world)
            {
                return match world.call(&content, name, args.clone()).await {
                    Err(error) if error.class() == "builtins:KeyError" => {
                        args.items.insert(0, Val::Object(self));
                        world.call(&missing, "__call__", args).await
                    }
                    found => found,
                };
            }
            match Arc::clone(&self).look(name, world).await? {
                Some(function) => world.call(&function, "__call__", args).await,
                None if name == "__setattr__" => {
                    let field = args.text(0, "name")?.to_owned();
                    world
                        .set(
                            &Val::Object(self),
                            &field,
                            args.items.pop().unwrap_or_default(),
                        )
                        .await?;
                    Ok(Val::None)
                }
                None => match self.content().filter(|_| self.has_content(name)) {
                    Some(content) => world.call(&content, name, args).await,
                    None if self.class.is_named_tuple()
                        && matches!(name, "__add__" | "__getitem__" | "count" | "index") =>
                    {
                        let values = self.record().into_iter().map(|(_, value)| value);
                        world.call(&Val::tuple(values), name, args).await
                    }
                    None if mixins::has(&self.class, name) => {
                        mixins::call(&Val::Object(self), name, args, world).await
                    }
                    None => world.common(&Val::Object(self), name, args).await,
                },
            }
        })
    }

    fn has(&self, name: &str) -> bool {
        mixins::has(&self.class, name)
    }

    fn is_true(&self) -> bool {
        self.content().is_none_or(|content| content.is_true())
    }
}

/// The last part of the name of a class.
pub(crate) fn short(name: &str) -> &str {
    name.rsplit([':', '.']).next().unwrap_or(name)
}

/// A class as a value.
pub(crate) struct ClassObject(pub(crate) Arc<Class>);

impl Object for ClassObject {
    fn class(&self) -> &'static str {
        "builtins:type"
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple(["class".into(), self.0.name.as_str().into()]))
    }

    fn repr(&self) -> Option<String> {
        Some(format!("<class '{}'>", self.0.name.replace(':', ".")))
    }

    fn set(&self, name: &str, value: Val) -> bool {
        lock(&self.0.values).insert(name.to_owned(), value);
        true
    }

    fn has(&self, name: &str) -> bool {
        self.0.is_enumeration()
            && ["__iter__", "__getitem__", "__contains__", "__len__"].contains(&name)
    }

    fn look<'a>(
        self: Arc<Self>,
        name: &'a str,
        world: &'a World,
    ) -> BoxFuture<'a, Result<Option<Val>>> {
        Box::pin(async move {
            let class = &self.0;
            if class.is_enumeration() {
                let members = class.members(world);
                if let Some(found) = members.of_name(name).or_else(|| members.table(name)) {
                    return Ok(Some(found));
                }
            }
            Ok(match class.owner(name, world) {
                Some((_, Kind::Value)) => class.value(name, world),
                Some((_, kind)) => class.method(name, world).map(|(_, function)| match kind {
                    Kind::Class => Val::object(Bound {
                        of: Val::object(Self(Arc::clone(class))),
                        function,
                    }),
                    _ => function,
                }),
                None => match name {
                    "__name__" | "__qualname__" => Some(short(&class.name).into()),
                    "__module__" => class.name.split_once(':').map(|(module, _)| module.into()),
                    "_fields" => Some(Val::tuple(
                        class.text.tuple.iter().map(|name| name.as_str().into()),
                    )),
                    "__dataclass_fields__" if class.is_record() => {
                        Some(fields_of(class, world).into_iter().collect())
                    }
                    "__base__" => class.bases().first().map(|base| world.class_value(base)),
                    "__mro__" => {
                        let object = "builtins:object";
                        let mut all = world.all_bases(&class.name);
                        all.retain(|base| base != object);
                        let own = Val::object(Self(Arc::clone(class)));
                        let bases = all.iter().map(String::as_str).chain([object]);
                        let bases = bases.map(|base| world.class_value(base));
                        Some(Val::tuple([own].into_iter().chain(bases)))
                    }
                    "__new__" => world.name("builtins:object.__new__").ok(),
                    // The methods of a class of a library or of `object`.
                    _ => {
                        let names = class.bases().iter().map(|base| format!("{base}.{name}"));
                        // Each class has the names of `object`, also when it has no other base.
                        let common = Some(format!("builtins:object.{name}"));
                        let common = common.filter(|name| world.is_native(name));
                        let names: Vec<_> = names.chain(common).collect();
                        let field = names.iter().find_map(|name| world.field_of_class(name));
                        match field {
                            Some(read) => Some(read(&Val::object(Self(Arc::clone(class))), world)?),
                            None => names.iter().find_map(|name| world.name(name).ok()),
                        }
                    }
                },
            })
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
                // Rust knows only the names of the fields of such a class. An editor of YAML files works with objects that
                // only Python has, also when Hermes has its own class for it.
                if (self.0.is_outside || self.0.names().any(|name| name.starts_with("ruamel.")))
                    && let Some(python) = world.python()
                {
                    let class = &self.0.name;
                    return python
                        .ask(None, class, Some(args), Form::Value, world)
                        .await;
                }
                return make(&self.0, args, world).await;
            }
            if self.0.is_enumeration() {
                let members = self.0.members(world);
                match name {
                    "__iter__" => return Ok(Items::of(members.all())),
                    "__getitem__" => {
                        let key = args.text(0, "name")?;
                        return members
                            .of_name(key)
                            .ok_or_else(|| Error::new("builtins:KeyError", key));
                    }
                    "__contains__" => {
                        return Ok(members.of_value(args.need(0, "value")?).is_some().into());
                    }
                    "__len__" => return Ok(members.all().len().into()),
                    _ => {}
                }
            }
            match Arc::clone(&self).look(name, world).await? {
                Some(function) => world.call(&function, "__call__", args).await,
                None => world.common(&Val::Object(self), name, args).await,
            }
        })
    }
}

/// `Class(...)`.
async fn make(class: &Arc<Class>, args: Args, world: &World) -> Result {
    if class.is_outside
        && let Some(outside) = world.python()
    {
        // Only Python knows what a field is when nobody gives it.
        return outside
            .ask(None, &class.name, Some(args), Form::Later, world)
            .await;
    }
    if class.is_enumeration() {
        let value = args.need(0, "value").cloned().unwrap_or_default();
        if let Some(member) = class.members(world).of_value(&value) {
            return Ok(member);
        }
        if let Some((_, function)) = class.method("_missing_", world) {
            let of = Val::object(ClassObject(Arc::clone(class)));
            let member = world
                .call(&function, "__call__", Args::new([of, value.clone()]))
                .await?;
            if !member.is_none() {
                return Ok(member);
            }
        }
        return not_valid(&value, class);
    }
    if world.comes_from(&class.name, "builtins:BaseException") {
        let error: Val = Error::with_args(&class.name, args.items.clone()).into();
        start(class, &error, args, world).await?;
        return Ok(error);
    }
    let object = Instance::empty(class);
    if class.has("__del__", world) {
        object.end.set(world.clone()).ok();
    }
    *lock(&object.content) = content_of(class);
    let value = Val::Object(Arc::clone(&object) as _);
    if let Some((owner, _)) = class
        .owner("__new__", world)
        .filter(|(owner, _)| !owner.is_enumeration())
        && let Some((_, function)) = owner.method("__new__", world)
        && world.has_code(&function)
    {
        let mut all = args.clone();
        all.items
            .insert(0, Val::object(ClassObject(Arc::clone(class))));
        let made = world.call(&function, "__call__", all).await?;
        if made
            .as_object::<Instance>()
            .is_none_or(|made| !made.class.comes_from(&class.name))
        {
            return Ok(made);
        }
        start(class, &made, args, world).await?;
        return Ok(made);
    }
    if class.is_named_tuple() {
        fill_tuple(class, &object, args, world)?;
        return Ok(value);
    }
    if class.comes_from("builtins:str") {
        let text = world.name("builtins:str")?;
        let text = world.call(&text, "__call__", args.clone()).await?;
        *lock(&object.content) = Some(text);
    }
    start(class, &value, args, world).await?;
    Ok(value)
}

/// An empty dictionary for a class that comes from `dict`, and so on.
fn content_of(class: &Class) -> Option<Val> {
    let is = |names: &[&str]| names.iter().any(|name| class.comes_from(name));
    if is(&[
        "builtins:dict",
        "collections:OrderedDict",
        "collections:UserDict",
    ]) {
        return Some(Val::Dict(Arc::default()));
    }
    is(&["builtins:list", "collections:deque"]).then(|| Val::List(Arc::default()))
}

/// `str.__new__(class, text)`.
pub(crate) async fn new_text(mut args: Args, world: &World) -> Result {
    if args.items.is_empty() {
        return Err(Error::new(
            "builtins:TypeError",
            "str.__new__(): not enough arguments",
        ));
    }
    let class = args.items.remove(0);
    let text = world
        .call(&world.name("builtins:str")?, "__call__", args)
        .await?;
    let Some(class) = class.as_object::<ClassObject>() else {
        return Ok(text);
    };
    let object = Instance::empty(&class.0);
    *lock(&object.content) = Some(text);
    Ok(Val::Object(object))
}

/// Runs `__init__`.
async fn start(class: &Arc<Class>, object: &Val, mut args: Args, world: &World) -> Result<()> {
    let own = class.owner("__init__", world);
    // The nearest class counts: one with its own code, or a dataclass, whose code Python wrote.
    let record = class
        .line(world)
        .iter()
        .find(|class| class.has_record_code() || class.text.names.contains_key("__init__"));
    match (own, record) {
        (_, Some(record))
            if record.has_record_code() && !record.text.names.contains_key("__init__") =>
        {
            fill_record(record, object, args, world).await
        }
        (Some(_), _) => {
            let Some((_, function)) = class.method("__init__", world) else {
                return Ok(());
            };
            args.items.insert(0, object.clone());
            world.call(&function, "__call__", args).await.map(drop)
        }
        // The constructor of a class of a library.
        (None, _) => {
            let base = class.bases().iter().find(|base| {
                !base.starts_with("builtins:") && !base.starts_with("abc:") && world.is_native(base)
            });
            if let Some(base) = base {
                args.items.insert(0, object.clone());
                let name = format!("{base}.__init__");
                world.call(&world.name(&name)?, "__call__", args).await?;
            } else if let Some(content) = object
                .as_object::<Instance>()
                .and_then(|object| object.content())
                .filter(|content| content.text().is_none())
            {
                world
                    .call(
                        &content,
                        if matches!(content, Val::List(_)) {
                            "extend"
                        } else {
                            "update"
                        },
                        args,
                    )
                    .await?;
            }
            Ok(())
        }
    }
}

async fn fill_record(class: &Arc<Class>, object: &Val, args: Args, world: &World) -> Result<()> {
    let Val::Object(target) = object else {
        return Ok(());
    };
    let mut given = args.items.into_iter();
    let mut named = args.named;
    let mut only_init = Vec::new();
    for field in &class.text.fields {
        let place = named.iter().position(|(name, _)| *name == field.name);
        let from_place = if field.init && !field.named {
            given.next()
        } else {
            None
        };
        let value = match (from_place, place) {
            (Some(value), None) => Some(value),
            (None, Some(place)) if field.init => Some(named.swap_remove(place).1),
            (Some(_), Some(_)) => {
                let text = format!(
                    "{}.__init__() got multiple values for argument '{}'",
                    short(&class.name),
                    field.name
                );
                return Err(Error::new("builtins:TypeError", text));
            }
            _ => None,
        };
        let value = match (value, &field.make, &field.default) {
            (Some(value), ..) => value,
            (None, Some(make), _) => {
                world
                    .call(&world.read(make), "__call__", Args::default())
                    .await?
            }
            (None, None, Some(default)) => world.read(default),
            (None, None, None) if !field.init => continue,
            (None, None, None) => {
                let text = format!(
                    "{}.__init__() missing 1 required positional argument: '{}'",
                    short(&class.name),
                    field.name
                );
                return Err(Error::new("builtins:TypeError", text));
            }
        };
        if field.is_only_init {
            only_init.push(value);
        } else {
            target.set(&field.name, value);
        }
    }
    if let Some((name, _)) = named.first() {
        let text = format!(
            "{}.__init__() got an unexpected keyword argument '{name}'",
            short(&class.name)
        );
        return Err(Error::new("builtins:TypeError", text));
    }
    let real = object
        .as_object::<Instance>()
        .map_or_else(|| Arc::clone(class), |object| Arc::clone(&object.class));
    if let Some((_, function)) = real.method("__post_init__", world) {
        only_init.insert(0, object.clone());
        world
            .call(&function, "__call__", Args::new(only_init))
            .await?;
    }
    Ok(())
}

fn fill_tuple(class: &Class, object: &Instance, args: Args, world: &World) -> Result<()> {
    let mut given = args.items.into_iter();
    let mut named: HashMap<_, _> = args.named.into_iter().collect();
    for name in &class.text.tuple {
        let default = || class.text.defaults.get(name).map(|value| world.read(value));
        let value = given
            .next()
            .or_else(|| named.remove(name))
            .or_else(default)
            .ok_or_else(|| {
                let text = format!(
                    "{}.__new__() missing 1 required positional argument: '{name}'",
                    short(&class.name)
                );
                Error::new("builtins:TypeError", text)
            })?;
        object.set(name, value);
    }
    Ok(())
}

/// The name of the class that a value is, for a class of Hermes, of a library or of Python.
pub(crate) fn class_name(value: &Val) -> Option<String> {
    if let Some(class) = value.as_object::<ClassObject>() {
        return Some(class.0.name.clone());
    }
    value
        .as_object::<Function>()
        .filter(|function| function.is_class)
        .map(|function| function.name.clone())
}
