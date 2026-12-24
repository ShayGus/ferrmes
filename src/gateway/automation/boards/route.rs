//! Which app and which profile may send the news of a task. A wrong answer would write with the name of another bot.

use serde_json::{Value, json};

use super::{KEPT, filled};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Object, Set, Tuple, is_true, members, to_text},
    },
    turn::tools::{attributes, or_nothing, some, tell},
};

/// These kinds of chat have the id of the thread in `chat_id`, and not the id of the channel around it.
const THREADS: [&str; 5] = ["thread", "forum", "forum_post", "forum-post", "topic"];
const UNROUTABLE: &str = "gateway.kanban_watchers_notifier:_warn_unroutable_sub_once";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.kanban_watchers_notifier:_wake_scope_id",
        |call, sub: Dictionary| async {
            workspace_of(Live::optional(call, "adapter").as_ref(), &sub).await
        }
    )
    .keeps(KEPT),
    plain!(
        "gateway.kanban_watchers_notifier:_chat_type_of",
        &[],
        |call, sub: Dictionary, metadata: Dictionary| kind_of(&sub, &metadata)
    ),
    flow!(
        "gateway.kanban_watchers_notifier:_warn_anchorless_thread_sub_once",
        |call, sub: Dictionary, platform: Value| async {
            let metadata = metadata_of(&sub);
            if !is_in_thread(&sub, &metadata) || metadata.some("parent_chat_id").is_some() {
                return Ok(());
            }
            let warned = "gateway.kanban_watchers_notifier:_ANCHORLESS_WARNED";
            if !is_new(&Live::name(call, warned), &sub, &platform).await? {
                return Ok(());
            }
            tracing::warn!(
                "kanban notifier: subscription for {} on {} thread {} has no parent_chat_id anchor \
                 and matched no profile route; it will not be delivered. Re-subscribe with `hermes \
                 kanban notify-subscribe ... --parent-chat-id <channel id> [--guild-id <guild id>]`.",
                str_of(&sub.value("task_id")),
                str_of(&platform),
                str_of(&sub.value("chat_id"))
            );
            Ok(())
        }
    ),
    flow!(UNROUTABLE, |call,
                       sub: Dictionary,
                       platform: Value,
                       message: String,
                       extra_args: Value| async {
        let warned = "gateway.kanban_watchers_notifier:_UNROUTABLE_WARNED";
        if !is_new(&Live::name(call, warned), &sub, &platform).await? {
            return Ok(());
        }
        let app = to_text(&value_of(&platform)).unwrap_or_default();
        let first = [sub.value("task_id"), app.into(), sub.value("chat_id")];
        let more = members(&extra_args).cloned().unwrap_or_default();
        let values: Vec<_> = first.into_iter().chain(more).collect();
        tracing::warn!("{}", filled(&message, &values));
        Ok(())
    }),
    flow!(
        "gateway.kanban_watchers_notifier:_platform_names",
        |call| async {
            let items = names_in(&Live::argument(call, "mapping")).await?;
            Ok(Set {
                items,
                is_frozen: false,
            })
        }
    )
    .keeps(&["mapping"]),
    flow!(
        "gateway.kanban_watchers_notifier:_adapter_for_subscription",
        |call, platform: Value, sub: Dictionary, owner_profile: Value| async {
            let run = Live::argument(call, "runner");
            app_for(&run, &platform, &sub, owner_profile).await
        }
    )
    .keeps(&["runner"]),
];

pub(super) fn metadata_of(sub: &Dictionary) -> Dictionary {
    sub.part("delivery_metadata")
}

/// The kind of the chat. It is empty when nobody said it.
fn kind_of(sub: &Dictionary, metadata: &Dictionary) -> String {
    let kind = sub.some("chat_type").or_else(|| metadata.some("chat_type"));
    strip(&kind.map_or_default(str_of)).to_lowercase()
}

fn is_in_thread(sub: &Dictionary, metadata: &Dictionary) -> bool {
    sub.some("thread_id").is_some() || THREADS.contains(&kind_of(sub, metadata).as_str())
}

/// Each subscription gets a warning only one time.
async fn is_new(warned: &Live<'_>, sub: &Dictionary, platform: &Value) -> Done<bool> {
    let thread = or_nothing(&sub.value("thread_id"));
    let key = Tuple {
        items: (sub.value("task_id"), platform, sub.value("chat_id"), thread),
    };
    if warned.says("__contains__", [&key]).await? {
        return Ok(false);
    }
    tell(warned, "add", [key]).await?;
    Ok(true)
}

