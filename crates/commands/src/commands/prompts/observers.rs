//! The thread that tells the plugins about the questions for a person. It runs the plugins one after the other, so a slow
//! or a broken one never holds a question.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::super::step::Step;
use crate::rules::{
    Rule,
    live::Live,
    macros::inner,
    values::{Tuple, members},
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_prompt_hooks:_enqueue", |call| {
        let any = Live::name(&call, "contextvars:copy_context");
        let args = json!([
            any.given("hook_name"),
            Live::optional(&call, "authority"),
            any.given("payload")
        ]);
        tell_later(&any, args).await.map(|()| Value::Null)
    }),
    inner!("gateway.session_prompt_hooks:_drain", |call| async {
        work(&Live::name(call, "gateway.session_prompt_hooks:_calls")).await
    }),
];

/// The work of the thread: it runs the plugins, one call after the other.
async fn work(calls: &Live<'_>) -> Step<()> {
    loop {
        let next = calls.part_of("get", ()).await?;
        let place = next.part_of("__getitem__", [0]).await?;
        let args = (
            calls.other("gateway.session_prompt_hooks:_dispatch"),
            next.item(1).await?,
            next.item(2).await?,
            next.item(3).await?,
        );
        place.call::<IgnoredAny>("run", args).await?;
    }
}

/// Gives the call to the thread, and starts the thread when there is none.
async fn tell_later(any: &Live<'_>, args: Value) -> Step<()> {
    let of = |name: &str| any.other(&format!("gateway.session_prompt_hooks:{name}"));
    let mut items = vec![json!(any.part_of("", ()).await?)];
    items.extend(members(&args).into_iter().flatten().cloned());
    of("_calls").call::<Value>("put", [Tuple { items }]).await?;
    let start = async {
        let module = any.other("importlib:import_module");
        let module = module.part_of("", ["gateway.session_prompt_hooks"]).await?;
        if let Some(thread) = module.child("_worker").await?
            && thread.call::<bool>("is_alive", ()).await?
        {
            return Ok(());
        }
        let named = json!({
            "target": of("_drain"), "daemon": true, "name": "session-prompt-hooks",
        });
        let thread = any.other("threading:Thread");
        let thread = thread.part_of_named("", (), named).await?;
        module.set("_worker", &thread).await?;
        thread.call::<Value>("start", ()).await.map(|_| ())
    };
    of("_worker_lock").hold("", start).await
}
