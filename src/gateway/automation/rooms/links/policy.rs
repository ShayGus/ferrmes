//! What a member may do in a room that is on another gateway: its tools, and who allows a dangerous step. The gateway
//! of the member decides this, and the other one gets a copy with a hash.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::{
    checks::{Check, is_name},
    log::hash,
    plan::hashed,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::fallible,
    busy::{NONE, made},
    python::{equal, quoted, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Record, Tuple},
    },
    turn::tools::or_nothing,
};

const CHECK: Check<'_> = Check("gateway.hosted_room_execution_policy:RoomExecutionPolicyError");
const CLASS: &str = "gateway.hosted_room_execution_policy:RoomExecutionPolicy";
const SCOPE: &str = "gateway.hosted_room_execution_policy:_served_profile_scope";
pub(super) const MAPPING: &str = "gateway.hosted_room_execution_policy:execution_policy_mapping";
const FIELDS: [&str; 6] = [
    "version",
    "target_profile",
    "enabled_toolsets",
    "approval_mode",
    "max_iterations",
    HASH,
];
const VERSION: i64 = 1;
pub(super) const HASH: &str = "policy_digest";
const MOST_IN_NAME: usize = 128;
const MOST_TOOLSETS: usize = 128;
/// The largest number that JavaScript has without a loss.
const MOST_STEPS: i64 = (1 << 53) - 1;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    fallible!(
        "gateway.hosted_room_execution_policy:RoomExecutionPolicy.from_mapping",
        |_call, value: Value| Policy::of(&value).map(Policy::in_python)
    ),
    plain!(
        "gateway.hosted_room_execution_policy:RoomExecutionPolicy.as_mapping",
        &[],
        |call| call.get::<Record<Policy>>("self")?.fields.mapping()
    ),
    flow!(SCOPE, |call, target_profile: String| async {
        let near = Live::name(call, "contextlib:nullcontext");
        let is = async |name: &str| near.function(name, [&target_profile]).await;
        let normal: Value = is("hermes_cli.profiles:normalize_profile_name").await?;
        // `default` is the home that the gateway started with.
        if normal == "default" || is("hermes_cli.profiles:profile_matches_home").await? == true {
            return Ok(made("contextlib:nullcontext", &NONE));
        }
        if is("hermes_cli.profiles:profile_exists").await? != true {
            let name = quoted(&target_profile);
            let text = format!("target_profile {name} is not a live profile");
            return Err(CHECK.fail(text));
        }
        let home = made("hermes_cli.profiles:get_profile_dir", &[&target_profile]);
        Ok(made("gateway.run:_profile_runtime_scope", &[home]))
    }),
    flow!(MAPPING, |call, target_profile: Value| async {
        let profile = name(&target_profile, "target_profile")?;
        let policy = if let Some(config) = Live::optional(call, "config") {
            of_settings(&config, profile).await?
        } else {
            let scope = Live::name(call, SCOPE);
            let work = async {
                let load = "gateway.run:_load_gateway_config";
                let config = scope.other(load).part_of("", ()).await?;
                of_settings(&config, profile.clone()).await
            };
            scope.within("", [&profile], work).await?
        };
        Ok(policy.mapping())
    })
    .keeps(&["config"]),
];

