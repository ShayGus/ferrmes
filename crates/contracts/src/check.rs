//! Looks if a value has the shape of a message, and makes the object of its class.

use ferrmes_objects::{Args, Error, Key, Record, RecordKind, Set, Table, Val, World};
use futures_util::future::BoxFuture;
use serde_json::Value;

use crate::{
    problem::{Problem, choices},
    shape::{Extra, Field, Kind, Shape, Size, shape},
};

/// The field of an object with the values that its class does not know.
pub const EXTRA: &str = "__pydantic_extra__";
/// The field with the names of the fields that the message had.
pub const GIVEN: &str = "__pydantic_fields_set__";

pub enum Wrong {
    Problems(Vec<Problem>),
    /// Another error, for example of a function of Hermes.
    Error(Error),
}

impl From<Error> for Wrong {
    fn from(error: Error) -> Self {
        Self::Error(error)
    }
}

impl From<Problem> for Wrong {
    fn from(problem: Problem) -> Self {
        Self::Problems(vec![problem])
    }
}

/// How near the value was to what the shape says. A union takes the choice that is the nearest.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Near {
    /// The value had to be changed, such as a text with a number.
    Changed,
    /// Another type with the same value, such as a whole number for a number.
    Same,
    Exact,
}

pub struct Good {
    pub value: Val,
    near: Near,
    /// How many fields of messages are in the value.
    fields: Option<usize>,
}

type Checked<T = Good> = Result<T, Wrong>;

const fn good(value: Val, near: Near) -> Checked {
    Ok(Good {
        value,
        near,
        fields: None,
    })
}

/// Collects the values of a list, a dictionary or a message, and the problems of all of them.
struct Parts {
    problems: Vec<Problem>,
    near: Near,
    fields: Option<usize>,
}

impl Parts {
    const fn new() -> Self {
        Self {
            problems: Vec::new(),
            near: Near::Exact,
            fields: None,
        }
    }

