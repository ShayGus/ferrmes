//! The gateway starts a worker, checks that the right program answers, and gives it one turn.

use serde_json::{Value, json};

use super::{super::tools::refusal, KEPT};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        dictionary::Dictionary,
    },
    busy::made,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_word, members},
    },
    turn::tools::{inside, tell},
};

/// A small starter program can stand between the gateway and the worker, such as the one of a virtual environment.
const MOST_STARTERS: usize = 3;
const VERIFY: &str = "gateway.session_worker_reservation:verify_worker_identity";
const STORE: &str = "gateway.session_worker_reservation:authority_persistence";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(VERIFY, |call, hello: Value| async {
        let own = call.get::<Value>("$HERE").unwrap_or_default();
        verify(&Live::argument(call, "process"), &hello, &own).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_worker_reservation:owner_worker_subject",
        |call| async {
            let system = Live::name(call, "os:name");
            if system.field::<Value>("").await? == "nt" {
                let find = "gateway.runtime_bootstrap_windows:_process_sid";
                let own = made("os:getpid", &crate::gateway::busy::NONE);
                let person: String = system.function(find, [own]).await?;
                return Ok(format!("sid:{person}"));
            }
            let person: i64 = system.function("os:getuid", ()).await?;
            Ok(format!("uid:{person}"))
        }
    ),
    flow!(
        "gateway.session_worker_reservation:reserve_admission_worker",
        |call,
         admission_id: Value,
         principal_id: Value,
         hello: Value,
         worker_subject: Value,
         detach_socket: Value| async {
            let owner = Live::argument(call, "authority");
            tell(&owner, "_require_admission_open", ()).await?;
            let args = (Object::argument("process"), hello);
            let found: Tuple<(Value, Value)> = owner.function(VERIFY, args).await?;
            let (pid, birth) = found.items;
            let mut named = json!({
                "epoch": inside(&owner, "epoch"),
                "admission_id": admission_id,
                "principal_id": principal_id,
                "profile_id": inside(&owner, "profile_id"),
                "pid": pid,
                "birth": birth,
                "secret": made("secrets:token_urlsafe", &[32]),
                "owner": owner
                    .other("gateway.session_worker_reservation:owner_rule")
                    .part_of("", ())
                    .await?,
                "worker_subject": worker_subject,
            });
            if !detach_socket.is_null() {
                named["detach_socket"] = detach_socket;
            }
            let store = owner.other(STORE).part_of("", [&owner]).await?;
            let reserve = "worker_executions.reserve_for_admission";
            let row = store.part_of_named(reserve, (), named).await?;
            let as_dict = "gateway.session_worker_reservation:asdict";
            owner.made_by(as_dict, [row]).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_worker_reservation:lose_admission_worker",
        |call, scope: Dictionary| async {
            let owner = Live::argument(call, "authority");
            let store = owner.other(STORE).part_of("", [&owner]).await?;
            let row = owner.given("row");
            let is_strict = scope.named("require_exit").cloned();
            let named = json!({
                "epoch": scope.value("epoch"),
                "admission_id": row.call::<Value>("__getitem__", ["admission_id"]).await?,
                "execution_id": scope.value("execution_id"),
                "generation": scope.value("generation"),
                "require_exit": is_strict.unwrap_or_else(|| false.into()),
                "stop_generation": scope.value("stop_generation"),
            });
            let lose = "worker_executions.lose_reservation";
            store.make_named(lose, (), named).await.map(drop)
        }
    )
    .keeps(KEPT),
];

fn is_whole(value: &Value) -> bool {
    value.is_i64() || value.is_u64()
}

/// The program that says hello must be the one that the gateway started, or a child of it. The gateway decides this,
/// and never the program.
async fn verify(process: &Live<'_>, hello: &Value, own: &Value) -> Done<Tuple<(Value, Value)>> {
    if !process.is_one_of(&["subprocess:Popen"]).await? || process.make("poll", ()).await?.is_some()
    {
        return Err(refusal("worker_not_live"));
    }
    let hello = Dictionary::or_empty(Some(hello));
    let (pid, birth) = (hello.value("pid"), hello.value("birth"));
    let is_right = hello.value("type") == "hello"
        && is_whole(&pid)
        && birth.is_number()
        && hello
            .value("ancestors")
            .as_array()
            .is_some_and(|all| all.iter().all(is_whole));
    if !is_right {
        return Err(refusal("invalid_worker_frame"));
    }
    if pid.as_i64().is_none_or(|pid| pid <= 0) || pid == *own {
        return Err(refusal("permission_denied"));
    }
    match parents(process, &pid, &birth, own).await {
        Err(error) if is_a(process, &error, &["psutil:Error"]).await? => {
            Err(refusal("worker_not_live").because(&error))
        }
        parents => {
            let first: Value = process.field("pid").await?;
            let is_ours = parents?.is_some_and(|all| pid == first || all.contains(&first));
            if is_ours {
                Ok(Tuple {
                    items: (pid, birth),
                })
            } else {
                Err(refusal("permission_denied"))
            }
        }
    }
}

/// The programs above the worker, if the worker is what it says.
async fn parents(
    process: &Live<'_>,
    pid: &Value,
    birth: &Value,
    own: &Value,
) -> Done<Option<Vec<Value>>> {
    let find = process.other("psutil:Process");
    let first = find.part_of("", [inside(process, "pid")]).await?;
    if first.call::<Value>("ppid", ()).await? != *own
        || is_word(&first.call("status", ()).await?, "zombie")
    {
        return Ok(None);
    }
    let worker = find.part_of("", [pid]).await?;
    let born = "hermes_cli.process_identity:worker_birth";
    let born: Value = process.function(born, [&worker]).await?;
    if born.as_f64() != birth.as_f64()
        || !worker.says("is_running", ()).await?
        || is_word(&worker.call("status", ()).await?, "zombie")
    {
        return Ok(None);
    }
    let all = worker.part_of("parents", ()).await?;
    let ids = made("operator:attrgetter", &["pid"]);
    let ids = made("builtins:map", &(ids, all));
    let ids: Value = process.function("builtins:list", [ids]).await?;
    let ids = members(&ids).cloned().unwrap_or_default();
    Ok(Some(ids.into_iter().take(MOST_STARTERS).collect()))
}