/// The value of a member of an enumeration, or the value itself.
fn value_of(platform: &Value) -> Value {
    let member = platform
        .get("v")
        .filter(|_| platform.get("$enum").is_some());
    member.unwrap_or(platform).clone()
}

/// The names of the apps in a dictionary of apps, in small letters.
pub(super) async fn names_in(apps: &Live<'_>) -> Done<Vec<String>> {
    let keys: Vec<Value> = apps.function("builtins:list", [apps]).await?;
    let mut names = Vec::new();
    for key in keys {
        let name = match to_text(&value_of(&key)) {
            Some(name) => name,
            None => apps.function("builtins:str", [key]).await?,
        };
        names.push(name.to_lowercase());
    }
    Ok(names)
}

/// The workspace of the chat, for example in Slack. The chat of the person has it in its key, so the wake needs it too.
pub(super) async fn workspace_of(app: Option<&Live<'_>>, sub: &Dictionary) -> Done<Option<String>> {
    let metadata = metadata_of(sub);
    let keys = ["scope_id", "guild_id", "slack_team_id", "team_id"];
    if let Some(name) = keys.iter().find_map(|key| metadata.some(key)) {
        return Ok(Some(str_of(name)));
    }
    let Some(app) = app else {
        return Ok(None);
    };
    let Some(find) = app.method("scope_id_for_chat").await? else {
        return Ok(None);
    };
    let chat = or_nothing(&sub.value("chat_id"));
    match except(find.call::<Value>("", [chat]).await)? {
        Ok(name) => Ok(some(&name).map(str_of)),
        Err(error) => {
            tracing::debug!(
                "kanban notifier: scope lookup failed for chat {}: {}",
                str_of(&sub.value("chat_id")),
                error.text()
            );
            Ok(None)
        }
    }
}

/// The app that may send this news. A profile without a bot of its own never gets the main bot without a route.
async fn app_for<'a>(
    run: &Live<'a>,
    platform: &Value,
    sub: &Dictionary,
    owner: Value,
) -> Done<Option<Live<'a>>> {
    let app = run
        .make("_authorization_adapter", (platform, &owner))
        .await?;
    let config = run.child("config").await?;
    let is_shared = match &config {
        Some(config) => is_true(&attributes(config, ["multiplex_profiles"]).await?[0]),
        None => false,
    };
    let (Some(config), true) = (config, is_shared) else {
        return Ok(app);
    };
    let first = run.make("adapters.get", [platform]).await?;
    if let Some(app) = app {
        let is_first = match &first {
            Some(first) => app.same(first).await?,
            None => false,
        };
        if !is_first {
            return Ok(Some(app));
        }
    }
    let names = ["_kanban_notifier_profile", "_primary_profile_name"];
    let [news, mut main] = attributes(run, names).await?;
    if !is_true(&main) {
        main = run.call("_active_profile_name", ()).await?;
    }
    let profile = [owner, news].into_iter().find(is_true);
    let profile = profile.unwrap_or_else(|| main.clone());
    let name = value_of(platform);
    // A profile with a bot of its own for this app never borrows the main one.
    if let Some(all) = run.child("_profile_adapters").await?
        && let Some(own) = all.make("get", [&profile]).await?
        && names_in(&own)
            .await?
            .contains(&str_of(&name).to_lowercase())
    {
        return Ok(None);
    }
    let place = Place::of(sub);
    if let Some(is_theirs) = by_route(run, &config, platform, sub, &place, &profile).await? {
        return Ok(first.filter(|_| is_theirs));
    }
    if profile == main {
        return Ok(first);
    }
    // The API has only ids of conversations and no chats, so the database of the profile must know this one.
    let is_theirs = name == "api_server" && {
        let check = "gateway.kanban_watchers_notifier:session_owned_by_profile";
        run.other(check)
            .says("", (config, profile, &place.chat))
            .await?
    };
    Ok(first.filter(|_| is_theirs))
}

/// Where the news goes.
struct Place {
    guild: Value,
    parent: Value,
    chat: Value,
    thread: Value,
    user: Value,
    is_in_thread: bool,
    /// The channel around the thread, when the person who subscribed said what kind of chat it is.
    known_parent: Value,
}

