//! What a new gateway does when there is one on this computer: it starts, it leaves the work to the other one, it takes
//! its place, or it gives up.

use serde_json::{Value, json};

use super::attach;
use crate::gateway::{
    profiles::{
        http::{ask, made, part_of},
        served::is_set,
    },
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth},
    },
};

const FIND: &str = attach!("host_gateway");
const WAIT: &str = attach!("ATTACH_CHANNEL_WAIT_S");
const ALONE: &str = attach!("standalone_attach_decision");
const START: &str = "start";
const ATTACH: &str = "attach";
const REFUSE: &str = "refuse";
const REPLACE: &str = "replace-host";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(attach!("attach_message"), &[], |call| {
        Box::pin(async move { Some(Answer::result(attach_text(&call).await)) })
    }),
    Rule::flow(attach!("_unknown_served_message"), &[], |call| {
        Box::pin(async move { Some(Answer::result(unknown_text(&call).await)) })
    }),
    Rule::flow(attach!("_refuse_message"), &[], |call| {
        Box::pin(async move { Some(Answer::result(refuse_text(&call).await)) })
    }),
    Rule::plain(attach!("standalone_rescan_message"), &[], |call| {
        let profile: String = call.get("profile")?;
        let text = format!(
            "The host gateway still serves profile '{profile}'; gateway.standalone is not live yet. Wait for the host \
             gateway to rescan (<=30s), or send the rescan-profiles control verb to the host gateway before starting \
             this profile's gateway."
        );
        Some(text.into())
    }),
    Rule::flow(ALONE, &[], |call| {
        Box::pin(async move { Some(Answer::result(alone(&call).await)) })
    }),
    Rule::flow(attach!("decide"), &[WAIT], |call| {
        Box::pin(async move { Some(Answer::result(decide(&call).await)) })
    }),
];

async fn described(call: &Call) -> Result<(String, String), HermesError> {
    let gateway = Live::argument(call, "gateway").call("describe", ()).await?;
    Ok((gateway, call.get("profile").unwrap_or_default()))
}

async fn attach_text(call: &Call) -> Result<String, HermesError> {
    let (gateway, profile) = described(call).await?;
    let label: String = Live::argument(call, "gateway")
        .field("profile_label")
        .await?;
    Ok(format!(
        "✓ The host gateway already serves profile '{profile}' — nothing to start.\n  {gateway}\n  One gateway per host \
         serves every profile; manage it with `hermes -p {label} gateway restart`."
    ))
}

async fn unknown_text(call: &Call) -> Result<String, HermesError> {
    let (gateway, profile) = described(call).await?;
    Ok(format!(
        "⏳ A gateway already owns this host and has not published its served set yet.\n   {gateway}\n   Whether it will \
         serve profile '{profile}' is unknown, so starting a second gateway\n   now could double-bind this profile's \
         platforms. Nothing was started; this is a\n   transient state and a service supervisor will retry.\n   Take \
         the host over (only from the home that launched it):  hermes gateway run --replace\n   Start anyway:  hermes \
         gateway run --force"
    ))
}

async fn refuse_text(call: &Call) -> Result<String, HermesError> {
    let migrate = migrate_command(call).await?;
    let (gateway, profile) = described(call).await?;
    Ok(format!(
        "❌ A gateway already owns this host and will not serve profile '{profile}'.\n   {gateway}\n   Exactly one \
         gateway per host serves every profile, so starting a second one\n   would double-bind this profile's \
         platforms.\n   Fold this profile into it:   {migrate}\n   Or start one anyway:         hermes gateway run \
         --force\n   (--replace only replaces an owner that serves this profile, so it would not take this one over.)"
    ))
}

/// The command that brings all profiles into one gateway.
async fn migrate_command(call: &Call) -> Result<String, HermesError> {
    let command = Live::name(call, "hermes_cli.gateway_migrate:MIGRATE_COMMAND");
    command.field("").await
}

/// The decision, with a text for the person. `is_passing` says that it can change soon, so a new try is good.
fn decision(outcome: &str, text: &str, owner: Option<&Live<'_>>, is_passing: bool) -> Value {
    let args = json!([outcome, text, owner, is_passing]);
    made(attach!("HostAttachDecision"), args)
}

/// The gateway starts as if there was no other one.
fn start() -> Value {
    decision(START, "", None, false)
}

/// A text of this module about a gateway and the profile.
async fn text(
    call: &Call,
    name: &str,
    owner: &Live<'_>,
    profile: &str,
) -> Result<String, HermesError> {
    ask(call, name, json!([owner, profile])).await
}

async fn does_serve(owner: &Live<'_>, profile: &str) -> Result<bool, HermesError> {
    let Truth(serves) = owner.call("serves", [profile]).await?;
    Ok(serves)
}

async fn name_of_home(call: &Call) -> Result<String, HermesError> {
    let home = json!([Object::argument("our_home")]);
    ask(call, attach!("profile_name_for_home"), home).await
}

