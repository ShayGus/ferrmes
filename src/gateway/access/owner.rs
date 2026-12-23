//! Which logins are the owner of this computer. It is `gateway/owner_identity.py` of Hermes.
//!
//! Hermes has one user. Each person who can log in to its web page is this user, so all logins have the rights of the
//! owner. Only a program of this computer keeps its own name, because the name says which account it has.

use serde_json::{Map, Value, json};

use super::identity::{login_of, subject};
use crate::gateway::{
    python::strip,
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Dict, is_true, to_text},
    },
};

const OWNER: &str = "gateway.owner_identity:host_owner_subject";

pub(super) const RULES: &[Rule] = &[
    Rule::flow(OWNER, &[], |call| {
        Box::pin(async move {
            let owner = "gateway.session_worker_reservation:owner_worker_subject";
            let owner = Live::name(&call, owner);
            let owner = owner.call::<Value>("", json!([]), json!({})).await;
            Some(Answer::result(owner))
        })
    }),
    Rule::flow("gateway.owner_identity:principal_subject", &[], |call| {
        Box::pin(async move {
            let Dict(identity) = call.get("identity")?;
            let own = subject(&identity)?;
            let provider = to_text(identity.get("provider").unwrap_or(&Value::Null))?;
            let provider = if identity.get("provider").is_some_and(is_true) {
                strip(&provider)
            } else {
                ""
            };
            // An older version also wrote a login of the web page as a local one.
            let login = match provider {
                "local" => login_of(&own).ok()?.map(|(provider, ..)| provider),
                provider => Some(provider.to_owned()),
            };
            let login = login.filter(|login| login != "local" && has_user(&identity));
            Some(Answer::result(match login {
                Some(login) => name_of(&call, &login, own).await,
                None => Ok(own),
            }))
        })
    }),
    Rule::flow("gateway.owner_identity:_login_provider", &[], |call| {
        Box::pin(async move {
            let provider: String = call.get("provider")?;
            Some(Answer::result(is_login(&call, &provider).await))
        })
    }),
    Rule::flow("gateway.owner_identity:same_owner", &[], |call| {
        Box::pin(async move {
            let (stored, subject) = (call.get("stored")?, call.get("subject")?);
            Some(Answer::result(are_same(&call, &stored, &subject).await))
        })
    }),
    Rule::flow("gateway.owner_identity:owners_agree", &[], |call| {
        Box::pin(async move {
            let (first, second) = (call.get("first")?, call.get("second")?);
            let answer = match are_same(&call, &first, &second).await {
                Ok(false) => are_same(&call, &second, &first).await,
                answer => answer,
            };
            Some(Answer::result(answer))
        })
    }),
];

fn has_user(identity: &Map<String, Value>) -> bool {
    identity.get("user_id").is_some_and(is_true)
}

async fn name_of(call: &Call, provider: &str, own: String) -> Result<String, HermesError> {
    if is_login(call, provider).await? {
        Live::name(call, OWNER).call("", json!([]), json!({})).await
    } else {
        Ok(own)
    }
}

/// The ways to log in that Hermes has without a plugin. The last two act for a person who already logged in.
const LOGINS: [&str; 5] = [
    "basic",
    "nous",
    "self-hosted",
    "session-token",
    "server-internal",
];

/// Whether people can log in with this provider.
async fn is_login(call: &Call, provider: &str) -> Result<bool, HermesError> {
    if LOGINS.contains(&provider) {
        return Ok(true);
    }
    let plugins = "hermes_cli.dashboard_auth.registry:list_session_entries";
    let plugins = Live::name(call, plugins);
    let Some(plugins) = plugins.make("", json!([]), json!({})).await? else {
        return Ok(false);
    };
    for index in 0..plugins.length().await? {
        if let Some(plugin) = plugins.item(index).await? {
            let name: Value = plugin.field("name").await?;
            if name == provider {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether a saved owner is this one. It has the names of older versions too. A name that is not the owner never gets
/// the things of the owner.
async fn are_same(call: &Call, stored: &Value, subject: &Value) -> Result<bool, HermesError> {
    if stored == subject {
        return Ok(true);
    }
    let rule = Live::name(call, "gateway.session_persistence:owner_rule");
    let rule = rule.make("", json!([]), json!({})).await?;
    let compare = Live::name(call, "session_rules.legacy_local:same_owner");
    compare
        .call("", json!([stored, subject, rule]), json!({}))
        .await
}
