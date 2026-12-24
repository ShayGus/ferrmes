//! What the agent may do with the connected apps of an account: the tools of an app, the rules of the organization and
//! those of the member, and the switch for an app in this profile.

use serde_json::{Map, Value, json};

use super::{
    super::step::{Step, is_a, new, read},
    connectors::refusal,
};
use crate::rules::{
    HermesError, Rule,
    live::Live,
    macros::inner,
    values::{Plain, Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    inner!(
        "tui_gateway.methods_connectors_account:_.connectors.tools",
        |call, rid: Plain| async { tools(rid.0, &Live::argument(call, "request")).await }
    ),
    inner!(
        "tui_gateway.methods_connectors_account:_.connectors.catalog",
        |call, rid: Plain| async { catalog(rid.0, &Live::name(call, CLIENT)).await }
    ),
    inner!(
        "tui_gateway.methods_connectors_account:_.connectors.policy.get",
        |call, rid: Plain| async {
            let any = Live::name(call, CLIENT);
            let answer = rules_of(&any).await;
            answered(rid.0, &any, answer).await
        }
    ),
    inner!(
        "tui_gateway.methods_connectors_account:_.connectors.policy.set",
        |call, rid: Plain| async {
            let request = Live::argument(call, "request");
            let answer = change(&request).await;
            answered(rid.0, &request, answer).await
        }
    ),
    inner!(
        "tui_gateway.methods_connectors_account:_policy_rule_fields",
        |call| async { fields(&Live::argument(call, "body")).await }
    ),
    inner!(
        "tui_gateway.methods_connectors_account:_contract_policy_body",
        |call| async { body(&Live::argument(call, "body")).await }
    ),
    inner!(
        "tui_gateway.methods_connectors_account:_contract_policy_effective",
        |call| async { effective(&Live::argument(call, "effective")).await }
    ),
    Rule::plain(
        "tui_gateway.methods_connectors_account:_policy_auth_error",
        &[],
        |call| {
            Some(
                json!(Tuple {
                    items: no_login(&call.get("exc")?)
                })
                .into(),
            )
        },
    ),
    Rule::plain(
        "tui_gateway.methods_connectors_account:_policy_error",
        &[],
        |call| {
            Some(
                json!(Tuple {
                    items: failed(&call.get("exc")?)
                })
                .into(),
            )
        },
    ),
    inner!(
        "tui_gateway.methods_connectors:_capture_connector_rpc_owner",
        |call, params: Plain| async { remember_owner(&Live::name(call, ORIGIN), &params.0).await }
    ),
    inner!("tui_gateway.methods_connectors:_refusals", |call| async {
        Live::name(call, "importlib:import_module")
            .make("", ["tui_gateway.connector_refusals"])
            .await
    }),
    inner!(
        "tui_gateway.methods_connectors:_desktop_page_vars",
        |call| async {
            let any = Live::name(call, ORIGIN);
            let name: Value = any
                .function("tui_gateway.server:_current_profile_name", ())
                .await?;
            // Only the page of the app asks for an account. The gateway can be on another computer, so it cannot know the
            // app from its own variables.
            let named = json!({"source": "desktop", "profile": name, "cron_session": ""});
            let set = any.other("gateway.session_context:set_session_vars");
            let tokens = set.part_of_named("", (), named).await?;
            let done = call.give::<Value>(Value::Null).await;
            any.function::<Value>("tui_gateway.server:_clear_session_context", [tokens])
                .await?;
            done.map(drop)
        }
    ),
    inner!(
        "tui_gateway.methods_connectors:_account_scope",
        |call| async {
            let request = Live::argument(call, "request");
            let home: Value = request
                .function("tui_gateway.server:_account_home", [&request])
                .await?;
            let scope = request.other("tui_gateway.server:_session_profile_runtime_scope");
            let inside = async {
                let page = request.other("tui_gateway.server:_desktop_page_vars");
                page.within("", (), async { call.give::<Value>(Value::Null).await })
                    .await
            };
            scope
                .within("", [json!({"profile_home": home})], inside)
                .await
                .map(drop)
        }
    ),
    inner!(
        "tui_gateway.methods_connectors:_install_update_hook",
        |call| async {
            let work = Live::name(call, "tools.connectors.operation:ConnectionOperation");
            if is_true(
                &work
                    .known_field("_update_hook_installed")
                    .await?
                    .unwrap_or(Value::Null),
            ) {
                return Ok(());
            }
            // `Live::set` is for objects. Python sets a field of a class in another way.
            let set = work.other("builtins:setattr");
            set.call::<()>("", (&work, "_update_hook_installed", true))
                .await?;
            let tell = work.other("tui_gateway.server:_connection_update");
            let tell = new("builtins:staticmethod", [tell], json!({}));
            set.call("", (&work, "on_change", tell)).await
        }
    ),
];

const CLIENT: &str = "tools.connectors.portal.client:PortalConnectorClient";
const ORIGIN: &str = "tui_gateway.server:_connector_rpc_origin";
const CONTRACTS: &str = "tui_gateway.contracts.connectors";
const NO_LOGIN: &str = "tools.connectors.gateway.errors:GatewayAuthError";
const FAILED: &str = "tools.connectors.gateway.errors:ToolGatewayError";

/// The code, the reason and the text of a refusal.
type Reason = (i64, &'static str, &'static str);

const NO_POLICY: Reason = (
    5034,
    "policy_unavailable",
    "Connector policy is unavailable.",
);
const WRONG_CHANGE: Reason = (
    4000,
    "invalid_policy",
    "Connector policy change is invalid.",
);
const NO_ACCESS: Reason = (
    4030,
    "org_access_denied",
    "This account cannot manage connectors for this organization.",
);
const NO_RIGHT: Reason = (
    4030,
    "forbidden_scope",
    "Connector policy cannot be changed for this member.",
);

fn no(id: &Value, (code, reason, text): Reason) -> Value {
    refusal(id, &code.into(), &reason.into(), &text.into())
}

fn no_login(error: &HermesError) -> Reason {
    let code = error.field("code").as_str().unwrap_or_default();
    match code {
        "no_access" | "ORG_ACCESS_DENIED" => NO_ACCESS,
        "forbidden" => NO_RIGHT,
        "invalid_token" | "INVALID_TOKEN" | "NO_TOKEN" => SIGN_IN,
        _ if error.field("status") == 401 => SIGN_IN,
        _ => NO_POLICY,
    }
}

const SIGN_IN: Reason = (4032, "needs_nous_auth", "Sign in to use connectors.");

fn failed(error: &HermesError) -> Reason {
    match error.field("code").as_str().unwrap_or_default() {
        "policy_changed" => (
            4090,
            "policy_conflict",
            "Connector policy changed. Refresh and try again.",
        ),
        "org_required" => (
            4090,
            "org_required",
            "Select an organization to manage connector rules.",
        ),
        "forbidden" => NO_RIGHT,
        "no_access" => NO_ACCESS,
        "invalid_connector_policy" => WRONG_CHANGE,
        "HTTP_400" if error.field("status") == 400 => WRONG_CHANGE,
        _ => NO_POLICY,
    }
}

async fn client<'a>(any: &Live<'a>) -> Step<Live<'a>> {
    let client = any.other(CLIENT).part_of("", ()).await?;
    client.call::<Value>("require_authentication", ()).await?;
    Ok(client)
}

