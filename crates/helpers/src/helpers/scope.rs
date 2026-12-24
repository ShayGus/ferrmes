//! Which agent, person, home and secrets the current task works for. It is `hermes_scope.py`.
//!
//! The state is a chain of nodes in a context variable, one for each change. A change ends in any order, so the nodes
//! above it are made again without it.

use serde_json::{Map, Value, json};

use crate::{
    python::repr,
    rules::{HermesError, Rule, live::Live, macros::flow},
    step::{Step, named, new},
};

const STATE: &str = "hermes_scope:_STATE";
const EMPTY: &str = "hermes_scope:_EMPTY";

macro_rules! scope {
    ($name:literal) => {
        concat!("hermes_scope:", $name)
    };
}

/// The check of a new object: some of its fields must have a text.
macro_rules! full {
    ($class:literal, $field:literal) => {
        flow!(
            concat!("hermes_scope:", $class, ".__post_init__"),
            |call| async {
                let me = Live::argument(call, "self");
                full_text(&me, $class, $field).await
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    full!("Principal", "id"),
    full!("System", "reason"),
    full!("Group", "id"),
    flow!(scope!("Fence.__post_init__"), |call| async {
        let me = Live::argument(call, "self");
        for field in ["epoch", "generation"] {
            let number: Value = me.field(field).await?;
            if !number.as_i64().is_some_and(|number| number >= 1) {
                let text = format!("Fence.{field} must be a positive int");
                return Err(HermesError::new("builtins:ValueError", text));
            }
        }
        Ok(())
    }),
    flow!(scope!("Scope.__post_init__"), |call| async {
        check_scope(&Live::argument(call, "self")).await
    }),
    flow!(scope!("TurnScope.__post_init__"), |call| async {
        let me = Live::argument(call, "self");
        check_scope(&me).await?;
        full_text(&me, "TurnScope", "session").await?;
        full_text(&me, "TurnScope", "turn").await?;
        if me
            .part("fence")
            .await?
            .is_one_of(&[scope!("Fence")])
            .await?
        {
            return Ok(());
        }
        Err(wrong_type("TurnScope.fence must be a Fence"))
    }),
    flow!(scope!("Scope.is_local"), |call| async {
        is_local(&Live::argument(call, "self")).await
    }),
    flow!(scope!("Scope.home"), |call| async {
        let me = Live::argument(call, "self");
        Ok::<_, HermesError>(if is_local(&me).await? {
            me.field("agent").await?
        } else {
            Value::Null
        })
    }),
    flow!(scope!("Scope.for_turn"), |call| async {
        let me = Live::argument(call, "self");
        let known = (
            me.child("tenant").await?,
            me.child("agent").await?,
            me.child("actor").await?,
            me.given("session"),
            me.given("turn"),
            me.given("fence"),
        );
        let more = json!({
            "owner": me.child("owner").await?, "can_administer": me.field::<Value>("can_administer").await?,
        });
        Ok::<_, HermesError>(new(scope!("TurnScope"), known, more))
    }),
    flow!(scope!("TurnScope.for_turn"), |call| async {
        let me = Live::argument(call, "self");
        let given = |name: &str| me.given(name);
        let other =
            json!({"session": given("session"), "turn": given("turn"), "fence": given("fence")});
        Ok::<_, HermesError>(new("dataclasses:replace", [&me], other))
    }),
    flow!(scope!("_Change.__init__"), |call| async {
        let me = Live::argument(call, "self");
        me.set("fields", me.given("fields")).await?;
        me.set("owner", me.given("owner")).await?;
        me.set("token", None::<Value>).await
    }),
    flow!(scope!("_Change.resettable"), |call| async {
        can_end(&Live::argument(call, "self")).await
    }),
    flow!(scope!("StateToken.__init__"), |call| async {
        let me = Live::argument(call, "self");
        let change = me.given("change");
        me.set("_change", &change).await?;
        change
            .set("token", new("weakref:ref", [&me], json!({})))
            .await
    }),
    flow!(scope!("StateToken.reset"), |call| async {
        pop(&Live::argument(call, "self")).await
    }),
    flow!(scope!("StateToken.__enter__"), |call| async {
        Ok::<_, HermesError>(json!(Live::argument(call, "self")))
    }),
    flow!(scope!("StateToken.__exit__"), |call| async {
        pop(&Live::argument(call, "self")).await
    }),
    flow!(scope!("current_state"), |call| async {
        current(&Live::name(call, STATE))
            .await
            .map(|state| json!(state))
    }),
    flow!(scope!("current_scope"), |call| async {
        let state = current(&Live::name(call, STATE)).await?;
        state.child("scope").await.map(|scope| json!(scope))
    }),
    flow!(scope!("push_state"), |call| async {
        let fields = named(&Live::argument(call, "fields")).await?;
        push(&Live::name(call, STATE), fields)
            .await
            .map(|token| json!(token))
    }),
    flow!(scope!("pop_state"), |call| async {
        pop(&Live::argument(call, "token")).await
    }),
];

fn wrong_type(text: &str) -> HermesError {
    HermesError::new("builtins:TypeError", text)
}

async fn full_text(me: &Live<'_>, class: &str, field: &str) -> Step<()> {
    let value: Value = me.field(field).await?;
    if value.as_str().is_some_and(|text| !text.is_empty()) {
        return Ok(());
    }
    let text = format!("{class}.{field} must be a non-empty string");
    Err(HermesError::new("builtins:ValueError", text))
}

async fn is_local(scope: &Live<'_>) -> Step<bool> {
    let tenant: Value = scope.field("tenant").await?;
    Ok(tenant == "local")
}

/// A scope of a hosted agent must say who owns it. On an own computer it is the person who asks.
async fn check_scope(me: &Live<'_>) -> Step<()> {
    full_text(me, "Scope", "tenant").await?;
    full_text(me, "Scope", "agent").await?;
    let actor = me.child("actor").await?;
    let is_person = match &actor {
        Some(actor) if actor.is_one_of(&[scope!("Principal")]).await? => true,
        Some(actor) if actor.is_one_of(&[scope!("System")]).await? => false,
        _ => return Err(wrong_type("Scope.actor must be a Principal or a System")),
    };
    let owner = me.child("owner").await?;
    let rights: Value = me.field("can_administer").await?;
    if owner.is_none() || rights.is_null() {
        if !is_local(me).await? {
            let text = "a hosted Scope must name its owner and whether it may administer";
            return Err(HermesError::new("builtins:ValueError", text));
        }
        // The object does not let anybody change it, so its own way to set a field refuses this.
        let set = me.other("builtins:object.__setattr__");
        if owner.is_none() {
            let owner = if is_person {
                actor
            } else {
                Some(me.other(scope!("LOCAL_OWNER")))
            };
            set.call::<()>("", (me, "owner", owner)).await?;
        }
        if rights.is_null() {
            set.call::<()>("", (me, "can_administer", true)).await?;
        }
    }
    let owner = me.child("owner").await?;
    let owners = [scope!("Principal"), scope!("Group")];
    let is_owner = match &owner {
        Some(owner) => owner.is_one_of(&owners).await?,
        None => false,
    };
    if !is_owner {
        return Err(wrong_type("Scope.owner must be a Principal or a Group"));
    }
    if !me.field::<Value>("can_administer").await?.is_boolean() {
        return Err(wrong_type("Scope.can_administer must be a bool"));
    }
    Ok(())
}

/// The change that is on top.
async fn top<'a>(near: &Live<'a>) -> Step<Option<Live<'a>>> {
    near.other(STATE).make("get", ()).await
}

async fn state_of<'a>(near: &Live<'a>, node: Option<&Live<'a>>) -> Step<Live<'a>> {
    match node {
        Some(node) => node.part("state").await,
        None => Ok(near.other(EMPTY)),
    }
}

/// What the current task works for: `scope`, `home`, `secrets` and `terminal`.
pub(crate) async fn current<'a>(near: &Live<'a>) -> Step<Live<'a>> {
    state_of(near, top(near).await?.as_ref()).await
}

