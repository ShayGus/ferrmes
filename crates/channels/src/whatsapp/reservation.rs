//! The gateway's cross-process lock permits renewals by the same process.
//! A linked device may have only one local writer, including a pairing task
//! that is still flushing after the dashboard cancelled the call.
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use super::{
    WhatsAppSettings,
    session::{fatal, storage_error},
};
use crate::{ConnectError, Platform, platform_lock::Lease};

static ACTIVE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

struct Local(PathBuf);

impl Drop for Local {
    fn drop(&mut self) {
        ACTIVE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
    }
}

pub(super) struct Reservation(Option<(Lease, Local)>);

impl Reservation {
    pub(super) async fn acquire(settings: &WhatsAppSettings) -> Result<Self, ConnectError> {
        Self::reserve(settings, false).await
    }
    pub(super) async fn pairing(settings: &WhatsAppSettings) -> Result<Self, ConnectError> {
        Self::reserve(settings, true).await
    }
    async fn reserve(settings: &WhatsAppSettings, pairing: bool) -> Result<Self, ConnectError> {
        let dir = settings.session.clone();
        let mut lock = settings.lock.clone();
        lock.process_owner = pairing;
        let home = settings.home.clone();
        // A dropped waiter must not split publication of the on-disk lease
        // from ownership of its local guard.
        tokio::spawn(async move {
            if !ACTIVE
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(dir.clone())
            {
                return Err(fatal(
                    "whatsapp-session_lock",
                    "WhatsApp session is already in use by this gateway.",
                    true,
                ));
            }
            let local = Local(dir);
            let lease = lock
                .acquire(Platform::WhatsApp, &home, &local.0.to_string_lossy())
                .await?;
            Ok(Self(Some((lease, local))))
        })
        .await
        .map_err(storage_error)?
    }

    pub(super) async fn release(mut self) {
        if let Some((lease, local)) = self.0.take() {
            lease.release().await;
            drop(local);
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Some((lease, local)) = self.0.take() {
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    lease.release().await;
                    drop(local);
                });
            } else {
                drop(lease);
                drop(local);
            }
        }
    }
}
