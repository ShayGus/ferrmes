//! Where the keys are: `mautrix.util.async_db.Database` and `PgCryptoStore`. The library `matrix-sdk-sqlite` keeps them.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

use ferrmes_objects::{Args, Error, Names, Native, Object, Result, Val, World};
use futures_util::future::BoxFuture;
use matrix_sdk::ruma::UserId;
use matrix_sdk_base::crypto::store::{
    CryptoStore,
    types::{Changes, PendingChanges},
};
use matrix_sdk_sqlite::SqliteCryptoStore;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use crate::{
    errors::value,
    machine::failed,
    old_store::{self, Old},
};

const CLASS: &str = "mautrix.crypto.store.asyncpg:PgCryptoStore";
const FILE: &str = "mautrix.util.async_db:Database";

pub(crate) const NAMES: Names = &[
    (
        CLASS,
        Native::Class {
            bases: &[],
            make: |args, _| Box::pin(async move { Keys::made(&args) }),
        },
    ),
    (
        "mautrix.crypto.store.asyncpg:PgCryptoStore.upgrade_table",
        Native::Value(|| Val::None),
    ),
    (
        "mautrix.util.async_db:Database.create",
        Native::Function(|args, _| {
            Box::pin(async move {
                let url = args.need(0, "url")?.to_text();
                let path = url
                    .strip_prefix("sqlite:///")
                    .or(url.strip_prefix("sqlite:"));
                let path = path.ok_or_else(|| value(format!("Unknown database scheme {url}")))?;
                Ok(Val::object(File(path.into())))
            })
        }),
    ),
];

/// The database file of the library of Python. Rust reads it once, and keeps its own file next to it.
struct File(PathBuf);

impl Object for File {
    fn class(&self) -> &'static str {
        FILE
    }

    fn has(&self, name: &str) -> bool {
        ["start", "stop"].contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        _: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            if self.has(name) {
                Ok(world.later(async { Ok(Val::None) }))
            } else {
                Err(Error::no_field(FILE, name))
            }
        })
    }
}

/// The name of the value that says which keys of the old file are in the new one.
const TAKEN: &str = "ferrmes:taken";

/// `PgCryptoStore`
pub(crate) struct Keys {
    person: String,
    /// The text that opens the keys in the old file.
    secret: String,
    file: Arc<File>,
    device: Mutex<Option<String>>,
    /// Hermes deleted the keys, because they are for another device.
    is_deleted: AtomicBool,
}

impl Keys {
    fn made(args: &Args) -> Result {
        let file = args.named("db").and_then(Val::as_object::<File>);
        Ok(Val::object(Self {
            person: args.need(0, "account_id")?.to_text(),
            secret: args.need(1, "pickle_key")?.to_text(),
            file: file.ok_or_else(|| value("the store needs a database"))?,
            device: Mutex::default(),
            is_deleted: AtomicBool::new(false),
        }))
    }

    fn folder(&self) -> PathBuf {
        let name = utf8_percent_encode(&self.person, NON_ALPHANUMERIC);
        let folder = self.file.0.parent().unwrap_or_else(|| Path::new("."));
        folder.join(format!("rust-crypto-{name}"))
    }

    /// What the library of Python left for this account.
    async fn old(&self) -> Result<Option<Old>> {
        let (file, person, secret) = (
            self.file.0.clone(),
            self.person.clone(),
            self.secret.clone(),
        );
        let work = move || old_store::read(&file, &person, &secret);
        tokio::task::spawn_blocking(work)
            .await
            .map_err(|error| failed(&error))?
            .map_err(|error| failed(&error))
    }

    /// The store that is there already.
    async fn known(&self) -> Result<Option<SqliteCryptoStore>> {
        let folder = self.folder();
        let is_there = tokio::fs::try_exists(&folder).await;
        if !is_there.map_err(|error| failed(&error))? {
            return Ok(None);
        }
        let store = SqliteCryptoStore::open(folder, None).await;
        store.map(Some).map_err(|error| failed(&error))
    }

