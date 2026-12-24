//! The settings that one chat has for itself, for the time of one turn.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, things},
    busy::made,
    python::is_true,
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Object, Truth, Tuple},
    },
};

use super::tools::{
    give, give_with, given, inside, made_with, new, refusal_with, run_in, set_variables, tell,
};

macro_rules! policy {
    ($name:literal) => {
        concat!("gateway.session_policy:", $name)
    };
}

pub(super) const RULES: &[Rule] = &[
    flow!(policy!("protect_branch_secrets"), |call| branch(call)),
    flow!(policy!("_serving_local_desktop_within"), |call| async {
        let serving = Live::name(call, "hermes_cli.process_identity:serving_local_desktop");
        Live::argument(call, "scope")
            .hold("", serving.within("", [true], give(call)))
            .await
    }),
    flow!(policy!("policy_scope"), |call| scope(call)),
    flow!(policy!("profile_read_scope"), |call| async {
        let own = Live::argument(call, "policy");
        let named = json!({"for_turn": given("for_turn")});
        let read = own
            .make_named("read_profile", [given("authority")], named)
            .await?;
        give_with(
            call,
            &[(
                policy!("_TURN_PROFILE"),
                json!(Tuple { items: (own, read) }),
            )],
        )
        .await
    }),
];

/// A new chat takes the logins of its parent. They stay in memory until the new chat is saved, also when somebody
/// deletes the parent now.
async fn branch(call: &Call) -> Done<()> {
    let owner = Live::argument(call, "authority");
    let id = given("session_id");
    let bots = owner
        .made_by("gateway.session_local_recovery:local_adapter_map", [&owner])
        .await?;
    let local = Object::name("gateway.config:Platform.LOCAL");
    let bot = match bots {
        Some(bots) => bots.make("get", [local]).await?,
        None => None,
    };
    let own = match bot {
        Some(bot) => match bot.child("policies").await? {
            Some(policies) => policies.make("get", [&id]).await?,
            None => None,
        },
        None => None,
    };
    let Some(own) = own else {
        return give(call).await;
    };
    let token = new(&owner, "builtins:object").await?;
    owner.put("_pending_branch_policies", &token, own).await?;
    let done = give(call).await;
    tell(&owner, "_pending_branch_policies.__delitem__", [&token]).await?;
    if done.is_err()
        && !owner.call::<bool>("sessions.__contains__", [&id]).await?
        && !owner
            .call::<bool>("retired_local.__contains__", [&id])
            .await?
    {
        // The parent is gone and there is no new chat, so nobody needs the logins.
        owner
            .function::<()>(policy!("release_launch_secrets"), (&owner, [&id]))
            .await?;
    }
    done
}

/// The folder, the terminal, the tools and the logins of a chat, for one turn.
async fn scope(call: &Call) -> Done<()> {
    let Some(own) = Live::optional(call, "policy") else {
        return give(call).await;
    };
    let owner = Live::optional(call, "authority");
    let folder: Value = own.field("cwd").await?;
    if !own
        .function::<Truth>(policy!("workspace_ready"), [&own])
        .await?
        .0
    {
        let detail = folder.as_str().unwrap_or_default();
        return Err(refusal_with("workspace_unavailable", Some("cwd"), detail));
    }
    let terminal = own
        .other("json:loads")
        .part_of("", [inside(&own, "terminal_json")])
        .await?;
    let read = own
        .make_named("read_profile", [&owner], json!({"for_turn": true}))
        .await?;
    if own.child("config_secret_ref").await?.is_some() {
        let skip = made(policy!("secret_skip"), &(&own, &read));
        let logins = "gateway.session_policy_credentials:recover_config_secrets";
        let logins = made_with(logins, &(&owner, &own), json!({"skip": skip}));
        let logins = own.other("builtins:dict").part_of("", [logins]).await?;
        for row in things(&own, run_in(&logins, "items", vec![])).await? {
            let Some(path) = row.item(0).await? else {
                continue;
            };
            if path.value::<Value>(0).await?.is_null() {
                let key: Value = path.value(1).await?;
                terminal
                    .put("", key, made("operator:getitem", &(row, 1)))
                    .await?;
            }
        }
    }
    // All steps of the turn use this one look at the settings of the profile.
    let row = (
        policy!("_TURN_PROFILE"),
        json!(Tuple {
            items: (&own, &read)
        }),
    );
    let profile = set_variables(call, &[row]).await?;
    let done = in_profile(call, &own, owner.as_ref(), &terminal, folder).await;
    profile.back().await?;
    done
}

async fn in_profile(
    call: &Call,
    own: &Live<'_>,
    owner: Option<&Live<'_>>,
    terminal: &Live<'_>,
    folder: Value,
) -> Done<()> {
    let config = || async {
        own.part_of_named("config", [owner], json!({"secrets": false}))
            .await
    };
    let mut active = None;
    if is_true(&own.field("follows_profile").await?) {
        let tools = own.make("current_toolsets", [config().await?]).await?;
        let with = own.other("dataclasses:replace");
        active = Some(
            with.part_of_named("", [own], json!({"toolsets": tools}))
                .await?,
        );
    }
    let active = active.as_ref().unwrap_or(own);
    let set = own
        .other("agent.runtime_cwd:set_session_cwd")
        .part_of("", [folder])
        .await?;
    let home = match (Live::optional(call, "home"), owner) {
        (Some(_), _) => given("home"),
        (None, Some(owner)) => made("builtins:getattr", &(owner, "profile_id", Value::Null)),
        (None, None) => Value::Null,
    };
    let bind = own.other("agent.runtime_scope:bind_terminal_policy");
    let bound = bind
        .part_of_named("", [terminal], json!({"profile_home": home}))
        .await?;
    let variables = set_variables(call, &[(policy!("_ACTIVE_POLICY"), json!(active))]).await?;
    let work = async {
        // Small extra questions to a model use the settings of the profile. A chat without the settings of the person
        // has its own part for them.
        let more = if is_true(&own.field("ignore_user_config").await?) {
            let part = config().await?.make("get", ["auxiliary"]).await?;
            let scope = own.other("agent.auxiliary_task_config:session_auxiliary_scope");
            scope.part_of("", [part]).await?
        } else {
            new(own, "contextlib:nullcontext").await?
        };
        let environment = own.within("client_env_scope", (), give(call));
        let work = more.hold("", environment);
        let editor = own.other("gateway.session_local_mcp:editor_mcp_scope");
        let work = editor.within("", (owner, own), work);
        own.other("gateway.session_local_editor:editor_scope")
            .within("", [own], work)
            .await
    };
    let done = Box::pin(work).await;
    variables.back().await?;
    own.function::<()>(
        "terminal_backends.terminal_scope:reset_terminal_scope",
        [&bound],
    )
    .await?;
    set.call::<()>("var.reset", [&set]).await?;
    done
}
