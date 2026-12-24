//! The values of the store as JSON, and back. `python/line.py` has the format.

use std::{iter, sync::Arc};

use base64::{Engine, prelude::BASE64_STANDARD};
use ferrmes_objects::{
    Args, DateTime, Error, Object, Path, Record, RecordKind, Set, Table, Val, World, moment::Fixed,
};
use futures_util::FutureExt;
use serde_json::{Map, Number, Value, json};

use crate::{
    objects::{IN_PYTHON, Objects, Remote},
    scope,
};

/// The classes of functions.
const FUNCTIONS: [&str; 3] = [
    "builtins:builtin_function_or_method",
    "builtins:function",
    "builtins:method",
];

/// The methods with two underscores that a stand-in in Python can have.
const SPECIAL: [&str; 27] = [
    "__aenter__",
    "__aexit__",
    "__aiter__",
    "__anext__",
    "__await__",
    "__bool__",
    "__call__",
    "__contains__",
    "__delitem__",
    "__enter__",
    "__eq__",
    "__exit__",
    "__float__",
    "__fspath__",
    "__ge__",
    "__getitem__",
    "__gt__",
    "__hash__",
    "__int__",
    "__iter__",
    "__le__",
    "__len__",
    "__lt__",
    "__next__",
    "__setitem__",
    "__str__",
    "__repr__",
];

/// Writes the values of one message.
pub(crate) struct Writer<'a> {
    objects: &'a Objects,
    world: &'a World,
    /// What the other side must know about the classes in this message.
    pub(crate) classes: Map<String, Value>,
    /// The objects of Python in this message. They must live until the message is gone.
    pub(crate) alive: Vec<Val>,
    /// The errors around the value that it writes now. The answer of a server can hold the error that holds it.
    inside: Vec<Val>,
}

impl<'a> Writer<'a> {
    pub(crate) fn new(objects: &'a Objects, world: &'a World) -> Self {
        Self {
            objects,
            world,
            classes: Map::new(),
            alive: Vec::new(),
            inside: Vec::new(),
        }
    }

    pub(crate) fn value(&mut self, value: &Val) -> Value {
        match value {
            Val::None => Value::Null,
            Val::Bool(value) => (*value).into(),
            Val::Int(number) => match (i64::try_from(*number), u64::try_from(*number)) {
                (Ok(number), _) => number.into(),
                (_, Ok(number)) => number.into(),
                _ => json!({"$int": number.to_string()}),
            },
            Val::Float(number) => Number::from_f64(*number)
                .map_or_else(|| json!({"$float": value.repr()}), Value::Number),
            Val::Text(text) => (**text).into(),
            Val::Bytes(bytes) => json!({"$bytes": BASE64_STANDARD.encode(bytes)}),
            Val::Tuple(items) => json!({"$tuple": self.all(items)}),
            Val::List(list) => {
                let items = list.items().clone();
                self.all(&items)
            }
            Val::Dict(dict) => {
                let items = dict.items().clone();
                self.dict(&items)
            }
            Val::Set(set) => {
                let items: Vec<_> = set.items().keys().map(|key| key.0.clone()).collect();
                json!({"$set": self.all(&items), "frozen": set.is_frozen})
            }
            Val::Object(object) => self.object(object, value),
        }
    }

    fn all(&mut self, items: &[Val]) -> Value {
        items.iter().map(|item| self.value(item)).collect()
    }

    pub(crate) fn args(&mut self, args: &Args) -> (Value, Value) {
        let named = args.named.iter();
        let named: Map<_, _> = named
            .map(|(name, value)| (name.clone(), self.value(value)))
            .collect();
        (self.all(&args.items), named.into())
    }

    fn dict(&mut self, items: &Table) -> Value {
        let is_plain = |key: &str| !key.starts_with('$');
        if items.keys().all(|key| key.text().is_some_and(is_plain)) {
            let items = items.iter();
            let items = items.map(|(key, value)| (key.0.to_text(), self.value(value)));
            return Value::Object(items.collect());
        }
        let items = items.iter();
        let items: Vec<_> = items
            .map(|(key, value)| json!([self.value(&key.0), self.value(value)]))
            .collect();
        json!({"$map": items})
    }

