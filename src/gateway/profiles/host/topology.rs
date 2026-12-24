//! Which profiles the one gateway of this computer serves, for the programs that show it to a person.

use serde_json::{Value, json};

use super::{GATEWAY, attach, meeting};
use crate::gateway::{
    profiles::http::{ask, made, part_of},
    python::is_true,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple},
    },
};

macro_rules! topology {
    ($name:literal) => {
        concat!("gateway.host_topology:", $name)
    };
}
const NORMAL: &str = topology!("_normalized");
const FIND: &str = topology!("host_gateway_topology");
const STATE: &str = "hermes_cli.gateway_multiplex_served";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(NORMAL, &[], |call| {
        let name: Value = call.get("name")?;
        if !is_true(&name) {
            return Some("".into());
        }
        let normal = "hermes_cli.profiles:normalize_profile_name";
        Some(made(normal, json!([name])).into())
    }),
    Rule::flow(topology!("HostGatewayTopology.serves"), &[], |call| {
        Box::pin(async move { Some(Answer::result(serves(&call).await)) })
    }),
    Rule::flow(topology!("HostGatewayTopology.describe"), &[], |call| {
        Box::pin(async move { Some(Answer::result(describe(&call).await)) })
    }),
    Rule::flow(topology!("_from_host_record"), &[], |call| {
        Box::pin(async move { Some(Answer::result(from_record(&call).await)) })
    }),
    Rule::flow(topology!("_from_served_record"), &[], |call| {
        Box::pin(async move { Some(Answer::result(from_state(&call).await)) })
    }),
    Rule::flow(FIND, &[], |call| {
        Box::pin(async move { Some(Answer::result(find(&call).await)) })
    }),
    Rule::flow(topology!("host_gateway_serving"), &[], |call| {
        Box::pin(async move { Some(Answer::result(find_for(&call).await)) })
    }),
];

async fn serves(call: &Call) -> Result<bool, HermesError> {
    let wanted: String = ask(call, NORMAL, json!([Object::argument("profile_name")])).await?;
    if wanted.is_empty() {
        return Ok(false);
    }
    let own = Live::argument(call, "self");
    let mut is_there = false;
    for profile in own.field::<Tuple<Vec<Value>>>("profiles").await?.items {
        is_there |= ask::<String>(call, NORMAL, json!([profile])).await? == wanted;
    }
    Ok(is_there)
}

async fn describe(call: &Call) -> Result<String, HermesError> {
    let own = Live::argument(call, "self");
    let profiles: Tuple<Vec<String>> = own.field("profiles").await?;
    let profiles = if profiles.items.is_empty() {
        "an unknown profile set".to_owned()
    } else {
        profiles.items.join(", ")
    };
    let id: Value = own.field("pid").await?;
    Ok(format!(
        "the host gateway (PID {id}) serving profiles {profiles}"
    ))
}

/// The gateway in the record of this computer. A record without a proof that its program runs is not enough: it can be
/// an old one, and another program can have its number now.
async fn from_record(call: &Call) -> Result<Value, HermesError> {
    let read = Live::name(call, meeting!("read_record"));
    let Some(record) = read.make("", [GATEWAY]).await? else {
        return Ok(Value::Null);
    };
    let id: Value = record.field("pid").await?;
    if !is_true(&id) || record.field::<Value>("create_time").await?.is_null() {
        return Ok(Value::Null);
    }
    let is_alive = meeting!("record_names_live_owner");
    let Truth(is_alive) = ask(call, is_alive, json!([record])).await?;
    if !is_alive {
        return Ok(Value::Null);
    }
    let own_home = made("hermes_constants:get_hermes_home", json!([]));
    let homes = json!([part_of(&record, "home"), own_home]);
    let Truth(is_foreign) = ask(call, attach!("launched_by_other_tenant"), homes).await?;
    if is_foreign {
        return Ok(Value::Null);
    }
    let found = json!({
        "pid": made("builtins:int", json!([id])),
        "profiles": made("builtins:tuple", json!([part_of(&record, "profiles")])),
        "source": "host_record",
        "home": made(attach!("record_home"), json!([record])),
    });
    topology(call, found).await
}

/// A gateway from before the record writes its profiles into the state of the first profile.
async fn from_state(call: &Call) -> Result<Value, HermesError> {
    let find = format!("{STATE}:live_default_gateway_pid");
    let id: Value = ask(call, &find, json!([])).await?;
    if id.is_null() {
        return Ok(Value::Null);
    }
    let read = format!("{STATE}:recorded_served_profiles");
    let served: Option<Vec<Value>> = ask(call, &read, json!([])).await?;
    let mut profiles = vec![json!("default")];
    for profile in served.into_iter().flatten() {
        if ask::<String>(call, NORMAL, json!([profile])).await? != "default" {
            profiles.push(made("builtins:str", json!([profile])));
        }
    }
    let found = json!({
        "pid": made("builtins:int", json!([id])),
        "profiles": Tuple { items: profiles },
        "source": "served_record",
    });
    topology(call, found).await
}

async fn topology(call: &Call, found: Value) -> Result<Value, HermesError> {
    let topology = Live::name(call, topology!("HostGatewayTopology"));
    let found = topology.part_of_named("", (), found).await?;
    Ok(json!(found))
}

async fn find(call: &Call) -> Result<Value, HermesError> {
    for place in [
        topology!("_from_host_record"),
        topology!("_from_served_record"),
    ] {
        if let Some(found) = Live::name(call, place).make("", ()).await? {
            return Ok(json!(found));
        }
    }
    Ok(Value::Null)
}

async fn find_for(call: &Call) -> Result<Value, HermesError> {
    let Some(found) = Live::name(call, FIND).make("", ()).await? else {
        return Ok(Value::Null);
    };
    let profile: Value = match call.get("profile_name") {
        Some(Value::Null) | None => {
            let active = "hermes_cli.profiles:get_active_profile_name";
            ask(call, active, json!([])).await?
        }
        Some(profile) => profile,
    };
    let Truth(serves) = found.call("serves", [profile]).await?;
    Ok(if serves { json!(found) } else { Value::Null })
}