    /// Opens the store. It takes the keys of the old file when they are new to it.
    pub(crate) async fn open(&self, person: &UserId, device: &str) -> Result<SqliteCryptoStore> {
        let old = self.old().await?;
        let store = SqliteCryptoStore::open(self.folder(), None).await;
        let mut store = store.map_err(|error| failed(&error))?;
        let Some(old) = old else {
            return Ok(store);
        };
        let taken = store.get_custom_value(TAKEN).await;
        if taken.map_err(|error| failed(&error))?.as_deref() == Some(old.mark.as_slice()) {
            return Ok(store);
        }
        let mark = old.mark.clone();
        if !self.is_deleted.load(Relaxed) {
            let account = store.load_account().await.map_err(|error| failed(&error))?;
            if account.is_some() {
                // Hermes ran with Python again after Rust did, so the keys of Python are the newer ones.
                store = self.again(store).await?;
            }
            take(&store, old, person, device).await?;
        }
        let saved = store.set_custom_value(TAKEN, mark).await;
        saved.map_err(|error| failed(&error))?;
        Ok(store)
    }

    /// Puts the store away, and gives an empty one.
    async fn again(&self, store: SqliteCryptoStore) -> Result<SqliteCryptoStore> {
        store.close().await.map_err(|error| failed(&error))?;
        let folder = self.folder();
        tokio::fs::remove_dir_all(&folder)
            .await
            .map_err(|error| failed(&error))?;
        let store = SqliteCryptoStore::open(folder, None).await;
        store.map_err(|error| failed(&error))
    }

    async fn device_id(&self) -> Result<Option<String>> {
        if self.is_deleted.load(Relaxed) {
            return Ok(None);
        }
        if let Some(store) = self.known().await? {
            let account = store.load_account().await.map_err(|error| failed(&error))?;
            store.close().await.map_err(|error| failed(&error))?;
            if let Some(account) = account {
                return Ok(Some(account.device_id().to_string()));
            }
        }
        let file = self.file.0.clone();
        let person = self.person.clone();
        tokio::task::spawn_blocking(move || old_store::device(&file, &person))
            .await
            .map_err(|error| failed(&error))?
            .map_err(|error| failed(&error))
    }

    async fn delete(&self) -> Result<()> {
        self.is_deleted.store(true, Relaxed);
        if let Some(store) = self.known().await? {
            self.again(store).await?;
        }
        Ok(())
    }
}

/// Puts the keys of the old file into the new store.
async fn take(store: &SqliteCryptoStore, old: Old, person: &UserId, device: &str) -> Result<()> {
    let old = old
        .convert(person, device)
        .map_err(|error| failed(&error))?;
    let account = PendingChanges {
        account: Some(old.account),
    };
    store
        .save_pending_changes(account)
        .await
        .map_err(|error| failed(&error))?;
    let changes = Changes {
        sessions: old.sessions,
        inbound_group_sessions: old.rooms,
        ..Changes::default()
    };
    store
        .save_changes(changes)
        .await
        .map_err(|error| failed(&error))?;
    let people: Vec<_> = old.people.iter().map(|person| (&**person, true)).collect();
    store
        .save_tracked_users(&people)
        .await
        .map_err(|error| failed(&error))
}

impl Object for Keys {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn has(&self, name: &str) -> bool {
        [
            "open",
            "get_device_id",
            "put_device_id",
            "delete",
            "get_account",
            "put_account",
        ]
        .contains(&name)
    }

    fn call<'a>(
        self: Arc<Self>,
        name: &'a str,
        args: Args,
        world: &'a World,
    ) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            Ok(match name {
                "get_device_id" => world.later(async move {
                    let device = self.device_id().await?;
                    let mut own = self.device.lock().unwrap_or_else(PoisonError::into_inner);
                    if device.as_ref().is_some_and(|device| !device.is_empty()) {
                        *own = device;
                    }
                    Ok(own.clone().unwrap_or_default().into())
                }),
                "put_device_id" => {
                    let device = args.need(0, "device_id")?.to_text();
                    *self.device.lock().unwrap_or_else(PoisonError::into_inner) = Some(device);
                    world.later(async { Ok(Val::None) })
                }
                "delete" => world.later(async move { Ok(self.delete().await?.into()) }),
                // The old keys can be there under an older secret. Reading them tries all of them.
                "get_account" => world.later(async move {
                    let is_there = !self.is_deleted.load(Relaxed) && self.old().await?.is_some();
                    Ok(if is_there { true.into() } else { Val::None })
                }),
                "open" | "put_account" => world.later(async { Ok(Val::None) }),
                _ => return Err(Error::no_field(CLASS, name)),
            })
        })
    }
}