impl Place {
    fn of(sub: &Dictionary) -> Self {
        let metadata = metadata_of(sub);
        let or_none = |key: &str| sub.some(key).cloned().unwrap_or_default();
        let guild = metadata.some("scope_id").cloned();
        let is_in_thread = is_in_thread(sub, &metadata);
        // The column says `dm` when nobody said it, so only the metadata counts here.
        let stated = metadata.some("chat_type").map_or_default(str_of);
        let stated = strip(&stated).to_lowercase();
        let is_known = !stated.is_empty() && !THREADS.contains(&stated.as_str());
        let chat = sub.value("chat_id");
        Self {
            guild: guild.unwrap_or_else(|| metadata.value("guild_id")),
            parent: metadata.value("parent_chat_id"),
            thread: or_none("thread_id"),
            user: or_none("user_id"),
            known_parent: if is_in_thread && is_known {
                chat.clone()
            } else {
                Value::Null
            },
            is_in_thread,
            chat,
        }
    }
}

/// What the routes of the settings say, in their order. Nothing means that no route has this chat.
async fn by_route(
    run: &Live<'_>,
    config: &Live<'_>,
    platform: &Value,
    sub: &Dictionary,
    place: &Place,
    profile: &Value,
) -> Done<Option<bool>> {
    let Some(routes) = config.child("profile_routes").await? else {
        return Ok(None);
    };
    let name = value_of(platform);
    let or = |first: &Value, second: &Value| some(first).unwrap_or(second).clone();
    for route in routes.items().await? {
        let names = ["profile", "guild_id", "chat_id", "user_id"];
        let [owner, guild, chat, user] = attributes(&route, names).await?;
        let mut ask = json!({
            "guild_id": place.guild,
            "chat_id": place.chat,
            "thread_id": place.thread,
            "parent_chat_id": place.parent,
            "user_id": place.user,
        });
        if route.call_named("matches", [&name], ask.clone()).await? {
            if owner != *profile {
                let line = "kanban notifier: subscription for %s on %s chat %s is stamped with \
                    profile %s but a profile_routes entry pins that chat to profile %s; it will not \
                    be delivered. Re-subscribe with `hermes kanban notify-subscribe ... \
                    --notifier-profile %s`.";
                let args = (sub, platform, line, profile, &owner, &owner);
                run.function::<()>(UNROUTABLE, args).await?;
                return Ok(Some(false));
            }
            let homes = Object::name("gateway.run:_multiplex_profile_homes");
            let homes: Vec<Value> = run.other("operator:call").call("", (homes, config)).await?;
            let mut served = homes.iter().filter_map(|row| members(row)?.first());
            return Ok(Some(served.any(|name| name == profile)));
        }
        // An old subscription can miss an id. If this route could be the right one, nobody may send the news.
        let parent = or(&place.parent, &place.known_parent);
        let parent = match some(&parent) {
            None if place.is_in_thread => chat,
            _ => parent,
        };
        ask["guild_id"] = or(&place.guild, &guild);
        ask["parent_chat_id"] = parent;
        ask["user_id"] = or(&place.user, &user);
        if route.call_named("matches", [&name], ask).await? {
            return Ok(Some(false));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn place(sub: &Value) -> Place {
        Place::of(&Dictionary::or_empty(Some(sub)))
    }

    #[test]
    fn only_a_stated_kind_of_chat_names_the_channel_around_a_thread() {
        let sub = json!({"chat_id": "7", "thread_id": "9", "chat_type": "dm"});
        assert!(place(&sub).is_in_thread);
        assert_eq!(place(&sub).known_parent, Value::Null);
        let sub = json!({
            "chat_id": "7", "thread_id": "9", "delivery_metadata": {"chat_type": "Channel"},
        });
        assert_eq!(place(&sub).known_parent, "7");
        let sub = json!({"chat_id": "7", "delivery_metadata": {"chat_type": "channel"}});
        assert_eq!(place(&sub).known_parent, Value::Null);
    }

    #[test]
    fn an_empty_thread_is_no_thread() {
        let sub = json!({"chat_id": "7", "thread_id": "", "chat_type": "dm"});
        assert!(!place(&sub).is_in_thread);
        assert_eq!(place(&sub).thread, Value::Null);
        assert!(place(&json!({"chat_id": "7", "chat_type": " Topic "})).is_in_thread);
    }
}
