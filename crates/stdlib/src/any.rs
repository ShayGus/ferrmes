//! What Python does with any value: `for`, `getattr` and `<`. The store will have these itself.

use std::cmp::Ordering;

use ferrmes_objects::{Args, Error, Result, Val, World};

use crate::arguments::class_name;

pub(crate) trait Generic {
    /// What `for` takes from the value.
    async fn items(&self, value: &Val) -> Result<Vec<Val>>;

    async fn compare(&self, a: &Val, b: &Val) -> Result<Ordering>;
}

impl Generic for World {
    async fn items(&self, value: &Val) -> Result<Vec<Val>> {
        Ok(match value {
            Val::List(list) => list.items().clone(),
            Val::Tuple(items) => items.to_vec(),
            Val::Dict(dict) => dict.items().keys().map(|key| key.0.clone()).collect(),
            Val::Set(set) => set.items().keys().map(|key| key.0.clone()).collect(),
            Val::Text(text) => text
                .chars()
                .map(|letter| letter.to_string().into())
                .collect(),
            Val::Bytes(bytes) => bytes.iter().map(|byte| (*byte).into()).collect(),
            Val::Object(_) => {
                let all = self.call(value, "__iter__", Args::default()).await?;
                let mut items = Vec::new();
                loop {
                    match self.call(&all, "__next__", Args::default()).await {
                        Ok(item) => items.push(item),
                        Err(error) if error.class() == "builtins:StopIteration" => break,
                        Err(error) => return Err(error),
                    }
                }
                items
            }
            _ => {
                let text = format!("'{}' object is not iterable", class_name(value));
                return Err(Error::new("builtins:TypeError", text));
            }
        })
    }

    async fn compare(&self, a: &Val, b: &Val) -> Result<Ordering> {
        if a.is_equal(b) {
            return Ok(Ordering::Equal);
        }
        let known = match (a, b) {
            (Val::Text(a), Val::Text(b)) => Some(a.cmp(b)),
            (Val::Bytes(a), Val::Bytes(b)) => Some(a.cmp(b)),
            (Val::Tuple(a), Val::Tuple(b)) => {
                for (a, b) in a.iter().zip(b.iter()) {
                    match Box::pin(self.compare(a, b)).await? {
                        Ordering::Equal => {}
                        other => return Ok(other),
                    }
                }
                Some(a.len().cmp(&b.len()))
            }
            (Val::Object(_), _) => {
                let is_less = self.call(a, "__lt__", Args::new([b.clone()])).await?;
                Some(if is_less.is_true() {
                    Ordering::Less
                } else {
                    Ordering::Greater
                })
            }
            _ => match (a.int(), b.int()) {
                (Some(a), Some(b)) => Some(a.cmp(&b)),
                _ => a.number().and_then(|a| a.partial_cmp(&b.number()?)),
            },
        };
        known.ok_or_else(|| {
            let (a, b) = (class_name(a), class_name(b));
            let text = format!("'<' not supported between instances of '{a}' and '{b}'");
            Error::new("builtins:TypeError", text)
        })
    }
}
