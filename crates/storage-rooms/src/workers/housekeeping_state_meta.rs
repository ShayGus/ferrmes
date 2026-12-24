//! `persistence.housekeeping.state_meta` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.housekeeping.state_meta:StateMetaRepository.get`
fn state_meta_repository_get(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.state_meta:StateMetaRepository.set`
fn state_meta_repository_set(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.state_meta:StateMetaRepository.replace`
fn state_meta_repository_replace(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.state_meta:StateMetaRepository.set_at_admission_boundary`
fn state_meta_repository_set_at_admission_boundary(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.housekeeping.state_meta:StateMetaRepository.list_prefix`
fn state_meta_repository_list_prefix(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.housekeeping.state_meta:StateMetaRepository.get",
        state_meta_repository_get
    ),
    code!(
        "persistence.housekeeping.state_meta:StateMetaRepository.set",
        state_meta_repository_set
    ),
    code!(
        "persistence.housekeeping.state_meta:StateMetaRepository.replace",
        state_meta_repository_replace
    ),
    code!(
        "persistence.housekeeping.state_meta:StateMetaRepository.set_at_admission_boundary",
        state_meta_repository_set_at_admission_boundary
    ),
    code!(
        "persistence.housekeeping.state_meta:StateMetaRepository.list_prefix",
        state_meta_repository_list_prefix
    ),
];
