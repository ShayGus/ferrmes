//! The keys that Hermes with Python made: the file `crypto.db` of mautrix. Without them other people would see a new
//! device, and Hermes could not read the messages that they encrypt for the old one.

use std::{error::Error, path::Path, time::SystemTime};

use matrix_sdk::ruma::{
    DeviceId, DeviceKeyAlgorithm, MilliSecondsSinceUnixEpoch, OwnedUserId, RoomId,
    SecondsSinceUnixEpoch, UserId,
};
use matrix_sdk_base::crypto::{
    olm::{
        Account, InboundGroupSession, PickledAccount, PickledInboundGroupSession, PickledSession,
        SenderData, Session,
    },
    types::{EventEncryptionAlgorithm, SigningKey, SigningKeys},
    vodozemac::{Curve25519PublicKey, Ed25519PublicKey, megolm, olm},
};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use sha2::{Digest, Sha256};

type Problem = Box<dyn Error + Send + Sync>;

/// The keys as they are in the old file.
pub(crate) struct Old {
    account: olm::Account,
    is_shared: bool,
    /// It changes with each change of the account.
    pub(crate) mark: Vec<u8>,
    sessions: Vec<OldSession>,
    rooms: Vec<OldRoom>,
    people: Vec<OwnedUserId>,
}

struct OldSession {
    sender: Curve25519PublicKey,
    session: olm::Session,
    made: SecondsSinceUnixEpoch,
    used: SecondsSinceUnixEpoch,
}

struct OldRoom {
    room: String,
    sender: Curve25519PublicKey,
    signer: Option<Ed25519PublicKey>,
    session: megolm::InboundGroupSession,
}

/// The same keys for the new store.
pub(crate) struct Converted {
    pub(crate) account: Account,
    pub(crate) sessions: Vec<Session>,
    pub(crate) rooms: Vec<InboundGroupSession>,
    pub(crate) people: Vec<OwnedUserId>,
}

fn open(file: &Path) -> Result<Option<Connection>, Problem> {
    if !file.exists() {
        return Ok(None);
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let file = Connection::open_with_flags(file, flags)?;
    let is_known = file
        .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'crypto_account'")?
        .exists([])?;
    Ok(is_known.then_some(file))
}

/// The device of the old account.
pub(crate) fn device(file: &Path, person: &str) -> Result<Option<String>, Problem> {
    let Some(file) = open(file)? else {
        return Ok(None);
    };
    let device = file
        .query_row(
            "SELECT device_id FROM crypto_account WHERE account_id = ?1",
            [person],
            |row| row.get(0),
        )
        .optional()?;
    Ok(device)
}

/// Reads all keys of a person. `secret` is `person:device`. An older Hermes used two other secrets.
pub(crate) fn read(file: &Path, person: &str, secret: &str) -> Result<Option<Old>, Problem> {
    let Some(file) = open(file)? else {
        return Ok(None);
    };
    let account: Option<(bool, Vec<u8>)> = file
        .query_row(
            "SELECT shared, CAST(account AS BLOB) FROM crypto_account WHERE account_id = ?1",
            [person],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((is_shared, locked)) = account else {
        return Ok(None);
    };
    let secrets = [
        secret.to_owned(),
        format!("{person}:default"),
        person.to_owned(),
    ];
    let mark = Sha256::digest(&locked).to_vec();
    let account = unlock(&locked, &secrets, olm::Account::from_libolm_pickle)
        .ok_or("the old keys open with no known secret (BAD_ACCOUNT_KEY)")?;
    Ok(Some(Old {
        account,
        is_shared,
        mark,
        sessions: sessions(&file, person, &secrets)?,
        rooms: rooms(&file, person, &secrets)?,
        people: people(&file)?,
    }))
}

/// Opens one old key with the first secret that fits.
fn unlock<T, E>(
    locked: &[u8],
    secrets: &[String],
    open: impl Fn(&str, &[u8]) -> Result<T, E>,
) -> Option<T> {
    let locked = std::str::from_utf8(locked).ok()?;
    secrets
        .iter()
        .find_map(|secret| open(locked, secret.as_bytes()).ok())
}

fn sessions(
    file: &Connection,
    person: &str,
    secrets: &[String],
) -> Result<Vec<OldSession>, Problem> {
    let mut rows = file.prepare(
        "SELECT session_id, sender_key, CAST(session AS BLOB), CAST(strftime('%s', created_at) AS INTEGER), \
         CAST(strftime('%s', MAX(last_encrypted, last_decrypted)) AS INTEGER) \
         FROM crypto_olm_session WHERE account_id = ?1",
    )?;
    let mut rows = rows.query([person])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let (id, sender, locked): (String, String, Vec<u8>) =
            (row.get(0)?, row.get(1)?, row.get(2)?);
        let Some(session) = unlock(&locked, secrets, olm::Session::from_libolm_pickle) else {
            unreadable("crypto_olm_session", &id);
            continue;
        };
        let time = |place| {
            let time: Option<i64> = row.get(place).ok().flatten();
            seconds(time)
        };
        found.push(OldSession {
            sender: Curve25519PublicKey::from_base64(&sender)?,
            session,
            made: time(3),
            used: time(4),
        });
    }
    Ok(found)
}

fn rooms(file: &Connection, person: &str, secrets: &[String]) -> Result<Vec<OldRoom>, Problem> {
    let mut rows = file.prepare(
        "SELECT session_id, sender_key, signing_key, room_id, CAST(session AS BLOB) \
         FROM crypto_megolm_inbound_session WHERE account_id = ?1 AND session IS NOT NULL",
    )?;
    let mut rows = rows.query([person])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let (id, sender): (String, String) = (row.get(0)?, row.get(1)?);
        let signer: Option<String> = row.get(2)?;
        let locked: Vec<u8> = row.get(4)?;
        let open = megolm::InboundGroupSession::from_libolm_pickle;
        let Some(session) = unlock(&locked, secrets, open) else {
            unreadable("crypto_megolm_inbound_session", &id);
            continue;
        };
        found.push(OldRoom {
            room: row.get(3)?,
            sender: Curve25519PublicKey::from_base64(&sender)?,
            signer: signer
                .as_deref()
                .map(Ed25519PublicKey::from_base64)
                .transpose()?,
            session,
        });
    }
    Ok(found)
}

