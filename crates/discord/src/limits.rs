//! The rate limits of Discord: how many requests of one kind it takes in a time. This works as the
//! `Ratelimit` of `discord.py`, also in this: the request that uses the last free place ends only
//! when Discord takes requests again.

use crate::error::{Answer, Error, Result};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::time::Instant;

/// After this time without a request, a limit can be forgotten.
const UNUSED: Duration = Duration::from_mins(5);
/// How long a request waits for news when nothing says when the limit ends.
const NO_END_KNOWN: Duration = Duration::from_secs(30);

#[derive(Debug)]
struct State {
    limit: i64,
    remaining: i64,
    /// Requests on their way.
    outgoing: i64,
    reset_after: f64,
    expires: Option<Instant>,
    dirty: bool,
    last_request: Instant,
    waiting: VecDeque<oneshot::Sender<Result<()>>>,
}

#[derive(Debug)]
pub struct Limit {
    state: Mutex<State>,
    /// Held while one request waits for the end of the limit.
    sleeping: tokio::sync::Mutex<()>,
    longest_wait: Option<f64>,
}

impl State {
    fn reset(&mut self) {
        self.remaining = self.limit - self.outgoing;
        self.expires = None;
        self.reset_after = 0.0;
        self.dirty = false;
    }

    /// Lets up to `count` requests go on, or ends them with an error. One goes on in each case.
    fn wake(&mut self, count: i64, error: Option<&Error>) {
        let mut awake = 0;
        while let Some(one) = self.waiting.pop_front() {
            if one
                .send(error.map_or(Ok(()), |error| Err(error.clone())))
                .is_ok()
            {
                awake += 1;
            }
            if awake >= count {
                break;
            }
        }
    }
}

pub fn seconds(value: f64) -> Duration {
    Duration::try_from_secs_f64(value).unwrap_or_default()
}

impl Limit {
    pub fn new(longest_wait: Option<f64>) -> Arc<Self> {
        let state = State {
            limit: 1,
            remaining: 1,
            outgoing: 0,
            reset_after: 0.0,
            expires: None,
            dirty: false,
            last_request: Instant::now(),
            waiting: VecDeque::new(),
        };
        Arc::new(Self {
            state: Mutex::new(state),
            sleeping: tokio::sync::Mutex::new(()),
            longest_wait,
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn too_long(&self, wait: f64) -> Option<Error> {
        self.longest_wait
            .filter(|longest| *longest != 0.0 && wait > *longest)
            .map(|_| Error::rate_limited(wait))
    }

    /// Takes over what the headers of an answer say.
    pub fn update(&self, answer: &Answer) {
        let number = |name: &str, other: i64| {
            answer
                .header(name)
                .and_then(|text| text.parse().ok())
                .unwrap_or(other)
        };
        let after = answer
            .header("X-Ratelimit-Reset-After")
            .and_then(|text| text.parse::<f64>().ok());
        let reset_after = after.unwrap_or_else(|| {
            let end = answer
                .header("X-Ratelimit-Reset")
                .and_then(|text| text.parse::<f64>().ok());
            let now = chrono::Utc::now().timestamp_micros();
            #[expect(
                clippy::cast_precision_loss,
                reason = "a time in seconds with its fraction"
            )]
            end.map_or(0.0, |end| end - now as f64 / 1e6)
        });
        let mut state = self.state();
        state.limit = number("X-Ratelimit-Limit", 1);
        state.remaining = number("X-Ratelimit-Remaining", 0);
        if state.dirty {
            state.remaining = state.remaining.min(state.limit - state.outgoing);
        }
        state.dirty = true;
        state.reset_after = reset_after;
        state.expires = Some(Instant::now() + seconds(reset_after));
    }

    pub fn is_unused(&self) -> bool {
        let state = self.state();
        state.last_request.elapsed() >= UNUSED && state.outgoing == 0 && state.waiting.is_empty()
    }

    async fn refresh(&self) {
        let reset_after = self.state().reset_after;
        let error = self.too_long(reset_after);
        let sleeping = self.sleeping.lock().await;
        if error.is_none() {
            let reset_after = self.state().reset_after;
            tokio::time::sleep(seconds(reset_after)).await;
        }
        drop(sleeping);
        let mut state = self.state();
        state.reset();
        let count = state.remaining;
        state.wake(count, error.as_ref());
    }

    /// Waits until Discord takes another request of this kind.
    pub async fn place(self: &Arc<Self>) -> Result<Place> {
        {
            let mut state = self.state();
            let now = Instant::now();
            state.last_request = now;
            if state.expires.is_some_and(|expires| now > expires) {
                state.reset();
            }
            if let (Some(longest), Some(expires)) = (self.longest_wait, state.expires) {
                let wait = expires.saturating_duration_since(now).as_secs_f64();
                if wait > longest {
                    return Err(Error::rate_limited(wait));
                }
            }
        }
        loop {
            let mut turn = {
                let mut state = self.state();
                if state.remaining > 0 {
                    state.remaining -= 1;
                    state.outgoing += 1;
                    return Ok(Place {
                        limit: Some(Arc::clone(self)),
                    });
                }
                let (sender, receiver) = oneshot::channel();
                state.waiting.push_back(sender);
                Turn {
                    limit: self,
                    receiver,
                    taken: false,
                }
            };
            turn.wait().await?;
        }
    }
}

/// The turn of a waiting request. When the request ends before it uses its turn, the next one gets it.
struct Turn<'a> {
    limit: &'a Limit,
    receiver: oneshot::Receiver<Result<()>>,
    taken: bool,
}

