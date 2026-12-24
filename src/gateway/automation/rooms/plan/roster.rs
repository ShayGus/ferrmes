//! The members of a room, and who is meant by an `@` in a text.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;
use serde_json::{Value, json};

use super::{CHECK, Member, ROOM, Room, hashed, id, positive, record, text_or_empty};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    python::{pattern, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::{self, Items, Record, Tuple},
    },
};

const MOST_IN_NAME: usize = 200;
const FEWEST: usize = 2;
pub(super) const MOST: usize = 6;
/// The keys that only the list of a Desktop app has.
const OF_DESKTOP: [&str; 13] = [
    "connectionId",
    "connectionKind",
    "connectionLabel",
    "connection_id",
    "connection_kind",
    "connection_label",
    "remoteSource",
    "route",
    "sourceMissing",
    "sourceReachable",
    "sourceScoped",
    "targetProfile",
    "target_profile",
];
/// Python takes four other letters for `i`, `s` and `k` when it does not look at the case.
pub(super) static MENTION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        "@([A-Za-z0-9\u{130}\u{131}\u{17f}\u{212a}][A-Za-z0-9\u{130}\u{131}\u{17f}\u{212a}._:-]*)",
    )
});

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.hosted_room_discussion:validate_roster",
        |call, value: Value| async {
            let profiles = local_profiles(call).await?;
            let members = roster(&value, &profiles)?;
            let items = members.iter().map(Member::in_python).collect::<Vec<_>>();
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.hosted_room_discussion:validate_room",
        |call, value: Value| async {
            let profiles = local_profiles(call).await?;
            Ok(record(ROOM, room(&value, &profiles)?))
        }
    ),
    plain!(
        "gateway.hosted_room_discussion:resolve_mentions",
        &[],
        |_call, texts: Items<Value>, members: Items<Record<Member>>, default_all: bool| {
            let members: Vec<_> = members.0.iter().map(|member| &member.fields).collect();
            let texts = texts.0.iter().map(text_or_empty);
            let meant = mentioned(texts, &members, default_all);
            let items: Vec<_> = meant.into_iter().map(Member::in_python).collect();
            Tuple { items }
        }
    ),
];

/// The names of the profiles that this gateway serves.
pub(super) async fn local_profiles(call: &Call) -> Done<Vec<String>> {
    let given: Value = call.get("local_profiles").unwrap_or_default();
    let of = |names: &[Value]| {
        let names = names.iter().map(|name| id(name, "local profile"));
        names.collect::<Done<Vec<_>>>()
    };
    if let Some(names) = values::members(&given) {
        return of(names);
    }
    let near = Live::name(call, "builtins:list");
    of(&near.call::<Vec<Value>>("", [given]).await?)
}

/// `gateway.hosted_room_discussion:_validate_member_target` of Hermes.
fn target(value: &Value, profile: &str, locals: &[String], index: usize) -> Done<Value> {
    let local = || {
        if locals.iter().any(|local| local == profile) {
            return Ok(json!({"kind": "local", "profile": profile}));
        }
        let text = format!("member {index} profile '{profile}' is not local to this gateway");
        Err(CHECK.fail(text))
    };
    if value.is_null() {
        return local();
    }
    let Some(given) = Dictionary::of(value) else {
        return Err(CHECK.fail(format!("member {index} target must be an object")));
    };
    let kind = given.value("kind");
    let (kind, keys): (_, &[&str]) = match kind.as_str() {
        Some("local") => ("local", &["kind", "profile"]),
        Some("peer") => (
            "peer",
            &[
                "kind",
                "peer_id",
                "installation_id",
                "profile",
                "capability_digest",
            ],
        ),
        _ => {
            let text = format!("member {index} target kind must be local or peer");
            return Err(CHECK.fail(text));
        }
    };
    let target = CHECK.fields(value, &format!("member {index} {kind} target"), keys, &[])?;
    let own = id(
        &target.value("profile"),
        &format!("member {index} target profile"),
    )?;
    if own != profile {
        let text = format!("member {index} {kind} target profile does not match member profile");
        return Err(CHECK.fail(text));
    }
    if kind == "local" {
        return local();
    }
    let digest = target.value("capability_digest");
    let is_hash = |text: &str| text.len() == 64 && super::super::files::is_hex(text);
    if !digest.as_str().is_some_and(is_hash) {
        let text = format!("member {index} capability_digest must be a sha256 digest");
        return Err(CHECK.fail(text));
    }
    let part = |key: &str| id(&target.value(key), &format!("member {index} {key}"));
    Ok(json!({
        "kind": "peer", "peer_id": part("peer_id")?, "installation_id": part("installation_id")?,
        "profile": own, "capability_digest": digest,
    }))
}

