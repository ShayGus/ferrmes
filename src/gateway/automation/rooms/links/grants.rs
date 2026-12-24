//! The permits for one member of a room. The gateway of the member writes and signs a permit, and the gateway of the
//! room shows it with each turn. A permit is for one room, one member and one profile, and it ends by itself.

use base64::{
    Engine as _, alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use serde_json::{Value, json};

use super::{
    super::{checks::Check, plan::hashed},
    VERSION, catalog, digest,
    task::{Kind, checked},
};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    profiles::secrets::{hmac_sha256, is_same},
    python::{equal, number, parse, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Record, is_true, members},
    },
};

pub(super) const CHECK: Check<'_> = Check("gateway.hosted_room_peer:HostedRoomGrantError");
/// Tests put another clock at this name.
const CLOCK: &str = "gateway.hosted_room_peer:clock";
const POLICY_HASH: &str = "execution_policy_digest";
const SCOPE: [(&str, Kind); 8] = [
    ("grant_id", Kind::Name),
    ("room_id", Kind::Name),
    ("home_install_id", Kind::Name),
    ("authority_gateway_id", Kind::Name),
    ("authority_epoch", Kind::Number),
    ("member_id", Kind::Name),
    ("target_install_id", Kind::Name),
    ("target_profile", Kind::Name),
];
const PERMISSIONS: [&str; 4] = ["approve", "dispatch", "status", "stop"];
const TOKEN_BYTES: usize = 16 * 1024;
const LEAST_IN_SECRET: usize = 32;
const DAY: f64 = 24.0 * 60.0 * 60.0;
const MOST_FOR_TURNS: f64 = DAY;
const MOST_FOR_STATUS: f64 = 30.0 * DAY;
/// The clock of the other gateway can be a little behind.
const EARLY: f64 = 30.0;
/// The last bits of a text can be anything, as in Python.
/// `gateway.hosted_room_peer:_b64encode` of Hermes.
/// `gateway.hosted_room_peer:_b64decode` of Hermes.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::URL_SAFE,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.hosted_room_peer:issue_room_grant",
        |call,
         secret: Bytes,
         execution_policy_digest: Value,
         permissions: Value,
         issued_at: Value,
         ttl_seconds: Value,
         status_ttl_seconds: Value,
         status_expires_at: Value| async {
            if secret.0.len() < LEAST_IN_SECRET {
                return Err(CHECK.fail("room grant secret must be at least 32 bytes"));
            }
            let near = Live::name(call, CLOCK);
            let now: Value = near.call("", [issued_at]).await?;
            let times = Times::new(&now, &ttl_seconds, &status_ttl_seconds, &status_expires_at)?;
            let permissions = allowed(&permissions)?;
            let mut permit = Dictionary::default();
            permit.put("version", VERSION);
            for (field, kind) in SCOPE {
                permit.put(
                    field,
                    checked(kind, &call.get(field).unwrap_or_default(), field)?,
                );
            }
            let policy = if is_true(&execution_policy_digest) {
                execution_policy_digest
            } else {
                let profile = str_of(&permit.value("target_profile"));
                let policy = catalog::policy_of(&near, &profile);
                policy.await?[super::policy::HASH].take()
            };
            permit.put(POLICY_HASH, digest(&policy, POLICY_HASH)?);
            permit.put("permissions", permissions);
            permit.put("issued_at", times.start);
            permit.put("expires_at", times.end);
            permit.put("status_expires_at", times.last);
            signed(&secret.0, &permit)
        }
    ),
    flow!(
        "gateway.hosted_room_peer:verify_room_grant",
        |call,
         secret: Bytes,
         token: Value,
         dispatch: Record<Dictionary>,
         permission: String,
         now: Value| async {
            let near = Live::name(call, CLOCK);
            let permit = opened(&near, &secret.0, &token, &permission, now).await?;
            let task = dispatch.fields;
            if !equal(&permit.value("version"), &task.value("protocol_version")) {
                return Err(CHECK.fail("room grant protocol does not match dispatch"));
            }
            let scope = SCOPE.iter().map(|(field, _)| *field).skip(1);
            let is_same = |field: &str| equal(&permit.value(field), &task.value(field));
            if !scope.chain([POLICY_HASH]).all(is_same) {
                return Err(CHECK.fail("room grant scope does not match dispatch"));
            }
            Ok(permit)
        }
    ),
    flow!(
        "gateway.hosted_room_peer:decode_room_grant",
        |call, secret: Bytes, token: Value, permission: String, now: Value| async {
            let near = Live::name(call, CLOCK);
            opened(&near, &secret.0, &token, &permission, now).await
        }
    ),
    flow!(
        "gateway.hosted_room_peer:room_grant_hard_expiry",
        |call, token: Value, now: Value| async {
            // Only the member can read the permit for sure. This gateway only plans with its time.
            let end = claims(&token).and_then(|claims| {
                let end = claims.named("status_expires_at");
                number(end.or_else(|| claims.named("expires_at"))?)
            });
            if let Some(end) = end {
                return Ok(end);
            }
            let now: f64 = Live::name(call, CLOCK).call("", [now]).await?;
            Ok(now + MOST_FOR_STATUS)
        }
    ),
    plain!(
        "gateway.hosted_room_peer:room_grant_matches_scope",
        &[],
        |_call,
         token: Value,
         room_id: Value,
         member_id: Value,
         home_install_id: Value,
         authority_gateway_id: Value,
         authority_epoch: Value| {
            let expected = [
                ("room_id", room_id),
                ("member_id", member_id),
                ("home_install_id", home_install_id),
                ("authority_gateway_id", authority_gateway_id),
                ("authority_epoch", authority_epoch),
            ];
            claims(&token).is_some_and(|claims| {
                let mut expected = expected.iter();
                expected.all(|(field, value)| equal(&claims.value(field), value))
            })
        }
    ),
    flow!(
        "gateway.hosted_room_peer:room_grant_needs_dispatch_refresh",
        |call, token: Value, now: Value, leeway_seconds: Value| async {
            let end = claims(&token).and_then(|claims| number(&claims.value("expires_at")));
            let (Some(end), Some(early)) = (end, number(&leeway_seconds)) else {
                return Ok(true);
            };
            let now = Live::name(call, CLOCK).call::<Value>("", [now]).await;
            let now = crate::gateway::access::ask::except(now)?.ok();
            let now = now.as_ref().and_then(number);
            Ok(now.is_none_or(|now| now + early.max(0.0) >= end))
        }
    ),
];