fn unreadable(table: &str, id: &str) {
    tracing::warn!(
        "Matrix: {table} row {id} cannot be unpickled with the current or legacy key; leaving it in place, its \
         sessions are unrecoverable"
    );
}

/// The people whose devices the old client followed.
fn people(file: &Connection) -> Result<Vec<OwnedUserId>, Problem> {
    let mut rows = file.prepare("SELECT user_id FROM crypto_tracked_user")?;
    let rows = rows.query_map([], |row| row.get::<_, String>(0))?;
    let mut people = Vec::new();
    for person in rows {
        people.extend(UserId::parse(person?).ok());
    }
    Ok(people)
}

fn seconds(time: Option<i64>) -> SecondsSinceUnixEpoch {
    let time = time.and_then(|time| u32::try_from(time).ok());
    time.map_or_else(SecondsSinceUnixEpoch::now, |time| {
        SecondsSinceUnixEpoch(time.into())
    })
}

impl Old {
    pub(crate) fn convert(self, person: &UserId, device: &str) -> Result<Converted, Problem> {
        let now = MilliSecondsSinceUnixEpoch::from_system_time(SystemTime::now());
        let account = Account::from_pickle(PickledAccount {
            user_id: person.to_owned(),
            device_id: <&DeviceId>::from(device).to_owned(),
            pickle: self.account.pickle(),
            shared: self.is_shared,
            dehydrated: false,
            uploaded_signed_key_count: 0,
            creation_local_time: now.unwrap_or_else(MilliSecondsSinceUnixEpoch::now),
            fallback_key_creation_timestamp: None,
        })?;
        let keys = account.device_keys();
        let sessions = self.sessions.into_iter().map(|old| {
            let pickle = PickledSession {
                pickle: old.session.pickle(),
                sender_key: old.sender,
                created_using_fallback_key: false,
                creation_time: old.made,
                last_use_time: old.used,
            };
            Session::from_pickle(keys.clone(), pickle)
        });
        let sessions = sessions.collect::<Result<_, _>>()?;
        let mut rooms = Vec::new();
        for old in self.rooms {
            let signer = old
                .signer
                .map(|key| (DeviceKeyAlgorithm::Ed25519, SigningKey::from(key)));
            let pickle = PickledInboundGroupSession {
                pickle: old.session.pickle(),
                sender_key: old.sender,
                signing_key: signer.into_iter().collect::<SigningKeys<_>>(),
                sender_data: SenderData::legacy(),
                forwarder_data: None,
                room_id: RoomId::parse(old.room)?,
                imported: false,
                backed_up: false,
                history_visibility: None,
                algorithm: EventEncryptionAlgorithm::MegolmV1AesSha2,
                shared_history: false,
            };
            rooms.push(InboundGroupSession::from_pickle(pickle)?);
        }
        Ok(Converted {
            account,
            sessions,
            rooms,
            people: self.people,
        })
    }
}
