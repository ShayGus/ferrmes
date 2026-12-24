//! The one chat of a profile for messages of other bots. The first message makes it.

use serde_json::{Value, json};

use super::{
    KEPT, TITLE,
    door::{may, tip_of, tip_of_id},
    kept,
    outcome::titled,
    reason_of,
};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::Dictionary,
    },
    automation::tools::{refusal, refusal_of, storage, tracked_write},
    busy::{NONE, made, partial},
    python::{first_letters, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Items, Object, Tuple, is_true, is_word},
    },
    turn::tools::{attributes, is_dict, or_nothing, some, tell},
};

const LOOK: &str = "gateway.session_bot:_target.<locals>.look";
const FOUND: &str = "gateway.session_bot:_target.<locals>.found";
const DISPLACEABLE: &str = "gateway.session_bot:displaceable_bot_chat";
const DISPLACE: &str = "gateway.session_bot:_displace_bot_chat";
const RELEASE: &str = "gateway.session_bot:release_superseded_bot_chat";
const LOCAL_SOURCES: &str = "persistence.authority.vocabulary:LEGACY_LOCAL_SOURCES";
const HANDED_OFF: &str = "gateway.session_route_recovery:handed_off_ref";
const APP_OF: &str = "gateway.session_route_recovery:_messaging_platform";
/// The most letters in a title.
const LETTERS: usize = 100;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!("gateway.session_bot:_target", |call| async {
        let items = target(
            &Live::argument(call, "authority"),
            &Live::argument(call, "actor"),
        )
        .await?;
        Ok(Tuple { items })
    })
    .keeps(KEPT),
    inner!(LOOK, |call| async {
        let (owner, actor) = (
            Live::argument(call, "authority"),
            Live::argument(call, "actor"),
        );
        let store = storage(&owner).await?;
        let Some(row) = titled(&store).await? else {
            return Ok((true, Value::Null));
        };
        let find = owner.other(DISPLACEABLE);
        let subject: Value = actor.field("subject").await?;
        let displaced: Value = find.call("", (&owner, row, subject)).await?;
        Ok((!displaced.is_null(), displaced))
    })
    .keeps(KEPT),
    inner!(FOUND, |call| async {
        let items = found(
            &Live::argument(call, "authority"),
            &Live::argument(call, "actor"),
            Live::optional(call, "ref"),
        )
        .await?;
        Ok(Tuple { items })
    })
    .keeps(KEPT),
    flow!(DISPLACEABLE, |call, subject: Value| async {
        let owner = Live::argument(call, "authority");
        displaceable(&owner, &Live::argument(call, "row"), &subject).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:unadoptable_bot_chat",
        |call, title: Value| async {
            let (owner, actor) = (
                Live::argument(call, "authority"),
                Live::argument(call, "actor"),
            );
            if title != TITLE || !may(&actor, "session:create").await? {
                return Ok(Value::Null);
            }
            let subject: Value = actor.field("subject").await?;
            let rule = owner_rule(&owner).await?;
            if subject != rule.field::<Value>("host_subject").await? {
                return Ok(Value::Null);
            }
            let store = storage(&owner).await?;
            match titled(&store).await? {
                Some(row) => owner.function(DISPLACEABLE, (&owner, row, subject)).await,
                None => Ok(Value::Null),
            }
        }
    )
    .keeps(KEPT),
    flow!("gateway.session_bot:_row_fields", |call| async {
        fields_of_row(&Live::argument(call, "row")).await
    })
    .keeps(KEPT),
    flow!(RELEASE, |call, route: Value, session_id: Value| async {
        release(
            &Live::argument(call, "persistence"),
            &Live::argument(call, "store"),
            &route,
            &session_id,
        )
        .await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:release_superseded_bot_chat_at_boot",
        |call| async {
            let store = Live::argument(call, "persistence");
            let Some(row) = titled(&store).await? else {
                return Ok(());
            };
            let tip = store
                .make("sessions.get", [tip_of(&store, &row).await?])
                .await?;
            let route: Value = tip.as_ref().unwrap_or(&row).field("session_key").await?;
            let chats = Live::argument(call, "store");
            let id: Value = row.field("session_id").await?;
            let args = (&store, chats, route, id);
            tell(&store.other(RELEASE), "", args).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_kept_local_history",
        |call, row: Dictionary, subject: Value| async {
            let profile = Live::argument(call, "own_profile");
            is_kept(&profile, &row, &Live::argument(call, "rule"), &subject).await
        }
    )
    .keeps(&["own_profile", "rule"]),
    flow!(
        "gateway.session_bot:_moved_aside_by_this_door",
        |call, pinned: Value| async {
            let Some(holder) = Live::optional(call, "holder") else {
                return Ok(false);
            };
            let store = storage(&Live::argument(call, "authority")).await?;
            let id: Value = holder.field("session_id").await?;
            if pinned != id && pinned != tip_of_id(&store, &id).await? {
                return Ok(false);
            }
            let title: Value = match store.make("sessions.get", [id]).await? {
                Some(row) => row.field("title").await?,
                None => Value::Null,
            };
            Ok(or_nothing(&title).starts_with("Bot Chat ("))
        }
    )
    .keeps(KEPT),
    flow!(DISPLACE, |call, sid: Value| async {
        displace(&Live::argument(call, "store"), &sid).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_bot:_create_bot_chat",
        |call, displace: Value| async {
            create(
                &Live::argument(call, "authority"),
                &Live::argument(call, "actor"),
                displace,
            )
            .await
        }
    )
    .keeps(KEPT),
    flow!("gateway.session_bot:_bot_chat_creation_id", |call| async {
        creation_id(
            &Live::argument(call, "authority"),
            &Live::argument(call, "actor"),
        )
        .await
    })
    .keeps(KEPT),
];

async fn owner_rule<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    let rule = near.other("gateway.session_bot:owner_rule");
    rule.part_of("", ()).await
}

/// The chat, its state in this gateway, and its entry in the list of chats.
async fn target<'a>(owner: &Live<'a>, actor: &Live<'_>) -> Done<(Live<'a>, Live<'a>, Live<'a>)> {
    let known = json!({"authority": owner, "actor": actor});
    let look = must(owner.callback(LOOK, known, &[]).await?)?;
    let (must_make, displaced): (bool, Value) = look.call("", ()).await?;
    let mut chat = None;
    if must_make {
        chat = make(owner, actor, &displaced).await?;
    }
    let store = storage(owner).await?;
    if chat.is_none() && titled(&store).await?.is_none() {
        // The chat went to a person in the meantime and gave its title back.
        chat = make(owner, actor, &Value::Null).await?;
    }
    // Python runs this in one step, so the chat cannot move between the looks.
    let known = json!({"authority": owner, "actor": actor, "ref": chat});
    let find = must(owner.callback(FOUND, known, &[]).await?)?;
    let found = find.part_of("", ()).await?;
    let [chat, live, entry] = [0, 1, 2].map(|place| found.part_of("__getitem__", [place]));
    Ok((chat.await?, live.await?, entry.await?))
}

async fn make<'a>(owner: &Live<'a>, actor: &Live<'_>, displaced: &Value) -> Done<Option<Live<'a>>> {
    let create = owner.other("gateway.session_bot:_create_bot_chat");
    let named = json!({"displace": displaced});
    create.make_named("", (owner, actor), named).await
}

/// The parts of the chat. A new one is known already, and an old one can belong to a chat app now.
async fn found<'a>(
    owner: &Live<'a>,
    actor: &Live<'_>,
    new: Option<Live<'a>>,
) -> Done<(Live<'a>, Live<'a>, Live<'a>)> {
    let mut is_handed_off = false;
    let chat = if let Some(chat) = new {
        chat
    } else {
        let store = storage(owner).await?;
        let row = must(titled(&store).await?)?;
        let tip = tip_of(&store, &row).await?;
        let Some(row) = store.make("sessions.get", [tip]).await? else {
            let error = refusal_of("not_found", Some("session_id"));
            return Err(error.with("detail", "session_missing"));
        };
        let id: Value = row.field("session_id").await?;
        if let Some(chat) = owner.made_by(HANDED_OFF, (owner, &id)).await? {
            is_handed_off = true;
            chat
        } else {
            let find = "gateway.session_local_migration:resolve_local_target";
            must(owner.made_by(find, (owner, actor, id)).await?)?
        }
    };
    owner
        .make("authorize", (actor, &chat, "session:submit"))
        .await?;
    let id: Value = chat.field("session_id").await?;
    let live = owner.part_of("sessions.__getitem__", [id]).await?;
    let route: Value = live.field("route").await?;
    let find = "runner.session_store.lookup_by_session_key";
    let entry = owner.make(find, [route]).await?;
    let platform: Value = live.field("source.platform").await?;
    let is_right = is_word(&platform, "local") || is_handed_off;
    match entry {
        Some(entry) if is_right => Ok((chat, live, entry)),
        _ => Err(refusal("admission_conflict")),
    }
}

