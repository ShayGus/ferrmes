//! Many events about one thing, such as five pushes to a pull request, become one. The last one counts.

use serde_json::json;

use super::template::has_name;
use crate::gateway::{
    profiles::http::tell,
    python::strip,
    rules::{Answer, Call, HermesError, Rule, values::Object},
};

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.webhook_coalesce:WebhookCoalescer.group_key",
        &[],
        |call| {
            Box::pin(async move {
                let route: String = call.get("route_name")?;
                let template: String = call.get("key_template")?;
                Some(Answer::result(group(&call, &route, &template).await))
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.webhook_coalesce:PendingEvent.prompt_with_note",
        &[".self.prompt", ".self.count"],
        |call| Some(with_note(call.need(".self.prompt")?, call.need(".self.count")?).into()),
    ),
];

/// The name of the thing that an event is about. The key of the route is a field of the event, or a template.
///
/// Without all its fields the event gets no name. Otherwise events about different things would become one.
async fn group(call: &Call, route: &str, key: &str) -> Result<Option<String>, HermesError> {
    let key = strip(key);
    let template = if key.contains('{') {
        key.to_owned()
    } else {
        format!("{{{key}}}")
    };
    let [payload, kind] = ["payload", "event_type"].map(Object::argument);
    let name: String = tell(
        call,
        "self",
        "_render",
        json!([template, payload, kind, route]),
    )
    .await?;
    Ok((!has_name(&name)).then(|| format!("{route}|{name}")))
}

fn with_note(prompt: String, events: u64) -> String {
    if events <= 1 {
        return prompt;
    }
    format!(
        "{prompt}\n\n(Note: {events} webhook events for this item arrived in quick succession and were coalesced — \
         this is the most recent one; earlier events are superseded.)"
    )
}