    /// The value of a part, or `None` when it has a problem.
    fn take(&mut self, part: Checked, place: &[&Val]) -> Checked<Option<Val>> {
        match part {
            Ok(part) => {
                self.near = self.near.min(part.near);
                if let Some(count) = part.fields {
                    *self.fields.get_or_insert_default() += count;
                }
                Ok(Some(part.value))
            }
            Err(Wrong::Problems(problems)) => {
                let steps = |problem| {
                    let steps = place.iter().rev();
                    steps.fold(problem, |problem: Problem, step| {
                        problem.at((*step).clone())
                    })
                };
                self.problems.extend(problems.into_iter().map(steps));
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn end(self, value: Val) -> Checked {
        if !self.problems.is_empty() {
            return Err(Wrong::Problems(self.problems));
        }
        Ok(Good {
            value,
            near: self.near,
            fields: self.fields,
        })
    }
}

pub fn check<'a>(kind: &'a Kind, input: &'a Val, world: &'a World) -> BoxFuture<'a, Checked> {
    Box::pin(async move {
        match kind {
            Kind::Any => good(input.clone(), Near::Exact),
            Kind::None if input.is_none() => good(Val::None, Near::Exact),
            Kind::None => Err(Problem::new("none_required", "Input should be None", input).into()),
            Kind::Bool => bool_of(input, world),
            Kind::Str { size, pattern } => {
                let (text, near) = text_of(input, world).ok_or_else(|| {
                    Problem::new("string_type", "Input should be a valid string", input)
                })?;
                check_size(
                    size,
                    text.text().unwrap_or_default().chars().count(),
                    &STRING,
                    input,
                )?;
                if let Some(pattern) = pattern
                    && !pattern.0.is_match(text.text().unwrap_or_default())
                {
                    let pattern = pattern.0.as_str();
                    let words = format!("String should match pattern '{pattern}'");
                    let problem = Problem::new("string_pattern_mismatch", words, input);
                    return Err(problem.with("pattern", pattern).into());
                }
                good(text, near)
            }
            Kind::Int { ge, le } => {
                let number = int_of(input, world)?;
                let value = number.value.int().unwrap_or_default();
                if let Some(least) = ge.filter(|least| value < i128::from(*least)) {
                    return Err(too_small(&least.to_string(), least, input).into());
                }
                if let Some(most) = le.filter(|most| value > i128::from(*most)) {
                    let words = format!("Input should be less than or equal to {most}");
                    let problem = Problem::new("less_than_equal", words, input);
                    return Err(problem.with("le", most).into());
                }
                Ok(number)
            }
            Kind::Float { ge } => {
                let number = float_of(input, world)?;
                let value = number.value.number().unwrap_or_default();
                if let Some(least) = ge.filter(|least| value < *least) {
                    return Err(too_small(&least.to_string(), least, input).into());
                }
                Ok(number)
            }
            Kind::Maybe { .. } if input.is_none() => good(Val::None, Near::Exact),
            Kind::Maybe { of } => check(of, input, world).await,
            Kind::List { of, size } => list(of, size, input, world).await,
            Kind::Dict { of, size } => dict(of, size, input, world).await,
            Kind::Literal { values } => {
                let values: Vec<_> = values.iter().cloned().map(Val::from_json).collect();
                // A member of an enumeration of texts is equal to its text.
                let text = match input {
                    Val::Object(_) => text_of(input, world).map(|(text, _)| text),
                    _ => None,
                };
                let same = text.as_ref().unwrap_or(input);
                let found = values.iter().find(|value| value.is_equal(same));
                if let Some(found) = found {
                    return good(found.clone(), Near::Exact);
                }
                Err(no_choice("literal_error", &values, input).into())
            }
            Kind::Enum { name, values } => member(name, values, input, world).await,
            Kind::Union { of } => union(of, input, world).await,
            Kind::Tagged { by, of } => tagged(by, of, input, world).await,
            Kind::Model { name } => model(name, input, world).await,
        }
    })
}

/// The words for something with a length.
struct Sized {
    name: &'static str,
    thing: &'static str,
    short: &'static str,
    long: &'static str,
}

const STRING: Sized = Sized {
    name: "String",
    thing: "character",
    short: "string_too_short",
    long: "string_too_long",
};
const LIST: Sized = Sized {
    name: "List",
    thing: "item",
    short: "too_short",
    long: "too_long",
};
const DICTIONARY: Sized = Sized {
    name: "Dictionary",
    ..LIST
};

fn check_size(size: &Size, length: usize, of: &Sized, input: &Val) -> Result<(), Problem> {
    let (kind, word, limit, name) = match (size.min, size.max) {
        (Some(min), _) if length < min => (of.short, "least", min, "min_length"),
        (_, Some(max)) if length > max => (of.long, "most", max, "max_length"),
        _ => return Ok(()),
    };
    let many = if limit == 1 { "" } else { "s" };
    let text = format!(
        "{} should have at {word} {limit} {}{many}",
        of.name, of.thing
    );
    if of.name == STRING.name {
        return Err(Problem::new(kind, text, input).with(name, limit));
    }
    let text = format!("{text} after validation, not {length}");
    let problem = Problem::new(kind, text, input).with("field_type", of.name);
    Err(problem.with(name, limit).with("actual_length", length))
}

fn too_small(words: &str, least: impl Into<Val>, input: &Val) -> Problem {
    let text = format!("Input should be greater than or equal to {words}");
    Problem::new("greater_than_equal", text, input).with("ge", least)
}

fn no_choice(kind: &'static str, values: &[Val], input: &Val) -> Problem {
    let expected = choices(values);
    let text = format!("Input should be {expected}");
    Problem::new(kind, text, input).with("expected", expected)
}

/// A text, also a member of an enumeration of texts.
fn text_of(input: &Val, world: &World) -> Option<(Val, Near)> {
    match input {
        Val::Text(_) => Some((input.clone(), Near::Exact)),
        Val::Object(object) if world.is_a(input, "builtins:str") => {
            Some((object.key().filter(|key| key.text().is_some())?, Near::Same))
        }
        Val::Bytes(bytes) => {
            let text = str::from_utf8(bytes).ok()?;
            Some((text.into(), Near::Changed))
        }
        _ => None,
    }
}

const NO_BOOL: &str = "Input should be a valid boolean";

fn bool_of(input: &Val, world: &World) -> Checked {
    let word = match input {
        Val::Bool(_) => return good(input.clone(), Near::Exact),
        #[expect(clippy::float_cmp, reason = "only the exact numbers count")]
        Val::Float(number) if *number == 0.0 || *number == 1.0 => Some(*number == 1.0),
        Val::Int(0) => Some(false),
        Val::Int(1) => Some(true),
        Val::Int(_) => None,
        Val::Float(number) if number.fract() == 0.0 => None,
        _ => {
            let Some((text, _)) = text_of(input, world) else {
                return Err(Problem::new("bool_type", NO_BOOL, input).into());
            };
            match text
                .text()
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str()
            {
                "0" | "off" | "f" | "false" | "n" | "no" => Some(false),
                "1" | "on" | "t" | "true" | "y" | "yes" => Some(true),
                _ => None,
            }
        }
    };
    let Some(word) = word else {
        let text = format!("{NO_BOOL}, unable to interpret input");
        return Err(Problem::new("bool_parsing", text, input).into());
    };
    good(word.into(), Near::Changed)
}

const NO_INT: &str = "Input should be a valid integer";

fn int_of(input: &Val, world: &World) -> Checked {
    let wrong = |kind, end: &str| Problem::new(kind, format!("{NO_INT}{end}"), input);
    match input {
        Val::Int(_) => good(input.clone(), Near::Exact),
        Val::Bool(value) => good(i128::from(*value).into(), Near::Same),
        Val::Float(number) if !number.is_finite() => {
            let text = "Input should be a finite number";
            Err(Problem::new("finite_number", text, input).into())
        }
        Val::Float(number) if number.fract() == 0.0 => {
            #[expect(clippy::cast_possible_truncation, reason = "the number is whole")]
            let number = *number as i128;
            good(number.into(), Near::Changed)
        }
        Val::Float(_) => {
            Err(wrong("int_from_float", ", got a number with a fractional part").into())
        }
        _ => {
            let Some((text, _)) = text_of(input, world) else {
                return Err(wrong("int_type", "").into());
            };
            let number = whole(text.text().unwrap_or_default());
            let end = ", unable to parse string as an integer";
            let number = number.ok_or_else(|| wrong("int_parsing", end))?;
            good(number.into(), Near::Changed)
        }
    }
}

/// `"12"`, `" 12 "`, `"1_000"` and `"12.0"` are whole numbers.
fn whole(text: &str) -> Option<i128> {
    let text = text.trim();
    let text = match text.split_once('.') {
        Some((start, end)) if end.bytes().all(|sign| sign == b'0') => start,
        _ => text,
    };
    without_lines(text)?.parse().ok()
}

/// A number can have one `_` between two digits.
fn without_lines(text: &str) -> Option<String> {
    let is_wrong = text.starts_with('_') || text.ends_with('_') || text.contains("__");
    (!is_wrong).then(|| text.replace('_', ""))
}

const NO_FLOAT: &str = "Input should be a valid number";

fn float_of(input: &Val, world: &World) -> Checked {
    let near = if matches!(input, Val::Float(_)) {
        Near::Exact
    } else {
        Near::Same
    };
    if let Some(number) = input.number() {
        return good(number.into(), near);
    }
    let Some((text, _)) = text_of(input, world) else {
        return Err(Problem::new("float_type", NO_FLOAT, input).into());
    };
    let number = without_lines(text.text().unwrap_or_default().trim());
    let number: Option<f64> = number.and_then(|number| number.parse().ok());
    let number = number.ok_or_else(|| {
        let text = format!("{NO_FLOAT}, unable to parse string as a number");
        Problem::new("float_parsing", text, input)
    })?;
    good(number.into(), Near::Changed)
}

async fn list(of: &Kind, size: &Size, input: &Val, world: &World) -> Checked {
    let wrong = || Problem::new("list_type", "Input should be a valid list", input);
    let (items, near) = match input {
        Val::List(list) => (list.items().clone(), Near::Exact),
        Val::Tuple(items) => (items.to_vec(), Near::Changed),
        Val::Set(_) => (world.items(input).await?, Near::Changed),
        Val::Object(_)
            if !["builtins:str", "builtins:dict", BASE]
                .iter()
                .any(|class| world.is_a(input, class))
                && world.has(input, "__iter__").await =>
        {
            (world.items(input).await?, Near::Changed)
        }
        _ => return Err(wrong().into()),
    };
    let mut parts = Parts::new();
    parts.near = near;
    let mut checked = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let item = check(of, item, world).await;
        checked.extend(parts.take(item, &[&index.into()])?);
    }
    let long = Size {
        min: None,
        max: size.max,
    };
    check_size(&long, items.len(), &LIST, input)?;
    if parts.problems.is_empty() {
        check_size(size, items.len(), &LIST, input)?;
    }
    parts.end(checked.into_iter().collect())
}

