//! The profile in an address: `/p/<profile>/v1/...`. An address with a profile that this gateway does not serve must
//! never reach another one.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::gateway::{
    profiles::http::{Halt, Reply, ask, finish, served_profiles},
    python::strip,
    rules::{
        Answer, Call, HermesError, Rule,
        values::{Object, Truth},
    },
};

/// Other gateways reach the first profile of a computer with this name.
const HANDLE: &str = "hermes";
const PLACE: &str = ".request.match_info";
const SERVES_MANY: &str = ".adapter.gateway_runner.config.multiplex_profiles";
const REJECTED: &str = "gateway.platforms.api_server:_PROFILE_REJECTED";
const OWN: &str = "gateway.platforms.api_server:_prefix_names_served_profile";
const IS_FREE: &str = "gateway.platforms.api_server_profile_prefix:_handle_is_free";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server:_prefix_names_served_profile",
        &[],
        |call| {
            Box::pin(async move {
                let profile: String = call.get("profile")?;
                let is_own = "hermes_cli.profiles:profile_matches_home";
                let is_own = ask::<Truth>(&call, is_own, json!([profile])).await;
                Some(is_own.is_ok_and(|Truth(is_own)| is_own).into())
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server:_names_launch_profile",
        &[],
        |call| {
            Box::pin(async move {
                let profile: String = call.get("profile")?;
                Some(started_as(&call, &profile).await.unwrap_or_default().into())
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_profile_prefix:unknown_profile_body",
        &[],
        |_| Some(unknown().into()),
    ),
    Rule::flow(
        "gateway.platforms.api_server_profile_prefix:_handle_is_free",
        &[],
        |call| {
            Box::pin(async move {
                let exists = "hermes_cli.profiles:profile_exists";
                match ask::<Truth>(&call, exists, json!([HANDLE])).await {
                    Ok(Truth(exists)) => Some((!exists).into()),
                    Err(error) => {
                        let error = error.class_name();
                        tracing::warn!("Cannot check for a '{HANDLE}' profile: {error}");
                        Some(false.into())
                    }
                }
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_profile_prefix:_prefix_profile",
        &[PLACE],
        |call| Box::pin(async move { Some(Answer::result(named(&call).await)) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_profile_prefix:rejection_response",
        &[PLACE],
        |call| Box::pin(async move { finish(rejection(&call).await) }),
    ),
    // `gateway.platforms.api_server:APIServerAdapter._resolve_request_profile` of Hermes is only a call of this one.
    Rule::flow(
        "gateway.platforms.api_server_profile_prefix:resolve_request_profile",
        &[PLACE, SERVES_MANY, REJECTED],
        |call| Box::pin(async move { finish(profile(&call).await) }),
    ),
];

#[derive(Default, Deserialize)]
struct Place {
    #[serde(default)]
    profile: Option<String>,
}

fn unknown() -> Value {
    json!({"error": "Unknown or unconfigured profile", "code": "profile_unknown"})
}

/// Whether the gateway started as this profile.
async fn started_as(call: &Call, profile: &str) -> Result<bool, HermesError> {
    let home: Value = ask(
        call,
        "hermes_constants:get_routing_process_hermes_home",
        json!([]),
    )
    .await?;
    let is_own = Object::name("hermes_cli.profiles:profile_matches_home");
    let Truth(is_own) = call
        .python(&is_own, "", json!([profile]), json!({"home": home}))
        .await?;
    Ok(is_own)
}

/// The profile in the address as it is on the disk, or an empty text. Upper and lower case are the same.
async fn named(call: &Call) -> Result<String, HermesError> {
    let place: Place = call.need(PLACE).unwrap_or_default();
    let profile = place.profile.unwrap_or_default();
    match strip(&profile) {
        "" => Ok(String::new()),
        name => {
            ask(
                call,
                "hermes_cli.profiles:normalize_profile_name",
                json!([name]),
            )
            .await
        }
    }
}

/// The answer to an address with a wrong profile. Another gateway uses the first profile only if there is no
/// profile with the name `hermes` at all, so the answer tells the two cases apart.
async fn rejection(call: &Call) -> Result<Reply, Halt> {
    if named(call).await? == HANDLE && !ask::<bool>(call, IS_FREE, json!([])).await? {
        let message =
            format!("Profile '{HANDLE}' exists on this host but this gateway does not serve it");
        let error = json!({"message": message, "code": "profile_not_served"});
        return Ok(Reply::error(404, error));
    }
    Ok(Reply::new(404, unknown()))
}

/// The profile that serves the request. Nothing is the profile of the gateway itself.
async fn profile(call: &Call) -> Result<Value, Halt> {
    let profile = named(call).await?;
    if profile.is_empty() {
        return Ok(Value::Null);
    }
    let is_handle = profile == HANDLE;
    let is_free = || ask::<bool>(call, IS_FREE, json!([]));
    let rejected = || Object::need(REJECTED).into();
    let Truth(serves_many) = call.need(SERVES_MANY).unwrap_or_default();
    if !serves_many {
        let is_own = ask::<bool>(call, OWN, json!([profile])).await?
            || (is_handle && ask(call, OWN, json!(["default"])).await? && is_free().await?);
        return Ok(if is_own { Value::Null } else { rejected() });
    }
    let served = match served_profiles(call).await {
        Ok(served) => served,
        Err(error) => {
            let error = error.class_name();
            tracing::warn!("Cannot list served profiles for /p/{profile}/: {error}");
            return Ok(rejected());
        }
    };
    let is_served = |name: &str| served.iter().any(|served| served == name);
    if is_served(&profile) {
        return Ok(profile.into());
    }
    if is_handle && is_served("default") && is_free().await? {
        return Ok("default".into());
    }
    Ok(rejected())
}