/// Whether somebody still has the token that ends this change.
async fn can_end(change: &Live<'_>) -> Step<bool> {
    match change.child("token").await? {
        Some(token) => Ok(token.make("", ()).await?.is_some()),
        None => Ok(false),
    }
}

async fn is_same(one: Option<&Live<'_>>, other: Option<&Live<'_>>) -> Step<bool> {
    match (one, other) {
        (Some(one), Some(other)) => one.same(other).await,
        (one, other) => Ok(one.is_none() && other.is_none()),
    }
}

async fn node<'a>(
    near: &Live<'a>,
    state: &Live<'a>,
    change: &Live<'a>,
    parent: Option<&Live<'a>>,
) -> Step<Live<'a>> {
    near.other(scope!("_Node"))
        .part_of("", (state, change, parent))
        .await
}

/// Two changes of one owner that nobody can end any more become one. Otherwise a program that never ends its changes
/// has a longer chain each time.
async fn fold<'a>(near: &Live<'a>, top: Option<Live<'a>>) -> Step<Option<Live<'a>>> {
    let mut chain = Vec::new();
    let mut next = top;
    while let Some(node) = next {
        let change = node.part("change").await?;
        next = node.child("parent").await?;
        chain.push((node, change));
    }
    let mut rebuilt: Option<(Live<'a>, Live<'a>)> = None;
    let mut is_folded = false;
    for (current, change) in chain.into_iter().rev() {
        let Some((below, below_change)) = rebuilt else {
            rebuilt = Some((current, change));
            continue;
        };
        let owner = change.child("owner").await?;
        let is_one = !can_end(&change).await?
            && !can_end(&below_change).await?
            && is_same(owner.as_ref(), below_change.child("owner").await?.as_ref()).await?;
        rebuilt = Some(if is_one {
            let mut fields = fields_of(&below_change).await?;
            fields.extend(fields_of(&change).await?);
            let merged = near
                .other(scope!("_Change"))
                .part_of("", (fields, owner))
                .await?;
            let state = current.part("state").await?;
            is_folded = true;
            let parent = below.child("parent").await?;
            (node(near, &state, &merged, parent.as_ref()).await?, merged)
        } else if is_folded {
            let state = current.part("state").await?;
            (node(near, &state, &change, Some(&below)).await?, change)
        } else {
            (current, change)
        });
    }
    Ok(rebuilt.map(|(node, _)| node))
}

