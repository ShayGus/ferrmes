//! `persistence.core.health` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.core.health:StorageHealth.storage_state`
fn storage_health_storage_state(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.core.health:StorageHealth.probe`
fn storage_health_probe(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.core.health:StorageHealth.storage_state",
        storage_health_storage_state
    ),
    code!(
        "persistence.core.health:StorageHealth.probe",
        storage_health_probe
    ),
];