/// The keys and the values of a dictionary.
async fn table_of(input: &Val, world: &World) -> Result<Option<Table>, Error> {
    match input {
        Val::Dict(dict) => Ok(Some(dict.items().clone())),
        Val::Object(_)
            if ["builtins:dict", "collections.abc:Mapping"]
                .iter()
                .any(|class| world.is_a(input, class)) =>
        {
            let mut table = Table::new();
            for key in world.items(input).await? {
                let value = Args::new([key.clone()]);
                let value = world.call(input, "__getitem__", value).await?;
                table.insert(Key(key), value);
            }
            Ok(Some(table))
        }
        _ => Ok(None),
    }
}

async fn dict(of: &(Kind, Kind), size: &Size, input: &Val, world: &World) -> Checked {
    let Some(table) = table_of(input, world).await? else {
        let text = "Input should be a valid dictionary";
        return Err(Problem::new("dict_type", text, input).into());
    };
    let mut parts = Parts::new();
    let mut checked = Vec::with_capacity(table.len());
    for (key, value) in &table {
        let name = check(&of.0, &key.0, world).await;
        let name = parts.take(name, &[&key.0, &"[key]".into()])?;
        let value = parts.take(check(&of.1, value, world).await, &[&key.0])?;
        checked.extend(name.zip(value));
    }
    if parts.problems.is_empty() {
        check_size(size, table.len(), &DICTIONARY, input)?;
    }
    parts.end(checked.into_iter().collect())
}