/// The times of a permit in seconds.
struct Times {
    start: f64,
    /// Until here the room can ask for turns.
    end: f64,
    /// Until here the room can ask how a turn is, and stop it.
    last: f64,
}

impl Times {
    fn new(now: &Value, length: &Value, for_status: &Value, last: &Value) -> Done<Self> {
        let error = || CHECK.fail("room grant lifetime is invalid");
        let number = |value: &Value| number(value).filter(|number| number.is_finite());
        let start = number(now).ok_or_else(error)?;
        let length = number(length).ok_or_else(error)?;
        let last = if last.is_null() {
            let after = if for_status.is_null() {
                Some(length)
            } else {
                number(for_status)
            };
            after.map(|after| start + after)
        } else {
            number(last)
        };
        let last = last.filter(|last| last.is_finite()).ok_or_else(error)?;
        let end = start + length;
        let is_right = length > 0.0
            && length <= MOST_FOR_TURNS
            && last >= end
            && last <= start + MOST_FOR_STATUS;
        is_right
            .then_some(Self { start, end, last })
            .ok_or_else(error)
    }
}

/// The permissions in the order of the alphabet.
fn allowed(given: &Value) -> Done<Vec<&'static str>> {
    let given = members(given).map_or(&[][..], Vec::as_slice);
    let is_known = |one: &Value| PERMISSIONS.iter().any(|known| one == known);
    if given.is_empty() || !given.iter().all(is_known) {
        return Err(CHECK.fail("room grant permissions are invalid"));
    }
    let chosen = |known: &&str| given.iter().any(|one| one == known);
    Ok(PERMISSIONS.into_iter().filter(chosen).collect())
}

fn signed(secret: &[u8], permit: &Dictionary) -> Done<String> {
    // `gateway.hosted_room_peer:_canonical_json` of Hermes.
    let text = hashed(&json!(permit), true);
    let sign = hmac_sha256(secret, &[text.as_bytes()]);
    let token = format!("{}.{}", BASE64.encode(&text), BASE64.encode(sign));
    if token.len() > TOKEN_BYTES {
        return Err(CHECK.fail("room grant is too large"));
    }
    Ok(token)
}

/// The two parts of a permit. `gateway.hosted_room_peer:_split_token` of Hermes.
fn parts(token: &str) -> Done<(Vec<u8>, Vec<u8>)> {
    let parts = token.split_once('.');
    let (text, sign) = parts.ok_or_else(|| CHECK.fail("room grant is invalid"))?;
    let read = |part: &str| {
        let bytes = BASE64.decode(part);
        bytes.map_err(|_| CHECK.fail("room grant encoding is invalid"))
    };
    Ok((read(text)?, read(sign)?))
}

fn read(text: &[u8]) -> Option<Value> {
    let text = str::from_utf8(text).ok().filter(|text| text.is_ascii())?;
    parse(text).ok()
}

/// What a permit says about itself. Nobody checked its signature.
fn claims(token: &Value) -> Option<Dictionary> {
    let (text, _) = parts(token.as_str()?).ok()?;
    Dictionary::of(&read(&text)?)
}

/// What a permit says, when its signature is right and it allows this work now.
async fn opened(
    near: &Live<'_>,
    secret: &[u8],
    token: &Value,
    permission: &str,
    now: Value,
) -> Done<Dictionary> {
    let permit = verified(secret, token)?;
    let now: Value = near.call("", [now]).await?;
    let now = number(&now).filter(|now| now.is_finite());
    let now = now.ok_or_else(|| CHECK.fail("room grant clock is invalid"))?;
    allows(&permit, permission, now)?;
    Ok(permit)
}

