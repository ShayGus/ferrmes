//! The bots of each profile, and how they follow the settings of the profile while the gateway runs.
//!
//! A change of the settings starts, restarts or stops only the bots that it is about. The bot of the profile that started
//! the gateway is a primary one, and the other ones are secondary.

pub(super) mod batch;
pub(super) mod environment;
pub(super) mod ledger;
pub(super) mod native;
pub(super) mod plan;
pub(super) mod plugins;
pub(super) mod primary;
pub(super) mod recovery;
pub(super) mod secondary;
pub(super) mod start;
pub(super) mod states;
pub(super) mod triggers;
pub(super) mod turns;
pub(super) mod verb;

use serde_json::{Value, json};

use super::served::{beside, own};
use crate::rules::{HermesError, live::Live};

/// A name of the module that has the bots of each profile.
macro_rules! module {
    ($name:literal) => {
        concat!("gateway.run_platform_reconcile:", $name)
    };
}
/// A method of the gateway in that module.
macro_rules! gateway {
    ($name:literal) => {
        concat!(
            "gateway.run_platform_reconcile:GatewayPlatformReconcileMixin.",
            $name
        )
    };
}
use {gateway, module};

const UNREADABLE: &str = "gateway.run_platform_reconcile:PlatformConfigUnreadable";
/// What each bot of the first profile was made from.
const PRINTS: &str = "_primary_build_prints";
pub(super) const HOME_SCOPE: &str = "gateway.run:_profile_runtime_scope";

/// The name of an app, such as `telegram`.
pub(super) fn name_of(app: &Value) -> &str {
    app["v"].as_str().unwrap_or_default()
}

/// The names of these apps.
pub(super) fn names_of(apps: &[Value]) -> Vec<&str> {
    apps.iter().map(name_of).collect()
}

/// `[*dict]`: the apps of a dictionary in a field. There are none without the field.
pub(super) async fn apps_in(object: &Live<'_>, field: &str) -> Result<Vec<Value>, HermesError> {
    match object.child(field).await? {
        Some(dict) => keys(&dict).await,
        None => Ok(Vec::new()),
    }
}

pub(super) async fn keys(dict: &Live<'_>) -> Result<Vec<Value>, HermesError> {
    dict.function("builtins:list", [dict]).await
}

/// What a dictionary has for this key. A task stays a task.
pub(super) async fn get<'a>(dict: &Live<'a>, key: &Value) -> Result<Option<Live<'a>>, HermesError> {
    dict.later("get", [key]).await
}

/// What a dictionary in a field has for a profile, or nothing.
pub(super) async fn of_profile<'a>(
    own: &Live<'a>,
    field: &str,
    profile: &str,
) -> Result<Option<Live<'a>>, HermesError> {
    match own.child(field).await? {
        Some(dict) => get(&dict, &json!(profile)).await,
        None => Ok(None),
    }
}