    fn object(&mut self, object: &Arc<dyn Object>, value: &Val) -> Value {
        if let Some(remote) = value.as_object::<Remote>() {
            self.alive.push(value.clone());
            return json!({"$py": remote.number()});
        }
        if let Some(error) = Error::of(value) {
            return if self.inside.iter().any(|other| other.is_equal(value)) {
                self.keep(object, value)
            } else {
                self.error(&error)
            };
        }
        if let Some(record) = self.world.record(value) {
            if record.class == scope::NODE {
                return scope::write(record, self, |writer| writer.keep(object, value));
            }
            match record.kind {
                RecordKind::Member => {
                    let value = record.fields.iter().find(|(name, _)| name == "_value_");
                    let value = value.map_or(Value::Null, |(_, value)| self.value(value));
                    return json!({"$enum": record.class, "v": value});
                }
                RecordKind::Data if !record.is_frozen => return self.keep(object, value),
                RecordKind::Data | RecordKind::Tuple => {
                    let fields = record.fields.iter();
                    let fields: Map<_, _> = fields
                        .map(|(name, value)| (name.clone(), self.value(value)))
                        .collect();
                    return json!({"$": record.class, "f": fields});
                }
            }
        }
        if let Some(text) = value.content().filter(|content| content.text().is_some()) {
            let class = self.world.class_of(value);
            // The agent does not know the classes of the gateway.
            if ["gateway.", "tui_gateway.", "plugins."]
                .iter()
                .any(|name| class.starts_with(name))
            {
                return self.value(&text);
            }
            let fields = self.now(value, "__dict__").unwrap_or_default();
            return json!({"$text": self.value(&text), "class": class, "f": self.value(&fields)});
        }
        if let Some(path) = Path::get(value) {
            return json!({"$path": path});
        }
        match object.class() {
            "datetime:datetime" if let Some(text) = DateTime::write(value) => {
                let zone = self.now(value, "tzinfo").unwrap_or_default();
                // The text has only the offset at this time, and the zone has the one of each time.
                if self.world.class_of(&zone) == "zoneinfo:ZoneInfo" {
                    let fold = self.now(value, "fold").unwrap_or_default();
                    return json!({"$time": text, "zone": self.value(&zone), "fold": self.value(&fold)});
                }
                return json!({"$time": text});
            }
            "asyncio.events:AbstractEventLoop" => return json!({"$loop": true}),
            class if let Some(args) = self.parts(class, value) => {
                return json!({"$make": class, "args": args});
            }
            "builtins:module" => {
                let name = self.now(value, "__name__").map(|name| name.to_text());
                return json!({"$module": name});
            }
            _ => {}
        }
        // The module of a chat app is not in Python, so its classes and functions stay here.
        let name = self.world.name_of(value);
        if let Some(name) = name.filter(|name| !name.starts_with("plugins.platforms.")) {
            if self.world.class_of(value) == "builtins:type" {
                return json!({"$class": name});
            }
            // Python has the functions of libraries too.
            if self.world.parameters(value).is_none() && !name.starts_with("ferrmes") {
                return json!({"$name": name});
            }
        }
        if let Some(name) = Objects::mark(value, self.world) {
            return json!({"$name": name});
        }
        self.keep(object, value)
    }

    /// A field that needs no work.
    fn now(&self, value: &Val, name: &str) -> Option<Val> {
        self.world.get(value, name).now_or_never()?.ok()
    }

    /// What makes a value of a library again that never changes, see `PARTS` in `python/line.py`.
    fn parts(&mut self, class: &str, value: &Val) -> Option<Vec<Value>> {
        let names: &[&str] = match class {
            "datetime:date" => &["year", "month", "day"],
            "datetime:time" => &["hour", "minute", "second", "microsecond", "tzinfo"],
            "datetime:timedelta" => &["days", "seconds", "microseconds"],
            "decimal:Decimal" => return Some(vec![value.to_text().into()]),
            "datetime:timezone" => {
                let Fixed { offset, name } = &*value.as_object::<Fixed>()?;
                let micros = offset.subsec_nanos() / 1_000;
                let offset = json!([0, offset.num_seconds(), micros]);
                let offset = json!({"$make": "datetime:timedelta", "args": offset});
                return Some(
                    iter::once(offset)
                        .chain(name.clone().map(Value::from))
                        .collect(),
                );
            }
            "zoneinfo:ZoneInfo" => &["key"],
            _ => return None,
        };
        let parts = names.iter().map(|name| self.now(value, name));
        let parts: Vec<_> = parts.collect::<Option<_>>()?;
        Some(parts.iter().map(|part| self.value(part)).collect())
    }