/// `gateway.hosted_room_execution_policy:_identifier` of Hermes.
fn name(value: &Value, field: &str) -> Done<String> {
    let invalid = format!("{field} is invalid");
    CHECK.formed(
        &or_nothing(value).into(),
        field,
        MOST_IN_NAME,
        is_name,
        &invalid,
    )
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[expect(clippy::struct_field_names, reason = "the names of Hermes")]
pub(super) struct Policy {
    version: i64,
    pub(super) target_profile: String,
    enabled_toolsets: Tuple<Vec<String>>,
    pub(super) approval_mode: String,
    max_iterations: i64,
    pub(super) policy_digest: String,
}

impl Policy {
    /// A policy from outside, after all checks.
    pub(super) fn of(value: &Value) -> Done<Self> {
        let wrong = |text: &str| CHECK.fail(text);
        let value = Dictionary::of(value);
        let value = value.filter(|value| {
            value.0.len() == FIELDS.len() && FIELDS.iter().all(|name| value.has(name))
        });
        let value = value.ok_or_else(|| wrong("execution policy fields are invalid"))?;
        if !equal(&value.value("version"), &json!(VERSION)) {
            return Err(wrong("execution policy version is unsupported"));
        }
        let target_profile = name(&value.value("target_profile"), "target_profile")?;
        let toolsets = value.value("enabled_toolsets");
        let toolsets = toolsets
            .as_array()
            .filter(|names| (1..=MOST_TOOLSETS).contains(&names.len()));
        let bad_toolsets = || wrong("enabled_toolsets are invalid");
        let toolsets = toolsets.ok_or_else(bad_toolsets)?.iter();
        let toolsets: Done<Vec<_>> = toolsets.map(|one| name(one, "enabled_toolset")).collect();
        let mut toolsets = toolsets?;
        toolsets.sort_unstable();
        let has_twins = toolsets.windows(2).any(|pair| pair[0] == pair[1]);
        if has_twins || !toolsets.iter().any(|name| name == "bot_room") {
            return Err(bad_toolsets());
        }
        let mode = strip(&or_nothing(&value.value("approval_mode"))).to_lowercase();
        if !matches!(mode.as_str(), "manual" | "smart" | "off") {
            return Err(wrong("approval_mode is invalid"));
        }
        let steps = value.value("max_iterations");
        let steps = CHECK.number(&steps, "max_iterations is invalid", 1, Some(MOST_STEPS))?;
        let policy = Self::new(target_profile, toolsets, mode, steps);
        let given = or_nothing(&value.value(HASH));
        if strip(&given).to_lowercase() != policy.policy_digest {
            return Err(wrong("policy_digest does not match the execution policy"));
        }
        Ok(policy)
    }

    fn new(target_profile: String, toolsets: Vec<String>, mode: String, steps: i64) -> Self {
        let mut policy = Self {
            version: VERSION,
            target_profile,
            enabled_toolsets: Tuple { items: toolsets },
            approval_mode: mode,
            max_iterations: steps,
            policy_digest: String::new(),
        };
        // `gateway.hosted_room_execution_policy:_policy_digest` of Hermes.
        let mut unsigned = policy.mapping();
        unsigned.remove(&HASH.into());
        policy.policy_digest = hash(hashed(&json!(unsigned), true));
        policy
    }

    pub(super) fn mapping(&self) -> Dictionary {
        let mut mapping = Dictionary::default();
        mapping.put("version", self.version);
        mapping.put("target_profile", self.target_profile.clone());
        mapping.put("enabled_toolsets", self.enabled_toolsets.items.clone());
        mapping.put("approval_mode", self.approval_mode.clone());
        mapping.put("max_iterations", self.max_iterations);
        mapping.put(HASH, self.policy_digest.clone());
        mapping
    }

    pub(super) fn in_python(self) -> Record<Self> {
        Record {
            class: CLASS.to_owned(),
            fields: self,
        }
    }
}

/// The policy that the settings of the profile give.
async fn of_settings(config: &Live<'_>, profile: String) -> Done<Policy> {
    let mapping = Object::name("collections.abc:Mapping");
    let is_mapping = "builtins:isinstance";
    if !config.function(is_mapping, (config, mapping)).await? {
        return Err(CHECK.fail("gateway config is invalid"));
    }
    let settings = made("builtins:dict", &[config]);
    let find = "tools.toolsets:_get_platform_tools";
    let toolsets = made(find, &(settings, "api_server"));
    let toolsets: Vec<String> = config.function("builtins:list", [toolsets]).await?;
    let mut toolsets = [toolsets, vec!["bot_room".to_owned()]].concat();
    toolsets.sort_unstable();
    toolsets.dedup();
    let part = async |name: &str| {
        let part: Value = config.call("get", [name]).await?;
        Done::Ok(Dictionary::or_empty(Some(&part)))
    };
    let (agent, approvals) = (part("agent").await?, part("approvals").await?);
    let is_off = Object::name("approval.gate:_YOLO_MODE_FROZEN");
    let mode = if config.function("builtins:bool", [is_off]).await? {
        "off".to_owned()
    } else {
        let mode = approvals.named("mode").cloned();
        let mode = mode.unwrap_or_else(|| "manual".into());
        let normal = "approval.context:_normalize_approval_mode";
        config.function(normal, [mode]).await?
    };
    let limit = "hermes_cli.config:resolve_turn_limit";
    let limit: i64 = config.function(limit, [agent.value("max_turns")]).await?;
    let policy = Policy::new(profile, toolsets, mode, limit.min(MOST_STEPS));
    Policy::of(&json!(policy.mapping()))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::gateway::automation::rooms::links) fn policy() -> Policy {
        let toolsets = vec!["bot_room".to_owned(), "file".to_owned()];
        Policy::new("reviewer".to_owned(), toolsets, "manual".to_owned(), 90)
    }

    #[test]
    fn the_hash_is_the_one_of_hermes() {
        let digest = "28c699573bb253bd8304ee3dda6d736a608b6cf19207d552c28a0c5544921564";
        assert_eq!(policy().policy_digest, digest);
        assert_eq!(Policy::of(&json!(policy().mapping())).unwrap(), policy());
    }

    #[test]
    fn a_changed_policy_is_refused() {
        for (name, value) in [
            ("max_iterations", json!(91)),
            ("max_iterations", json!(0)),
            ("max_iterations", json!(true)),
            ("approval_mode", json!("off")),
            ("enabled_toolsets", json!(["file"])),
            ("enabled_toolsets", json!(["bot_room", "bot_room"])),
            ("target_profile", json!("other")),
            ("version", json!(2)),
            ("more", json!(1)),
        ] {
            let mut changed = policy().mapping();
            changed.put(name, value);
            Policy::of(&json!(changed)).unwrap_err();
        }
    }
}