/// A profile can have a gateway of its own. It starts only when each other gateway says that it does not serve this
/// profile.
async fn alone(call: &Call) -> Result<Value, HermesError> {
    let home = json!([Object::argument("our_home")]);
    let is_alone = "hermes_cli.profiles:profile_is_standalone";
    let Truth(is_alone) = ask(call, is_alone, home).await?;
    if !is_alone {
        return Ok(Value::Null);
    }
    let profile = name_of_home(call).await?;
    let owner = Live::optional(call, "owner");
    let others = Live::name(call, attach!("_coexisting_gateways"))
        .part_of("", [&owner])
        .await?;
    let next = Live::name(call, "builtins:next");
    while let Some(other) = next.make("", json!([others, null])).await? {
        if !is_set(&other, "served_known").await? {
            let name = attach!("_unknown_served_message");
            let text = text(call, name, &other, &profile).await?;
            return Ok(decision(REFUSE, &text, Some(&other), true));
        }
        if does_serve(&other, &profile).await? {
            let text = attach!("standalone_rescan_message");
            let text: String = ask(call, text, json!([profile])).await?;
            return Ok(decision(REFUSE, &text, Some(&other), true));
        }
    }
    tracing::info!(
        "Profile '{profile}' is standalone by config; starting beside the host multiplexer"
    );
    Ok(decision(START, "", owner.as_ref(), false))
}

/// An error of the search leads to a start, as if there was no other gateway.
async fn decide(call: &Call) -> Result<Value, HermesError> {
    let profile = name_of_home(call).await?;
    let find = Live::name(call, FIND);
    let owner = match find.make("", ()).await {
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::debug!("host gateway probe failed; starting as before ({kind})");
            return Ok(start());
        }
        owner => owner?,
    };
    let Some(mut owner) = owner else {
        return beside(call, None).await;
    };
    if is_other(call, &owner).await? {
        return beside(call, None).await;
    }
    let is_known = is_set(&owner, "served_known").await?;
    let Truth(replace) = call.get("replace").unwrap_or_default();
    // Nobody may replace a gateway that says that it does not serve this profile: it belongs to another profile.
    if replace && (does_serve(&owner, &profile).await? || !is_known) {
        return Ok(decision(REPLACE, "", Some(&owner), false));
    }
    if is_known && let Some(alone) = decision_alone(call, Some(&owner)).await? {
        return Ok(alone);
    }
    if does_serve(&owner, &profile).await? {
        return attached(call, &owner, &profile).await;
    }
    if !is_known {
        // A new gateway writes its record a moment before it can answer.
        let wait: Value = call.need(WAIT).unwrap_or_default();
        let wait = json!({"wait_for_channel": wait});
        let Some(found) = find.make_named("", (), wait).await? else {
            return Ok(start());
        };
        owner = found;
        if let Some(alone) = decision_alone(call, Some(&owner)).await? {
            return Ok(alone);
        }
        if does_serve(&owner, &profile).await? {
            return attached(call, &owner, &profile).await;
        }
    }
    let request = Live::name(call, attach!("request_serve_profile"));
    let request = request.make_named("", [&profile], json!({"owner": owner}));
    let ready = match request.await {
        Err(error) if !error.is_cancel() => {
            let kind = error.class_name();
            tracing::debug!("host gateway rescan request failed ({kind})");
            None
        }
        ready => ready?,
    };
    if let Some(ready) = ready {
        if does_serve(&ready, &profile).await? {
            return attached(call, &ready, &profile).await;
        }
        if is_set(&ready, "standalone").await? {
            // Each profile has a gateway of its own here. An end with an error would park this one for ever.
            let migrate = migrate_command(call).await?;
            let its: String = ready.call("describe", ()).await?;
            tracing::info!(
                "Another profile's standalone gateway owns this host ({its}); starting profile '{profile}' beside it. \
                 Fold every profile onto one gateway with: {migrate}"
            );
            return Ok(start());
        }
    }
    let is_known = is_set(&owner, "served_known").await?;
    let name = if is_known {
        attach!("_refuse_message")
    } else {
        attach!("_unknown_served_message")
    };
    let text = text(call, name, &owner, &profile).await?;
    Ok(decision(REFUSE, &text, Some(&owner), !is_known))
}

/// Whether the gateway of the record is this program, or one of another folder of Hermes.
async fn is_other(call: &Call, owner: &Live<'_>) -> Result<bool, HermesError> {
    let id: i64 = ask(call, attach!("os.getpid"), json!([])).await?;
    if owner.field::<i64>("pid").await? == id {
        return Ok(true);
    }
    let homes = json!([part_of(owner, "home"), Object::argument("our_home")]);
    let Truth(is_foreign) = ask(call, attach!("launched_by_other_tenant"), homes).await?;
    Ok(is_foreign)
}

async fn decision_alone(
    call: &Call,
    owner: Option<&Live<'_>>,
) -> Result<Option<Value>, HermesError> {
    let args = json!([Object::argument("our_home"), owner]);
    let alone = Live::name(call, ALONE).make("", args).await?;
    Ok(alone.map(|alone| json!(alone)))
}

async fn beside(call: &Call, owner: Option<&Live<'_>>) -> Result<Value, HermesError> {
    let alone = decision_alone(call, owner).await?;
    Ok(alone.unwrap_or_else(start))
}

/// The other gateway serves the profile, so there is nothing to start.
async fn attached(call: &Call, owner: &Live<'_>, profile: &str) -> Result<Value, HermesError> {
    let text = text(call, attach!("attach_message"), owner, profile).await?;
    Ok(decision(ATTACH, &text, Some(owner), true))
}