    /// An object that stays here.
    fn keep(&mut self, object: &Arc<dyn Object>, value: &Val) -> Value {
        let class = object.class();
        let mut parts = json!({"$rs": self.objects.give(object), "class": class});
        if FUNCTIONS.contains(&class) {
            for (part, field) in [("name", "__qualname__"), ("async", "__is_async__")] {
                if let Some(found) = self.now(value, field).filter(Val::is_true) {
                    parts[part] = self.value(&found);
                }
            }
            if let Some(module) = self.now(value, "__module__")
                && let Some(name) = parts["name"].as_str()
            {
                parts["name"] = format!("{}:{name}", module.to_text()).into();
            }
            if let Some(names) = self.world.parameters(value) {
                parts["parameters"] = names.into();
            }
        } else if let Some((make, args)) = object.in_python() {
            let (items, named) = self.args(&args);
            parts["make"] = json!([make, items, named]);
        } else if self.objects.is_new_class(class) {
            let is_type = class == "builtins:type";
            let has = |name: &&str| {
                is_type && **name == *"__call__"
                    || object.has(name)
                    || self.now(value, name).is_some() && !name.ends_with("r__")
            };
            let special: Vec<_> = SPECIAL.iter().copied().filter(has).collect();
            self.classes.insert(
                class.to_owned(),
                json!({"bases": self.world.all_bases(class), "special": special}),
            );
        }
        parts
    }

    pub(crate) fn error(&mut self, error: &Error) -> Value {
        let value = Val::from(error.clone());
        if let Some(remote) = error.field(IN_PYTHON) {
            return json!({"$": error.class(), "args": [], "object": self.value(&remote)});
        }
        self.inside.push(value.clone());
        let args = self.all(&error.args());
        let fields = error.fields();
        let fields: Map<_, _> = fields
            .iter()
            .filter(|(name, _)| !name.starts_with("__"))
            .map(|(name, value)| (name.clone(), self.value(value)))
            .collect();
        let mut parts = json!({"$": error.class(), "args": args, "attrs": fields});
        if let Some(cause) = error.cause() {
            parts["cause"] = json!({"$": cause.class(), "args": [cause.text()], "attrs": {}});
        }
        self.inside.pop();
        if let Val::Object(object) = &value {
            parts["object"] = json!({"$rs": self.objects.give(object)});
        }
        parts
    }
}

/// Reads the values of one message.
pub(crate) struct Reader<'a> {
    pub(crate) objects: &'a Objects,
    pub(crate) world: &'a World,
}

