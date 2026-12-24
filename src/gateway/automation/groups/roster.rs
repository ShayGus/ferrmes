//! The list of bots. The desktop app shows it, and asks for it every five seconds.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{
    KEPT,
    disk::{folders, has_avatar, meta, revisions},
    store_of,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::{Dictionary, is_dictionary},
    },
    automation::{bots::door::text_of, tools::refusal},
    busy::made,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Object, Tuple, is_true, members},
    },
    turn::tools::{attributes, some, tell},
};

const SERVED: &str = "gateway.session_authorities:served_profile_name";
const READ: &str = "gateway.session_group_controls:_read_bot_sessions";
const DEGRADED: &str = "gateway.session_group_controls:_DEGRADED";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_group_controls:_roster_siblings",
        |call, params: Dictionary| async {
            siblings(&Live::argument(call, "connection"), &params).await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_controls:_bot_sessions",
        |call| async {
            sessions(
                &Live::argument(call, "authority"),
                &Live::argument(call, "actor"),
            )
            .await
        }
    )
    .keeps(KEPT),
    flow!(READ, |call, subject: Value, operator: Value| async {
        let store = Live::argument(call, "store");
        let person = if is_true(&operator) {
            Value::Null
        } else {
            subject
        };
        let rule = made("gateway.session_group_controls:owner_rule", &json!([]));
        let named = json!({"owner_user_id": person, "owner": rule});
        let roster = store
            .part_of_named("sessions.roster_sessions", (), named)
            .await?;
        let mut answer = Dictionary::default();
        for name in ["last_session", "worker_session", "canonical_session"] {
            let row: Value = match roster.child(name).await? {
                Some(row) => store.function("dataclasses:asdict", [row]).await?,
                None => Value::Null,
            };
            answer.put(name, row);
        }
        Ok(answer)
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_group_controls:_sibling_sessions",
        |call| async {
            sibling_sessions(
                &Live::argument(call, "authority"),
                &Live::argument(call, "reader"),
            )
            .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_controls:_profiles",
        |call, home: HermesPath, params: Dictionary| async {
            let siblings = Live::argument(call, "siblings");
            let (owner, actor) = (
                Live::argument(call, "authority"),
                Live::argument(call, "actor"),
            );
            profiles(&owner, &actor, &home, &params, &siblings).await
        }
    )
    .keeps(KEPT),
];

/// The other bots that this gateway serves, and who reads their conversations. Only a program that sees the whole
/// computer reads them.
pub(super) async fn siblings<'a>(
    link: &Live<'a>,
    params: &Dictionary,
) -> Done<Vec<Tuple<(Live<'a>, Option<Live<'a>>)>>> {
    let (owner, actor) = (link.part("authority").await?, link.part("actor").await?);
    if owner.child("runner.session_authorities").await?.is_none() {
        return Ok(Vec::new());
    }
    let wants = params
        .named("include_sessions")
        .is_none_or(|wish| wish == true);
    let may_read = wants && link.is_on("host_scoped").await?;
    let runner = owner.part("runner").await?;
    let find = owner.other("gateway.session_authorities:local_bots");
    let bots = find.part_of("", [runner]).await?;
    let mut rows = Vec::new();
    for place in 0..bots.length().await? {
        let bot = bots.part_of("__getitem__", [place]).await?;
        let other = bot.part("authority").await?;
        if other.same(&owner).await? {
            continue;
        }
        let [problem] = attributes(&bot, ["problem"]).await?;
        let reader = if may_read && problem.is_null() {
            let names = ["subject", "capabilities", "transport_id"];
            let [subject, rights, way] = attributes(&actor, names).await?;
            let profile: Value = other.field("profile_id").await?;
            let new = owner.other("gateway.session_contract:SessionActor");
            Some(new.part_of("", (subject, profile, rights, way)).await?)
        } else {
            None
        };
        rows.push(Tuple {
            items: (bot, reader),
        });
    }
    Ok(rows)
}