async fn member(name: &str, values: &[Value], input: &Val, world: &World) -> Checked {
    if world.class_of(input) == name {
        return good(input.clone(), Near::Exact);
    }
    let class = world.class_value(name);
    let made = world.call(&class, "__call__", Args::new([input.clone()]));
    if let Ok(member) = made.await {
        return good(member, Near::Changed);
    }
    let values: Vec<_> = values.iter().cloned().map(Val::from_json).collect();
    Err(no_choice("enum", &values, input).into())
}

async fn union(of: &[(String, Kind)], input: &Val, world: &World) -> Checked {
    let mut best: Option<Good> = None;
    let mut problems = Vec::new();
    for (label, kind) in of {
        match check(kind, input, world).await {
            Ok(good) if good.near == Near::Exact && good.fields.is_none() => return Ok(good),
            Ok(good) => {
                let is_better = best
                    .as_ref()
                    .is_none_or(|best| match (good.fields, best.fields) {
                        (Some(new), Some(old)) if new != old => new > old,
                        _ => good.near > best.near,
                    });
                if is_better {
                    best = Some(good);
                }
            }
            Err(Wrong::Problems(wrong)) => {
                problems.extend(wrong.into_iter().map(|one| one.at(label.as_str())));
            }
            Err(error) => return Err(error),
        }
    }
    best.ok_or(Wrong::Problems(problems))
}

fn no_fields(input: &Val) -> Problem {
    let text = "Input should be a valid dictionary or object to extract fields from";
    Problem::new("model_attributes_type", text, input)
}

