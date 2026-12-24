//! Methods of the HTTP interface that only call a function of another module with the same values. The Python program
//! does not ask Rust for them.

use serde_json::{Map, Value, json};

use crate::{
    busy::made,
    rules::{Call, HermesError, Rule, live::Live, macros::flow},
    turn::tools::{all_of, given},
};

/// A method that calls `$to` with the arguments in the first list by place, and with the others by name.
/// With `server`, that function also gets the module of the interface.
macro_rules! passed_on {
    ($name:literal, $to:literal, [$($place:literal),*], [$($named:literal),*]) => {
        flow!(concat!("gateway.platforms.api_server:APIServerAdapter.", $name), |call| async {
            pass_on(call, concat!("gateway.platforms.", $to), &[$($place),*], names(&[$($named),*])).await
        })
    };
    ($name:literal, $to:literal, [$($place:literal),*], [$($named:literal),*], server) => {
        flow!(concat!("gateway.platforms.api_server:APIServerAdapter.", $name), |call| async {
            let mut named = names(&[$($named),*]);
            let server = made("importlib:import_module", &["gateway.platforms.api_server"]);
            named.insert("_api_server".to_owned(), json!(server));
            pass_on(call, concat!("gateway.platforms.", $to), &[$($place),*], named).await
        })
    };
}

pub(in crate::profiles) const RULES: &[Rule] = &[
    passed_on!(
        "_resolve_request_profile",
        "api_server_profile_prefix:resolve_request_profile",
        ["self", "request"],
        []
    ),
    passed_on!(
        "_ensure_hosted_member_session",
        "api_server_room_dispatch:_ensure_hosted_member_session",
        ["self", "dispatch"],
        []
    ),
    passed_on!(
        "_normalize_room_dispatch",
        "api_server_room_dispatch:_normalize_room_dispatch",
        ["self", "request", "body"],
        [],
        server
    ),
    passed_on!(
        "_handle_update_job",
        "api_server_cron_jobs:handle_update_job",
        ["self", "request"],
        []
    ),
    passed_on!(
        "send_clarify",
        "api_server_authority_runs:send_clarify",
        ["self"],
        ["chat_id", "clarify_id"]
    ),
    passed_on!(
        "_make_run_event_callback",
        "api_server_runs:_make_run_event_callback",
        ["self", "run_id", "loop"],
        [],
        server
    ),
    passed_on!(
        "run_internal_session_turn",
        "api_server_runs:run_internal_session_turn",
        ["self"],
        ["session_id", "text", "profile", "notification_category"],
        server
    ),
    passed_on!(
        "_run_idempotency_scope",
        "api_server_runs:_run_idempotency_scope",
        ["self", "request"],
        [],
        server
    ),
    passed_on!(
        "_check_run_auth",
        "api_server_runs:_check_run_auth",
        ["self", "request"],
        ["permission"],
        server
    ),
    passed_on!(
        "_request_owns_run",
        "api_server_runs:_request_owns_run",
        ["self", "request", "run_id"],
        []
    ),
    passed_on!(
        "_durable_run_status",
        "api_server_runs:_durable_run_status",
        ["self", "request", "run_id"],
        []
    ),
    passed_on!(
        "_handle_runs",
        "api_server_runs:_handle_runs",
        ["self", "request"],
        [],
        server
    ),
    passed_on!(
        "_room_grant_token",
        "api_server_room_grants:_room_grant_token",
        ["request"],
        []
    ),
    passed_on!(
        "_room_grant_secret",
        "api_server_room_grants:_room_grant_secret",
        ["self"],
        []
    ),
    passed_on!(
        "_room_grant_claims",
        "api_server_room_grants:_room_grant_claims",
        ["self", "request"],
        ["permission"]
    ),
    flow!(
        "gateway.platforms.api_server:APIServerAdapter._set_run_status",
        |call| async {
            let fields = all_of(call, "fields").await?;
            let to = "gateway.platforms.api_server_runs:_set_run_status";
            pass_on(call, to, &["self", "run_id", "status"], fields).await
        }
    ),
    passed_on!(
        "_release_run_owner_if_forgotten",
        "api_server_runs:_release_run_owner_if_forgotten",
        ["self", "run_id"],
        []
    ),
    passed_on!(
        "_sweep_orphaned_runs",
        "api_server_runs:_sweep_orphaned_runs",
        ["self"],
        []
    ),
    passed_on!(
        "_sweep_orphaned_runs_once",
        "api_server_runs:_sweep_orphaned_runs_once",
        ["self", "now"],
        []
    ),
    flow!(
        "gateway.platforms.api_server_openai_routes:_ResponsesStream._item_id",
        |call| async {
            let to = "gateway.platforms.api_server_response_identity:next_item_id";
            let args = ["self.response_id", "self._identity_counts", "kind"];
            pass_on(call, to, &args, names(&["call_id", "commentary"])).await
        }
    ),
];

fn names(names: &[&str]) -> Map<String, Value> {
    let named = names
        .iter()
        .map(|name| ((*name).to_owned(), json!(given(name))));
    named.collect()
}

async fn pass_on<'a>(
    call: &'a Call,
    to: &str,
    args: &[&str],
    named: impl Into<Value>,
) -> Result<Option<Live<'a>>, HermesError> {
    let args: Vec<_> = args.iter().map(|name| given(name)).collect();
    Live::name(call, to)
        .make_named("", args, named.into())
        .await
}
