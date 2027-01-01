use std::time::{Duration, SystemTime};

use indexmap::IndexMap;

/// The ids of the messages that a channel already took. A chat app can send a message more than one time.
///
/// Hermes forgets an id only when there are too many of them, or when it comes again after its time. No ready cache
/// has this rule.
#[derive(Debug)]
pub struct SeenMessages {
    /// Each id with the time when it came.
    ids: IndexMap<String, SystemTime>,
    most: usize,
    kept_for: Duration,
}

impl SeenMessages {
    /// The number of ids that Hermes keeps.
    pub const MOST: usize = 2000;

    /// `most` is the number of ids that can stay. With 0, all of them stay until their time is over.
    #[must_use]
    pub fn new(most: usize, kept_for: Duration) -> Self {
        Self {
            ids: IndexMap::new(),
            most,
            kept_for,
        }
    }

    /// Says if the id came before, and keeps it. A message without an id is always new.
    pub fn is_repeat(&mut self, id: &str, now: SystemTime) -> bool {
        if id.is_empty() {
            return false;
        }
        if self
            .ids
            .get(id)
            .is_some_and(|came| self.is_fresh(*came, now))
        {
            return true;
        }
        self.ids.shift_remove(id);
        self.ids.insert(id.to_owned(), now);
        if self.ids.len() > self.most {
            self.forget(now);
        }
        false
    }

    /// Takes the ids that `other` still knows, with the time when they came.
    pub(crate) fn absorb(&mut self, other: &Self, now: SystemTime) {
        for (id, came) in &other.ids {
            if self.is_fresh(*came, now) {
                self.ids.entry(id.clone()).or_insert(*came);
            }
        }
    }

    /// The clock of a computer can go back, so an id can come from the future.
    fn is_fresh(&self, came: SystemTime, now: SystemTime) -> bool {
        !now.duration_since(came)
            .is_ok_and(|age| age >= self.kept_for)
    }

    /// Forgets the old ids. If that is not enough, it keeps the newest ones.
    fn forget(&mut self, now: SystemTime) {
        let mut ids = std::mem::take(&mut self.ids);
        ids.retain(|_, came| self.is_fresh(*came, now));
        self.ids = ids;
        if self.most > 0
            && let Some(too_many) = self.ids.len().checked_sub(self.most)
        {
            self.ids.sort_by_cached_key(|_, came| *came);
            self.ids.drain(..too_many);
        }
    }
}