/// The result in the form of the contract with the app.
async fn shown(any: &Live<'_>, class: &str, thing: Option<Live<'_>>) -> Step<Value> {
    let class = any.other(&format!("{CONTRACTS}:{class}"));
    let checked = class
        .part_of_named("model_validate", [thing], json!({"from_attributes": true}))
        .await?;
    let Plain(answer) = checked
        .call_named("model_dump", (), json!({"mode": "json"}))
        .await?;
    Ok(answer)
}

fn ok(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": Plain(id), "result": Plain(result)})
}

async fn tools(id: Value, request: &Live<'_>) -> Step<Value> {
    let client = client(request).await?;
    let named = json!({"client": client, "refresh": request.field::<Value>("refresh").await?});
    let read = request.other("tools.connectors.portal.tools_cache:read_tools");
    let slug: Value = request.field("slug").await?;
    let missing = [
        "tools.connectors.portal.errors:InvalidConnectorSlug",
        "tools.connectors.gateway.errors:GatewayUnavailable",
    ];
    match read.make_named("", [slug], named).await {
        Err(error) if is_a(request, &error, &missing).await? => Ok(no(
            &id,
            (4041, "connector_not_found", "Connector not found."),
        )),
        list => Ok(ok(id, shown(request, "ConnectorToolsResult", list?).await?)),
    }
}

