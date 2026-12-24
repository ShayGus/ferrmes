//! Short ways that the steps of this part share.

use serde_json::{Value, json};

use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    busy::made,
    python::one_line,
    rules::{HermesError, live::Live, values::Object},
};

/// A function that needs nothing from Python while it works, and that can fail.
macro_rules! fallible {
    ($name:expr, |$call:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        $crate::gateway::rules::Rule::plain($name, &[], |$call| {
            $(let $param: $type = $call.get(stringify!($param).trim_start_matches("r#"))?;)*
            $crate::gateway::rules::macros::answer($work)
        })
    };
}

pub(super) use fallible;

/// The class of a [`refusal`].
pub(super) const REFUSAL: &str = "persistence.core.errors:AuthorityRefusal";

/// The state of Hermes refuses the work. The reason is a short code.
pub(in crate::gateway) fn refusal(reason: &str) -> HermesError {
    refusal_of(reason, None)
}

/// The same with the name of the value that is wrong.
pub(in crate::gateway) fn refusal_of(reason: &str, field: Option<&str>) -> HermesError {
    HermesError::new(REFUSAL, reason)
        .with("reason", reason)
        .with("field", field)
        .with("detail", Value::Null)
}

/// The same with a line about the reason. Hermes keeps the start of it.
pub(in crate::gateway) fn refusal_with(reason: &str, field: Option<&str>, detail: &str) -> HermesError {
    let detail = one_line(detail, 160);
    let detail = Some(detail).filter(|detail| !detail.is_empty());
    refusal_of(reason, field).with("detail", detail)
}

/// The storage of the profile that an authority serves.
pub(in crate::gateway) async fn storage<'a>(owner: &Live<'a>) -> Done<Live<'a>> {
    let find = "gateway.session_persistence:authority_persistence";
    owner.other(find).part_of("", [owner]).await
}

/// `functools.partial(object.method, args)`.
pub(in crate::gateway) fn bound(object: &Live<'_>, method: &str, args: Vec<Value>) -> Value {
    let method = crate::gateway::turn::tools::inside(object, method);
    let args: Vec<_> = [method].into_iter().chain(args).collect();
    made("functools:partial", &args)
}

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

/// Both parts of the named arguments. The second one wins.
pub(super) fn with_all(mut named: Value, more: Value) -> Value {
    if let (Value::Object(all), Value::Object(more)) = (&mut named, more) {
        all.extend(more);
    }
    named
}
