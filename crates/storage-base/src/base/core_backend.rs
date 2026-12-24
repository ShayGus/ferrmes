//! `persistence.core.backend` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.core.backend:PersistenceStore.serves_same_store`
fn persistence_store_serves_same_store(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.core.backend:PersistenceBackend.open`
fn persistence_backend_open(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.core.backend:PersistenceBackend.open_store_admin`
fn persistence_backend_open_store_admin(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.core.backend:PersistenceBackend.open_profile_repair`
fn persistence_backend_open_profile_repair(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.core.backend:PersistenceBackend.reopen`
fn persistence_backend_reopen(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.core.backend:PersistenceBackend.close`
fn persistence_backend_close(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.core.backend:PersistenceStore.serves_same_store",
        persistence_store_serves_same_store
    ),
    code!(
        "persistence.core.backend:PersistenceBackend.open",
        persistence_backend_open
    ),
    code!(
        "persistence.core.backend:PersistenceBackend.open_store_admin",
        persistence_backend_open_store_admin
    ),
    code!(
        "persistence.core.backend:PersistenceBackend.open_profile_repair",
        persistence_backend_open_profile_repair
    ),
    code!(
        "persistence.core.backend:PersistenceBackend.reopen",
        persistence_backend_reopen
    ),
    code!(
        "persistence.core.backend:PersistenceBackend.close",
        persistence_backend_close
    ),
];