/// The newest conversations of a bot. While its database does not change, the answer comes from the memory.
async fn sessions(owner: &Live<'_>, actor: &Live<'_>) -> Done<Dictionary> {
    let [subject, rights] = attributes(actor, ["subject", "capabilities"]).await?;
    let sees_all = members(&rights).is_some_and(|all| all.contains(&"session:operator".into()));
    let store = store_of(owner).await?;
    let place: Value = store.field("scope.profile_dir").await?;
    let read = json!([Object::name(READ), store, subject, sees_all]);
    let read = made("functools:partial", &read);
    let reader = Tuple {
        items: (subject, sees_all),
    };
    let find = "tui_gateway.profile_roster_cache:cached_reader_session_fields";
    owner.function(find, (place, reader, read)).await
}

/// The same for another bot. An error there costs only its own row.
async fn sibling_sessions(owner: &Live<'_>, reader: &Live<'_>) -> Done<Dictionary> {
    let [retires, is_over] = attributes(owner, ["retiring", "retired"]).await?;
    if is_true(&retires) || is_true(&is_over) {
        return Ok(Dictionary::default());
    }
    let broken = owner.other(DEGRADED);
    match except(sessions(owner, reader).await)? {
        Ok(rows) => {
            tell(&broken, "discard", [owner]).await?;
            Ok(rows)
        }
        Err(error) => {
            let profile: Value = owner.field("profile_id").await?;
            let line = format!(
                "Bots roster: {} is metadata-only, its session store did not answer ({})",
                str_of(&profile),
                error.text()
            );
            // One warning is enough until it works again.
            if broken.says("__contains__", [owner]).await? {
                tracing::debug!("{line}");
            } else {
                tracing::warn!("{line}");
            }
            tell(&broken, "add", [owner]).await?;
            Ok(Dictionary::default())
        }
    }
}

/// The list while it grows. A folder comes only one time.
struct Roster<'a> {
    near: Live<'a>,
    rows: Vec<Dictionary>,
    seen: Vec<PathBuf>,
}

/// The real place of a folder.
fn real(path: &Path) -> PathBuf {
    let real = path.canonicalize().or_else(|_| std::path::absolute(path));
    real.unwrap_or_else(|_| path.to_owned())
}

fn is_dict(value: &Value) -> bool {
    is_dictionary(value)
}

impl Roster<'_> {
    /// Adds a profile that is not in the list yet. It shows only what its file says about it, and its conversations
    /// when somebody may read them.
    async fn add(
        &mut self,
        name: &str,
        home: &Path,
        reach: Option<(&Live<'_>, &Live<'_>)>,
    ) -> Done<()> {
        let place = real(home);
        if self.seen.contains(&place) {
            return Ok(());
        }
        self.seen.push(place);
        let mut row = Dictionary::default();
        row.put("name", name);
        row.put("path", home.to_string_lossy().as_ref());
        row.put("is_default", name == "default");
        for key in ["model", "provider", "description", "display_name"] {
            row.put(key, "");
        }
        row.put("skill_count", 0);
        row.put("has_avatar", has_avatar(home));
        row.put("ui_meta_revisions", json!({}));
        if let Some((owner, reader)) = reach {
            row.update(sibling_sessions(owner, reader).await?);
        }
        let meta = meta(&self.near, name, &home.join("profile.yaml")).await?;
        if let Some(meta) = Dictionary::of(&meta) {
            let text = |key: &str| meta.some(key).map_or_default(str_of);
            row.put("description", strip(&text("description")));
            row.put("display_name", text("display_name"));
            add_look(&mut row, &meta);
        }
        self.rows.push(row);
        Ok(())
    }
}

/// How the desktop app shows the bot.
fn add_look(row: &mut Dictionary, meta: &Dictionary) {
    row.put("ui_meta_revisions", revisions(&meta.clone().into()));
    let look = meta.value("ui_meta");
    if is_dict(&look) {
        row.put("ui_meta", look);
    }
}

