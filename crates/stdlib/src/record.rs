//! Tuples whose things have names, such as the parts of an address (`collections.namedtuple`).

use futures_util::future::BoxFuture;

use crate::{operator, prelude::*};

pub(crate) struct Record {
    class: &'static str,
    names: &'static [&'static str],
    items: Vec<Val>,
    /// Fields that the class makes from the others.
    more: fn(&Self, &str) -> Option<Val>,
    /// Fields that are no things of the tuple.
    also: Vec<(&'static str, Val)>,
}

impl Record {
    pub(crate) fn new(
        class: &'static str,
        names: &'static [&'static str],
        items: Vec<Val>,
    ) -> Self {
        let more = |_: &Self, _: &str| None;
        Self {
            class,
            names,
            items,
            more,
            also: Vec::new(),
        }
    }

    pub(crate) fn also(mut self, fields: Vec<(&'static str, Val)>) -> Self {
        self.also = fields;
        self
    }

    pub(crate) fn with(mut self, more: fn(&Self, &str) -> Option<Val>) -> Self {
        self.more = more;
        self
    }

    pub(crate) fn items(&self) -> &[Val] {
        &self.items
    }

    pub(crate) fn text(&self, name: &str) -> String {
        self.get(name)
            .as_ref()
            .and_then(text_of)
            .unwrap_or_default()
    }
}

/// The things of a tuple with or without names.
pub(crate) fn items_of(value: &Val) -> Option<Vec<Val>> {
    match value {
        Val::Tuple(items) => Some(items.to_vec()),
        Val::List(items) => Some(items.items().clone()),
        value => value
            .as_object::<Record>()
            .map(|record| record.items.clone()),
    }
}

impl Object for Record {
    fn class(&self) -> &str {
        self.class
    }

    fn get(&self, name: &str) -> Option<Val> {
        if name == "_fields" {
            return Some(Val::tuple(self.names.iter().map(|name| (*name).into())));
        }
        if let Some((_, value)) = self.also.iter().find(|(known, _)| *known == name) {
            return Some(value.clone());
        }
        let place = self.names.iter().position(|known| *known == name);
        place.map_or_else(
            || (self.more)(self, name),
            |place| self.items.get(place).cloned(),
        )
    }

    fn parts(&self) -> Option<Vec<(String, Val)>> {
        let names = self.names.iter().map(|name| (*name).to_owned());
        self.class
            .starts_with("psutil.")
            .then(|| names.zip(self.items.iter().cloned()).collect())
    }

    fn has(&self, name: &str) -> bool {
        [
            "__getitem__",
            "__iter__",
            "__len__",
            "__contains__",
            "_replace",
            "_asdict",
            "index",
            "count",
        ]
        .contains(&name)
    }

    fn repr(&self) -> Option<String> {
        let class = self.class.rsplit(':').next().unwrap_or_default();
        // The classes of the system have the module in their text.
        let class = if class.starts_with("struct_") || self.class.starts_with("datetime:") {
            self.class.replace(':', ".")
        } else {
            class.to_owned()
        };
        let parts = self.names.iter().zip(&self.items);
        let parts: Vec<_> = parts
            .map(|(name, item)| format!("{name}={}", item.repr()))
            .collect();
        Some(format!("{class}({})", parts.join(", ")))
    }

    fn key(&self) -> Option<Val> {
        Some(Val::tuple(self.items.clone()))
    }

    fn is_true(&self) -> bool {
        !self.items.is_empty()
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            let first = || args.need(0, "value");
            Ok(match name {
                "__getitem__" => {
                    operator::item(&Val::tuple(self.items.clone()), first()?, world).await?
                }
                "__iter__" => crate::iterate::over(self.items.clone()),
                "__len__" => self.items.len().into(),
                "__contains__" => {
                    operator::contains(&Val::tuple(self.items.clone()), first()?, world)
                        .await?
                        .into()
                }
                "_asdict" => self
                    .names
                    .iter()
                    .copied()
                    .zip(self.items.iter().cloned())
                    .collect(),
                "_replace" => {
                    let mut items = self.items.clone();
                    for (name, value) in args.named {
                        let place = self.names.iter().position(|known| *known == name);
                        let place = place.ok_or_else(|| {
                            type_error(format!("Got unexpected field names: ['{name}']"))
                        })?;
                        items[place] = value;
                    }
                    Val::object(Self {
                        items,
                        also: self.also.clone(),
                        ..*self
                    })
                }
                "count" => {
                    let thing = first()?;
                    self.items
                        .iter()
                        .filter(|item| item.is_equal(thing))
                        .count()
                        .into()
                }
                "index" => {
                    let thing = first()?;
                    let place = self.items.iter().position(|item| item.is_equal(thing));
                    place
                        .ok_or_else(|| value_error("tuple.index(x): x not in tuple"))?
                        .into()
                }
                _ => {
                    let class = self.class.rsplit(':').next().unwrap_or_default();
                    let text = format!("'{class}' object has no attribute '{name}'");
                    return Err(Error::new("builtins:AttributeError", text));
                }
            })
        })
    }
}