impl Reader<'_> {
    pub(crate) fn value(&self, value: Value) -> Val {
        let mut fields = match value {
            Value::Array(items) => return items.into_iter().map(|item| self.value(item)).collect(),
            Value::Object(fields) => fields,
            plain => return Val::from_json(plain),
        };
        if fields.keys().next().is_some_and(|tag| tag.starts_with('$')) {
            return self.tagged(&mut fields).unwrap_or_else(|| {
                tracing::error!(tags = ?fields.keys(), "a value of the agent program is not known");
                Val::None
            });
        }
        let fields = fields.into_iter();
        fields
            .map(|(name, value)| (name, self.value(value)))
            .collect()
    }

    fn list(&self, value: Value) -> Vec<Val> {
        match value {
            Value::Array(items) => items.into_iter().map(|item| self.value(item)).collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn args(&self, items: Value, named: Value) -> Args {
        let named = match named {
            Value::Object(named) => named,
            _ => Map::new(),
        };
        let named = named.into_iter();
        Args {
            items: self.list(items),
            named: named
                .map(|(name, value)| (name, self.value(value)))
                .collect(),
        }
    }

    fn tagged(&self, fields: &mut Map<String, Value>) -> Option<Val> {
        let tag = fields.keys().next()?.clone();
        let content = fields.get_mut(&tag)?.take();
        let text = || content.as_str();
        match tag.as_str() {
            "$py" => {
                let value = fields.remove("value").map(|value| self.value(value));
                let class = fields.get("class").and_then(Value::as_str);
                let is_async = fields.contains_key("async");
                let object = self.objects.take(content.as_u64()?, class, is_async, value);
                Some(match fields.remove("state") {
                    Some(state) => scope::read(object, self.value(state), self.world),
                    None => object,
                })
            }
            "$rs" => self.objects.own(content.as_u64()?),
            "$tuple" => Some(Val::tuple(self.list(content))),
            "$set" => {
                let items = self.list(content).into_iter();
                let items = items.map(|item| (item.into(), Val::None)).collect();
                let is_frozen = fields.get("frozen").and_then(Value::as_bool);
                let set = Set::new(items, is_frozen.unwrap_or_default());
                Some(Val::Set(Arc::new(set)))
            }
            "$map" => {
                let Value::Array(pairs) = content else {
                    return None;
                };
                let pairs = pairs.into_iter().filter_map(|mut pair| {
                    Some((pair.get_mut(0)?.take(), pair.get_mut(1)?.take()))
                });
                Some(
                    pairs
                        .map(|(key, value)| (self.value(key), self.value(value)))
                        .collect(),
                )
            }
            "$bytes" => BASE64_STANDARD.decode(text()?).ok().map(Val::from),
            "$path" => text().map(Path::of),
            "$time" => {
                let time = DateTime::read(text()?)?;
                let Some(zone) = fields.remove("zone") else {
                    return Some(time);
                };
                let named = [("tzinfo", zone), ("fold", fields.remove("fold")?)];
                let named = named.map(|(name, value)| (name.to_owned(), self.value(value)));
                let args = Args {
                    items: Vec::new(),
                    named: named.into(),
                };
                self.world.call(&time, "replace", args).now_or_never()?.ok()
            }
            "$float" => text()?.parse::<f64>().ok().map(Val::from),
            "$int" => text()?.parse::<i128>().ok().map(Val::from),
            "$class" => Some(self.world.class_value(text()?)),
            "$name" | "$module" => self.world.name(text()?).ok(),
            "$loop" => self.world.name("asyncio:LOOP").ok(),
            "$make" => {
                let class = self.world.name(text()?).ok()?;
                let args = Args::new(self.list(fields.remove("args")?));
                let made = self.world.call(&class, "__call__", args);
                made.now_or_never()?.ok()
            }
            "$enum" => {
                let name = fields.remove("n").map(Val::from_json);
                let value = self.value(fields.remove("v")?);
                let fields = vec![
                    ("_name_".to_owned(), name.unwrap_or_default()),
                    ("_value_".to_owned(), value),
                ];
                Some(self.record(RecordKind::Member, text()?, true, fields))
            }
            "$" if fields.contains_key("args") => Some(self.error(text()?, fields).into()),
            "$" => {
                let Some(Value::Object(parts)) = fields.remove("f") else {
                    return None;
                };
                let parts = parts.into_iter();
                let parts = parts.map(|(name, value)| (name, self.value(value)));
                let kind = if fields.contains_key("tuple") {
                    RecordKind::Tuple
                } else {
                    RecordKind::Data
                };
                Some(self.record(kind, text()?, true, parts.collect()))
            }
            _ => None,
        }
    }

    fn record(
        &self,
        kind: RecordKind,
        class: &str,
        is_frozen: bool,
        fields: Vec<(String, Val)>,
    ) -> Val {
        self.world.make_record(Record {
            kind,
            class: class.to_owned(),
            is_frozen,
            fields,
        })
    }

    pub(crate) fn error(&self, class: &str, fields: &mut Map<String, Value>) -> Error {
        let object = fields.remove("object").map(|object| self.value(object));
        if let Some(error) = object.as_ref().and_then(Error::of) {
            return error; // it comes back to the side that made it
        }
        let args = fields.remove("args").map(|args| self.list(args));
        let mut error = Error::with_args(class, args.unwrap_or_default());
        if let Some(Value::Object(attributes)) = fields.remove("attrs") {
            for (name, value) in attributes {
                error = error.with(&name, self.value(value));
            }
        }
        if let Some(Value::Object(mut cause)) = fields.remove("cause") {
            let class = cause.remove("$").unwrap_or_default();
            let class = class.as_str().unwrap_or("builtins:Exception");
            error.set_cause(self.error(class, &mut cause));
        }
        if let Some(Value::String(text)) = fields.remove("text") {
            error = error.with_text(text);
        }
        match object {
            Some(object) => error.with(IN_PYTHON, object),
            None => error,
        }
    }
}