impl Turn<'_> {
    async fn wait(&mut self) -> Result<()> {
        loop {
            let expires = self.limit.state().expires;
            let longest = expires.map_or(NO_END_KNOWN, |end| {
                end.saturating_duration_since(Instant::now())
            });
            if let Ok(turn) = tokio::time::timeout(longest, &mut self.receiver).await {
                self.taken = true;
                return turn.unwrap_or(Ok(()));
            }
            self.limit.refresh().await;
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        if self.taken {
            return;
        }
        self.receiver.close();
        if matches!(self.receiver.try_recv(), Ok(Ok(()))) {
            self.limit.state().wake(1, None);
        }
    }
}

/// The right to send one request.
pub struct Place {
    limit: Option<Arc<Limit>>,
}

impl Place {
    /// Gives the place back. Without another free place it waits for the end of the limit.
    pub async fn free(mut self) {
        if let Some(limit) = self.limit.take()
            && give_back(&limit)
        {
            limit.refresh().await;
        }
    }
}

/// Whether the caller has to wait for the end of the limit.
fn give_back(limit: &Limit) -> bool {
    let awake = limit.sleeping.try_lock().is_ok();
    let mut state = limit.state();
    state.outgoing -= 1;
    let free = state.remaining - state.outgoing;
    if !awake {
        return false;
    }
    if free <= 0 {
        return true;
    }
    if !state.waiting.is_empty() {
        let error = limit.too_long(state.reset_after);
        state.wake(free, error.as_ref());
    }
    false
}

impl Drop for Place {
    /// The request was stopped on its way.
    fn drop(&mut self) {
        if let Some(limit) = self.limit.take()
            && give_back(&limit)
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(async move { limit.refresh().await });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Kind;

    fn headers(limit: i64, remaining: i64, after: f64) -> Answer {
        let header = |name: &str, value: String| (name.to_owned(), value);
        Answer {
            status: 200,
            headers: vec![
                header("x-ratelimit-limit", limit.to_string()),
                header("x-ratelimit-remaining", remaining.to_string()),
                header("x-ratelimit-reset-after", after.to_string()),
            ],
            ..Answer::default()
        }
    }

    /// One request: it takes a place, gets an answer with these headers and gives the place back.
    async fn request(limit: &Arc<Limit>, answer: &Answer) -> Result<()> {
        let place = limit.place().await?;
        limit.update(answer);
        place.free().await;
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn the_last_place_waits_for_the_end_of_the_limit() {
        let (limit, start) = (Limit::new(None), Instant::now());
        request(&limit, &headers(2, 1, 5.0)).await.unwrap();
        assert_eq!(start.elapsed(), Duration::ZERO);
        request(&limit, &headers(2, 0, 4.0)).await.unwrap();
        assert_eq!(start.elapsed().as_secs(), 4);
        // The limit is over: both places are free again.
        let (one, two) = (limit.place().await.unwrap(), limit.place().await.unwrap());
        assert_eq!(start.elapsed().as_secs(), 4);
        drop((one, two));
    }

    #[tokio::test(start_paused = true)]
    async fn a_second_request_waits_until_the_first_knows_the_limit() {
        let (limit, start) = (Limit::new(None), Instant::now());
        let first = limit.place().await.unwrap();
        let second = tokio::spawn({
            let limit = Arc::clone(&limit);
            async move { limit.place().await.map(|_place| Instant::now()) }
        });
        tokio::time::sleep(Duration::from_secs(2)).await;
        limit.update(&headers(5, 4, 1.0));
        first.free().await;
        assert_eq!((second.await.unwrap().unwrap() - start).as_secs(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_wait_that_is_too_long_is_an_error() {
        let limit = Limit::new(Some(30.0));
        request(&limit, &headers(1, 0, 60.0)).await.unwrap();
        let error = request(&limit, &headers(1, 0, 60.0)).await;
        // The limit was reset without a wait, as in discord.py, so the next request is free.
        assert_eq!(error, Ok(()));
        let place = limit.place().await.unwrap();
        limit.update(&headers(1, 0, 60.0));
        let error = limit.place().await.map(|_| ()).unwrap_err();
        assert_eq!(
            (error.kind, error.to_string().as_str()),
            (
                Kind::RateLimited,
                "Too many requests. Retry in 60.00 seconds."
            )
        );
        drop(place);
    }

    #[tokio::test(start_paused = true)]
    async fn a_stopped_request_gives_its_turn_to_the_next() {
        let limit = Limit::new(None);
        let first = limit.place().await.unwrap();
        let wait = |limit: &Arc<Limit>| {
            let limit = Arc::clone(limit);
            tokio::spawn(async move { limit.place().await.map(|_| ()) })
        };
        let (second, third) = (wait(&limit), wait(&limit));
        tokio::task::yield_now().await;
        second.abort();
        assert!(second.await.unwrap_err().is_cancelled());
        limit.update(&headers(5, 4, 1.0));
        first.free().await;
        assert_eq!(third.await.unwrap(), Ok(()));
    }
}