async fn fields_of(change: &Live<'_>) -> Step<Map<String, Value>> {
    match named(&change.part("fields").await?).await? {
        Value::Object(fields) => Ok(fields),
        _ => Ok(Map::new()),
    }
}

async fn replaced<'a>(state: &Live<'a>, fields: Value) -> Step<Live<'a>> {
    state
        .other("dataclasses:replace")
        .part_of_named("", [state], fields)
        .await
}

/// Gives the current task other fields until somebody ends the token.
pub(crate) async fn push<'a>(near: &Live<'a>, fields: Value) -> Step<Live<'a>> {
    let below = fold(near, top(near).await?).await?;
    let state = state_of(near, below.as_ref()).await?;
    let owner = state.child("scope").await?;
    let change = near
        .other(scope!("_Change"))
        .part_of("", (&fields, owner))
        .await?;
    let token = near
        .other(scope!("StateToken"))
        .part_of("", [&change])
        .await?;
    let state = replaced(&state, fields).await?;
    let top = node(near, &state, &change, below.as_ref()).await?;
    near.other(STATE).call::<Value>("set", [top]).await?;
    Ok(token)
}

/// The tenant and the agent of a scope.
async fn agent_of(scope: Option<&Live<'_>>) -> Step<Option<(Value, Value)>> {
    match scope {
        Some(scope) => Ok(Some((
            scope.field("tenant").await?,
            scope.field("agent").await?,
        ))),
        None => Ok(None),
    }
}

/// Ends one change. The later ones stay when the scope that they were made in is the same without it.
pub(crate) async fn pop(token: &Live<'_>) -> Step<()> {
    let ended = token.part("_change").await?;
    let before_node = top(token).await?;
    let (mut next, mut later) = (before_node.clone(), Vec::new());
    let node_of_it = loop {
        let Some(node) = next else {
            return Ok(());
        };
        let change = node.part("change").await?;
        if change.same(&ended).await? {
            break node;
        }
        later.push(change);
        next = node.child("parent").await?;
    };
    let before = state_of(token, before_node.as_ref())
        .await?
        .child("scope")
        .await?;
    let parent = node_of_it.child("parent").await?;
    let mut rebuilt = parent.clone();
    for change in later.into_iter().rev() {
        let state = state_of(token, rebuilt.as_ref()).await?;
        let owner = change.child("owner").await?;
        if is_same(state.child("scope").await?.as_ref(), owner.as_ref()).await? {
            let state = replaced(&state, fields_of(&change).await?.into()).await?;
            rebuilt = Some(node(token, &state, &change, rebuilt.as_ref()).await?);
        }
    }
    if let Some(before) = &before
        && !is_local(before).await?
    {
        let after = state_of(token, rebuilt.as_ref())
            .await?
            .child("scope")
            .await?;
        let agent = agent_of(Some(before)).await?;
        if agent_of(after.as_ref()).await? != agent {
            let base = state_of(token, parent.as_ref())
                .await?
                .child("scope")
                .await?;
            let bound = ended.part("fields").await?.make("get", ["scope"]).await?;
            let is_entered =
                agent_of(bound.as_ref()).await? == agent && agent_of(base.as_ref()).await? != agent;
            if !is_entered && let Some((tenant, agent)) = agent {
                let text = format!(
                    "a reset would leave hosted agent {} (tenant {}) from inside it; only the bind that entered it can",
                    repr(&agent),
                    repr(&tenant)
                );
                return Err(HermesError::new(scope!("ScopeSwitchRefused"), text));
            }
        }
    }
    token.other(STATE).call::<Value>("set", [rebuilt]).await?;
    Ok(())
}