/// All apps that a person can connect. The list for everybody has fewer details.
async fn catalog(id: Value, any: &Live<'_>) -> Step<Value> {
    let client = any.other(CLIENT).part_of("", ()).await?;
    let login: Value = any
        .function("tools.managed_tool_gateway:read_nous_access_token", ())
        .await?;
    let list = if is_true(&login) {
        "catalog"
    } else {
        "public_catalog"
    };
    let list = client.make(list, ()).await?;
    Ok(ok(id, shown(any, "ConnectorsCatalogResult", list).await?))
}

/// The answer to a request for the rules, or the refusal for its error.
async fn answered(id: Value, any: &Live<'_>, answer: Step<Value>) -> Step<Value> {
    let error = match answer {
        Ok(answer) => return Ok(ok(id, answer)),
        Err(error) => error,
    };
    let reason = if is_a(any, &error, &[NO_LOGIN]).await? {
        no_login(&error)
    } else if is_a(
        any,
        &error,
        &["tools.connectors.portal.policy:InvalidMemberPolicy"],
    )
    .await?
    {
        WRONG_CHANGE
    } else if is_a(any, &error, &[FAILED]).await? {
        failed(&error)
    } else {
        return Err(error);
    };
    Ok(no(&id, reason))
}

async fn dump(any: &Live<'_>, class: &str, named: Value) -> Step<Value> {
    let result = any
        .other(&format!("{CONTRACTS}:{class}"))
        .part_of_named("", (), named)
        .await?;
    let Plain(answer) = result
        .call_named("model_dump", (), json!({"mode": "json"}))
        .await?;
    Ok(answer)
}

async fn rules_of(any: &Live<'_>) -> Step<Value> {
    let policy = client(any).await?.part_of("policy", ()).await?;
    let all = policy.part("layers").await?;
    let mut layers = Vec::new();
    for at in 0..all.length().await? {
        let Some(layer) = all.item(at).await? else {
            continue;
        };
        let fields: Tuple<(Value, Value)> = read(&layer, &["kind", "revision"]).await?;
        let (kind, revision) = fields.items;
        let named = json!({
            "kind": kind, "revision": revision, "body": body(&layer.part("body").await?).await?,
        });
        layers.push(new(&format!("{CONTRACTS}:ConnectorPolicyLayer"), (), named));
    }
    let effective = effective(&policy.part("effective").await?).await?;
    dump(
        any,
        "ConnectorPolicyGetResult",
        json!({"layers": layers, "effective": effective}),
    )
    .await
}

/// Changes the rules of the member, or the switch of an app.
async fn change(request: &Live<'_>) -> Step<Value> {
    let change = request.part("change").await?;
    let client = client(request).await?;
    let policy = client.part_of("policy", ()).await?;
    let layers = policy.part("layers").await?;
    let mut own = None;
    for at in 0..layers.length().await? {
        if let Some(layer) = layers.item(at).await?
            && layer.field::<Value>("kind").await? == "member"
        {
            own = Some(layer);
            break;
        }
    }
    let expected: Value = request.field("expected_revision").await?;
    let (member, mut revision) = match &own {
        Some(layer) => (layer.child("body").await?, layer.field("revision").await?),
        None => (None, expected.clone()),
    };
    let mut now = policy.part("effective").await?;
    let rules = |name: &str| request.other(&format!("tools.connectors.portal.policy:{name}"));
    let has_tools = change
        .is_one_of(&["tui_gateway.contracts.connectors:ToolsChange"])
        .await?;
    let body = if has_tools {
        rules("compose_tools_write")
            .make("", (&member, &change))
            .await?
    } else {
        // The switch of an app belongs to this profile. The rules of the member are for all agents of the account, so
        // they change only when an older version of Hermes switched the app off there.
        let (app, is_on): (Value, Value) = read::<Tuple<_>>(&change, &["connector", "enabled"])
            .await?
            .items;
        let is_off =
            is_true(&is_on) && !is_true(&rules("member_allows").call("", (&member, app)).await?);
        if is_off {
            rules("compose_connector_write")
                .make("", (&member, &change))
                .await?
        } else {
            None
        }
    };
    if let Some(body) = body {
        body.put("", "expectedRevision", expected).await?;
        let result = client.part_of("set_policy", [body]).await?;
        revision = result.field("revision").await?;
        now = result.part("effective").await?;
    }
    if !has_tools {
        // After the rules: when they cannot change, the app stays off.
        let set = "tools.connectors.gateway.config:set_connector_allowed";
        let (app, is_on): (Value, Value) = read::<Tuple<_>>(&change, &["connector", "enabled"])
            .await?
            .items;
        request.function::<Value>(set, (app, is_on)).await?;
    }
    let named = json!({"revision": revision, "effective": effective(&now).await?});
    dump(request, "ConnectorPolicySetResult", named).await
}