/// The columns of a row that the checks need.
async fn fields_of_row(row: &Live<'_>) -> Done<Dictionary> {
    let mapping = Object::name("collections.abc:Mapping");
    let is_mapping = row.function("builtins:isinstance", (row, mapping)).await?;
    if is_mapping {
        return row.function("builtins:dict", [row]).await;
    }
    let find = "gateway.session_local_migration:legacy_row";
    let mut fields: Dictionary = row.function(find, [row]).await?;
    fields.put("id", row.field::<Value>("session_id").await?);
    Ok(fields)
}

fn is_bound(row: &Dictionary) -> bool {
    or_nothing(&row.value("chat_id")).starts_with("local-")
}

/// The id of the conversation that has the title now, when no bot can ever write in it.
async fn displaceable(owner: &Live<'_>, row: &Live<'_>, subject: &Value) -> Done<Value> {
    let row = fields_of_row(row).await?;
    if is_bound(&row) {
        return Ok(Value::Null);
    }
    let id = row.value("id");
    let store = storage(owner).await?;
    let tip = tip_of_id(&store, &id).await?;
    let tip = match store.make("sessions.get", [tip]).await? {
        Some(tip) => Some(fields_of_row(&tip).await?),
        None => None,
    };
    if let Some(tip) = &tip
        && let Some(lane) = owner.made_by(HANDED_OFF, (owner, tip.value("id"))).await?
    {
        // A chat app has it. When the person there began a new one, a new chat for bots takes the title.
        let find = "gateway.session_route_recovery:superseded_hand_off";
        let is_over = owner.function(find, (owner, lane)).await?;
        return Ok(if is_over { id } else { Value::Null });
    }
    let Some(tip) = tip else {
        return Ok(Value::Null);
    };
    for candidate in [&row, &tip] {
        if is_bound(candidate) {
            return Ok(Value::Null);
        }
        let place = or_nothing(&candidate.value("chat_id"));
        let place = if place.is_empty() {
            candidate.value("id")
        } else {
            place.into()
        };
        let marks = store.part_of("bindings.binding_marks", [place]).await?;
        let [policy, legacy] = attributes(&marks, ["policy", "legacy"]).await?;
        if is_true(&policy) || is_true(&legacy) {
            return Ok(Value::Null);
        }
    }
    let profile = store.part_of("sessions.store_owner", ()).await?;
    let rule = owner_rule(owner).await?;
    let is_kept = is_kept(&profile, &tip, &rule, subject).await?;
    Ok(if is_kept { Value::Null } else { id })
}

