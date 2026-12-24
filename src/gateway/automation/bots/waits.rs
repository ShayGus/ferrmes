//! The messages of a bot to other bots that have no answer yet, for the strip above its chat.

use serde_json::{Value, json};

use super::{
    KEPT,
    door::{may, must_serve},
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::tools::{refusal, storage},
    busy::made,
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Tuple, is_true},
    },
    turn::tools::attributes,
};

const LIST: &str = "gateway.session_teammate_waits:bot_delivery_list";
const STATE: &str = "gateway.session_teammate_waits:_target_live_state";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    plain!("gateway.session_teammate_waits:handlers", &[], || {
        let list = Object::name(LIST);
        let link = Object::argument("connection");
        json!({"bot_delivery.list": made("functools:partial", &(list, link))})
    }),
    flow!(STATE, |call,
                  _name: Value,
                  home: Value,
                  record: Dictionary| async {
        let near = Live::name(call, STATE);
        let runner = Live::optional(call, "runner");
        let target = match runner {
            Some(runner) => {
                let find = "gateway.session_authorities:authority_for_home";
                near.made_by(find, (runner, &home)).await?
            }
            None => None,
        };
        let Some(target) = target else {
            return stored(&near, &_name, &home, &record).await;
        };
        let [is_over] = attributes(&target, ["retired"]).await?;
        if is_true(&is_over) {
            return stored(&near, &_name, &home, &record).await;
        }
        let scope = near.other("gateway.session_authorities:owner_scope");
        let items = scope.within("", [&target], state(&target, &record)).await?;
        Ok(json!(Tuple { items }))
    })
    .keeps(&["runner"]),
    flow!(LIST, |call, params: Dictionary| async {
        list(&Live::argument(call, "connection"), &params).await
    })
    .keeps(KEPT),
];

/// This program does not serve the profile, so only the database knows.
async fn stored(near: &Live<'_>, name: &Value, home: &Value, record: &Dictionary) -> Done<Value> {
    let find = "bots.delivery_status:stored_live_state";
    near.function(find, (name, home, record)).await
}

/// The status of the message in the queue of the other bot, and what its turn waits for.
async fn state(target: &Live<'_>, record: &Dictionary) -> Done<(Option<Value>, Option<Value>)> {
    let admission = record.some("retry_admission_id");
    let admission = admission.or_else(|| record.some("admission_id"));
    let mut status = None;
    if let Some(admission) = admission {
        let named = json!({"admission_id": admission});
        let store = storage(target).await?;
        if let Some(row) = store.make_named("admissions.get", (), named).await? {
            status = Some(row.field("status").await?);
        }
    }
    let chat = record.some("session_id").cloned();
    let chat = chat.unwrap_or_else(|| "".into());
    let mut kind = None;
    if let Some(live) = target.make("sessions.get", [chat]).await?
        && let Some(controls) = live.child("controls").await?
    {
        let kinds: Vec<Value> = controls.call("waiting_kinds", ()).await?;
        kind = kinds.into_iter().next();
    }
    Ok((status, kind))
}

async fn list(link: &Live<'_>, params: &Dictionary) -> Done<Value> {
    let (owner, actor) = (link.part("authority").await?, link.part("actor").await?);
    must_serve(&owner).await?;
    if !may(&actor, "session:read").await? {
        return Err(refusal("permission_denied"));
    }
    if !params.0.iter().all(|(key, _)| key == "profile") {
        return Err(refusal("invalid_params"));
    }
    let thread = owner.other("asyncio:to_thread");
    let home: Value = owner.field("profile_id").await?;
    let resolve = Object::name("pathlib:Path.resolve");
    let home = made("pathlib:Path", &[home]);
    let home: Value = thread.call("", (resolve, home)).await?;
    let find = "gateway.session_authorities:served_profile_name";
    let sender: Value = owner.function(find, [&home]).await?;
    let runner = owner.child("runner").await?;
    let state = made("functools:partial", &(Object::name(STATE), runner));
    let root: Value = owner
        .function("bots.roster_probe:_hermes_root", [home])
        .await?;
    let read = Object::name("bots.delivery_status:list_sender_deliveries");
    let named = json!({"live_state": state});
    let rows = thread
        .call_named::<Value>("", (read, root, &sender), named)
        .await;
    match rows {
        // The window keeps the rows that it has.
        Err(error) if is_a(&owner, &error, &["builtins:OSError"]).await? => {
            let class = error.class_name().to_owned();
            let refusal = refusal("storage_unavailable").with("detail", class);
            Err(refusal.because(&error))
        }
        rows => Ok(json!({"sender": sender, "deliveries": rows?})),
    }
}
