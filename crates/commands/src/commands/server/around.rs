//! The functions that the decorators of Hermes put around the requests of a terminal: they open the profile, find the
//! chat, and make an answer of an error.
//!
//! The table of the requests in the store says which function is in which other one, and with which values. A function
//! gets them as its first arguments.

use serde_json::{Map, Value, json};

use super::super::{
    loose::to_text,
    step::{Step, except, is_a},
};
use crate::{
    python::{str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        values::{Plain, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.methods_complete:_catch.<locals>.deco.<locals>.handler",
        |call| {
            let around = Around::of(&call, "body")?;
            let answer = around.inside(json!([])).await;
            around.or_no(answer, call.get("fail_code")?)
        }
    ),
    function!(
        "tui_gateway.methods_config:_projects_handler.<locals>.deco.<locals>.handler",
        |call| {
            let around = Around::of(&call, "fn")?;
            let answer = around.inside(json!([])).await;
            around.or_no(answer, NO_PROJECTS)
        }
    ),
    function!(
        "tui_gateway.methods_projects:_projects_method.<locals>.decorator.<locals>.handler",
        |call| { with_projects(&Around::of(&call, "fn")?).await }
    ),
    function!(
        "tui_gateway.methods_connectors:_connector_guard.<locals>.handler",
        |call| { of_connectors(&Around::of(&call, "fn")?).await }
    ),
    function!(
        "tui_gateway.methods_connectors_account:_account_method.<locals>.decorate.<locals>.handler",
        |call| { of_account(&Around::of(&call, "fn")?).await }
    ),
    function!(
        "tui_gateway.methods_session:_session_arg.<locals>.deco.<locals>.handler",
        |call| {
            let around = Around::of(&call, "fn")?;
            let find = around.cell("resolve");
            with_chat(&around, &find).await
        }
    ),
    function!("tui_gateway.methods_session:<lambda>:30", |call| {
        let params = Live::argument(&call, "params");
        let find = params.other("tui_gateway.server:_sess_nowait");
        find.make("", (&params, params.given("rid"))).await
    }),
    function!(
        "tui_gateway.methods_session:_pet_method.<locals>.deco.<locals>.handler",
        |call| {
            let around = Around::of(&call, "fn")?;
            of_pet(&around, call.get("name")?, call.get("slug")?).await
        }
    ),
    function!("tui_gateway.methods_session:<lambda>:1552", |call| {
        let Plain(params) = call.get("params")?;
        let slug = text(params.as_object()?, "slug");
        Step::Ok(json!({"ok": false, "slug": slug}))
    }),
    function!(
        "tui_gateway.methods_tools:_profile_scoped_rpc.<locals>.deco.<locals>.handler",
        |call| {
            let around = Around::of(&call, "body")?;
            let rules = Rules {
                code: call.get("fail_code")?,
                before: call.get("prefix")?,
                has_profile: call.get("scoped")?,
                has_chat: call.get("live_session")?,
                hides_wrong_profile: call.get("catch_resolve")?,
            };
            of_profile(&around, &rules).await
        }
    ),
    function!("tui_gateway.methods_tools:<lambda>:105", |call| {
        let value: Value = call.get("v")?;
        Step::Ok(is_true(&value) && !strip(&to_text(&value)).is_empty())
    }),
    function!("tui_gateway.methods_tools:<lambda>:106", |call| {
        let value: Value = call.get("v")?;
        Step::Ok(!value.is_null() && !to_text(&value).is_empty())
    }),
    function!("tui_gateway.methods_tools:<lambda>:274", |call| {
        toolsets(&Live::argument(&call, "params"), true).await
    }),
    function!("tui_gateway.methods_tools:<lambda>:275", |call| {
        toolsets(&Live::argument(&call, "params"), false).await
    }),
    function!("tui_gateway.methods_tools:<lambda>:282", |call| {
        let id: Value = call.get("rid")?;
        let result = in_table(&Live::argument(&call, "params")).await;
        result.map(|result| json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }),
    function!(
        "tui_gateway.methods_onboarding:register.<locals>.<lambda>:386",
        |call| {
            let ended = Live::argument(&call, "ended");
            let tell = ended.other("tui_gateway.server:_broadcast_global_event");
            tell.make("", ("onboarding.ended", &ended)).await
        }
    ),
];

const NO_PROJECTS: i64 = 5061;

/// A function around another one.
struct Around<'a> {
    inside: Live<'a>,
    id: Value,
    params: Map<String, Value>,
}

impl<'a> Around<'a> {
    /// `name` is the name that the decorator gives to the function inside.
    fn of(call: &'a Call, name: &str) -> Option<Self> {
        let Plain(Value::Object(params)) = call.get("params")? else {
            return None;
        };
        Some(Self {
            inside: Live::argument(call, name),
            id: call.get("rid")?,
            params,
        })
    }

    /// A value that the decorator got.
    fn cell(&self, name: &str) -> Live<'a> {
        self.inside.given(name)
    }

    fn server(&self, name: &str) -> Live<'a> {
        self.inside.other(&format!("tui_gateway.server:{name}"))
    }

    /// Calls the function inside, with more arguments after the request.
    async fn inside(&self, more: Value) -> Step<Value> {
        let mut args = vec![json!(self.cell("rid")), json!(self.cell("params"))];
        args.extend(more.as_array().into_iter().flatten().cloned());
        Ok(json!(self.inside.make("", args).await?))
    }

    fn no(&self, code: i64, text: impl Into<Value>) -> Value {
        let error = json!({"code": code, "message": text.into()});
        json!({"jsonrpc": "2.0", "id": self.id, "error": error})
    }

    /// An error becomes an answer with this code. A cancel goes on.
    fn or_no(&self, answer: Step<Value>, code: i64) -> Step<Value> {
        let answer = except(answer)?;
        Ok(answer.unwrap_or_else(|error| self.no(code, error.to_string())))
    }
}