/// A person moved to another conversation on a chat app. When the old one is the chat for bots, it gives its title back.
async fn release(store: &Live<'_>, chats: &Live<'_>, route: &Value, id: &Value) -> Done<()> {
    let root = first_of(store, id).await?;
    let Some(row) = store.make("sessions.get", [&root]).await? else {
        return Ok(());
    };
    let names = ["title", "created_source", "source"];
    let [title, created, source] = attributes(&row, names).await?;
    let is_local = || store.other(LOCAL_SOURCES);
    if title != TITLE
        || !is_local().says("__contains__", [created]).await?
        || store.made_by(APP_OF, [source]).await?.is_none()
    {
        return Ok(());
    }
    let now: Value = chats.call("peek_session_id", [route]).await?;
    if now.is_null() || first_of(store, &now).await? == root {
        return Ok(());
    }
    if store.function(DISPLACE, (store, &root)).await? {
        let (root, route) = (str_of(&root), str_of(route));
        tracing::info!(
            "Bot Chat {root} was handed off to {route} and that lane moved on: moved it aside"
        );
    }
    Ok(())
}

/// The first part of a conversation.
async fn first_of(store: &Live<'_>, id: &Value) -> Done<Value> {
    let Items(line) = store.call("lineage.lineage", [id]).await?;
    Ok(line.into_iter().next().unwrap_or_else(|| id.clone()))
}

