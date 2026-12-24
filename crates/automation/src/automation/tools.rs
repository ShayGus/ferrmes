//! Short ways that the steps of this part share.

use serde_json::{Value, json};

pub(super) use crate::turn::tools::{
    REFUSAL, bound, refusal, refusal_of, refusal_with, storage, with_all,
};
use crate::{
    access::{ask::Done, dictionary::Dictionary},
    rules::{live::Live, values::Object},
};

/// A function that needs nothing from Python while it works, and that can fail.
macro_rules! fallible {
    ($name:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::rules::Rule::plain($name, &[], |$call| {
            $(let $param: $type = $call.get(stringify!($param).trim_start_matches("r#"))?;)*
            $crate::rules::macros::answer($work)
        })
    };
}

pub(super) use fallible;

/// Writes to the database in another thread. The write also ends when the caller goes away.
pub(super) async fn tracked_write<'a>(
    owner: &Live<'a>,
    write: Value,
    named: Value,
) -> Done<Option<Live<'a>>> {
    let run = owner.other("gateway.session_runtime_workers:tracked_write");
    run.make_named("", (owner, write), named).await
}

/// `await asyncio.to_thread(work, args)`.
pub(super) async fn off_loop<'a>(
    near: &Live<'a>,
    work: &str,
    args: Vec<Value>,
) -> Done<Option<Live<'a>>> {
    let work = json!(Object::name(work));
    let args: Vec<_> = [work].into_iter().chain(args).collect();
    near.made_by("asyncio:to_thread", args).await
}

/// Whether a dictionary has exactly these keys.
pub(super) fn has_only(values: &Dictionary, keys: &[&str]) -> bool {
    values.0.len() == keys.len() && keys.iter().all(|key| values.has(key))
}

/// The text of a value that must be a text with something in it.
pub(super) fn text_of(values: &Dictionary, key: &str) -> Option<String> {
    let text = values.named(key)?.as_str()?;
    (!text.is_empty()).then(|| text.to_owned())
}

/// The object in a field of the authority. The first one that needs it makes it.
pub(super) async fn kept<'a>(owner: &Live<'a>, name: &str, empty: Value) -> Done<Live<'a>> {
    if owner.child(name).await?.is_none() {
        owner.set(name, empty).await?;
    }
    owner.part(name).await
}
