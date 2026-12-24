//! The bots of the other profiles that start together. Each group has only bots that can start at the same time: two
//! bots with the same key never do.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, things},
    busy::made,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::Tuple,
    },
    turn::tools::{CANCELLED, given, inside, tell},
};

macro_rules! bot {
    ($name:literal) => {
        concat!(
            "gateway.run_adapters_recovery:_StagedProfileAdapter.",
            $name
        )
    };
}

macro_rules! batch {
    ($name:literal) => {
        concat!(
            "gateway.run_adapters_recovery:_SecondaryConnectBatch.",
            $name
        )
    };
}

const THIS: &[&str] = &["self", "item", "claims"];

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(bot!("non_none_claims"), |call| async {
        let this = Live::argument(call, "self");
        let items = things(&this, inside(&this, "claims")).await?;
        Ok::<_, HermesError>(json!(Tuple { items }))
    })
    .keeps(THIS),
    flow!(bot!("wave_keys"), |call| async {
        let this = Live::argument(call, "self");
        let claims = inside(&this, "non_none_claims");
        let alone = this.other("gateway.run_adapters_recovery:_ONE_PER_WAVE_PLATFORMS");
        let app = inside(&this, "platform");
        if !alone.call("__contains__", [&app]).await? {
            return Ok(claims);
        }
        // Two bots of this app never start together, but the later one is not refused.
        let key = Tuple {
            items: ("wave", app),
        };
        Ok(made("operator:add", &(claims, Tuple { items: [key] })))
    })
    .keeps(THIS),
    plain!(batch!("checkpoint"), &[], || {
        let count = |list: &str| made("builtins:len", &[given(list)]);
        Tuple {
            items: (count("self.staged"), count("self.deferred")),
        }
    })
    .keeps(THIS),
    plain!(batch!("has_work"), &[], || {
        let both = [given("self.staged"), given("self.deferred")];
        made("builtins:any", &[both])
    })
    .keeps(THIS),
    flow!(batch!("has_pending_conflict"), |call| async {
        let this = Live::argument(call, "self");
        for claim in things(&this, given("claims")).await? {
            if this.call("pending_claims.__contains__", [claim]).await? {
                return Ok(true);
            }
        }
        Ok::<_, HermesError>(false)
    })
    .keeps(THIS),
    flow!(batch!("stage"), |call| async {
        let this = Live::argument(call, "self");
        tell(&this, "staged.append", [given("item")]).await?;
        let id = made("builtins:id", &[given("item.adapter")]);
        tell(&this, "staged_owners.add", [id]).await?;
        tell(&this, "pending_claims.update", [given("item.wave_keys")]).await
    })
    .keeps(THIS),
    flow!(batch!("defer"), |call| async {
        let this = Live::argument(call, "self");
        tell(&this, "deferred.append", [given("item")]).await?;
        tell(&this, "pending_claims.update", [given("item.wave_keys")]).await
    })
    .keeps(THIS),
    flow!(batch!("staged_platforms"), |call| async {
        let this = Live::argument(call, "self");
        let bots = things(&this, inside(&this, "staged")).await?;
        let apps = bots.iter().map(|bot| inside(bot, "platform"));
        Ok::<_, HermesError>(apps.collect::<Vec<_>>())
    })
    .keeps(THIS),
    flow!(batch!("take_wave"), |call| async {
        let this = Live::argument(call, "self");
        let wave = this.part("staged").await?;
        this.set("staged", json!([])).await?;
        tell(&this, "staged_owners.clear", ()).await?;
        Ok::<_, HermesError>(json!(wave))
    })
    .keeps(THIS),
    flow!(batch!("take_deferred"), |call| async {
        let this = Live::argument(call, "self");
        let waiting = this.part("deferred").await?;
        this.set("deferred", json!([])).await?;
        tell(&this, "staged_owners.clear", ()).await?;
        tell(&this, "pending_claims.clear", ()).await?;
        Ok::<_, HermesError>(json!(waiting))
    })
    .keeps(THIS),
    flow!(
        batch!("rollback"),
        |call, checkpoint: Tuple<(usize, usize)>| async {
            rollback(&Live::argument(call, "self"), checkpoint.items).await
        }
    )
    .keeps(&["self", "release_claim"]),
    flow!(
        "gateway.run_adapters_recovery:_await_to_completion",
        |call| async {
            // A job in a thread cannot stop. So the caller that gave its turn to the job waits for the end of it, also when
            // somebody cancels the caller.
            let work = Live::argument(call, "work");
            let mut is_cancelled = false;
            while !work.call::<bool>("done", ()).await? {
                let all = made("builtins:list", &[[&work]]);
                match work.other("asyncio:wait").make("", [all]).await {
                    Err(error) if error.is(CANCELLED) => is_cancelled = true,
                    done => {
                        done?;
                    }
                }
            }
            if is_cancelled {
                return Err(HermesError::made(
                    CANCELLED,
                    &work.other("asyncio:CancelledError").part_of("", ()).await?,
                ));
            }
            work.make("result", ()).await
        }
    ),
];

/// Takes back the bots that came after this point, and their keys.
async fn rollback(this: &Live<'_>, (staged, deferred): (usize, usize)) -> Done<()> {
    let release = this.given("release_claim");
    let bots = things(this, inside(this, "staged")).await?;
    let (keep, back) = bots.split_at(staged.min(bots.len()));
    for bot in back {
        let args = ["profile_name", "platform", "adapter"].map(|field| inside(bot, field));
        release.make("", args).await?;
        let id = made("builtins:id", &[inside(bot, "adapter")]);
        tell(this, "staged_owners.discard", [id]).await?;
    }
    let cut = |from: usize| made("builtins:slice", &(from, Value::Null));
    tell(this, "staged.__delitem__", [cut(staged)]).await?;
    tell(this, "deferred.__delitem__", [cut(deferred)]).await?;
    tell(this, "pending_claims.clear", ()).await?;
    let later = things(this, inside(this, "deferred")).await?;
    for bot in keep.iter().chain(&later) {
        tell(this, "pending_claims.update", [inside(bot, "wave_keys")]).await?;
    }
    Ok(())
}