async fn fields(body: &Live<'_>) -> Step<Map<String, Value>> {
    let mode: String = body.field("mode").await?;
    let mut fields = Map::new();
    if mode == "unrestricted" || mode == "deny-all" {
        return Ok(fields);
    }
    let name = if mode == "allow" {
        "connectors"
    } else {
        "disabled_connectors"
    };
    fields.insert(name.to_owned(), json!(body.child(name).await?));
    let all = body
        .other("builtins:list")
        .part_of("", [body.part_of("tools.items", ()).await?])
        .await?;
    let mut tools = Map::new();
    for at in 0..all.length().await? {
        let Some(pair) = all.item(at).await? else {
            continue;
        };
        if let Some(rule) = pair.item(1).await? {
            tools.insert(pair.value(0).await?, rule.field("disable").await?);
        }
    }
    fields.insert("tools".to_owned(), tools.into());
    let tags = match body.child("tags").await? {
        Some(tags) => {
            let named = json!({"enable": tags.child("enable").await?, "disable": tags.child("disable").await?});
            new(&format!("{CONTRACTS}:ConnectorPolicyTags"), (), named)
        }
        None => Value::Null,
    };
    fields.insert("tags".to_owned(), tags);
    Ok(fields)
}

/// The class of the contract for the rules with this mode.
fn class(mode: &str, start: &str, end: &str) -> Step<String> {
    let kind = match mode {
        "unrestricted" => "Unrestricted",
        "deny-all" => "DenyAll",
        "allow" => "Allow",
        "deny" => "Deny",
        _ => return Err(HermesError::new("builtins:KeyError", mode)),
    };
    Ok(format!("{CONTRACTS}:{start}{kind}{end}"))
}

async fn body(body: &Live<'_>) -> Step<Value> {
    let mode: String = body.field("mode").await?;
    let class = class(&mode, "ConnectorPolicy", "Body")?;
    let mut named = fields(body).await?;
    named.insert("mode".to_owned(), mode.into());
    Ok(new(&class, (), named))
}

async fn effective(rules: &Live<'_>) -> Step<Value> {
    let names = ["mode", "version", "revision", "issued_at_ms"];
    let all: Tuple<Vec<Value>> = read(rules, &names).await?;
    let mode = all.items[0].as_str().unwrap_or_default();
    let class = class(mode, "ConnectorPolicyEffective", "")?;
    let mut answer = fields(rules).await?;
    answer.extend(names.map(str::to_owned).into_iter().zip(all.items));
    Ok(new(&class, (), answer))
}

/// Keeps the chat that a request belongs to, for a question that the app gets later.
async fn remember_owner(origin: &Live<'_>, params: &Value) -> Step<()> {
    let owner = params
        .get("owner")
        .filter(|owner| owner["type"] == "session");
    let id = owner
        .and_then(|owner| owner["session_id"].as_str())
        .unwrap_or_default();
    let find = origin.other("tui_gateway.server:_current_session_steer_authority");
    let chat = find.part_of("", [id]).await?.item(1).await?;
    let home = match &chat {
        Some(chat) => chat.make("get", ["profile_home"]).await?,
        None => None,
    };
    origin
        .call::<Value>(
            "set",
            [Tuple {
                items: (chat, home),
            }],
        )
        .await
        .map(drop)
}
