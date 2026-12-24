//! The chats that another program made on this computer. A terminal lists them, shows one, or takes one into Hermes.

use serde_json::{Value, json};

use super::{
    super::step::{Step, is_a},
    Request,
};
use crate::rules::{HermesError, Rule, values::Plain};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.methods_session_foreign:_foreign_list",
        |call| { list(&Request::of(&call)?).await }
    ),
    function!(
        "tui_gateway.methods_session_foreign:_foreign_history_request",
        |call| {
            let is_import: bool = call.get("importing")?;
            open(&Request::of(&call)?, is_import).await
        }
    ),
    function!(
        "tui_gateway.methods_session_foreign:_foreign_preview",
        |call| { open(&Request::of(&call)?, false).await }
    ),
    function!(
        "tui_gateway.methods_session_foreign:_foreign_import",
        |call| { open(&Request::of(&call)?, true).await }
    ),
];

const WRONG_PARAMS: i64 = -32602;
const NO_ANSWER: i64 = -32000;

async fn list(request: &Request<'_>) -> Step<Value> {
    let given = |name, other: Value| request.given(name).unwrap_or(other);
    let find = request
        .any
        .other("hermes_cli.foreign_sessions_browser:list_foreign_sessions");
    let args = (
        given("source", Value::Null),
        given("offset", 0.into()),
        given("limit", 25.into()),
    );
    match find.make("", args).await {
        Ok(found) => Ok(request.ok(found)),
        Err(error) => {
            let no = "Could not read session folders on this backend";
            refusal(request, error, no).await
        }
    }
}

/// Shows one chat of another program, or writes it into the database of the profile.
async fn open(request: &Request<'_>, is_import: bool) -> Step<Value> {
    let work = async {
        let place = request.server("_profile_db");
        let place = place
            .open(
                "",
                [Plain(json!(request.params))],
                json!({"writer": is_import}),
            )
            .await?;
        let db = place.object().ok();
        let work = async {
            let store = request.server("_persistence_for");
            let store = store.open("", [&db], json!({})).await?;
            let work = async {
                let Some(db) = &db else {
                    let no = request.server("_db_unavailable_error");
                    let named = json!({"code": NO_ANSWER});
                    return no.call_named("", [&request.id], named).await;
                };
                let id = request.given("id");
                let named = json!({"persistence": store.object().ok()});
                let of = |name: &str| {
                    let name = format!("hermes_cli.foreign_sessions_browser:{name}");
                    request.any.other(&name)
                };
                let found = if is_import {
                    let profile = request.server("_response_profile_name");
                    let profile: Value = profile.call("", [request.given("profile")]).await?;
                    let take = of("import_browser_session");
                    take.make_named("", (id, db, profile), named).await?
                } else {
                    let show = of("preview_foreign_session");
                    show.make_named("", (id, db), named).await?
                };
                Ok(request.ok(found))
            };
            let work = work.await;
            store.leave(work).await
        };
        let work = work.await;
        place.leave(work).await
    };
    match work.await {
        Ok(answer) => Ok(answer),
        Err(error) => {
            let no = "Could not read this session on the backend";
            refusal(request, error, no).await
        }
    }
}

/// The answer for a wrong value or for a file that is not there. Another error goes on.
async fn refusal(request: &Request<'_>, error: HermesError, no: &str) -> Step<Value> {
    if is_a(&request.any, &error, &["builtins:ValueError"]).await? {
        return Ok(request.no(WRONG_PARAMS, error.to_string()));
    }
    if is_a(&request.any, &error, &["builtins:OSError"]).await? {
        return Ok(request.no(NO_ANSWER, no));
    }
    Err(error)
}
