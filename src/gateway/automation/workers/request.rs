//! The questions of a worker: it registers, it takes over a turn, and it saves what the turn did.

use serde_json::{Value, json};

use super::{super::tools::refusal, KEPT};
use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    busy::made,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_word},
    },
    turn::tools::{all_of, inside, tell},
};

/// Who the worker is, and which turn it runs.
pub(super) const SCOPE: [&str; 7] = [
    "profile_id",
    "session_id",
    "execution_id",
    "generation",
    "pid",
    "birth",
    "secret",
];
const SAVES: [&str; 4] = ["epoch", "sequence", "operation", "payload"];
const CLAIM: &str = "gateway.session_worker:_claim";
const VERIFY: &str = "gateway.session_worker:_verify";
const KEY: &str = "gateway.session_worker:_flight_key";
const WRITES: &str = "gateway.session_worker:_IN_FLIGHT";
const WRITES_LOCK: &str = "gateway.session_worker:_IN_FLIGHT_LOCK";
const STORE: &str = "gateway.session_worker:authority_persistence";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(KEY, |call, profile_id: Value, sequence: Value| async {
        let params: Dictionary = Live::argument(call, "params").field("").await?;
        let (turn, count) = (params.value("execution_id"), params.value("generation"));
        Ok(Tuple {
            items: (profile_id, turn, count, sequence),
        })
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_worker:persist_tracked",
        |call, key: Value| async {
            let store = Live::argument(call, "persistence");
            let named = json!(all_of(call, "kwargs").await?);
            let (writes, lock) = (store.other(WRITES), store.other(WRITES_LOCK));
            lock.hold("", tell(&writes, "add", [&key])).await?;
            let save = "worker_executions.persist_operation";
            let saved = store.make_named(save, (), named).await;
            lock.hold("", tell(&writes, "discard", [&key])).await?;
            saved
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_worker:receipt_in_flight",
        |call, key: Value| async {
            let (writes, lock) = (Live::name(call, WRITES), Live::name(call, WRITES_LOCK));
            lock.hold("", writes.says("__contains__", [key])).await
        }
    ),
    flow!(CLAIM, |call| async {
        let worker = Worker::of(&Live::argument(call, "connection")).await?;
        worker.claim(call.get("$HERE")).await
    })
    .keeps(KEPT),
    flow!(VERIFY, |call, claim: Value| async {
        let link = Live::argument(call, "connection");
        let owner = inside(&link, "authority");
        let store = link.other(STORE).part_of("", [owner]).await?;
        let store = store.part("worker_executions").await?;
        let params: Dictionary = link.given("params").field("").await?;
        let mut named = params.only(&["execution_id", "session_id", "generation"]);
        named.put(
            "sequence",
            params
                .named("sequence")
                .cloned()
                .unwrap_or_else(|| 0.into()),
        );
        named.put(
            "operation",
            params
                .named("operation")
                .cloned()
                .unwrap_or_else(|| "".into()),
        );
        named.put(
            "payload",
            params
                .named("payload")
                .cloned()
                .unwrap_or_else(|| json!({})),
        );
        let target: Value = store
            .call_named("publication_target", (), named.into())
            .await?;
        let mut named = params.only(&["execution_id", "generation"]);
        named.put("session_id", target);
        named.put("adoption_secret", claim);
        store
            .make_named("verify_claim", (), named.into())
            .await
            .map(drop)
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_worker:worker_request",
        |call, operation: String| async {
            let link = Live::argument(call, "connection");
            answer(&link, &operation).await
        }
    )
    .keeps(KEPT),
];

impl Dictionary {
    /// Only these keys, of those that are there.
    fn only(&self, keys: &[&str]) -> Self {
        let mut part = Self::default();
        for key in keys {
            if let Some(value) = self.named(key) {
                part.put(key, value.clone());
            }
        }
        part
    }
}

/// Whether the values have exactly the keys of the worker, and these.
pub(super) fn has_scope(params: &Dictionary, more: &[&str]) -> bool {
    let keys: Vec<_> = SCOPE.iter().chain(more).copied().collect();
    super::super::tools::has_only(params, &keys)
}

/// Refuses the work of a profile that this gateway does not serve anymore.
pub(super) async fn must_serve(owner: &Live<'_>) -> Done<()> {
    let check = "gateway.session_authorities:require_serving";
    owner.function(check, [owner]).await
}

/// A worker that asks something.
pub(super) struct Worker<'a> {
    link: Live<'a>,
    pub(super) owner: Live<'a>,
    pub(super) params: Dictionary,
}

impl<'a> Worker<'a> {
    pub(super) async fn of(link: &Live<'a>) -> Done<Self> {
        Ok(Self {
            link: link.clone(),
            owner: link.part("authority").await?,
            params: link.given("params").field("").await?,
        })
    }

    /// Checks that the worker is a running program of the same person, and gives the mark of its work.
    async fn claim(&self, own: Option<Value>) -> Done<Value> {
        let (link, params) = (&self.link, &self.params);
        let profile: Value = self.owner.field("profile_id").await?;
        let actor = link.part("actor").await?;
        if params.value("profile_id") != profile
            || actor.field::<Value>("profile_id").await? != profile
        {
            return Err(refusal("profile_mismatch"));
        }
        if !actor.is_on("capabilities").await? {
            return Err(refusal("permission_denied"));
        }
        let secret = params.value("secret");
        let length = secret.as_str().map_or(0, |secret| secret.chars().count());
        let pid = params.value("pid");
        let is_known = pid.as_i64().is_some_and(|pid| pid > 0) && Some(&pid) != own.as_ref();
        let birth = params.value("birth");
        if !is_known || !birth.is_number() || !(16..=256).contains(&length) {
            return Err(refusal("invalid_params"));
        }
        match self.is_running(&pid, &birth).await {
            Err(error) if is_a(link, &error, &["psutil:Error"]).await? => {
                return Err(refusal("worker_not_live").because(&error));
            }
            is_running => {
                if !is_running? {
                    return Err(refusal("permission_denied"));
                }
            }
        }
        let store = link.other(STORE).part_of("", [&self.owner]).await?;
        let named = params.only(&["execution_id", "session_id"]);
        let origin = "worker_executions.claim_origin";
        let origin: Value = store.call_named(origin, (), named.into()).await?;
        // The same mark comes again only for the same work of the same program.
        let mut row = params.only(&SCOPE);
        row.put("session_id", origin.clone());
        row.put("principal", actor.field::<Value>("subject").await?);
        let named = json!({"canonical_target": origin, "payload": Value::from(row)});
        let mark = link.other("gateway.session_worker:admission_fingerprint");
        mark.call_named("", (), named).await
    }

    /// Whether it is still the same program, and a program of the same person.
    async fn is_running(&self, pid: &Value, birth: &Value) -> Done<bool> {
        let find = self.link.other("psutil:Process");
        let program = find.part_of("", [pid]).await?;
        let born = "hermes_cli.process_identity:worker_birth";
        let born: Value = self.link.function(born, [&program]).await?;
        if born.as_f64() != birth.as_f64() || !program.says("is_running", ()).await? {
            return Ok(false);
        }
        let status: Value = program.call("status", ()).await?;
        if is_word(&status, "zombie") {
            return Ok(false);
        }
        let person: Value = program.call("username", ()).await?;
        let own = find.part_of("", ()).await?;
        Ok(own.call::<Value>("username", ()).await? == person)
    }

    /// The mark of the worker. The check reads the database, so it runs in another thread.
    pub(super) async fn mark(&self, store: &Live<'_>) -> Done<Value> {
        let check = Object::name(CLAIM);
        let args = (check, &self.link, Object::argument("ref"), given_params());
        store.call("aio.call", args).await
    }

    /// Whether the worker may take over a turn. The ticket of a normal program does not allow it.
    pub(super) async fn may_adopt(&self) -> Done<()> {
        let rights = "actor.capabilities.__contains__";
        if self.link.says(rights, ["worker:adopt"]).await? {
            return Ok(());
        }
        Err(refusal("permission_denied"))
    }

    pub(super) async fn verify(&self, store: &Live<'_>, params: Value, mark: &Value) -> Done<()> {
        let check = Object::name(VERIFY);
        let args = (check, &self.link, Object::argument("ref"), params, mark);
        store.make("aio.call", args).await.map(drop)
    }
}

pub(super) fn given_params() -> Value {
    json!(Object::argument("params"))
}

async fn answer<'a>(link: &Live<'a>, operation: &str) -> Done<Option<Live<'a>>> {
    let owner = link.part("authority").await?;
    must_serve(&owner).await?;
    let worker = Worker::of(link).await?;
    let params = &worker.params;
    let kind = params.value("operation");
    if operation == "persist"
        && let Some(kind) = kind.as_str()
    {
        let args = (link, Object::argument("ref"), given_params());
        if kind.starts_with("delegation.") {
            let next = "gateway.session_worker_delegation:worker_delegation_request";
            return link.made_by(next, args).await;
        }
        if kind == "child.reserve" {
            let next = "gateway.session_worker_child:worker_child_request";
            return link.made_by(next, args).await;
        }
    }
    let more: &[&str] = match operation {
        "register" => &["kind"],
        "adopt" => &[],
        _ => &SAVES,
    };
    if !has_scope(params, more) {
        return Err(refusal("invalid_params"));
    }
    let store = link.other(STORE).part_of("", [&owner]).await?;
    let mark = worker.mark(&store).await?;
    let mut named = params.only(&["execution_id", "session_id", "generation"]);
    named.put("epoch", inside(&owner, "epoch"));
    if operation == "register" {
        must_serve(&owner).await?;
        tell(&owner, "_require_admission_open", ()).await?;
        // A normal program must not leave a row that nobody takes, because the queue would wait for it.
        let args = (
            inside(link, "actor"),
            Object::argument("ref"),
            "worker:adopt",
        );
        owner.make("authorize", args).await?;
        if params.value("kind") != "compute" {
            return Err(refusal("unsupported_producer"));
        }
        named.put("kind", "compute");
        named.put("adoption_secret", mark);
        named.put("require_idle", true);
        let register = "aio.worker_executions.register";
        let row = store.part_of_named(register, (), named.into()).await?;
        return link.made_by("gateway.session_worker:asdict", [row]).await;
    }
    worker.may_adopt().await?;
    if operation == "persist" && kind == "receipt.status" {
        return status(&worker, &store, &mark).await.map(Some);
    }
    worker.verify(&store, given_params(), &mark).await?;
    must_serve(&owner).await?;
    if operation == "adopt" {
        named.put("adoption_secret", mark);
        let adopt = "aio.worker_executions.adopt";
        let row = store.part_of_named(adopt, (), named.into()).await?;
        let row = made("gateway.session_worker:asdict", &[row]);
        let more = json!({"dispatch_receipts": true});
        return link.made_by("operator:or_", (row, more)).await;
    }
    let sequence = params.value("sequence");
    let key: Value = link
        .function(
            KEY,
            (inside(&owner, "profile_id"), given_params(), sequence),
        )
        .await?;
    // The payload stays in Python, because it can be large.
    let get = |key| made("operator:getitem", &(given_params(), key));
    for name in SAVES {
        named.put(name, get(name));
    }
    let save = Object::name("gateway.session_worker:persist_tracked");
    let args = (save, &store, key);
    let result = store.make_named("aio.call", args, named.into()).await?;
    if kind == "execution.finish" {
        // Messages can wait behind this worker, and nothing else would start them.
        tell(&owner, "wake_after_worker", [params.value("session_id")]).await?;
    }
    Ok(result)
}

/// A worker that waited too long asks whether the gateway still writes. It changes nothing.
async fn status<'a>(worker: &Worker<'a>, store: &Live<'a>, mark: &Value) -> Done<Live<'a>> {
    let payload = Dictionary::or_empty(Some(&worker.params.value("payload")));
    let target = payload.value("sequence");
    if !target.is_i64() && !target.is_u64() {
        return Err(refusal("invalid_params"));
    }
    let scope = worker.params.only(&SCOPE);
    worker.verify(store, scope.into(), mark).await?;
    let link = &worker.link;
    let args = (inside(&worker.owner, "profile_id"), given_params(), target);
    let key: Value = link.function(KEY, args).await?;
    let runs = "gateway.session_worker:receipt_in_flight";
    let runs = link.function::<bool>(runs, [key]).await?;
    let answer = json!({"in_flight": runs});
    must(link.made_by("builtins:dict", [answer]).await?)
}