async fn tagged(by: &str, of: &[(String, Kind)], input: &Val, world: &World) -> Checked {
    let tag = if let Some(table) = table_of(input, world).await? {
        table.get(&Key::from(by)).cloned()
    } else if matches!(input, Val::Object(_)) {
        world.get(input, by).await.ok()
    } else {
        return Err(no_fields(input).into());
    };
    let word = format!("'{by}'");
    let Some(tag) = tag else {
        let text = format!("Unable to extract tag using discriminator {word}");
        let problem = Problem::new("union_tag_not_found", text, input);
        return Err(problem.with("discriminator", word).into());
    };
    let tag = tag.to_text();
    if let Some((_, kind)) = of.iter().find(|(word, _)| *word == tag) {
        let mut parts = Parts::new();
        let value = parts.take(check(kind, input, world).await, &[&tag.as_str().into()])?;
        return parts.end(value.unwrap_or_default());
    }
    let tags: Vec<_> = of.iter().map(|(word, _)| format!("'{word}'")).collect();
    let tags = tags.join(", ");
    let text = format!(
        "Input tag '{tag}' found using {word} does not match any of the expected tags: {tags}"
    );
    let problem = Problem::new("union_tag_invalid", text, input);
    let problem = problem.with("discriminator", word).with("tag", tag);
    Err(problem.with("expected_tags", tags).into())
}

/// The class that all messages come from.
pub const BASE: &str = "pydantic.main:BaseModel";

/// The name of a class without its module.
pub fn short(name: &str) -> &str {
    name.rsplit([':', '.']).next().unwrap_or(name)
}

/// A message of this class.
pub async fn model(name: &str, input: &Val, world: &World) -> Checked {
    let Some(shape) = shape(name) else {
        let text = format!("{name} has no shape");
        return Err(Error::new("builtins:NotImplementedError", text).into());
    };
    if world.is_a(input, name) {
        return good(input.clone(), Near::Exact);
    }
    let source = if let Some(table) = table_of(input, world).await? {
        Source::Table(table)
    } else if shape.attributes && matches!(input, Val::Object(_)) {
        Source::Object(input)
    } else if shape.root.is_some() {
        Source::Object(input)
    } else {
        let class = short(name);
        let (kind, text) = if shape.record {
            (
                "dataclass_type",
                format!("Input should be a dictionary or an instance of {class}"),
            )
        } else if shape.attributes {
            return Err(no_fields(input).into());
        } else {
            let text = format!("Input should be a valid dictionary or instance of {class}");
            ("model_type", text)
        };
        return Err(Problem::new(kind, text, input)
            .with("class_name", class)
            .into());
    };
    if shape.record {
        return record(name, shape, &source, world).await;
    }
    let object = world.new_object(name)?;
    let near = Near::Changed;
    let fields = if let Some(root) = &shape.root {
        let value = check(root, input, world).await?;
        world.set(&object, "root", value.value).await?;
        value.fields
    } else {
        Some(fill(&object, shape, &source, world).await?)
    };
    let value = end(object, shape, input, world).await?;
    Ok(Good {
        value,
        near,
        fields,
    })
}

/// Runs the function of Hermes that looks at the whole message.
pub async fn end(object: Val, shape: &Shape, input: &Val, world: &World) -> Checked<Val> {
    let Some(after) = &shape.after else {
        return Ok(object);
    };
    let after = world.function(after);
    let done = world.call(&after, "__call__", Args::new([object])).await;
    done.map_err(|error| {
        let (kind, word) = if world.comes_from(error.class(), "builtins:ValueError") {
            ("value_error", "Value")
        } else if world.comes_from(error.class(), "builtins:AssertionError") {
            ("assertion_error", "Assertion")
        } else {
            return error.into();
        };
        let text = format!("{word} error, {}", error.text());
        Problem::new(kind, text, input).with("error", error).into()
    })
}

/// Where the fields of a message come from.
pub enum Source<'a> {
    Table(Table),
    Object(&'a Val),
}

impl Source<'_> {
    async fn find(&self, name: &str, world: &World) -> Option<Val> {
        match self {
            Self::Table(table) => table.get(&Key::from(name)).cloned(),
            Self::Object(object) => world.get(object, name).await.ok(),
        }
    }
}

struct Filled {
    /// The fields of the class, and whether the message had them.
    fields: Vec<(String, Val, bool)>,
    extra: Table,
    parts: Parts,
}

