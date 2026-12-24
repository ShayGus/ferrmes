//! A bot takes back a message that it sent to another bot.

use serde_json::{Value, json};

use super::{
    KEPT,
    door::{home_of, key_of, must_serve, tracked},
    outcome::{delivery_result, may_retry, retry_of},
    retry::{in_order, read, save},
    shape::retry_name,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::{refusal, storage},
    rules::{Rule, live::Live, macros::flow, values::is_word},
};

const CANCEL: &str = "gateway.session_bot_cancel:_cancel";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_bot_cancel:cancel",
        |call, params: Dictionary| async {
            let link = Live::argument(call, "connection");
            let owner = link.part("authority").await?;
            must_serve(&owner).await?;
            tracked::<Value>(&owner, CANCEL, &link, &params).await
        }
    )
    .keeps(KEPT),
    flow!(CANCEL, |call, params: Dictionary| async {
        let link = Live::argument(call, "connection");
        let (owner, actor) = (link.part("authority").await?, link.part("actor").await?);
        let known = ["id", "profile", "author_id"];
        let is_known = |key: &Value| key.as_str().is_some_and(|key| known.contains(&key));
        if !params.0.iter().all(|(key, _)| is_known(key)) {
            return Err(refusal("invalid_params"));
        }
        let home = home_of(&owner, &actor, &params.value("profile")).await?;
        let key = key_of(&params)?;
        let work = async {
            let (_, record) = read(&owner, &home, &key.clone().into()).await?;
            let Some(mut record) = record.filter(|old| old.some("admission_id").is_some()) else {
                return Err(refusal("not_found"));
            };
            let subject: Value = actor.field("subject").await?;
            if record.value("principal_id") != subject
                || record.part("author").value("id") != params.value("author_id")
            {
                return Err(refusal("permission_denied"));
            }
            let status = stop(&link, &owner, &key, &mut record).await?;
            record.update(delivery_result(&owner, &record).await?);
            save(&owner, &home, &record).await?;
            Ok(json!({
                "delivery_id": key,
                "status": status,
                "receipt_status": record.value("status"),
            }))
        };
        in_order(&owner, work).await
    })
    .keeps(KEPT),
];

/// Stops the attempt that waits or runs now, and also the new one that would follow it.
async fn stop(
    link: &Live<'_>,
    owner: &Live<'_>,
    key: &str,
    record: &mut Dictionary,
) -> Done<&'static str> {
    let retry = retry_of(owner, record).await?;
    let has_retry = retry.is_some();
    let current = retry.unwrap_or_else(|| record.value("admission_id"));
    let store = storage(owner).await?;
    let named = json!({"admission_id": current});
    let row = store.make_named("admissions.get", (), named).await?;
    let runs = match row {
        Some(row) => !is_word(&row.field("status").await?, "terminal"),
        None => false,
    };
    let is_withdrawn = !has_retry && (runs || may_retry(owner, record).await?);
    if is_withdrawn {
        let mut retry = record.part("retry");
        retry.put("identity", retry_name(key));
        retry.put("refused", "cancelled");
        record.put("retry", retry);
    }
    if !runs {
        // The first attempt failed, and the new one never starts.
        return Ok(if is_withdrawn {
            "cancelled"
        } else {
            "finished"
        });
    }
    let near = crate::gateway::busy::made(
        "gateway.session_contract:SessionRef",
        &(
            crate::gateway::turn::tools::inside(owner, "profile_id"),
            record.value("session_id"),
        ),
    );
    let answer: Dictionary = link
        .call("cancel", (near, json!({"admission_id": current})))
        .await?;
    Ok(if !is_word(&answer.value("status"), "terminal") {
        "stopping"
    } else if is_word(&answer.value("outcome"), "cancelled") {
        "cancelled"
    } else {
        "finished"
    })
}
