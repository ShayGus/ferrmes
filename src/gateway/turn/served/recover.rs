//! After a start: the messages and the turns that the last run left go on, or somebody hears that they are lost.

use serde_json::{Value, json};

use super::{
    homes::{folder, path},
    in_scope, own,
};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::rows,
    },
    busy::made,
    delivery::objects::fields_of,
    files::resolve,
    python::str_of,
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Set, Tuple},
    },
};

const SERVING: &str = "gateway.session_authorities:serving_authorities";
const STORE: &str = "gateway.session_persistence:authority_persistence";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!("gateway.run_runtime:_authorities", |call| async {
        let run = Live::argument(call, "runner");
        let all = "gateway.session_authorities:all_authorities";
        run.made_by(all, [&run]).await
    }),
    turn!(
        "gateway.run_runtime:recover_served_native_rows",
        |call| async {
            let run = Live::argument(call, "runner");
            if run.child("session_authorities").await?.is_none() {
                return Ok(());
            }
            let all = must(run.made_by(SERVING, [&run]).await?)?;
            for owner in all.items().await? {
                let recover = own(&run, "recover_profile_native_sessions");
                let done = recover.make("", (&run, &owner)).await;
                if except(done)?.is_err() {
                    // The messages stay in the queue for the next start.
                    let profile = str_of(&owner.field("profile_id").await?);
                    tracing::error!("Native session recovery failed for {profile}");
                }
            }
            Ok(())
        }
    ),
    turn!("gateway.run_runtime:recover_bot_mailbox", |call| async {
        let owner = Live::argument(call, "authority");
        let recover = "gateway.session_bot:recover_bot_deliveries";
        let Err(error) = owner.function::<Value>(recover, [&owner]).await else {
            return Ok(());
        };
        if !is_a(&owner, &error, &["bots.live_delivery:MailboxUnusable"]).await? {
            return Err(error);
        }
        let place: Value = match owner.made_by(STORE, [&owner]).await? {
            Some(store) => {
                let place = "persistence_assembly:store_location";
                let profile = store.child("scope").await?;
                owner.function(place, [profile]).await?
            }
            None => owner.field("profile_id").await?,
        };
        let place = match place.get("$path") {
            Some(_) => folder(&place).display().to_string(),
            None => str_of(&place),
        };
        let error = error.text();
        tracing::warn!("Bot Chat recovery skipped for {place}: {error}");
        Ok(())
    }),
    turn!(
        "gateway.run_runtime:_recover_profile_bot_mailbox",
        |call| async {
            let run = Live::argument(call, "runner");
            Box::pin(mailbox_of(&run, &run.given("authority"))).await
        }
    ),
    turn!(
        "gateway.run_runtime:recover_gateway_native_sessions",
        |call| async {
            let run = Live::argument(call, "runner");
            let all = must(run.made_by(SERVING, [&run]).await?)?.items().await?;
            let results = must(run.made_by("builtins:dict", ()).await?)?;
            if all.is_empty() {
                return Ok(results);
            }
            let rooms = "gateway.session_hosted_service:ensure_hosted_service";
            run.function::<Value>(rooms, [&run]).await?;
            for owner in all {
                in_scope(&owner, local_chats(&owner)).await?;
                let recover = own(&run, "recover_profile_native_sessions");
                let done = recover.make("", (&run, &owner)).await?;
                results.call::<()>("update", [done]).await?;
            }
            Ok(results)
        }
    ),
    turn!(
        "gateway.run_runtime:_native_recovery_bindings",
        |call| async {
            let run = Live::argument(call, "runner");
            let owner = run.given("authority");
            let work = bindings(&run, &owner);
            in_scope(&owner, Box::pin(work)).await
        }
    ),
    turn!(
        "gateway.run_runtime:_prime_recovered_egress",
        |call| async {
            let all = Live::argument(call, "bindings");
            for row in all.items().await? {
                let Some(adapter) = row.item(2).await? else {
                    continue;
                };
                if let Some(prime) = adapter.method("prime_routing_cache").await? {
                    let new = row.other("gateway.platforms.event:MessageEvent");
                    let named = json!({"text": "", "source": row.item(1).await?});
                    let event = new.part_of_named("", (), named).await?;
                    prime.call::<Value>("", [event]).await?;
                }
            }
            Ok(())
        }
    )
    .keeps(&["bindings"]),
    turn!(
        "gateway.run_runtime:recover_profile_native_sessions",
        |call| async {
            let run = Live::argument(call, "runner");
            Box::pin(chats_of(&run, &run.given("authority"))).await
        }
    ),
];

/// The chats of the terminal and the messages of webhooks that the last run did not finish.
pub(super) async fn local_chats(owner: &Live<'_>) -> Done<()> {
    let local = owner.other("gateway.session_local_startup:recover_local_sessions_async");
    let named = json!({"schedule": true});
    local.call_named::<Value>("", [owner], named).await?;
    let webhooks = "gateway.platforms.webhook_ingress:recover_webhook_finalizations";
    owner.function::<Value>(webhooks, [owner]).await.map(drop)
}

