//! What the gateway does with the receipts when it starts: it waits again for open answers, and it sends the messages
//! of an older Hermes.

use serde_json::{Value, json};

use super::{
    HELD, KEPT,
    door::{Door, checked_id, held_error, text_of, tip_of},
    is_open,
    mailbox::remember,
    outcome::{is_committed, titled},
    reason_of,
    retry::{actor, followed, in_order, maybe_retry, target, write},
    shape::{order, wrong_shape},
};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    automation::tools::{refusal_of, storage},
    busy::made,
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Tuple, is_true},
    },
    turn::tools::attributes,
};

/// A door writes a pin, asks the queue and takes the pin back in much less than a second. So an older pin than this
/// many seconds belongs to nobody.
const GRACE: f64 = 300.0;
const SCAN: &str = "gateway.session_bot:_scan_owner_receipts";

/// A receipt with its file.
type Receipt = (HermesPath, Dictionary);
/// The place of a ticket in its queue.
type Place = (Option<i64>, String);

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_bot:_warn_malformed",
        |_call, path: Value, problem: Value| async {
            warn(&path, &str_of(&problem));
            Ok(())
        }
    ),
    flow!(SCAN, |call, home: Value| async {
        let owner = Live::argument(call, "authority");
        let Scan {
            root,
            receipts,
            barrier,
        } = scan(&owner, &home).await?;
        let rows = receipts.into_iter().map(|items| Tuple { items });
        let barrier = barrier.map(|(order, name)| {
            let order = order.map_or_else(|| json!({"$float": "-inf"}), Value::from);
            Tuple {
                items: (order, name),
            }
        });
        Ok(Tuple {
            items: (root, rows.collect::<Vec<_>>(), barrier),
        })
    })
    .keeps(KEPT),
    flow!("gateway.session_bot:_migrate", |call, home: Value| async {
        let door = Door {
            owner: Live::argument(call, "authority"),
            actor: Live::argument(call, "actor"),
            home,
        };
        migrate(&door).await
    })
    .keeps(KEPT),
    flow!("gateway.session_bot:recover_bot_deliveries", |call| async {
        let owner = Live::argument(call, "authority");
        let store = storage(&owner).await?;
        let home: Value = store.field("scope.profile_dir").await?;
        in_order(&owner, recover(&owner, &store, home)).await
    })
    .keeps(KEPT),
];

fn warn(path: &Value, problem: &str) {
    let path = text_of(path);
    tracing::warn!("Skipping malformed Bot mailbox receipt {path} ({problem})");
}

/// All receipts that somebody can use. No old ticket after the `barrier` may go to the queue now, because one before it
/// is not clear yet.
struct Scan {
    root: HermesPath,
    receipts: Vec<Receipt>,
    barrier: Option<Place>,
}

/// Reads all receipts, and clears the pins that a program left when it ended.
async fn scan(owner: &Live<'_>, home: &Value) -> Done<Scan> {
    let pins = owner.other("builtins:list").part_of("", ()).await?;
    let scan = owner.other("gateway.session_bot:scan_receipts");
    let found: Tuple<(HermesPath, Vec<Tuple<Receipt>>)> = scan.call("", (home, &pins)).await?;
    let (root, rows) = found.items;
    let mut receipts: Vec<_> = rows.into_iter().map(|row| row.items).collect();
    let mut barrier: Option<Place> = None;
    let pins: Vec<Tuple<(HermesPath, Dictionary, f64)>> = pins.call("copy", ()).await?;
    for pin in pins {
        let (path, record, time) = pin.items;
        let key = record.value("delivery_id");
        let id = str_of(&key);
        let problem = wrong_shape(owner, &path, &record).await?;
        let warn = || warn(&json!(path), &str_of(&json!(problem)));
        let request = format!("bot:{id}").into();
        if record.value("profile_home") != text_of(home).as_str()
            || is_committed(owner, &record, &request).await?
        {
            warn();
            continue;
        }
        let now: f64 = owner.function("time:time", ()).await?;
        let age = now - time;
        let is_legacy = record.has("owner");
        let mut is_clear = false;
        if age >= GRACE && is_legacy {
            let requeue = owner.other("gateway.session_bot:requeue_pin");
            let ticket: Option<Dictionary> = requeue.call("", (home, &key)).await?;
            if let Some(ticket) = ticket
                && wrong_shape(owner, &path, &ticket).await?.is_none()
            {
                is_clear = true;
                receipts.push((path.clone(), ticket));
            }
        } else if age >= GRACE {
            let withdraw = owner.other("gateway.session_bot:withdraw_pin");
            is_clear = is_true(&withdraw.call("", (home, &key)).await?);
        }
        if !is_clear {
            if is_legacy {
                let place = order(&path.path, &record);
                barrier = Some(barrier.map_or(place.clone(), |first| first.min(place)));
            }
            warn();
            continue;
        }
        let done = if is_legacy { "Requeued" } else { "Withdrew" };
        tracing::info!(
            "{done} Bot delivery {id} pre-admission pin (age {age:.0}s): nothing was admitted",
            age = age.trunc()
        );
    }
    Ok(Scan {
        root,
        receipts,
        barrier,
    })
}

