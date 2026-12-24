//! Voice channels. songbird does the work: the connection to the voice server, the encryption, and the packets of
//! sound in both directions. What the bot does with sound is here, as in Hermes.

pub mod audio;
pub mod client;
pub mod mixer;
pub mod play;
pub mod receiver;

use std::sync::{Mutex, MutexGuard, PoisonError};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