/// A profile whose old work cannot be read stops alone. The other profiles start.
async fn mailbox_of(run: &Live<'_>, owner: &Live<'_>) -> Done<()> {
    let recover = own(run, "recover_bot_mailbox");
    let done = in_scope(owner, recover.call::<()>("", [owner])).await;
    let Err(error) = except(done)? else {
        return Ok(());
    };
    let all = run.child("session_authorities").await?;
    let name: Value = match &all {
        Some(all) => all.call("profile_name", [owner]).await?,
        None => Value::Null,
    };
    // Without the profile that started this program there is no gateway.
    let Some(all) = all.filter(|_| !name.is_null()) else {
        return Err(error);
    };
    let (text, shown) = (error.text(), str_of(&name));
    tracing::error!("[MULTIPLEX] Profile '{shown}' not served: startup recovery failed: {text}");
    let home: Value = owner.field("profile_id").await?;
    let home = path(&resolve(&folder(&home)));
    let retire = own(run, "_retire_profile_authority");
    let park = own(run, "park_profile");
    if !retire.says("", [owner]).await? {
        own(run, "_withdraw_profile_home")
            .call::<()>("", (run, home))
            .await?;
        let why = format!(
            "startup recovery failed; ownership retained (a control-socket rescan, `hermes -p {shown} gateway run`, \
             serves it once its writer stops): {text}"
        );
        return park.call("", (run, name, why)).await;
    }
    all.call::<Value>("remove", [&home]).await?;
    own(run, "_publish_served_set")
        .call::<()>("", [run])
        .await?;
    own(run, "release_profile_home")
        .call::<()>("", (run, home))
        .await?;
    let why = format!(
        "startup recovery failed (a control-socket rescan, `hermes -p {shown} gateway run`, serves it again): {text}"
    );
    park.call("", (run, name, why)).await
}

/// The chats with waiting messages, and the way back to the app of each one.
async fn bindings<'a>(run: &Live<'a>, owner: &Live<'a>) -> Done<Tuple<(Live<'a>, Vec<Value>)>> {
    let Some(store) = run.made_by(STORE, [owner]).await? else {
        let profile = str_of(&owner.field("profile_id").await?);
        let class = "persistence.core.errors:StoreUnavailable";
        let error = format!("no storage handle for {profile}");
        return Err(HermesError::new(class, error));
    };
    let waits = Set {
        items: vec!["queued", "unknown"],
        is_frozen: true,
    };
    let named = json!({"statuses": waits});
    let pending = store
        .part_of_named("admissions.pending_targets", (), named)
        .await?;
    let mut found = Vec::new();
    if !pending.is_true().await? {
        return Ok(Tuple {
            items: (pending, found),
        });
    }
    let entries = run.part_of("session_store.list_sessions", ()).await?;
    let fields = ["session_id", "origin"];
    let sessions: Vec<(Value, Value)> = fields_of(&entries, &fields).await?;
    for (index, (session, origin)) in sessions.into_iter().enumerate() {
        if origin.is_null() {
            continue;
        }
        let chat: Value = owner.call("logical_owner", [session]).await?;
        if !pending.says("__contains__", [&chat]).await? {
            continue;
        }
        let entry = entries.item(index).await?;
        let source = "gateway.session_native_recovery_routes:recovered_native_source";
        let source = run.made_by(source, (run, owner, entry, &chat)).await?;
        let adapter = run.make("_adapter_for_source", [&source]).await?;
        let items = (chat, source, adapter);
        found.push(json!(Tuple { items }));
    }
    Ok(Tuple {
        items: (pending, found),
    })
}

async fn chats_of<'a>(run: &Live<'a>, owner: &Live<'a>) -> Done<Live<'a>> {
    // The database of a large profile can be slow, so another thread reads it.
    let find = Object::name("gateway.run_runtime:_native_recovery_bindings");
    let found = run.made_by("asyncio:to_thread", (find, run, owner)).await?;
    let found = must(found)?;
    let pending = must(found.item(0).await?)?;
    let bindings = must(found.item(1).await?)?;
    let work = async {
        own(run, "_prime_recovered_egress")
            .call::<()>("", [&bindings])
            .await?;
        let done = owner.part_of("recover_native_sessions", [bindings]).await?;
        let rest = made("builtins:set", &[&done]);
        let rest = made("operator:sub", &(pending, rest));
        let detached = "gateway.session_detached:recover_detached_sessions";
        let detached = run.made_by(detached, (owner, rest)).await?;
        let detached = made("builtins:dict.fromkeys", &(detached, "detached"));
        done.call::<()>("update", [detached]).await?;
        Ok(done)
    };
    let done = in_scope(owner, work).await?;
    let all: Value = done.field("").await?;
    let profile = str_of(&owner.field("profile_id").await?);
    for (chat, end) in rows(&all) {
        let end = str_of(end);
        tracing::info!("Native session startup recovery {chat} ({profile}): {end}");
    }
    Ok(done)
}