/// Gives the tickets of an older Hermes to the queue, in their order.
pub(super) async fn migrate(door: &Door<'_>) -> Done<()> {
    let (owner, home) = (&door.owner, &door.home);
    let Scan {
        root,
        receipts,
        barrier,
    } = scan(owner, home).await?;
    let mut tickets: Vec<(Place, Dictionary)> = Vec::new();
    for (path, record) in receipts {
        let place = order(&path.path, &record);
        if record.has("owner")
            && record.some("admission_id").is_none()
            && is_open(&record)
            && barrier.as_ref().is_none_or(|barrier| place < *barrier)
        {
            tickets.push((place, record));
        }
    }
    if tickets.is_empty() {
        return Ok(());
    }
    tickets.sort_by(|(a, _), (b, _)| a.cmp(b));
    let chat = target(owner, &door.actor).await?;
    let now: Value = chat.2.field("session_id").await?;
    let store = storage(owner).await?;
    for (_, mut record) in tickets {
        let pinned = record.part("owner");
        let id = pinned.value("session_id");
        // A ticket goes on with its conversation when that became shorter, but never with a new conversation.
        if pinned.value("profile_home") != text_of(home).as_str()
            || store.call::<Value>("lineage.tip", [&id]).await? != now
        {
            continue;
        }
        must_be_free(owner, home, &id).await?;
        if record.value("status") == "claimed" {
            record.put("status", "ambiguous");
            record.put("reason", "unknown_execution");
            write(owner, home, &record, json!({"expect": "claimed"})).await?;
            continue;
        }
        let parse = "agent.turn_author:parse_turn_author";
        let author = made(parse, &[record.value("author")]);
        let category = record.named("notification_category").cloned();
        let category = category.unwrap_or_else(|| "result".into());
        let args = json!([
            owner,
            door.actor,
            home,
            root,
            checked_id(&record.value("delivery_id"))?,
            record.value("message"),
            chat.0,
            chat.1,
            chat.2,
        ]);
        let named = json!({
            "author": author, "legacy": record, "notification_category": category,
        });
        let admit = owner.other("gateway.session_bot:_admit");
        admit.call_named::<Value>("", args, named).await?;
    }
    Ok(())
}

/// No other program may write in the conversation of a ticket.
async fn must_be_free(owner: &Live<'_>, home: &Value, id: &Value) -> Done<()> {
    let guard = owner.other("hermes_cli.active_sessions:active_session_holders_guard");
    let named = json!({"registry_home": home});
    let done = async {
        let scope = guard.open("", [id], named).await?;
        let holders = scope.object()?;
        let look = async {
            for place in 0..holders.length().await? {
                let holder: Value = holders.value(place).await?;
                let find = "hermes_cli.active_sessions:is_authority_lease";
                if is_true(&owner.function(find, [&holder]).await?) {
                    continue;
                }
                let find = "hermes_cli.active_sessions:lease_holder_facts";
                let facts = owner.function(find, [holder]).await?;
                let line = "another session writer holds this session";
                return Err(held_error(line, facts));
            }
            Ok(())
        };
        let look = look.await;
        scope.leave(look).await
    };
    let done: Done<()> = done.await;
    let broken = "hermes_cli.active_sessions:ActiveSessionRegistryError";
    match done {
        Err(error) if is_a(owner, &error, &[broken]).await? => {
            let line = "the active-session registry is unreadable, so no writer can be ruled out";
            let refusal = refusal_of(HELD, Some("session_registry"));
            Err(refusal.with("detail", line).because(&error))
        }
        done => done,
    }
}

async fn recover(owner: &Live<'_>, store: &Live<'_>, home: Value) -> Done<()> {
    let Scan { receipts, .. } = scan(owner, &home).await?;
    for (path, record) in receipts {
        if record.value("profile_home") != text_of(&home).as_str()
            || record.some("admission_id").is_none()
        {
            continue;
        }
        let id = str_of(&record.value("delivery_id"));
        let look = async {
            let mut record = followed(owner, &home, record).await?;
            if !is_open(&record) {
                maybe_retry(owner, &home, &mut record).await?;
            }
            Ok(record)
        };
        let record = match look.await {
            Err(error) => {
                // One receipt that the storage cannot answer must not stop the gateway. The next start reads it again.
                let Some(reason) = reason_of(owner, &error).await? else {
                    return Err(error);
                };
                let path = path.path.display();
                let line = format!("Bot delivery {id} not recovered: {reason} ({path})");
                let named = json!({"exc_info": error});
                let log = owner.other("gateway.session_bot:logging.getLogger");
                let log = log.part_of("", ["gateway.session_bot"]).await?;
                log.call_named::<()>("error", ["%s", &line], named).await?;
                continue;
            }
            record => record?,
        };
        write(owner, &home, &record, json!({})).await?;
        remember(owner, &home, &record).await?;
    }
    let Some(row) = titled(store).await? else {
        return Ok(());
    };
    let tip = tip_of(store, &row).await?;
    let Some(row) = store.make("sessions.get", [tip]).await? else {
        return Ok(());
    };
    let [place, id, person] = attributes(&row, ["chat_id", "session_id", "user_id"]).await?;
    let place = if is_true(&place) { place } else { id };
    let marks = store.part_of("bindings.binding_marks", [place]).await?;
    if !is_true(&marks.field("policy").await?) {
        // Nobody owns this old conversation, and the first sender from outside must not get it.
        return Ok(());
    }
    let rights = ["session:submit", "session:read"];
    let door = Door {
        actor: actor(owner, &person, &rights, "bot-owner-recovery").await?,
        owner: owner.clone(),
        home,
    };
    migrate(&door).await
}
