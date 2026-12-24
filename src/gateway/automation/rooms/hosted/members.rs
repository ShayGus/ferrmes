//! The bots of this computer that a group can have as members: the ones that this program serves, and the homes in
//! the settings. A folder of a profile alone is no member, because nobody would run its turns.

use serde_json::{Value, json};

use super::{
    super::{KEPT, checks::is_name},
    is_real,
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::refusal_with,
    python::{repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{HermesPath, Tuple, is_true},
    },
    turn::tools::attributes,
};

const MODULE: &str = "gateway.session_hosted_members";
const HOME_KEY: &str = "hermes_constants:hermes_home_key";
const SECTION: &str = "hosted_rooms.profiles";
/// The most letters of a wrong value that count, when the program looks if it said so before.
const LETTERS: usize = 200;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_hosted_members:member_roster",
        |call, siblings: Value| async {
            let owner = Live::argument(call, "authority");
            let items = roster(&owner, is_true(&siblings)).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_members:refuse_unseatable",
        |_call, members: Value, refused: Value| async {
            let refused = Dictionary::or_empty(Some(&refused));
            unseatable(&members, &refused).map_or(Ok(()), Err)
        }
    ),
    flow!("gateway.session_hosted_members:_served", |call| async {
        let served = Served::of(&Live::argument(call, "authority")).await?;
        Ok(Tuple {
            items: (served.own, served.homes, served.refused),
        })
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_members:_configured",
        |call, own: Value| async { settings(&Live::argument(call, "authority"), &own).await }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_hosted_members:_config_entry",
        |call, name: Value, value: Value, served: Value, seated: Value| async {
            let (served, seated) = (
                Dictionary::or_empty(Some(&served)),
                Dictionary::or_empty(Some(&seated)),
            );
            let near = Live::name(call, HOME_KEY);
            let entry = Entry::of(&near, &name, &value, &served, &seated).await?;
            Ok(Tuple {
                items: (entry.home, entry.reason, entry.detail),
            })
        }
    ),
    flow!(
        "gateway.session_hosted_members:_report",
        |call, own: Value, field: Value, value: Value, detail: Value| async {
            let near = Live::name(call, &format!("{MODULE}:_REPORTED"));
            report(&near, &own, &str_of(&field), &value, &str_of(&detail)).await
        }
    ),
];

/// The bots that this program serves, with their homes. A bot that has no name of its own is refused.
struct Served {
    own: Value,
    homes: Dictionary,
    refused: Dictionary,
}

impl Served {
    async fn of(owner: &Live<'_>) -> Done<Self> {
        let [runner, profile] = attributes(owner, ["runner", "profile_id"]).await?;
        let bots = "gateway.session_authorities:local_bots";
        let bots = owner.other(bots).part_of("", [runner]).await?;
        let mut found = Vec::new();
        for bot in bots.items().await? {
            let is_own = bot.part("authority").await?.same(owner).await?;
            let names = ["name", "home", "problem", "retiring"];
            found.push((is_own, attributes(&bot, names).await?));
        }
        let own = found.iter().find(|(is_own, _)| *is_own);
        let own = if let Some((_, [name, ..])) = own {
            name.clone()
        } else {
            // There is no list of profiles. The gateway still owns its rooms.
            let name = "gateway.session_authorities:served_profile_name";
            owner.function(name, [&profile]).await?
        };
        let (mut homes, mut refused) = (Dictionary::default(), Dictionary::default());
        for (is_own, [name, home, problem, is_leaving]) in found {
            if !problem.is_null() {
                let detail = str_of(&problem).replace(" yet", " in groups yet");
                refused.set(name, refused_with("invalid_params", "members", &detail));
            } else if is_own || !is_true(&is_leaving) {
                homes.set(name, home);
            }
        }
        if refused.get(&own).is_none() && homes.get(&own).is_none() {
            homes.set(own.clone(), path(owner, profile).await?);
        }
        Ok(Self {
            own,
            homes,
            refused,
        })
    }
}

async fn path(near: &Live<'_>, value: Value) -> Done<Value> {
    near.function("pathlib:Path", [value]).await
}

/// The reason, the field and the text of a refusal.
fn refused_with(reason: &str, field: &str, detail: &str) -> Value {
    json!(Tuple {
        items: (reason, field, detail),
    })
}

/// The homes of all members that are possible, and the names that a new member cannot have.
async fn roster(owner: &Live<'_>, has_siblings: bool) -> Done<(Dictionary, Dictionary)> {
    let Served {
        own,
        homes: served,
        mut refused,
    } = Served::of(owner).await?;
    let blocked = refused.clone();
    let mut homes = served.clone();
    if !has_siblings {
        homes.0.retain(|(name, _)| *name == own);
        for (name, _) in served.0.iter().filter(|(name, _)| *name != own) {
            let detail = "only a host-scoped connection seats a served profile without an entry";
            let why = refused_with("permission_denied", "members", detail);
            refused.set(name.clone(), why);
        }
    }
    let mut seated = Dictionary::default();
    for (name, home) in &served.0 {
        seated.set(owner.function(HOME_KEY, [home]).await?, name.clone());
    }
    let entries: Value = owner
        .function(&format!("{MODULE}:_configured"), (owner, &own))
        .await?;
    for (name, value) in Dictionary::or_empty(Some(&entries)).0 {
        if blocked.get(&name).is_some() {
            continue;
        }
        let field = format!("{SECTION}.{}", str_of(&name));
        let entry = Entry::of(owner, &name, &value, &served, &seated).await?;
        let why = entry.reason.zip(entry.detail);
        if has_siblings && served.get(&name).is_some() {
            // The program serves this bot, so its home counts and not the one of the settings.
            if let Some((_, detail)) = why {
                report(owner, &own, &field, &value, &detail).await?;
            }
        } else if let Some((reason, detail)) = why {
            report(owner, &own, &field, &value, &detail).await?;
            refused.set(name.clone(), refused_with(reason, &field, &detail));
            match entry.home {
                Some(home) => homes.set(name, home),
                None => homes.remove(&name),
            }
        } else if let Some(home) = entry.home {
            let key: Value = owner.function(HOME_KEY, [&home]).await?;
            homes.set(name.clone(), home);
            refused.remove(&name);
            if seated.get(&key).is_none() {
                seated.set(key, name);
            }
        }
    }
    Ok((homes, refused))
}