/// Whether the owner of this computer, or the sender, can still open this old conversation. Then it keeps its title.
async fn is_kept(
    profile: &Live<'_>,
    row: &Dictionary,
    rule: &Live<'_>,
    subject: &Value,
) -> Done<bool> {
    let source = row.value("source");
    let local = profile.other(LOCAL_SOURCES);
    if !local.says("__contains__", [&source]).await? {
        return Ok(false);
    }
    let writer = row.value("user_id");
    let owner: Value = rule.field("host_subject").await?;
    if is_true(&writer) && is_foreign(row, rule, &owner, subject).await? {
        // Only the desktop app keeps the conversation of somebody else.
        return Ok(source == "desktop");
    }
    let first = if subject.is_null() { &writer } else { subject };
    let check = profile.other("session_rules.legacy_local:validate_legacy_row");
    for (place, person) in [first, &owner].into_iter().enumerate() {
        if place == 1 && person == first {
            continue;
        }
        let named = json!({"subject": person, "rule": rule});
        match check.make_named("", (profile, row), named).await {
            Err(error) if reason_of(profile, &error).await?.is_some() => {}
            done => return done.map(|_| true),
        }
    }
    Ok(false)
}

/// Whether the writer of a conversation is neither the owner of this computer nor the sender, but has some other name.
async fn is_foreign(
    row: &Dictionary,
    rule: &Live<'_>,
    owner: &Value,
    subject: &Value,
) -> Done<bool> {
    let writer = row.value("user_id");
    let label = "session_rules.legacy_local:legacy_account_label";
    if is_true(&rule.function(label, (row, rule)).await?) {
        return Ok(false);
    }
    let same = rule.other("session_rules.legacy_local:same_owner");
    for person in [Some(owner), some(subject)].into_iter().flatten() {
        if same.says("", (&writer, person, rule)).await? {
            return Ok(false);
        }
    }
    let parse = "gateway.session_identity:parse_authenticated_subject";
    Ok(rule.made_by(parse, [writer]).await?.is_none())
}

/// Gives a conversation another title, which a person can still find.
async fn displace(store: &Live<'_>, id: &Value) -> Done<bool> {
    let source: Value = match store.make("sessions.get", [id]).await? {
        Some(row) => row.field("source").await?,
        None => Value::Null,
    };
    let title = new_title(&or_nothing(&source), &str_of(id));
    store
        .says("sessions.retitle_canonical_bot_chat", (id, title))
        .await
}

fn new_title(source: &str, id: &str) -> String {
    let label = match source {
        "" | "api_server" | "bot_peer_dm" => "API",
        source => source,
    };
    let title = format!("Bot Chat ({label} {id})");
    if title.chars().count() <= LETTERS {
        return title;
    }
    format!("{}…)", first_letters(&title, LETTERS - 2))
}

/// Makes the chat, on the surface of the desktop app, because a person sees it there.
async fn create<'a>(
    owner: &Live<'a>,
    actor: &Live<'_>,
    displaced: Value,
) -> Done<Option<Live<'a>>> {
    if !may(actor, "session:create").await? {
        return Err(refusal("not_found"));
    }
    let store = storage(owner).await?;
    let new = made("asyncio:Lock", &NONE);
    let lock = kept(owner, "_titled_create_lock", new).await?;
    let work = async {
        if let Some(held) = titled(&store).await? {
            if displaced.is_null() || !is_still(owner, actor, &held, &displaced).await? {
                return Ok(None);
            }
            let id = str_of(&displaced);
            tracing::warn!(
                "Bot Chat title held by {id}, a conversation no FIFO can own: moving it aside"
            );
            let write = json!([Object::name(DISPLACE), store, displaced]);
            let write = made("functools:partial", &write);
            let run = owner.other("gateway.session_runtime_workers:tracked_write");
            let is_moved: bool = run.call("", (owner, write)).await?;
            // Another way of the gateway can free the title too, and then nobody has it.
            if !is_moved && titled(&store).await?.is_some() {
                return Ok(None);
            }
        }
        mint(owner, actor, &store).await.map(Some)
    };
    lock.hold("", work).await
}

