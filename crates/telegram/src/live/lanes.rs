//! The order of the updates. The updates of one chat, or of one topic, come one after the other. Those of other chats
//! do not wait for them.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use ferrmes_objects::{Args, Object, Result, Val, World};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio_util::sync::CancellationToken;

use super::claims::object;

/// A chat and one of its topics.
type Lane = (i128, Option<String>);

/// `PerChatUpdateProcessor`
pub(super) struct Lanes {
    /// How many updates can be in work at the same time.
    places: Arc<Semaphore>,
    /// The function that finds a topic which began just now.
    adopt: Val,
    /// The last update of each lane.
    tails: Arc<Mutex<HashMap<Lane, CancellationToken>>>,
}

impl Object for Lanes {
    fn class(&self) -> &'static str {
        "plugins.platforms.telegram.update_admission:PerChatUpdateProcessor"
    }
}

/// The turn of one update. The next update of its lanes comes when this one and all before it are done.
pub(super) struct Turn {
    before: Vec<CancellationToken>,
    done: CancellationToken,
    lanes: Vec<Lane>,
    tails: Arc<Mutex<HashMap<Lane, CancellationToken>>>,
    _place: Option<OwnedSemaphorePermit>,
}

impl Turn {
    /// Waits for the updates before this one.
    pub(super) async fn begin(&self) {
        for before in &self.before {
            before.cancelled().await;
        }
    }
}

fn leave(
    done: &CancellationToken,
    lanes: &[Lane],
    tails: &Mutex<HashMap<Lane, CancellationToken>>,
) {
    done.cancel();
    let mut tails = tails.lock().unwrap_or_else(PoisonError::into_inner);
    for lane in lanes {
        // A later update has its own token there. That one is not done yet.
        if tails.get(lane).is_some_and(CancellationToken::is_cancelled) {
            tails.remove(lane);
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let (done, lanes) = (self.done.clone(), std::mem::take(&mut self.lanes));
        self.before.retain(|before| !before.is_cancelled());
        if self.before.is_empty() {
            leave(&done, &lanes, &self.tails);
            return;
        }
        // An update that ends too early gives its turn away only when the updates before it are done.
        let (before, tails) = (std::mem::take(&mut self.before), Arc::clone(&self.tails));
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                for before in before {
                    before.cancelled().await;
                }
                leave(&done, &lanes, &tails);
            });
        }
    }
}

fn part(value: &Val, name: &str) -> Val {
    let part = object(value).ok().and_then(|object| object.get(name));
    part.unwrap_or_default()
}

impl Lanes {
    pub(super) fn new(most: usize, adopt: Val) -> Self {
        Self {
            places: Arc::new(Semaphore::new(most)),
            adopt,
            tails: Arc::default(),
        }
    }

    /// Puts an update at the end of its lanes. Call it for one update after the other.
    pub(super) async fn enter(&self, update: &Val, world: &World) -> Result<Turn> {
        // Nobody closes the places.
        let place = Arc::clone(&self.places).acquire_owned().await.ok();
        let chat = part(&part(update, "effective_chat"), "id").int();
        let lanes = match chat {
            Some(chat) => {
                self.lanes(chat, &part(update, "effective_message"), world)
                    .await?
            }
            None => Vec::new(),
        };
        let done = CancellationToken::new();
        let mut tails = self.tails.lock().unwrap_or_else(PoisonError::into_inner);
        let before = lanes
            .iter()
            .filter_map(|lane| tails.insert(lane.clone(), done.clone()));
        Ok(Turn {
            before: before.collect(),
            done,
            tails: Arc::clone(&self.tails),
            lanes,
            _place: place,
        })
    }

    async fn lanes(&self, chat: i128, message: &Val, world: &World) -> Result<Vec<Lane>> {
        if !message.is_none() && !self.adopt.is_none() {
            let adopted = world.run(&self.adopt, Args::new([message.clone()])).await?;
            if !adopted.is_none() {
                // A message that belongs to a new topic must also wait for its chat.
                return Ok(vec![(chat, None), (chat, Some(adopted.to_text()))]);
            }
        }
        let is_topic = part(message, "is_topic_message").is_true()
            && !part(message, "forum_topic_created").is_true();
        let topic = part(message, "message_thread_id");
        let topic = (is_topic && !topic.is_none()).then(|| topic.to_text());
        Ok(vec![(chat, topic)])
    }
}

#[cfg(test)]
mod tests {
    use std::slice;

    use super::*;

    fn lanes() -> Lanes {
        Lanes::new(8, Val::None)
    }

    impl Lanes {
        /// A turn in these lanes, without an update.
        fn turn(&self, lanes: &[Lane]) -> Turn {
            let done = CancellationToken::new();
            let mut tails = self.tails.lock().unwrap();
            let before = lanes
                .iter()
                .filter_map(|lane| tails.insert(lane.clone(), done.clone()));
            Turn {
                before: before.collect(),
                done,
                tails: Arc::clone(&self.tails),
                lanes: lanes.to_vec(),
                _place: None,
            }
        }
    }

    async fn is_ready(turn: &Turn) -> bool {
        let time = std::time::Duration::from_millis(10);
        tokio::time::timeout(time, turn.begin()).await.is_ok()
    }

    #[tokio::test(start_paused = true)]
    async fn one_chat_keeps_its_order() {
        let (lanes, chat, other) = (lanes(), (5, None), (6, None));
        let first = lanes.turn(slice::from_ref(&chat));
        let second = lanes.turn(slice::from_ref(&chat));
        let third = lanes.turn(&[chat]);
        assert!(is_ready(&first).await);
        assert!(!is_ready(&second).await);
        assert!(is_ready(&lanes.turn(&[other])).await);
        // The second one ends early. The third one still waits for the first one.
        drop(second);
        assert!(!is_ready(&third).await);
        drop(first);
        assert!(is_ready(&third).await);
        drop(third);
        assert!(lanes.tails.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_topic_waits_for_its_chat() {
        let (lanes, chat, topic) = (lanes(), (5, None), (5, Some("7".to_owned())));
        let first = lanes.turn(slice::from_ref(&chat));
        let both = lanes.turn(&[chat, topic.clone()]);
        let next = lanes.turn(&[topic]);
        assert!(!is_ready(&both).await);
        assert!(!is_ready(&next).await);
        drop(first);
        assert!(is_ready(&both).await);
        assert!(!is_ready(&next).await);
        drop(both);
        assert!(is_ready(&next).await);
    }
}