/// The error for the first member of this computer that cannot be in the group.
pub(in crate::gateway::automation::rooms) fn unseatable(
    members: &Value,
    refused: &Dictionary,
) -> Option<HermesError> {
    for (index, member) in members.as_array()?.iter().enumerate() {
        let Some(member) = Dictionary::of(member) else {
            continue;
        };
        let target = Dictionary::of(&member.value("target")).unwrap_or_default();
        if target.named("kind").is_some_and(|kind| kind != "local") {
            continue;
        }
        let profile = member.value("profile");
        let Some(name) = profile.as_str() else {
            continue;
        };
        if let Some(why) = refused.named(name) {
            let [reason, field, detail] = [0, 1, 2].map(|place| why["$tuple"][place].clone());
            let detail = format!("member {index} profile '{name}': {}", str_of(&detail));
            return Some(refusal_with(&str_of(&reason), field.as_str(), &detail));
        }
    }
    None
}

/// The part of the settings with the homes. A part without anything in it is empty.
async fn settings(owner: &Live<'_>, own: &Value) -> Done<Value> {
    let scope = owner.other("gateway.session_authorities:owner_scope");
    // The threads of the rooms do not have the settings of the caller.
    let read = async {
        let load = "gateway.run:_load_gateway_config";
        let config = owner.other(load).part_of("", ()).await?;
        config.call::<Value>("get", ["hosted_rooms"]).await
    };
    let section = scope.within("", [owner], read).await?;
    let profiles = match Dictionary::of(&section) {
        Some(section) => section.value("profiles"),
        None => section,
    };
    if profiles.is_null() {
        return Ok(json!({}));
    }
    if Dictionary::of(&profiles).is_some() {
        return Ok(profiles);
    }
    let detail = "must map profile names to profile homes";
    report(owner, own, SECTION, &profiles, detail).await?;
    Ok(json!({}))
}

/// One home of the settings. A wrong one can still have a home: a room that is there keeps such a member.
struct Entry {
    home: Option<Value>,
    reason: Option<&'static str>,
    detail: Option<String>,
}

impl Entry {
    fn wrong(home: Option<Value>, reason: &'static str, detail: impl Into<String>) -> Self {
        Self {
            home,
            reason: Some(reason),
            detail: Some(detail.into()),
        }
    }

    async fn of(
        near: &Live<'_>,
        name: &Value,
        value: &Value,
        served: &Dictionary,
        seated: &Dictionary,
    ) -> Done<Self> {
        let is_right = name.as_str().is_some_and(is_name) && value.is_string();
        if !is_right {
            let detail = "must map a profile name to a home";
            return Ok(Self::wrong(None, "invalid_params", detail));
        }
        let target: HermesPath = near.function("pathlib:Path", [value]).await?;
        if !target.path.is_absolute() || !is_real(near, &target).await? {
            let detail = "must be an absolute, resolved home";
            return Ok(Self::wrong(None, "invalid_params", detail));
        }
        let key: Value = near.function(HOME_KEY, [&target]).await?;
        let own = served.get(name);
        if let Some(home) = own
            && near.function::<Value>(HOME_KEY, [home]).await? != key
        {
            let detail = "this gateway serves that profile from another home";
            return Ok(Self::wrong(None, "permission_denied", detail));
        }
        if let Some(other) = seated.get(&key).filter(|other| *other != name) {
            // The turns would go to that bot with the wrong name, and each of them would fail.
            let detail = format!("names the home already seated as '{}'", str_of(other));
            return Ok(Self::wrong(Some(json!(target)), "invalid_params", detail));
        }
        Ok(Self {
            home: Some(own.cloned().unwrap_or_else(|| json!(target))),
            reason: None,
            detail: None,
        })
    }
}

/// Writes one line about a wrong part of the settings. The program reads the settings again and again, so it writes
/// the line one time for each value.
async fn report(
    near: &Live<'_>,
    own: &Value,
    field: &str,
    value: &Value,
    detail: &str,
) -> Done<()> {
    let known = near.other(&format!("{MODULE}:_REPORTED"));
    let text: String = repr(value).chars().take(LETTERS).collect();
    let key = Tuple {
        items: (own, field, text, detail),
    };
    if !known.call::<bool>("__contains__", [&key]).await? {
        known.call::<()>("add", [&key]).await?;
        let own = str_of(own);
        tracing::warn!("Ignoring {field} for profile={own}: {detail}");
    }
    Ok(())
}
