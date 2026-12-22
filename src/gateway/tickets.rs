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
    use super::*;

    #[test]
    fn a_ticket_works_one_time() {
        let tickets = Tickets::default();
        let ticket = tickets.issue().unwrap();
        assert!(tickets.any_open());
        assert!(!tickets.redeem("another"));
        assert!(tickets.redeem(&ticket));
        assert!(!tickets.redeem(&ticket));
        assert!(!tickets.any_open());
    }

    #[test]
    fn an_old_ticket_does_not_work() {
        let tickets = Tickets::default();
        let ticket = tickets.issue().unwrap();
        for deadline in tickets.deadlines.lock().unwrap().values_mut() {
            *deadline = Instant::now();
        }
        assert!(!tickets.any_open());
        assert!(!tickets.redeem(&ticket));
    }

    #[test]
    fn the_number_of_open_tickets_has_a_limit() {
        let tickets = Tickets::default();
        for _ in 0..LIMIT {
            tickets.issue().unwrap();
        }
        assert_eq!(tickets.issue(), Err(TooManyTickets));
    }
}
