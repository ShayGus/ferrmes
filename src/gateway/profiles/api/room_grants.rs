//! The members of a room that live on another computer. The gateway of the room asks for a grant for one member, and
//! then it may do only the work of this member here.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{
    results::fields,
    run_state::room_scope,
    sessions::{body, gate},
};
use crate::gateway::{
    profiles::http::{Halt, Made, ask, finish, is_a, later, or_python, part_of, tell, text_of},
    python::{is_true, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Truth, Tuple},
    },
};

/// The room and its member, as the gateway of the room names them.
const IDENTITY: [&str; 5] = [
    "room_id",
    "home_install_id",
    "authority_gateway_id",
    "authority_epoch",
    "member_id",
];
/// A grant that was good, but the room must ask for a new one.
const RENEW: &str = "gateway.platforms.api_server_room_grants:RoomGrantReauthorizationRequired";
const LONGEST: &str = "gateway.hosted_room_peer:MAX_DISPATCH_GRANT_TTL_SECONDS";
const HOUR: f64 = 60.0 * 60.0;
const DAY: f64 = 24.0 * HOUR;

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server_room_grants:_json_error",
        &[],
        |call| {
            let message: Value = call.get("message")?;
            let status: u16 = call.get("status")?;
            Some(error_by(&maker(), status, &message, call.get("error_kwargs")?).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_room_grants:_require_unchanged_execution_policy",
        &[],
        |call| {
            let Plain(claims) = call.get("claims")?;
            let Plain(policy) = call.get("execution_policy")?;
            Some(Answer::result(
                same_policy(&claims, &policy).map(|()| Value::Null),
            ))
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_room_grant_error_response",
        &[],
        |call| {
            Box::pin(async move {
                let find = json!([Object::argument("exc"), Object::name(RENEW)]);
                let is_old = ask(&call, "builtins:isinstance", find).await;
                Some(Answer::result(
                    is_old.map(|is_old| wrong_grant(&maker(), is_old)),
                ))
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_room_grants:_hard_expiry",
        &[],
        |call| {
            let Plain(claims) = call.get("claims")?;
            Some(Answer::result(last_end(&claims)))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_room_grants:_room_identity",
        &[],
        |call| {
            let Plain(source) = call.get("source")?;
            let as_types: bool = call.get("coerce")?;
            let identity = identity(&source, as_types);
            Some(Answer::result(identity.map(Value::Object)))
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:request_target_profile",
        &[],
        |call| Box::pin(async move { Some(Answer::result(profile(&call, &variable()).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_local_target",
        &[],
        |call| {
            Box::pin(async move {
                let Plain(claims) = call.get("claims")?;
                let claims = Some(&claims).filter(|claims| !claims.is_null());
                let place = target(&call, claims, &variable()).await;
                Some(Answer::result(place.map(|items| json!(Tuple { items }))))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_local_room_catalog",
        &[],
        |call| {
            Box::pin(async move {
                let (profile, install): (String, String) =
                    (call.get("profile")?, call.get("installation_id")?);
                let both = catalog(&call, &profile, &install).await;
                Some(Answer::result(both.map(|items| json!(Tuple { items }))))
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_room_grants:_http_routes",
        &[],
        |_| {
            let own = Object::argument("self");
            let route = |method: &str, path: &str, work: Value| {
                let path = format!("/v1/room-members/{path}");
                json!(Tuple {
                    items: (method, path, work)
                })
            };
            let close = "gateway.platforms.api_server_room_grants:_run_close_route";
            let work = |name| part_of(&own, name);
            Some(Answer::from(json!([
                route(
                    "POST",
                    "invitations",
                    work("_handle_room_member_invitation")
                ),
                route(
                    "GET",
                    "capabilities",
                    work("_handle_room_member_capabilities")
                ),
                route(
                    "POST",
                    "grants/refresh",
                    work("_handle_room_member_grant_refresh")
                ),
                route(
                    "POST",
                    "grants/revoke",
                    work("_handle_room_member_grant_revoke")
                ),
                route(
                    "POST",
                    "runs/close",
                    json!(Made::by(close, [&own], json!({})))
                ),
            ])))
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._room_grant_token` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_room_grant_token",
        &[],
        |call| {
            Box::pin(async move {
                let name = json!(["Authorization"]);
                let header: Result<Value, _> = tell(&call, "request", "headers.get", name).await;
                Some(Answer::result(header.map(|header| token(&header))))
            })
        },
    ),
    // `gateway.platforms.api_server:APIServerAdapter._room_grant_secret` of Hermes is only a call of this one.
    Rule::plain(
        "gateway.platforms.api_server_room_grants:_room_grant_secret",
        &[],
        |_| {
            let secret = "gateway.hosted_room_peer:gateway_room_grant_secret";
            Answer::of(&Made::by(secret, json!([]), json!({})))
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_decode_request_grant",
        &[],
        |call| {
            Box::pin(async move {
                let right: String = call.get("permission")?;
                Some(Answer::result(signed(&call, &right).await))
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_room_grants:_room_store",
        &[],
        |_| Some(store().into()),
    ),
    // `gateway.platforms.api_server:APIServerAdapter._room_grant_claims` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_room_grant_claims",
        &[],
        |call| {
            Box::pin(async move {
                let right: String = call.get("permission")?;
                Some(Answer::result(current(&call, &right).await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:room_run_claims",
        &[],
        |call| {
            Box::pin(async move {
                let right: String = call.get("permission")?;
                let own = Object::name("gateway.platforms.api_server:_api_request_profile").into();
                let claims = async {
                    let claims = claims(&call, &right).await?;
                    target(&call, Some(&claims), &own).await?;
                    Ok::<_, HermesError>(claims)
                };
                Some(Answer::result(claims.await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_handle_room_member_invitation",
        &[],
        |call| Box::pin(async move { finish(invite(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_issue_invitation",
        &[],
        |call| {
            Box::pin(async move {
                let Plain(body) = call.get("body")?;
                let profile: String = call.get("profile")?;
                let invitation = invitation(&call, &body, &profile).await;
                Some(Answer::result(invitation.map(Value::Object)))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_handle_room_member_capabilities",
        &[],
        |call| {
            Box::pin(async move {
                let can = capabilities(&call).await;
                Some(can.unwrap_or_else(|error| no(&error, &maker())).into())
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_handle_room_member_grant_refresh",
        &[LONGEST],
        |call| Box::pin(async move { finish(refresh(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_handle_room_member_grant_revoke",
        &[],
        |call| Box::pin(async move { finish(revoke(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_room_grants:_handle_room_member_run_close",
        &[],
        |call| Box::pin(async move { finish(close(&call).await) }),
    ),
];

/// What makes the body of a refusal. Hermes gives it to each of these functions.
fn maker() -> Value {
    Object::argument("_openai_error").into()
}

/// The profile in the address of the request, as a variable of Python.
fn variable() -> Value {
    Object::argument("_api_request_profile").into()
}

/// A refusal. Python makes its body, because it also hides the secrets in the message.
pub(super) fn error_by(maker: &Value, status: u16, message: &Value, named: Value) -> Value {
    let body = Made::by("operator:call", json!([maker, message]), named);
    json!(Made::by(
        "aiohttp.web:json_response",
        [body],
        json!({"status": status}),
    ))
}

/// The room can ask for a new grant only when the old one was good.
fn wrong_grant(maker: &Value, is_old: bool) -> Value {
    let (message, code, status) = if is_old {
        let text = "Room authorization needs to be renewed.";
        (text, "room_reauthorization_required", 403)
    } else {
        let text = "Room authorization is invalid or expired.";
        (text, "invalid_room_grant", 401)
    };
    let named = json!({"err_type": "gateway_auth_error", "code": code});
    error_by(maker, status, &message.into(), named)
}

fn no(error: &HermesError, maker: &Value) -> Value {
    wrong_grant(maker, error.is(RENEW))
}

fn answer(status: u16, body: Value) -> Value {
    json!(Made::by(
        "aiohttp.web:json_response",
        [body],
        json!({"status": status})
    ))
}

fn wrong(text: &str) -> HermesError {
    HermesError::new("builtins:ValueError", text)
}

fn no_field(name: &str) -> HermesError {
    HermesError::new("builtins:KeyError", name)
}

/// The secret in the header. It is empty when the client shows another kind of key.
fn token(header: &Value) -> String {
    let header = if is_true(header) {
        str_of(header)
    } else {
        String::new()
    };
    match header.split_once(' ') {
        Some((kind, token)) if kind.to_lowercase() == "hermesroom" => strip(token).to_owned(),
        _ => String::new(),
    }
}

/// A member works with the rights that the room knows. After a change, the room must ask again.
fn same_policy(claims: &Value, policy: &Value) -> Result<(), HermesError> {
    let sum = |of: &Value, name| {
        let sum = of.get(name).filter(|sum| is_true(sum));
        sum.map_or_else(String::new, str_of)
    };
    if sum(policy, "policy_digest") == sum(claims, "execution_policy_digest") {
        Ok(())
    } else {
        Err(HermesError::new(RENEW, "room execution policy changed"))
    }
}

/// The time when nobody can renew the grant again.
fn last_end(claims: &Value) -> Result<f64, HermesError> {
    let end = claims
        .get("expires_at")
        .ok_or_else(|| no_field("expires_at"))?;
    let end = claims.get("status_expires_at").unwrap_or(end);
    end.as_f64()
        .ok_or_else(|| HermesError::new("builtins:TypeError", "the end is not a number"))
}

/// The room and its member. `as_types` is for values that nobody has checked.
fn identity(source: &Value, as_types: bool) -> Result<Map<String, Value>, HermesError> {
    let read = |name: &str| {
        let value = source.get(name).ok_or_else(|| no_field(name))?;
        let class = if name == "authority_epoch" {
            "builtins:int"
        } else {
            "builtins:str"
        };
        let value = if as_types {
            json!(Made::by(class, [PlainRef(value)], json!({})))
        } else {
            json!(PlainRef(value))
        };
        Ok((name.to_owned(), value))
    };
    IDENTITY.into_iter().map(read).collect()
}

/// `float(value)` of Python.
async fn number(call: &Call, value: Option<&Value>, or: f64) -> Result<f64, HermesError> {
    let Some(value) = value else {
        return Ok(or);
    };
    if let Some(number) = value.as_f64() {
        return Ok(number);
    }
    let number = Made::by("builtins:float", [PlainRef(value)], json!({}));
    // As a text, because it can be `nan` or `inf`, and JSON does not have them.
    let text: String = ask(call, "builtins:repr", json!([number])).await?;
    text.parse()
        .map_err(|_| wrong("could not convert string to float"))
}

/// The profile that this request is for: the one in the address, or the own one of the listener.
pub(super) async fn profile(call: &Call, variable: &Value) -> Result<String, HermesError> {
    let given: Option<String> =
        ask(call, "operator:call", json!([part_of(variable, "get")])).await?;
    if let Some(given) = given.filter(|name| !name.is_empty()) {
        return Ok(given);
    }
    let home = Made::by("hermes_constants:get_hermes_home", json!([]), json!({}));
    let name = "gateway.session_authorities:served_profile_name";
    ask(call, name, json!([home])).await
}

pub(super) async fn own_install(call: &Call) -> Result<String, HermesError> {
    let install = "gateway.hosted_rooms:local_authority_gateway_id";
    ask(call, install, json!([])).await
}

/// The profile and the installation. A grant must be for both.
async fn target(
    call: &Call,
    claims: Option<&Value>,
    variable: &Value,
) -> Result<[String; 2], HermesError> {
    let place = [profile(call, variable).await?, own_install(call).await?];
    if let Some(claims) = claims {
        for (name, own) in ["target_profile", "target_install_id"].iter().zip(&place) {
            if claims.get(name).ok_or_else(|| no_field(name))? != own {
                return Err(wrong("room grant target does not match this profile"));
            }
        }
    }
    Ok(place)
}

/// What a member of a room may do in this profile now.
async fn policy(call: &Call, profile: &str) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let policy = "gateway.hosted_room_execution_policy:execution_policy_mapping";
    let policy = Live::name(call, policy);
    let policy = policy.call_named("", (), json!({"target_profile": profile}));
    own.within("_profile_scope", [profile], policy).await
}

/// What a member of a room may do here, and what this gateway can do.
async fn catalog(call: &Call, profile: &str, install: &str) -> Result<[Value; 2], HermesError> {
    let policy = policy(call, profile).await?;
    let version = Object::name("gateway.hosted_room_peer:PROTOCOL_VERSION");
    let named = json!({
        "installation_id": install, "protocol_versions": Tuple { items: [version] },
        "link_modes": Tuple { items: ["direct"] }, "persistent_process": true, "text": true, "attachments": false,
        "target_profile": profile, "execution_policy": policy,
    });
    let catalog = Live::name(call, "gateway.hosted_room_peer:catalog_mapping");
    let catalog = catalog.call_named("", json!([]), named).await?;
    Ok([policy, catalog])
}

/// The same through Python.
pub(super) async fn own_catalog(
    call: &Call,
    profile: &str,
    install: &str,
) -> Result<[Value; 2], HermesError> {
    let catalog = "gateway.platforms.api_server_room_grants:_local_room_catalog";
    let own = Object::argument("self");
    let both: Tuple<[Value; 2]> = ask(call, catalog, json!([own, profile, install])).await?;
    Ok(both.items)
}

/// The secret of this gateway. It stays in Python.
pub(super) fn secret() -> Value {
    let own = Object::argument("self");
    later(own, "_room_grant_secret", json!([]), json!({}))
}

/// Checks the signature, the time and the right. A grant that was taken back is still good here.
async fn signed(call: &Call, right: &str) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let request = json!([Object::argument("request")]);
    let token: Value = own.call("_room_grant_token", request).await?;
    if !is_true(&token) {
        return Err(wrong("room grant is missing"));
    }
    let read = Live::name(call, "gateway.hosted_room_peer:decode_room_grant");
    let args = json!([secret(), token]);
    let Plain(claims) = read
        .call_named("", args, json!({"permission": right}))
        .await?;
    Ok(claims)
}

/// A new handle on the storage of the profile. The rooms of all profiles are at its place `shared`.
fn store() -> Value {
    let scope = Made::by("persistence_assembly:profile_scope", json!([]), json!({}));
    json!(Made::by(
        "persistence_assembly:open_persistence",
        [scope],
        json!({})
    ))
}

/// The storage with the rooms of all profiles.
struct Rooms<'a> {
    call: &'a Call,
    store: Live<'a>,
}

impl<'a> Rooms<'a> {
    async fn work<T>(
        call: &'a Call,
        work: impl AsyncFnOnce(&Self) -> Result<T, HermesError>,
    ) -> Result<T, HermesError> {
        let store = Live::name(call, "persistence_assembly:open_persistence");
        let scope = Made::by("persistence_assembly:profile_scope", json!([]), json!({}));
        let scope = store.open("", [scope], json!({})).await?;
        let store = scope.object()?;
        let done = work(&Self { call, store }).await;
        scope.leave(done).await
    }

    /// Calls a function of `gateway/hosted_rooms.py`.
    async fn ask(&self, function: &str, named: &Value) -> Result<bool, HermesError> {
        let function = Live::name(self.call, &format!("gateway.hosted_rooms:{function}"));
        let mut named = named.clone();
        named["placement"] = "shared".into();
        let Truth(is_so) = function.call_named("", [&self.store], named).await?;
        Ok(is_so)
    }
}

/// The same check, and the room must not have taken the grant back.
async fn current(call: &Call, right: &str) -> Result<Value, HermesError> {
    let claims = signed(call, right).await?;
    let named = json!({"claims": PlainRef(&claims)});
    let check = async |rooms: &Rooms<'_>| {
        if rooms.ask("room_grant_is_revoked", &named).await? {
            return Err(HermesError::new(RENEW, "room grant is revoked"));
        }
        if !rooms.ask("peer_room_grant_is_current", &named).await? {
            return Err(HermesError::new(RENEW, "room grant is no longer current"));
        }
        Ok(())
    };
    Rooms::work(call, check).await?;
    Ok(claims)
}

/// The same through Python.
async fn claims(call: &Call, right: &str) -> Result<Value, HermesError> {
    let own = Live::argument(call, "self");
    let request = json!([Object::argument("request")]);
    let named = json!({"permission": right});
    let Plain(claims) = own.call_named("_room_grant_claims", request, named).await?;
    Ok(claims)
}

/// The classes of the errors of a storage.
fn store_errors() -> [Object; 3] {
    [
        "sqlite3:Error",
        "builtins:OSError",
        "persistence:STORE_FAILURES",
    ]
    .map(Object::name)
}

/// The gateway of a room asks for a grant for a new member. Only a client with the key of this gateway can do it.
async fn invite(call: &Call) -> Result<Value, Halt> {
    let request = json!([Object::argument("request")]);
    let refusal: Value = tell(call, "self", "_check_auth", request).await?;
    if !refusal.is_null() {
        return Ok(refusal);
    }
    let body = body(call).await?;
    let given = fields(body.clone());
    let other = ["grant_id", "ttl_seconds", "status_ttl_seconds"];
    let is_known = |name: &String| IDENTITY.contains(&&**name) || other.contains(&&**name);
    let refuse = |message: &str| {
        let named = json!({"code": "invalid_room_invitation"});
        error_by(&maker(), 400, &message.into(), named)
    };
    if !given.keys().all(is_known) || !IDENTITY.iter().all(|name| given.contains_key(*name)) {
        return Ok(refuse(
            "Invitation is missing required room authority fields.",
        ));
    }
    let made = async {
        let [profile, _] = target(call, None, &variable()).await?;
        invitation(call, &body, &profile).await
    };
    match made.await {
        Ok(more) => {
            let mut body = fields(json!({"object": "hermes.room_member.invitation"}));
            body.extend(more);
            Ok(answer(201, body.into()))
        }
        Err(error) => {
            let [database, system, storage] = store_errors();
            let others =
                ["RuntimeError", "TypeError", "ValueError"].map(|name| format!("builtins:{name}"));
            let [run, kind, value] = others.map(|name| Object::name(&name));
            let known = Tuple {
                items: [system, run, database, storage, kind, value],
            };
            if is_a(call, &error, known).await {
                Ok(refuse(&text_of(call, &error).await))
            } else {
                Err(error.into())
            }
        }
    }
}

/// Makes a grant for one member, and keeps its place in the storage.
async fn invitation(
    call: &Call,
    body: &Value,
    profile: &str,
) -> Result<Map<String, Value>, HermesError> {
    let install = own_install(call).await?;
    let time = number(call, body.get("ttl_seconds"), HOUR).await?;
    if !(60.0..=DAY).contains(&time) {
        return Err(wrong("ttl_seconds must be between 60 and 86400"));
    }
    let longest = number(call, body.get("status_ttl_seconds"), time).await?;
    if !(time..=30.0 * DAY).contains(&longest) {
        let text = "status_ttl_seconds must be at least ttl_seconds and no more than 2592000";
        return Err(wrong(text));
    }
    let [policy, catalog] = own_catalog(call, profile, &install).await?;
    let id = match body.get("grant_id").filter(|id| is_true(id)) {
        Some(id) => str_of(id),
        None => format!("grant-{}", Uuid::new_v4().simple()),
    };
    let now: f64 = ask(call, "time:time", json!([])).await?;
    let mut named = identity(body, true)?;
    named.extend(fields(json!({
        "grant_id": id, "target_install_id": install, "target_profile": profile,
        "execution_policy_digest": policy.get("policy_digest"), "issued_at": now, "ttl_seconds": time,
        "status_ttl_seconds": longest,
    })));
    let token = issue(call, named).await?;
    let read = Live::name(call, "gateway.hosted_room_peer:decode_room_grant");
    let args = json!([secret(), token]);
    let Plain(claims) = read
        .call_named("", args, json!({"permission": "status"}))
        .await?;
    let named = json!({"claims": PlainRef(&claims), "expires_at": last_end(&claims)?});
    let reserve = async |rooms: &Rooms<'_>| rooms.ask("reserve_peer_room", &named).await;
    Rooms::work(call, reserve).await?;
    let end = claims
        .get("expires_at")
        .ok_or_else(|| no_field("expires_at"))?;
    Ok(fields(json!({
        "grant": token, "target_profile": profile, "catalog": catalog, "expires_at": end.as_f64(),
        "status_expires_at": last_end(&claims)?,
    })))
}

async fn issue(call: &Call, named: Map<String, Value>) -> Result<String, HermesError> {
    let issue = Live::name(call, "gateway.hosted_room_peer:issue_room_grant");
    issue.call_named("", json!([secret()]), named.into()).await
}

async fn capabilities(call: &Call) -> Result<Value, HermesError> {
    let claims = claims(call, "status").await?;
    let [profile, install] = target(call, Some(&claims), &variable()).await?;
    let [_, catalog] = own_catalog(call, &profile, &install).await?;
    let mut body = fields(json!({"object": "hermes.room_member.capabilities"}));
    body.extend(identity(&claims, false)?);
    body.extend(fields(
        json!({"target_profile": profile, "catalog": catalog}),
    ));
    Ok(answer(200, body.into()))
}

/// The room gets a new grant in place of one that ends soon. It does not need the key of this gateway.
async fn refresh(call: &Call) -> Result<Value, Halt> {
    let body = body(call).await?;
    if fields(body.clone())
        .keys()
        .any(|name| name != "ttl_seconds")
    {
        let text = "Grant refresh accepts only ttl_seconds.".into();
        let named = json!({"code": "invalid_room_grant_refresh"});
        return Ok(error_by(&maker(), 400, &text, named));
    }
    let renewed = renewed(call, body.get("ttl_seconds")).await;
    Ok(renewed.unwrap_or_else(|error| no(&error, &maker())))
}

async fn renewed(call: &Call, wished: Option<&Value>) -> Result<Value, HermesError> {
    // Who may only read must not get the right to start work.
    let claims = claims(call, "dispatch").await?;
    let [profile, install] = target(call, Some(&claims), &variable()).await?;
    let now: f64 = ask(call, "time:time", json!([])).await?;
    let last_end = last_end(&claims)?;
    let rest = last_end - now;
    let longest = call.need(LONGEST).unwrap_or(DAY);
    let mut time = number(call, wished, longest).await?;
    if rest <= 0.0 || time <= 0.0 {
        return Err(wrong("room grant renewal horizon expired"));
    }
    for most in [longest, rest] {
        if most < time {
            time = most;
        }
    }
    let policy = policy(call, &profile).await?;
    same_policy(&claims, &policy)?;
    let mut named = identity(&claims, false)?;
    named.extend(fields(json!({
        "grant_id": format!("grant-refresh-{}", Uuid::new_v4().simple()), "target_install_id": install,
        "target_profile": profile, "execution_policy_digest": policy.get("policy_digest"),
        "permissions": PlainRef(claims.get("permissions").ok_or_else(|| no_field("permissions"))?),
        "issued_at": now, "ttl_seconds": time, "status_expires_at": last_end,
    })));
    let token = issue(call, named).await?;
    let body = json!({
        "object": "hermes.room_member.grant", "grant": token, "expires_at": now + time,
        "status_expires_at": last_end, "execution_policy": policy,
    });
    Ok(answer(200, body))
}

/// The room takes back the grant that it shows.
async fn revoke(call: &Call) -> Result<Value, Halt> {
    if is_true(&body(call).await?) {
        let text = "Grant revoke accepts no fields.".into();
        let named = json!({"code": "invalid_room_grant_revoke"});
        return Ok(error_by(&maker(), 400, &text, named));
    }
    let done = async {
        // The room can ask again when it did not get the answer, so a grant that was taken back is good here.
        let claims = signed(call, "status").await?;
        target(call, Some(&claims), &variable()).await?;
        let named = json!({"claims": PlainRef(&claims), "expires_at": last_end(&claims)?});
        let revoke = async |rooms: &Rooms<'_>| rooms.ask("revoke_room_grant_scope", &named).await;
        Rooms::work(call, revoke).await
    };
    let Err(error) = done.await else {
        let body = json!({"object": "hermes.room_member.grant.revocation", "revoked": true});
        return Ok(answer(200, body));
    };
    let items = store_errors();
    if is_a(call, &error, Tuple { items }).await {
        // Nothing was taken back, and the room must know that.
        let text = "Room grant store is unavailable.".into();
        let named = json!({"err_type": "server_error", "code": "room_grant_store_unavailable"});
        return Ok(error_by(&maker(), 503, &text, named));
    }
    let items = ["ValueError", "KeyError", "TypeError"]
        .map(|name| Object::name(&format!("builtins:{name}")));
    if is_a(call, &error, Tuple { items }).await {
        return Ok(wrong_grant(&maker(), false));
    }
    Err(error.into())
}

/// Finds the run of a task of the room. If there is none, the task can never start one again.
async fn close(call: &Call) -> Result<Value, Halt> {
    let server = |name: &str| Object::name(&format!("gateway.platforms.api_server:{name}")).into();
    let maker: Value = server("_openai_error");
    let claims = async {
        let claims = claims(call, "stop").await?;
        target(call, Some(&claims), &server("_api_request_profile")).await?;
        Ok(claims)
    };
    let claims = match claims.await {
        Ok(claims) => claims,
        Err(error) => return Ok(no(&error, &maker)),
    };
    let body = body(call).await?;
    let task = body.get("task_id").and_then(Value::as_str);
    let count = body.get("execution_generation").and_then(Value::as_i64);
    let task = task.filter(|task| !task.is_empty() && fields(body.clone()).len() == 2);
    let (Some(task), Some(count @ 1..)) = (task, count) else {
        let text = "Run close takes task_id and execution_generation.".into();
        let named = json!({"code": "invalid_room_run_close"});
        return Ok(error_by(&maker, 400, &text, named));
    };
    let find = part_of(
        Object::argument("self"),
        "_run_idempotency_store.find_or_close",
    );
    let args = json!([
        find,
        or_python(room_scope(&claims))?,
        format!("room:{task}:{count}")
    ]);
    let gate = gate(call).await?;
    let found = gate.call::<Tuple<(String, Plain)>>("to_thread", args);
    let (how, Plain(run)) = match found.await {
        Ok(Tuple { items }) => items,
        Err(error) => {
            let items = ["sqlite3:Error", "builtins:OSError"].map(Object::name);
            if !is_a(call, &error, Tuple { items }).await {
                return Err(error.into());
            }
            let text = "Run store is unavailable.".into();
            let named = json!({"err_type": "server_error", "code": "run_store_unavailable"});
            return Ok(error_by(&maker, 503, &text, named));
        }
    };
    let is_closed = how == "closed";
    let mut body = json!({"object": "hermes.room_member.run_close", "closed": is_closed});
    if !is_closed {
        body["run_id"] = json!(PlainRef(
            run.get("run_id").ok_or_else(|| no_field("run_id"))?
        ));
    }
    Ok(answer(200, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_key_of_a_room_is_a_grant() {
        let read = |header: Value| token(&header);
        assert_eq!(read(json!("HermesRoom  a.b ")), "a.b");
        assert_eq!(read(json!("hermesroom a b")), "a b");
        assert_eq!(read(json!("Bearer a.b")), "");
        assert_eq!(read(json!("HermesRoom")), "");
        assert_eq!(read(Value::Null), "");
    }

    #[test]
    fn a_grant_without_a_long_end_ends_with_its_right_to_work() {
        assert_eq!(last_end(&json!({"expires_at": 5})).ok(), Some(5.0));
        let claims = json!({"expires_at": 5.5, "status_expires_at": 9});
        assert_eq!(last_end(&claims).ok(), Some(9.0));
        assert!(last_end(&json!({"status_expires_at": 9})).is_err());
    }
}