/// `gateway.hosted_room_discussion:_validate_member` of Hermes.
fn member(value: &Value, index: usize, locals: &[String]) -> Done<Member> {
    let Some(given) = Dictionary::of(value) else {
        return Err(CHECK.fail(format!("member {index} must be an object")));
    };
    let of_desktop: Vec<_> = OF_DESKTOP
        .into_iter()
        .filter(|key| given.has(key))
        .collect();
    if !of_desktop.is_empty() {
        let keys = of_desktop.join(", ");
        let text = format!("member {index} contains cross-gateway fields: {keys}");
        return Err(CHECK.fail(text));
    }
    let required = ["member_id", "profile", "handle"];
    let label = format!("member {index}");
    let given = CHECK.fields(value, &label, &required, &["display_name", "target"])?;
    let part = |key: &str, word: &str| id(&given.value(key), &format!("{label} {word}"));
    let (member_id, profile) = (part("member_id", "id")?, part("profile", "profile")?);
    let handle = part("handle", "handle")?;
    let target = target(&given.value("target"), &profile, locals, index)?;
    let name = given.named("display_name").cloned();
    let name = name.unwrap_or_else(|| "".into());
    let Some(name) = name.as_str() else {
        return Err(CHECK.fail(format!("{label} display_name must be a string")));
    };
    let name = strip(name);
    if name.chars().count() > MOST_IN_NAME {
        return Err(CHECK.fail(format!("{label} display_name is too long")));
    }
    Ok(Member {
        member_id,
        profile,
        handle,
        display_name: name.to_owned(),
        target,
        aliases: Tuple { items: Vec::new() },
    })
}

/// The members of a room. No two of them have the same bot, id or name.
pub(super) fn roster(value: &Value, locals: &[String]) -> Done<Vec<Member>> {
    let Some(list) = value.as_array() else {
        return Err(CHECK.fail("members must be a list"));
    };
    if !(FEWEST..=MOST).contains(&list.len()) {
        let text = format!("members must contain between {FEWEST} and {MOST} entries");
        return Err(CHECK.fail(text));
    }
    let mut targets = HashSet::new();
    let mut ids = HashSet::new();
    // These two names are for all members.
    let mut handles = HashSet::from(["all".to_owned(), "everyone".to_owned()]);
    let has_hermes = locals
        .iter()
        .any(|local| local.eq_ignore_ascii_case("hermes"));
    let mut members = Vec::new();
    for (index, value) in list.iter().enumerate() {
        let mut member = member(value, index, locals)?;
        let is_local = member.target["kind"] == "local";
        if !targets.insert(hashed(&member.target, false).to_lowercase()) {
            let what = if is_local { "profiles" } else { "targets" };
            return Err(CHECK.fail(format!("member {what} must be unique")));
        }
        if !handles.insert(member.handle.to_lowercase()) {
            let text = "member handles must be unique and cannot reserve @all or @everyone";
            return Err(CHECK.fail(text));
        }
        if !ids.insert(member.member_id.to_lowercase()) {
            return Err(CHECK.fail("member ids must be unique"));
        }
        if is_local {
            let profile = member.profile.to_lowercase();
            let is_unnamed = profile == "default" && !has_hermes;
            member.aliases.items.push(profile);
            if is_unnamed {
                member.aliases.items.push("hermes".to_owned());
            }
        }
        members.push(member);
    }
    Ok(members)
}

/// An open room of this gateway.
pub(super) fn room(value: &Value, locals: &[String]) -> Done<Room> {
    let Some(given) = Dictionary::of(value) else {
        return Err(CHECK.fail("room must be an object"));
    };
    if !given.value("disbanded_at").is_null() {
        return Err(CHECK.fail("room is disbanded"));
    }
    let room_id = id(&given.value("room_id"), "room_id")?;
    let name = given.value("name");
    let name = strip(name.as_str().unwrap_or_default());
    if name.is_empty() {
        return Err(CHECK.fail("room name must be a non-empty string"));
    }
    if name.chars().count() > MOST_IN_NAME {
        return Err(CHECK.fail("room name is too long"));
    }
    let gateway_id = id(&given.value("authority_gateway_id"), "authority_gateway_id")?;
    let authority_epoch = positive(&given.value("authority_epoch"), "authority_epoch")?;
    let members = roster(&given.value("members"), locals)?;
    Ok(Room {
        room_id,
        name: name.to_owned(),
        members: Tuple {
            items: members.iter().map(Member::in_python).collect(),
        },
        gateway_id,
        authority_epoch,
    })
}