/// The row of the bot that this gateway belongs to.
async fn own_row(owner: &Live<'_>, home: &HermesPath) -> Done<Dictionary> {
    let name: String = owner.function(SERVED, [home]).await?;
    let find = owner.other("hermes_cli.profiles:_profile_info");
    let named = json!({"is_default": name == "default"});
    let about = find.part_of_named("", (&name, home), named).await?;
    let parts = [
        "is_default",
        "model",
        "provider",
        "description",
        "display_name",
        "skill_count",
    ];
    let mut row = Dictionary::default();
    row.put("name", name);
    row.put("path", home.path.to_string_lossy().as_ref());
    let empty = [
        Value::Null,
        Value::Null,
        Value::Null,
        "".into(),
        "".into(),
        0.into(),
    ];
    let known = attributes(&about, parts).await?;
    for ((part, value), empty) in parts.into_iter().zip(known).zip(empty) {
        let value = if empty.is_null() {
            value
        } else {
            some(&value).cloned().unwrap_or(empty)
        };
        row.put(part, value);
    }
    let path = home.path.join("profile.yaml");
    let meta: Value = if path.is_file() {
        let path = HermesPath { path };
        let text = json!({
            (NEW.as_str()): "pathlib:Path.read_text", "args": [path], "named": {"encoding": "utf-8-sig"},
        });
        owner.function("hermes_yaml:safe_load", [text]).await?
    } else {
        Value::Null
    };
    add_look(&mut row, &Dictionary::or_empty(Some(&meta)));
    row.put("has_avatar", has_avatar(&home.path));
    Ok(row)
}

/// All bots of this computer: the own one, those that this gateway serves, and all other profiles.
pub(super) async fn profiles(
    owner: &Live<'_>,
    actor: &Live<'_>,
    home: &HermesPath,
    params: &Dictionary,
    siblings: &Live<'_>,
) -> Done<Dictionary> {
    let wants = params.named("include_sessions").cloned();
    let Some(wants) = wants.map_or(Some(true), |wants| wants.as_bool()) else {
        return Err(refusal("invalid_params"));
    };
    let mut row = own_row(owner, home).await?;
    if wants {
        row.update(sessions(owner, actor).await?);
    }
    let mut roster = Roster {
        near: owner.clone(),
        rows: vec![row],
        seen: vec![real(&home.path)],
    };
    for place in 0..siblings.length().await? {
        let pair = siblings.part_of("__getitem__", [place]).await?;
        let bot = pair.part_of("__getitem__", [0]).await?;
        let reader = pair.make("__getitem__", [1]).await?;
        let folder: HermesPath = bot.field("home").await?;
        let name: String = owner.function(SERVED, [&folder]).await?;
        let other = bot.part("authority").await?;
        let reader = reader.as_ref().filter(|_| wants);
        let reach = reader.map(|reader| (&other, reader));
        roster.add(&name, &folder.path, reach).await?;
    }
    if let Some(service) = owner.child("hosted_room_service").await? {
        let homes: Dictionary = service.call("profile_homes", ()).await?;
        for (name, folder) in homes.0 {
            let folder = PathBuf::from(text_of(&folder));
            roster.add(&str_of(&name), &folder, None).await?;
        }
    }
    let find = "hermes_cli.profiles:_get_default_hermes_home";
    let root: HermesPath = owner.function(find, ()).await?;
    if root.path.is_dir() {
        roster.add("default", &root.path, None).await?;
    }
    let find = owner.other("gateway.session_group_controls:_named_profile_dirs");
    for folder in folders(&find).await? {
        let name = folder.path.file_name().unwrap_or_default();
        let name = name.to_string_lossy().into_owned();
        roster.add(&name, &folder.path, None).await?;
    }
    let find = "hermes_cli.install_identity:get_install_id";
    let id: Value = owner.function(find, ()).await?;
    let mut answer = Dictionary::default();
    answer.put("profiles", json!(roster.rows));
    answer.put("bot_mode_protocol", true);
    answer.put(
        "install_id",
        some(&id).cloned().unwrap_or_else(|| "".into()),
    );
    Ok(answer)
}