async fn fields(shape: &Shape, source: &Source<'_>, world: &World) -> Checked<Filled> {
    let mut parts = Parts::new();
    let mut fields = Vec::with_capacity(shape.fields.len());
    let mut known = Vec::new();
    for field in &shape.fields {
        let mut found = source.find(field.outside(), world).await;
        let mut name = field.outside();
        known.push(name);
        if shape.by_name && field.alias.is_some() {
            known.push(&field.name);
            if found.is_none() {
                found = source.find(&field.name, world).await;
                if found.is_some() {
                    name = &field.name;
                }
            }
        }
        if let Some(value) = found {
            let value = check(&field.kind, &value, world).await;
            if let Some(value) = parts.take(value, &[&name.into()])? {
                fields.push((field.name.clone(), value, true));
            }
        } else if let Some(value) = default(field, world).await? {
            fields.push((field.name.clone(), value, false));
        } else {
            let input = match source {
                Source::Table(table) => {
                    let pairs = table.iter();
                    pairs
                        .map(|(key, value)| (key.0.clone(), value.clone()))
                        .collect()
                }
                Source::Object(object) => (*object).clone(),
            };
            let problem = Problem::new("missing", "Field required", &input);
            parts.problems.push(problem.at(field.outside()));
        }
    }
    let mut extra = Table::new();
    if let Source::Table(table) = source
        && shape.extra != Extra::Ignore
    {
        let is_new = |name: &str| !known.contains(&name);
        for (key, value) in table {
            let Some(name) = key.text() else {
                let problem = Problem::new("invalid_key", "Keys should be strings", value);
                parts.problems.push(problem.at(key.0.clone()));
                continue;
            };
            if !is_new(name) {
                continue;
            }
            if shape.extra == Extra::Forbid {
                let text = "Extra inputs are not permitted";
                let problem = Problem::new("extra_forbidden", text, value);
                parts.problems.push(problem.at(name));
            } else {
                extra.insert(key.clone(), value.clone());
            }
        }
    }
    if !parts.problems.is_empty() {
        return Err(Wrong::Problems(parts.problems));
    }
    Ok(Filled {
        fields,
        extra,
        parts,
    })
}

/// The value of a field that the message does not have.
async fn default(field: &Field, world: &World) -> Checked<Option<Val>> {
    let Some(value) = &field.default else {
        return Ok(None);
    };
    if let Some(class) = value.get("$new").and_then(Value::as_str) {
        let class = world.class_value(class);
        let made = world.call(&class, "__call__", Args::default()).await?;
        return Ok(Some(made));
    }
    if let Some([Value::String(class), value]) = value
        .get("$member")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        let class = world.class_value(class);
        let value = Args::new([Val::from_json(value.clone())]);
        return Ok(Some(world.call(&class, "__call__", value).await?));
    }
    Ok(Some(Val::from_json(value.clone())))
}

/// Gives the object its fields. The answer is how many of them the message had.
pub async fn fill(
    object: &Val,
    shape: &Shape,
    source: &Source<'_>,
    world: &World,
) -> Checked<usize> {
    let filled = fields(shape, source, world).await?;
    let mut given = Table::new();
    for (name, value, is_given) in filled.fields {
        if is_given {
            given.insert(name.as_str().into(), Val::None);
        }
        world.set(object, &name, value).await?;
    }
    for (key, value) in &filled.extra {
        given.insert(key.clone(), Val::None);
        world
            .set(object, key.text().unwrap_or_default(), value.clone())
            .await?;
    }
    let count = given.len() + filled.parts.fields.unwrap_or_default();
    let extra = if shape.extra == Extra::Allow {
        let pairs = filled.extra.into_iter();
        pairs.map(|(key, value)| (key.0, value)).collect()
    } else {
        Val::None
    };
    world.set(object, EXTRA, extra).await?;
    let given = Set::new(given, false);
    world.set(object, GIVEN, Val::Set(given.into())).await?;
    Ok(count)
}

/// A dataclass in a message.
async fn record(name: &str, shape: &Shape, source: &Source<'_>, world: &World) -> Checked {
    let filled = fields(shape, source, world).await?;
    let fields = filled
        .fields
        .into_iter()
        .map(|(name, value, _)| (name, value));
    let value = world.make_record(Record {
        kind: RecordKind::Data,
        class: name.to_owned(),
        is_frozen: true,
        fields: fields.collect(),
    });
    Ok(Good {
        value,
        near: Near::Changed,
        fields: filled.parts.fields,
    })
}