/// Whether the same conversation has the title, and still nobody can write in it.
async fn is_still(
    owner: &Live<'_>,
    actor: &Live<'_>,
    held: &Live<'_>,
    displaced: &Value,
) -> Done<bool> {
    if held.field::<Value>("session_id").await? != *displaced {
        return Ok(false);
    }
    let subject: Value = actor.field("subject").await?;
    let now: Value = owner.function(DISPLACEABLE, (owner, held, subject)).await?;
    Ok(now == *displaced)
}

/// Writes the new chat. A chat that an older Hermes began to make goes on as it began.
async fn mint<'a>(owner: &Live<'a>, actor: &Live<'_>, store: &Live<'_>) -> Done<Live<'a>> {
    let id = creation_id(owner, actor).await?;
    let find = "gateway.session_local:staged_creation_source";
    let source: Value = owner.function(find, (owner, actor, &id, "gui")).await?;
    let home = made("pathlib:Path.home", &NONE);
    let home: String = owner.function("builtins:str", [home]).await?;
    let mut params = json!({"request_id": id, "source": source, "cwd": home});
    let find = "gateway.session_local:staged_creation_follows";
    if is_true(&owner.function(find, (owner, actor, &id)).await?) {
        params["follow_profile_config"] = true.into();
    }
    let stage = owner.other("gateway.session_local:stage_local_session");
    let mut chat = stage.part_of("", (owner, actor, params)).await?;
    if is_dict(&chat).await? {
        let commit = Object::name("gateway.session_local:commit_local_session");
        let epoch: Value = owner.field("epoch").await?;
        let named = json!({"epoch": epoch, "receipt": chat});
        let write = partial(owner, (commit, store), named).await?;
        tracked_write(owner, json!(write), json!({})).await?;
        let id = chat.part_of("__getitem__", ["session_id"]).await?;
        let restore = owner.other("gateway.session_local_recovery:restore_local_session");
        chat = restore.part_of("", (owner, id)).await?;
    }
    let title = Object::name("gateway.session_local_title:title_new_session");
    let write = partial(owner, (title, owner, &chat, TITLE), json!({})).await?;
    tracked_write(owner, json!(write), json!({})).await?;
    Ok(chat)
}

/// The name of the request that makes the chat. A chat that is deleted, has another title now, or went to a chat app is
/// used up, and the next name follows. An unfinished one goes on.
async fn creation_id(owner: &Live<'_>, actor: &Live<'_>) -> Done<Value> {
    let profile: String = owner.field("profile_id").await?;
    let base = format!("bot-chat:{profile}");
    let subject: Value = actor.field("subject").await?;
    let new = owner.other("persistence.authority.runtime:LocalGenerations");
    let named = json!({
        "profile_id": profile, "principal_id": subject, "base_request_id": base,
    });
    let chain = new.part_of_named("", (), named).await?;
    let store = storage(owner).await?;
    let mut named = json!({});
    loop {
        let pick = store
            .part_of_named("runtime.first_generation", [&chain], named)
            .await?;
        let number: i64 = pick.field("generation").await?;
        let is_used = match pick.child("row").await? {
            Some(row) => {
                let parts = ["title", "archived", "source"];
                let [title, archived, source] = attributes(&row, parts).await?;
                is_true(&title)
                    || is_true(&archived)
                    || owner.made_by(APP_OF, [source]).await?.is_some()
            }
            None => false,
        };
        if !is_used {
            let name = "persistence.authority.bindings:generation_request_id";
            return owner.function(name, (base, number)).await;
        }
        named = json!({"start": number + 1});
    }
}

#[cfg(test)]
mod tests {
    use super::new_title;

    #[test]
    fn a_title_says_where_the_conversation_came_from() {
        assert_eq!(new_title("", "api_1"), "Bot Chat (API api_1)");
        assert_eq!(new_title("telegram", "s1"), "Bot Chat (telegram s1)");
        let long = new_title("telegram", &"x".repeat(200));
        assert_eq!(long.chars().count(), 100);
        assert!(long.ends_with("x…)"));
    }
}
