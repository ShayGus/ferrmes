//! Which updates Hermes already served. Telegram sends an update again when its last answer did not arrive.

use std::sync::{Arc, Mutex, PoisonError};

use ferrmes_objects::{Args, Dict, Error, Key, Object, Result, Val, World};

const MODULE: &str = "plugins.platforms.telegram.update_admission";
const IN_WORK: &str = "_inflight_update_ids";
const PLACE: &str = "_update_admission";

/// The share of the running functions in one update. The rules of Hermes mark it as accepted or failed.
pub(super) struct Claim {
    pub(super) key: String,
    pub(super) update: Val,
    state: Mutex<State>,
}

#[derive(Clone, Copy)]
pub(super) struct State {
    pub(super) is_accepted: bool,
    pub(super) is_completed: bool,
    pub(super) is_failed: bool,
    pub(super) owners: usize,
}

impl Claim {
    pub(super) fn state(&self) -> State {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

impl Object for Claim {
    fn class(&self) -> &'static str {
        "plugins.platforms.telegram.update_admission:_Claim"
    }

    fn get(&self, name: &str) -> Option<Val> {
        let state = self.state();
        Some(match name {
            "key" => self.key.as_str().into(),
            "update" => self.update.clone(),
            "accepted" => state.is_accepted.into(),
            "completed" => state.is_completed.into(),
            "failed" => state.is_failed.into(),
            "owners" => state.owners.into(),
            _ => return None,
        })
    }

    fn set(&self, name: &str, value: Val) -> bool {
        let value = value.is_true();
        self.change(|state| match name {
            "accepted" => state.is_accepted = value,
            "completed" => state.is_completed = value,
            "failed" => state.is_failed = value,
            _ => {}
        });
        ["accepted", "completed", "failed"].contains(&name)
    }
}

/// The object behind a value.
pub(super) fn object(value: &Val) -> Result<&Arc<dyn Object>> {
    match value {
        Val::Object(object) => Ok(object),
        _ => Err(Error::new("builtins:TypeError", "it is no object")),
    }
}

/// A dictionary that is a field of the adapter.
fn table(adapter: &Val, name: &str) -> Result<Arc<Dict>> {
    match object(adapter)?.get(name) {
        Some(Val::Dict(dict)) => Ok(dict),
        _ => Err(Error::new(
            "builtins:AttributeError",
            format!("the adapter has no {name}"),
        )),
    }
}

/// Calls a function of the module of Hermes that keeps the numbers of the updates.
async fn run(world: &World, name: &str, args: impl IntoIterator<Item = Val>) -> Result {
    let function = world.name(&format!("{MODULE}:{name}"))?;
    world.run(&function, Args::new(args)).await
}

/// The updates in work for one adapter.
#[derive(Clone)]
pub(super) struct Claims {
    pub(super) adapter: Val,
    /// The claim of the running task. The adapter keeps it when it makes a new app.
    now: Val,
}

/// An update in work. When its task ends early, the update did not fail for good, so Telegram can send it again.
struct InWork<'a> {
    claims: &'a Claims,
    claim: &'a Arc<Claim>,
    is_done: bool,
}

impl Drop for InWork<'_> {
    fn drop(&mut self) {
        if !self.is_done {
            self.claim.change(|state| state.is_failed = true);
            self.claims.leave(self.claim);
        }
    }
}

impl Claims {
    pub(super) async fn new(adapter: Val, world: &World) -> Result<Self> {
        let near = object(&adapter)?;
        let mut now = near.get(PLACE).unwrap_or_default();
        if now.is_none() {
            let class = world.name("contextvars:ContextVar")?;
            let args = Args::new(["telegram_update_claim".into()]).with("default", Val::None);
            now = world.run(&class, args).await?;
            near.set(PLACE, now.clone());
        }
        Ok(Self { adapter, now })
    }

    /// The claim of this task.
    pub(super) async fn now(&self, world: &World) -> Result<Option<Arc<Claim>>> {
        let now = world.call(&self.now, "get", Args::default()).await?;
        Ok(now.as_object::<Claim>())
    }

    /// Serves an update, if it is a new one.
    pub(super) async fn serve<F>(
        &self,
        bot: i64,
        id: &Val,
        update: &Val,
        world: &World,
        work: impl FnOnce() -> F,
    ) -> Result<()>
    where
        F: Future<Output = Result<()>> + Send,
    {
        run(world, "_load_receipts", [self.adapter.clone(), bot.into()]).await?;
        let near = object(&self.adapter)?;
        let count = near
            .get("_updates_dispatched_total")
            .and_then(|count| count.int());
        near.set(
            "_updates_dispatched_total",
            (count.unwrap_or_default() + 1).into(),
        );
        let key = format!("{bot}:{}", id.to_text());
        let claim = Arc::new(Claim {
            key: key.clone(),
            update: update.clone(),
            state: Mutex::new(State {
                is_accepted: false,
                is_completed: false,
                is_failed: false,
                owners: 1,
            }),
        });
        if table(&self.adapter, "_seen_update_ids")?
            .get(&key)
            .is_some()
        {
            return Ok(());
        }
        {
            let pending = table(&self.adapter, IN_WORK)?;
            let mut pending = pending.items();
            if pending.contains_key(&Key::from(key.as_str())) {
                return Ok(());
            }
            pending.insert(Key::from(key), Val::Object(Arc::clone(&claim) as _));
        }
        let mut in_work = InWork {
            claims: self,
            claim: &claim,
            is_done: false,
        };
        let args = Args::new([Val::Object(Arc::clone(&claim) as _)]);
        let before = world.call(&self.now, "set", args).await?;
        let result = work().await;
        if result.is_err() {
            claim.change(|state| state.is_failed = true);
        }
        world.call(&self.now, "reset", Args::new([before])).await?;
        in_work.is_done = true;
        self.release(&claim, world).await?;
        result
    }

    /// Takes one share out of an update. Says if it was the last one.
    fn leave(&self, claim: &Claim) -> bool {
        claim.change(|state| state.owners = state.owners.saturating_sub(1));
        if claim.state().owners != 0 {
            return false;
        }
        if let Ok(all) = table(&self.adapter, IN_WORK) {
            all.items().shift_remove(&Key::from(claim.key.as_str()));
        }
        true
    }

    /// Ends one share in an update. After the last one Hermes knows if somebody served it.
    pub(super) async fn release(&self, claim: &Arc<Claim>, world: &World) -> Result<()> {
        if !self.leave(claim) {
            return Ok(());
        }
        let state = claim.state();
        if state.is_accepted || state.is_completed && !state.is_failed {
            let args = [self.adapter.clone(), claim.key.as_str().into()];
            run(world, "_record_receipt", args).await?;
        } else if !state.is_failed {
            // Telegram can send it again, because no number goes into the file.
            let names = run(world, "_field_names", [claim.update.clone()]).await?;
            let id = claim.key.split_once(':').map_or("", |(_, id)| id);
            tracing::info!(
                "[Telegram] Update {id} matched no core handler; not receipted (fields: {})",
                names.to_text()
            );
        }
        Ok(())
    }
}
