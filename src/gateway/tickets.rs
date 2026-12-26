//! One-use tickets. The control socket gives them out, and the WebSocket takes them back.
//!
//! Only this user can open the control socket, so a ticket proves that a connection to the open
//! network port also comes from this user.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};

use super::ids::random_hex;

/// How long a client can wait before it uses a ticket.
pub(super) const LIFETIME: Duration = Duration::from_secs(30);
const LIMIT: usize = 1024;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("bootstrap capacity exhausted")]
pub(super) struct TooManyTickets;

/// The tickets that are given out and not used. Only a hash of each one stays in memory.
#[derive(Default)]
pub(super) struct Tickets {
    deadlines: Mutex<HashMap<[u8; 32], Instant>>,
}

impl Tickets {
    pub(super) fn issue(&self) -> Result<String, TooManyTickets> {
        let ticket = random_hex();
        let now = Instant::now();
        let mut deadlines = self
            .deadlines
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        deadlines.retain(|_, deadline| *deadline > now);
        if deadlines.len() >= LIMIT {
            return Err(TooManyTickets);
        }
        deadlines.insert(hash(&ticket), now + LIFETIME);
        Ok(ticket)
    }

    /// Takes a ticket back. Returns whether it was good. It is not good a second time.
    pub(super) fn redeem(&self, ticket: &str) -> bool {
        let mut deadlines = self
            .deadlines
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        deadlines
            .remove(&hash(ticket))
            .is_some_and(|deadline| deadline > Instant::now())
    }

    /// Whether a client has a ticket that it can still use.
    pub(super) fn any_open(&self) -> bool {
        let now = Instant::now();
        let deadlines = self
            .deadlines
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        deadlines.values().any(|deadline| *deadline > now)
    }
}

fn hash(ticket: &str) -> [u8; 32] {
    Sha256::digest(ticket).into()
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    /// `test_ticket_atomic_single_use_profile_purpose_expiry_and_capacity` in `tests/gateway/test_runtime_bootstrap.py`
    /// of Hermes. A ticket of this gateway is always for a client and for its one profile, so the parts about the others
    /// are not here.
    #[test]
    fn a_ticket_is_for_one_client_and_for_30_seconds_and_their_number_has_a_limit() {
        let tickets = Tickets::default();
        let ticket = tickets.issue().unwrap();
        let grants = thread::scope(|scope| {
            [(); 8]
                .map(|()| scope.spawn(|| tickets.redeem(&ticket)))
                .map(|client| client.join().unwrap())
        });
        assert_eq!(grants.into_iter().filter(|is_good| *is_good).count(), 1);
        let expired = tickets.issue().unwrap();
        // 30 seconds later.
        for deadline in tickets.deadlines.lock().unwrap().values_mut() {
            *deadline -= Duration::from_secs(30);
        }
        assert!(!tickets.any_open());
        assert!(!tickets.redeem(&expired));
        for _ in 0..LIMIT {
            tickets.issue().unwrap();
        }
        assert_eq!(tickets.issue(), Err(TooManyTickets));
    }
}
