//! The one gateway of this computer: where it is, and which profiles it serves.
//!
//! Its record says only that it is there. Which profiles it serves comes from its own answer and from nowhere else.

use serde_json::{Map, Value, json};

use super::{GATEWAY, ROOT, attach, meeting};
use crate::gateway::{
    profiles::{
        http::{ask, made, part_of},
        served::{is_set, path, quiet},
    },
    python::{equal, is_true, str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

const MATCHING: &str = attach!("_probe_host_gateway.<locals>._matching_identity");
const LAST: &str = attach!("_cached_probe");
const LAST_LIMIT: &str = attach!("HOST_GATEWAY_CACHE_TTL_S");
const PAUSE: &str = attach!("_CHANNEL_POLL_S");
const FIND: &str = attach!("host_gateway");
const WAIT: &str = attach!("ATTACH_CHANNEL_WAIT_S");
const SAME_HOME: &str = "gateway.status:_same_hermes_home";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(attach!("_normalize"), &[], |call| {
        Box::pin(async move { Some(Answer::result(normal(&call).await)) })
    }),
    Rule::flow(attach!("profile_name_for_home"), &[], |call| {
        Box::pin(async move { Some(Answer::result(profile_of(&call).await)) })
    }),
    Rule::flow(attach!("HostGateway.serves"), &[], |call| {
        Box::pin(async move { Some(Answer::result(serves(&call).await)) })
    }),
    Rule::plain(attach!("HostGateway.profile_label"), &[], |_| {
        let home = Object::argument("self.home");
        Some(made(attach!("profile_name_for_home"), json!([home])).into())
    }),
    Rule::flow(attach!("HostGateway.describe"), &[], |call| {
        Box::pin(async move { Some(Answer::result(describe(&call).await)) })
    }),
    Rule::flow(attach!("record_home"), &[], |call| {
        Box::pin(async move { Some(Answer::result(home_of(&call).await)) })
    }),
    Rule::flow(attach!("launched_by_other_tenant"), &[], |call| {
        Box::pin(async move { Some(Answer::result(is_foreign(&call).await)) })
    }),
    Rule::flow(attach!("_identify"), &[], |call| {
        Box::pin(async move { Some(Answer::result(identify(&call).await)) })
    }),
    Rule::flow(attach!("_served_from_identity"), &[], |call| {
        Box::pin(async move { Some(Answer::result(served(&call).await)) })
    }),
    Rule::flow(attach!("_identity_matches"), &[], |call| {
        Box::pin(async move { Some(Answer::result(matches(&call).await)) })
    }),
    Rule::plain(attach!("invalidate_host_gateway_cache"), &[], |_| {
        Some(keep(&Value::Null).into())
    }),
    Rule::flow(MATCHING, &[], |call| {
        Box::pin(async move { Some(Answer::result(matching(&call).await)) })
    }),
    Rule::flow(attach!("_probe_host_gateway"), &[PAUSE], |call| {
        Box::pin(async move { Some(Answer::result(probe(&call).await)) })
    }),
    Rule::flow(FIND, &[LAST_LIMIT], |call| {
        Box::pin(async move { Some(Answer::result(find(&call).await)) })
    }),
    Rule::flow(attach!("host_gateway_serving"), &[], |call| {
        Box::pin(async move { Some(Answer::result(find_for(&call).await)) })
    }),
    Rule::flow(attach!("request_serve_profile"), &[WAIT], |call| {
        Box::pin(async move { Some(Answer::result(request(&call).await)) })
    }),
];

/// The name of a profile in the form in which Hermes keeps it. A name that is not allowed stays.
async fn normal(call: &Call) -> Result<Value, HermesError> {
    let name: Value = call.get("name").unwrap_or_default();
    let name = Some(name)
        .filter(is_true)
        .unwrap_or_else(|| json!("default"));
    let normal = "hermes_cli.profiles:normalize_profile_name";
    match ask(call, normal, json!([name])).await {
        Err(error) if !error.is_cancel() => Ok(strip(&str_of(&name)).to_lowercase().into()),
        normal => normal,
    }
}

async fn profile_of(call: &Call) -> Result<Value, HermesError> {
    let find = "gateway.status:_profile_name_for_home";
    let name: Value = ask(call, find, json!([path(Object::argument("home"))])).await?;
    Ok(Some(name)
        .filter(is_true)
        .unwrap_or_else(|| json!("default")))
}

/// Whether the gateway serves a profile. A gateway that did not answer yet says no.
async fn serves(call: &Call) -> Result<bool, HermesError> {
    let own = Live::argument(call, "self");
    if !is_set(&own, "served_known").await? {
        return Ok(false);
    }
    let normal = attach!("_normalize");
    let wanted: String = ask(call, normal, json!([Object::argument("profile")])).await?;
    for profile in own.field::<Tuple<Vec<Value>>>("profiles").await?.items {
        if ask::<String>(call, normal, json!([profile])).await? == wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn describe(call: &Call) -> Result<String, HermesError> {
    let own = Live::argument(call, "self");
    let served = if is_set(&own, "served_known").await? {
        let profiles: Tuple<Vec<String>> = own.field("profiles").await?;
        if profiles.items.is_empty() {
            "nothing".to_owned()
        } else {
            profiles.items.join(", ")
        }
    } else {
        "not published yet (its control socket has not answered)".to_owned()
    };
    let label: String = own.field("profile_label").await?;
    let id: Value = own.field("pid").await?;
    let id = str_of(&id);
    Ok(format!(
        "PID {id} (launched by profile '{label}'; serves: {served})"
    ))
}

/// The home from which the gateway of a record was started. An old record does not have it, and all old gateways had the
/// home of the first profile.
async fn home_of(call: &Call) -> Result<Value, HermesError> {
    let home: Option<Value> = Live::argument(call, "record").known_field("home").await?;
    Ok(match home.filter(is_true) {
        Some(home) => path(home),
        None => path(made(ROOT, json!([]))),
    })
}

/// Whether the gateway belongs to another folder of Hermes of the same user. There can be a profile with the same name,
/// and that is another profile.
async fn is_foreign(call: &Call) -> Result<bool, HermesError> {
    let its: Value = call.get("owner_home").unwrap_or_default();
    if !is_true(&its) {
        return Ok(false);
    }
    let find = Live::name(call, ROOT);
    let its = find
        .part_of_named("", (), json!({"home": Object::argument("owner_home")}))
        .await?;
    let ours = find
        .part_of_named("", (), json!({"home": Object::argument("our_home")}))
        .await?;
    let Truth(is_same) = ask(call, SAME_HOME, json!([its, ours])).await?;
    Ok(!is_same)
}

/// Asks the gateway of a home who it is.
async fn identify(call: &Call) -> Result<Value, HermesError> {
    let identify = Live::name(call, "gateway.control_socket:identify_gateway");
    let answer = identify.make("", [Object::argument("home")]);
    let answer = quiet(answer, |error| {
        let kind = error.class_name();
        tracing::debug!("host gateway identify failed ({kind})");
    });
    Ok(json!(answer.await?))
}

/// The profiles in the answer of a gateway. A gateway for one profile does not have the list. An older one has names in
/// the list, and a newer one has homes too.
async fn served(call: &Call) -> Result<Value, HermesError> {
    let identity: Map<String, Value> = call.get("identity").unwrap_or_default();
    let mut names = Vec::new();
    let served = identity.get("served_profiles").and_then(Value::as_array);
    for entry in served.into_iter().flatten() {
        let Some(entry) = entry.as_object() else {
            names.push(str_of(entry));
            continue;
        };
        let homes = ["home", "profile_id"].map(|name| entry.get(name));
        names.push(
            match homes.into_iter().flatten().find(|home| is_true(home)) {
                Some(home) => {
                    ask(
                        call,
                        attach!("profile_name_for_home"),
                        json!([str_of(home)]),
                    )
                    .await?
                }
                None => "default".to_owned(),
            },
        );
    }
    if names.is_empty() {
        let name = identity.get("profile").filter(|name| is_true(name));
        names.push(name.map_or_else(|| "default".to_owned(), str_of));
    }
    Ok(json!(Tuple { items: names }))
}

/// Whether an answer comes from the gateway of the record. The number of the program alone is not enough: the home comes
/// from the record too, so the answer must have the same one.
async fn matches(call: &Call) -> Result<bool, HermesError> {
    let Some(Value::Object(identity)) = call.get("identity") else {
        return Ok(false);
    };
    let id: Value = Live::argument(call, "record").field("pid").await?;
    if !equal(identity.get("pid").unwrap_or(&Value::Null), &id) {
        return Ok(false);
    }
    // An older gateway does not say its home.
    let Some(home) = identity.get("hermes_home").filter(|home| is_true(home)) else {
        return Ok(true);
    };
    let home = str_of(home);
    let expected = Object::argument("home");
    match ask::<Truth>(call, SAME_HOME, json!([path(&home), expected])).await {
        Err(error) if !error.is_cancel() => {
            let expected: String = ask(call, "builtins:str", json!([expected])).await?;
            Ok(home == expected)
        }
        is_same => is_same.map(|Truth(is_same)| is_same),
    }
}

async fn matching(call: &Call) -> Result<Value, HermesError> {
    let (record, home) = (Object::argument("record"), Object::argument("home"));
    let identity = Live::name(call, attach!("_identify"))
        .make("", [&home])
        .await?;
    let args = json!([identity, record, home]);
    let Truth(is_its) = ask(call, attach!("_identity_matches"), args).await?;
    Ok(if is_its { json!(identity) } else { Value::Null })
}

async fn probe(call: &Call) -> Result<Value, HermesError> {
    let read = Live::name(call, meeting!("read_record"));
    let Some(record) = read.make("", [GATEWAY]).await? else {
        return Ok(Value::Null);
    };
    // A record that nobody can prove must not choose the address to which this program connects.
    let Truth(is_alive) = ask(call, meeting!("record_names_live_owner"), json!([record])).await?;
    if !is_alive {
        return Ok(Value::Null);
    }
    let home = Live::name(call, attach!("record_home"))
        .part_of("", [&record])
        .await?;
    let known = json!({"home": home, "record": record});
    let matching = home.callback(MATCHING, known, &[]).await?;
    let wait: f64 = call.get("wait_for_channel").unwrap_or_default();
    let pause: Value = call.need(PAUSE).unwrap_or_default();
    let identity = Live::name(call, "agent.deadline:poll_until")
        .make("", json!([matching, wait.max(0.0), pause]))
        .await?;
    let gateway = attach!("HostGateway");
    let id = part_of(&record, "pid");
    if let Some(identity) = identity {
        let served = made(attach!("_served_from_identity"), json!([identity]));
        return Ok(made(gateway, json!([id, home, served])));
    }
    // There is a gateway, but nobody knows which profiles it serves.
    let nothing = Tuple {
        items: Vec::<Value>::new(),
    };
    Ok(made(gateway, json!([id, home, nothing, false])))
}

/// Keeps the result of the last search in the module.
fn keep(last: &Value) -> Value {
    let module = made("importlib:import_module", json!(["gateway.host_attach"]));
    made("builtins:setattr", json!([module, "_cached_probe", last]))
}

/// The gateway of this computer. One command asks for each profile, so an answer stays for some seconds.
async fn find(call: &Call) -> Result<Value, HermesError> {
    let clock = "time:monotonic";
    let wait: f64 = call.get("wait_for_channel").unwrap_or_default();
    let now: f64 = ask(call, clock, json!([])).await?;
    if wait <= 0.0
        && let Some(last) = Live::name(call, LAST).child("").await?
    {
        let limit: f64 = call.need(LAST_LIMIT).unwrap_or_default();
        if now - last.value::<f64>(0).await? < limit {
            return Ok(json!(last.item(1).await?));
        }
    }
    let found = Live::name(call, attach!("_probe_host_gateway"))
        .make("", [wait])
        .await?;
    let now: f64 = ask(call, clock, json!([])).await?;
    let last = Tuple {
        items: (now, &found),
    };
    ask::<Value>(call, "builtins:bool", json!([keep(&json!(last))])).await?;
    Ok(json!(found))
}

async fn find_for(call: &Call) -> Result<Value, HermesError> {
    let wait = json!({"wait_for_channel": Object::argument("wait_for_channel")});
    let found = Live::name(call, FIND).make_named("", (), wait).await?;
    if let Some(gateway) = &found
        && !does_serve(gateway).await?
    {
        return Ok(Value::Null);
    }
    Ok(json!(found))
}

/// Whether the gateway serves the profile in the arguments.
async fn does_serve(gateway: &Live<'_>) -> Result<bool, HermesError> {
    let Truth(serves) = gateway
        .call("serves", [Object::argument("profile")])
        .await?;
    Ok(serves)
}

/// Asks the gateway to look at the profiles again. The answer is the gateway if it serves the profile now, or if it is a
/// gateway for one profile that cannot take another one.
async fn request(call: &Call) -> Result<Value, HermesError> {
    let gateway = if let Some(gateway) = Live::optional(call, "owner") {
        Some(gateway)
    } else {
        let wait: Value = call.need(WAIT).unwrap_or_default();
        let wait = json!({"wait_for_channel": wait});
        Live::name(call, FIND).make_named("", (), wait).await?
    };
    let Some(gateway) = gateway else {
        return Ok(Value::Null);
    };
    if does_serve(&gateway).await? {
        return Ok(json!(gateway));
    }
    let rescan = Live::name(call, "gateway.control_socket:rescan_gateway_profiles");
    let home = part_of(&gateway, "home");
    let timeout = json!({"timeout": Object::argument("timeout")});
    let answer = rescan.call_named::<Value>("", [&home], timeout);
    let answer = quiet(answer, |error| {
        let kind = error.class_name();
        tracing::debug!("host gateway rescan failed ({kind})");
    });
    let answer = answer.await?;
    if !answer.is_object() {
        return Ok(Value::Null);
    }
    let served = answer["served_profiles"].as_array();
    let served = Tuple {
        items: served.into_iter().flatten().map(str_of).collect::<Vec<_>>(),
    };
    let is_alone = answer["multiplex"] == json!(false);
    let args = json!([part_of(&gateway, "pid"), home, served, true, is_alone]);
    let gateway = Live::name(call, attach!("HostGateway"))
        .part_of("", args)
        .await?;
    if is_alone || does_serve(&gateway).await? {
        return Ok(json!(gateway));
    }
    Ok(Value::Null)
}