/// A name without its case.
pub(super) fn fold(text: &str) -> String {
    let text = text.replace('\u{17f}', "s").replace('\u{212a}', "k");
    text.to_lowercase().replace('ß', "ss")
}

/// The members that a text names. A handle wins over another name, and a name of two members means nobody.
pub(super) fn mentioned<'m>(
    texts: impl IntoIterator<Item = String>,
    members: &[&'m Member],
    is_for_all: bool,
) -> Vec<&'m Member> {
    let by_handle: HashMap<_, _> = members
        .iter()
        .map(|member| (fold(&member.handle), *member))
        .collect();
    let mut by_alias: HashMap<String, Option<&Member>> = HashMap::new();
    for member in members {
        for alias in &member.aliases.items {
            let key = fold(alias);
            let is_taken = by_handle.get(&key).is_some_and(|other| other != member);
            let other = by_alias.get(&key);
            let is_double = other.is_some_and(|other| other.is_none_or(|other| other != *member));
            by_alias.insert(key, (!is_taken && !is_double).then_some(*member));
        }
    }
    let (mut meant, mut is_everyone) = (HashSet::new(), false);
    for text in texts {
        for found in MENTION.captures_iter(&text) {
            let name = fold(&found[1]);
            if name == "all" || name == "everyone" {
                is_everyone = true;
            } else if let Some(member) = by_handle.get(&name) {
                meant.insert(&member.member_id);
            } else if let Some(Some(member)) = by_alias.get(&name) {
                meant.insert(&member.member_id);
            }
        }
    }
    let is_everyone = is_everyone || (is_for_all && meant.is_empty());
    let mut members = members.to_vec();
    members.retain(|member| is_everyone || meant.contains(&member.member_id));
    members
}

#[cfg(test)]
mod tests {
    use super::{super::tests::room as lab, *};

    fn names(texts: &[&str], is_for_all: bool) -> Vec<String> {
        let room = lab();
        let members: Vec<_> = room.members().collect();
        let texts = texts.iter().map(ToString::to_string);
        let meant = mentioned(texts, &members, is_for_all);
        meant.iter().map(|member| member.handle.clone()).collect()
    }

    #[test]
    fn a_name_with_a_sign_means_a_member() {
        assert_eq!(names(&["@Bob and @ADA, go"], false), ["ada", "bob"]);
        assert_eq!(names(&["nobody"], false), [""; 0]);
        assert_eq!(names(&["nobody"], true), ["ada", "bob", "cy"]);
        assert_eq!(names(&["@bob @all"], false), ["ada", "bob", "cy"]);
        assert_eq!(names(&["@dan"], true), ["ada", "bob", "cy"]);
    }

    #[test]
    fn two_members_are_different() {
        let member = |id: &str, profile: &str, handle: &str| json!({"member_id": id, "profile": profile, "handle": handle});
        let locals = ["a", "b"].map(str::to_owned);
        let text = |members: Value| roster(&members, &locals).unwrap_err().text();
        let twins = json!([member("1", "a", "x"), member("2", "a", "y")]);
        assert_eq!(text(twins), "member profiles must be unique");
        let twins = json!([member("1", "a", "x"), member("1", "b", "y")]);
        assert_eq!(text(twins), "member ids must be unique");
        let all = json!([member("1", "a", "x"), member("2", "b", "All")]);
        assert_eq!(
            text(all),
            "member handles must be unique and cannot reserve @all or @everyone"
        );
        let far = json!([member("1", "a", "x"), member("2", "c", "y")]);
        assert_eq!(
            text(far),
            "member 1 profile 'c' is not local to this gateway"
        );
        assert_eq!(
            text(json!([])),
            "members must contain between 2 and 6 entries"
        );
    }

    #[test]
    fn the_unnamed_default_bot_is_hermes() {
        let members = json!([
            {"member_id": "1", "profile": "default", "handle": "x"},
            {"member_id": "2", "profile": "b", "handle": "y"},
        ]);
        let locals = ["default", "b"].map(str::to_owned);
        let members = roster(&members, &locals).unwrap();
        assert_eq!(members[0].aliases.items, ["default", "hermes"]);
        assert_eq!(members[1].aliases.items, ["b"]);
    }
}