/// The text of a field without the space around it, as `str(params.get(name) or "").strip()`.
fn text(params: &Map<String, Value>, name: &str) -> String {
    match params.get(name).filter(|value| is_true(value)) {
        Some(value) => strip(&str_of(value)).to_owned(),
        None => String::new(),
    }
}

/// Opens the database with the projects for the time of the request.
async fn with_projects(around: &Around<'_>) -> Step<Value> {
    const NO_PROJECT: i64 = 5062;
    const WRONG: i64 = 5063;

    let work = async {
        let projects = "hermes_cli.projects_db";
        let load = around.inside.other("importlib:import_module");
        let projects = load.part_of("", [projects]).await?;
        let place = projects.open("connect_closing", (), json!({})).await?;
        let work = async {
            let args = json!([projects, place.object()?]);
            around.inside(args).await
        };
        let work = work.await;
        place.leave(work).await
    };
    let error = match except(work.await)? {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    if error.is("tui_gateway.methods_projects:_NoProject") {
        return Ok(around.no(NO_PROJECT, "no such project"));
    }
    let is_wrong = is_a(&around.inside, &error, &["builtins:ValueError"]).await?;
    let code = if is_wrong { WRONG } else { NO_PROJECTS };
    Ok(around.no(code, error.to_string()))
}

const NO_PROFILE: &str = "tui_gateway.server:ProfileUnavailableError";
const NO_LOGIN: &str = "tools.connectors.gateway.errors:GatewayAuthError";

/// A request for the connected apps. The person sees a fixed text for an error, never what the website said.
async fn of_connectors(around: &Around<'_>) -> Step<Value> {
    let error = match except(around.inside(json!([])).await)? {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    if is_a(&around.inside, &error, &[NO_PROFILE]).await? {
        return Err(error);
    }
    if is_a(&around.inside, &error, &[NO_LOGIN]).await? {
        return without_login(around, &error).await;
    }
    let failed = around
        .inside
        .other("tui_gateway.connector_refusals:REQUEST_FAILED");
    let failed: Vec<Value> = around.inside.function("builtins:list", [failed]).await?;
    let mut args = vec![around.id.clone()];
    args.extend(failed);
    around.server("_connector_rpc_error").call("", args).await
}

async fn without_login(around: &Around<'_>, error: &HermesError) -> Step<Value> {
    let no = around.server("_connector_auth_error");
    no.call("", (&around.id, error)).await
}

/// A request of the page with the connected apps, which belongs to no chat.
async fn of_account(around: &Around<'_>) -> Step<Value> {
    const WRONG: i64 = 4000;
    const NO_ORGANIZATION: i64 = 4090;
    const NOT_THERE: i64 = 5034;

    let no = async |code: i64, reason: Live<'_>, text: Live<'_>| {
        let no = around.server("_connector_rpc_error");
        no.call::<Value>("", (&around.id, code, reason, text)).await
    };
    let gate = async |name: &str| {
        let closed: Value = around.server(name).call("", [&around.id]).await?;
        Step::Ok(Some(closed).filter(is_true))
    };
    let work = async {
        if let Some(closed) = gate("_account_gate_closed").await? {
            return Ok(closed);
        }
        let model = around.inside.given_or_none("params_model");
        let params = around.cell("params");
        let request = match model {
            Some(model) => match except(model.part_of("model_validate", [&params]).await)? {
                Ok(request) => request,
                Err(error) => {
                    let wrong = ["pydantic_core._pydantic_core:ValidationError"];
                    if !is_a(&around.inside, &error, &wrong).await? {
                        return Err(error);
                    }
                    let (reason, text) = (around.cell("invalid_reason"), around.cell("invalid"));
                    return no(WRONG, reason, text).await;
                }
            },
            None => params,
        };
        // A person without an account gets one only from a request that changes something.
        if around.cell("creates_guest").field("").await?
            && let Some(problem) = gate("_account_identity_error").await?
        {
            return Ok(problem);
        }
        let answer = around.inside.make("", (&around.id, request)).await;
        let error = match except(answer)? {
            Ok(answer) => return Ok(json!(answer)),
            Err(error) => error,
        };
        if is_a(&around.inside, &error, &[NO_LOGIN]).await? {
            return without_login(around, &error).await;
        }
        if *error.field("code") == "org_required" {
            let reasons = "tui_gateway.contracts.connectors:ConnectorErrorReason.org_required";
            let text = "Select an organization to manage connector rules.";
            let args = (
                &around.id,
                NO_ORGANIZATION,
                around.inside.other(reasons),
                text,
            );
            let no = around.server("_connector_rpc_error");
            return no.call("", args).await;
        }
        let (reason, text) = (
            around.cell("unavailable"),
            around.cell("unavailable_message"),
        );
        no(NOT_THERE, reason, text).await
    };
    let page = around.server("_desktop_page_vars");
    page.within("", (), work).await
}

/// Gives the function inside the chat of the request, or answers that there is none.
async fn with_chat(around: &Around<'_>, find: &Live<'_>) -> Step<Value> {
    let found = find
        .part_of("", (around.cell("params"), around.cell("rid")))
        .await?;
    match found.item(1).await? {
        Some(error) if error.is_true().await? => Ok(json!(error)),
        _ => around.inside(json!([found.item(0).await?])).await,
    }
}

/// A pet is only for fun, so an error in it does not become an error on the screen if the request has another answer.
async fn of_pet(around: &Around<'_>, name: String, has_slug: bool) -> Step<Value> {
    let work = async {
        if !has_slug {
            return around.inside(json!([])).await;
        }
        let slug = text(&around.params, "slug");
        if slug.is_empty() {
            return Ok(around.no(4004, "missing slug"));
        }
        around.inside(json!([slug])).await
    };
    let error = match except(work.await)? {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    tracing::debug!("{name} failed: {error}");
    let Some(other) = around.inside.given_or_none("fail_open") else {
        return Ok(around.no(5031, format!("{name} failed: {error}")));
    };
    let can_run: bool = other.function("builtins:callable", [&other]).await?;
    let other = if can_run {
        other.make("", [around.cell("params")]).await?
    } else {
        Some(other)
    };
    Ok(json!({"jsonrpc": "2.0", "id": around.id, "result": other}))
}

/// What `_profile_scoped_rpc` of Hermes does for one request.
#[expect(
    clippy::struct_excessive_bools,
    reason = "these are the options of the decorator"
)]
struct Rules {
    /// The number in the answer for an error.
    code: i64,
    /// The first words of the text in that answer.
    before: String,
    has_profile: bool,
    has_chat: bool,
    /// An error of the search for the profile gets the same answer. Without it, the error goes on.
    hides_wrong_profile: bool,
}

/// A request with its fields, its chat and its profile.
///
/// The settings and the keys of the profile count until its end. So a test of a server for tools uses the login of this
/// profile, and not the one of the profile that the gateway began with.
async fn of_profile(around: &Around<'_>, rules: &Rules) -> Step<Value> {
    let needs = around.cell("required");
    for place in 0..needs.length().await? {
        let need = needs.item(place).await?;
        let need = need.ok_or_else(|| HermesError::new("builtins:TypeError", "no field"))?;
        let name: String = need.value(0).await?;
        let value = around.params.get(&name).cloned().unwrap_or_default();
        let is_there = need.item(1).await?;
        let is_there = match is_there {
            Some(check) => check.call::<Value>("", [Plain(value)]).await?,
            None => Value::Null,
        };
        if !is_true(&is_there) {
            return Ok(around.no(4063, format!("{name} required")));
        }
    }
    let mut more = json!([]);
    if rules.has_chat {
        let find = around.server("_sess");
        let args = (around.cell("params"), around.cell("rid"));
        let found = find.part_of("", args).await?;
        if let Some(error) = found.item(1).await?
            && error.is_true().await?
        {
            return Ok(json!(error));
        }
        more = json!([found.item(0).await?]);
    }
    let answer = if rules.has_profile {
        let profile = text(&around.params, "profile");
        let home = async {
            let find = around.server("_profile_home");
            match find.make("", [&profile]).await? {
                Some(home) => home.function("builtins:str", [&home]).await,
                None => Ok(Value::Null),
            }
        };
        let home = match except(home.await)? {
            Ok(home) => home,
            Err(error) if is_a(&around.inside, &error, &[NO_PROFILE]).await? => {
                return Ok(around.no(4064, format!("profile '{profile}' not found")));
            }
            Err(error) if rules.hides_wrong_profile => {
                return Ok(around.no(rules.code, error.to_string()));
            }
            Err(error) => return Err(error),
        };
        let place = around.server("_session_profile_runtime_scope");
        let work = around.inside(more);
        place
            .within("", [json!({"profile_home": home})], work)
            .await
    } else {
        around.inside(more).await
    };
    match except(answer)? {
        Ok(answer) => Ok(answer),
        Err(error) => {
            // The caller of all requests has its own answers for these two.
            let known = [NO_PROFILE, "tui_gateway.session_lifecycle:SessionNotOwned"];
            if is_a(&around.inside, &error, &known).await? {
                return Err(error);
            }
            Ok(around.no(rules.code, format!("{}{error}", rules.before)))
        }
    }
}

/// The answer of a request that has only one step. The table has the number for an error and the step.
async fn in_table<'a>(params: &Live<'a>) -> Step<Option<Live<'a>>> {
    let table = params.other("tui_gateway.server:_SIMPLE_RPCS");
    let row = table.part_of("get", [params.given("_n")]).await?;
    let work = row.part_of("__getitem__", [1]).await?;
    work.make("", [params]).await
}

async fn toolsets(params: &Live<'_>, has_tools: bool) -> Step<Value> {
    let rows = params.other("tui_gateway.server:_toolset_rows");
    let rows = rows
        .make_named("", [params], json!({"with_tools": has_tools}))
        .await?;
    Ok(json!({"toolsets": rows}))
}