fn verified(secret: &[u8], token: &Value) -> Done<Dictionary> {
    let token = token.as_str().filter(|token| token.len() <= TOKEN_BYTES);
    let token = token.ok_or_else(|| CHECK.fail("room grant is invalid"))?;
    let (text, sign) = parts(token)?;
    if !is_same(&hmac_sha256(secret, &[&text]), &sign) {
        return Err(CHECK.fail("room grant signature is invalid"));
    }
    let permit = read(&text).ok_or_else(|| CHECK.fail("room grant payload is invalid"))?;
    let known = SCOPE.iter().map(|(field, _)| *field);
    let more = [
        "version",
        POLICY_HASH,
        "permissions",
        "issued_at",
        "expires_at",
    ];
    let known: Vec<_> = known.chain(more).collect();
    let permit = Dictionary::of(&permit).filter(|permit| {
        let is_with_status = permit.has("status_expires_at");
        known.iter().all(|field| permit.has(field))
            && permit.0.len() == known.len() + usize::from(is_with_status)
    });
    permit.ok_or_else(|| CHECK.fail("room grant fields are invalid"))
}

fn allows(permit: &Dictionary, permission: &str, now: f64) -> Done<()> {
    let error = || CHECK.fail("room grant lifetime is invalid");
    let time = |field: &str| {
        let time = number(&permit.value(field)).filter(|time| time.is_finite());
        time.ok_or_else(error)
    };
    let (start, end) = (time("issued_at")?, time("expires_at")?);
    let last = if permit.has("status_expires_at") {
        time("status_expires_at")?
    } else {
        end
    };
    if start >= end || end > last {
        return Err(error());
    }
    let is_long = matches!(permission, "approve" | "status" | "stop");
    if now < start - EARLY || now >= if is_long { last } else { end } {
        return Err(CHECK.fail("room grant is expired or not active"));
    }
    let given = permit.value("permissions");
    let is_given = |given: &Vec<Value>| given.iter().any(|one| one == permission);
    if !given.as_array().is_some_and(is_given) {
        return Err(CHECK.fail("room grant does not allow this operation"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[u8] = &[7; 32];

    fn permit() -> Dictionary {
        let mut permit = Dictionary::default();
        permit.put("version", VERSION);
        for (field, _) in SCOPE {
            permit.put(field, "a");
        }
        permit.put("authority_epoch", 1);
        permit.put(POLICY_HASH, "c".repeat(64));
        permit.put("permissions", vec!["dispatch", "status"]);
        permit.put("issued_at", 1000.0);
        permit.put("expires_at", 2000.0);
        permit.put("status_expires_at", 3000.0);
        permit
    }

    #[test]
    fn a_permit_ends() {
        let token = signed(SECRET, &permit()).unwrap();
        let permit = verified(SECRET, &json!(token)).unwrap();
        for (permission, now, is_right) in [
            ("dispatch", 969.0, false),
            ("dispatch", 970.0, true),
            ("dispatch", 1999.0, true),
            ("dispatch", 2000.0, false),
            ("status", 2999.0, true),
            ("status", 3000.0, false),
            ("stop", 1500.0, false),
        ] {
            let done = allows(&permit, permission, now);
            assert_eq!(done.is_ok(), is_right, "{permission} {now}");
        }
    }

    #[test]
    fn a_changed_permit_is_refused() {
        let token = signed(SECRET, &permit()).unwrap();
        let text = |token: &str, secret: &[u8]| verified(secret, &json!(token)).unwrap_err().text();
        assert_eq!(text(&token, &[8; 32]), "room grant signature is invalid");
        let other = signed(&[8; 32], &permit()).unwrap();
        let (mine, sign) = (
            token.split_once('.').unwrap().0,
            other.split_once('.').unwrap().1,
        );
        let mixed = format!("{mine}.{sign}");
        assert_eq!(text(&mixed, SECRET), "room grant signature is invalid");
        assert_eq!(text("a", SECRET), "room grant is invalid");
        assert_eq!(text("a.!", SECRET), "room grant encoding is invalid");
        assert_eq!(text("e30.", SECRET), "room grant signature is invalid");
        let mut more = permit();
        more.put("more", 1);
        let more = signed(SECRET, &more).unwrap();
        assert_eq!(text(&more, SECRET), "room grant fields are invalid");
    }

    #[test]
    fn a_permit_is_never_too_long() {
        let new = |length: f64, last: Value| {
            Times::new(&json!(1000.0), &json!(length), &Value::Null, &last).is_ok()
        };
        assert!(new(60.0, Value::Null));
        assert!(new(60.0, json!(1060.0)));
        for (length, last) in [
            (0.0, Value::Null),
            (-1.0, Value::Null),
            (MOST_FOR_TURNS + 1.0, Value::Null),
            (60.0, json!(1059.0)),
            (60.0, json!(1001.0 + MOST_FOR_STATUS)),
            (60.0, json!({"$float": "nan"})),
        ] {
            assert!(!new(length, last.clone()), "{length} {last}");
        }
        assert_eq!(
            allowed(&json!(["stop", "approve"])).unwrap(),
            ["approve", "stop"]
        );
        allowed(&json!(["stop", "root"])).unwrap_err();
        allowed(&json!([])).unwrap_err();
    }
}
