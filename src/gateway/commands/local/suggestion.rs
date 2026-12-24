//! The next message that a person will probably write. The model guesses it after an answer, when the chat has no other
//! work, and the terminal shows it as grey text.

use serde_json::{Value, json};

use super::super::{
    loose::text,
    step::{Step, except, new},
};
use crate::gateway::{
    python::first_letters,
    rules::{Rule, live::Live, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_prompt_suggestion:retire_or_offer_at_idle",
        |call| {
            let authority = Live::argument(&call, "authority");
            let chat = Live::argument(&call, "ref");
            let args = (&authority, &chat, Live::argument(&call, "live"));
            let idle = async {
                let retire = "gateway.session_retirement:retire_at_idle";
                if is_true(&authority.function(retire, &args).await?) {
                    return Ok(Value::Null);
                }
                authority.function(OFFER, args).await
            };
            idle.await
        }
    ),
    function!(
        "gateway.session_prompt_suggestion:offer_after_idle",
        |call| {
            let offer = async {
                let chat = Live::argument(&call, "ref");
                let offer = Offer {
                    authority: Live::argument(&call, "authority"),
                    live: Live::argument(&call, "live"),
                    id: chat.field("session_id").await?,
                };
                offer.start().await.map(|()| Value::Null)
            };
            offer.await
        }
    ),
    function!(GUESS, |call| {
        let offer = Offer {
            authority: Live::argument(&call, "authority"),
            live: Live::argument(&call, "live"),
            id: call.get("session_id")?,
        };
        let capture = Live::argument(&call, "capture");
        let anchor = Live::argument(&call, "anchor");
        let guess = except(offer.guess(&capture, &anchor).await);
        guess.map(|guess| {
            if let Err(error) = guess {
                let id = text(&offer.id);
                tracing::warn!("prompt suggestion for {id} failed: {}", error.text());
            }
            Value::Null
        })
    }),
    function!(
        "gateway.session_prompt_suggestion:publish_suggestion",
        |call| {
            let offer = Offer {
                authority: Live::argument(&call, "authority"),
                live: Live::argument(&call, "live"),
                id: call.get("session_id")?,
            };
            let anchor = Live::argument(&call, "anchor");
            let capture = Live::optional(&call, "capture");
            offer.publish(&anchor, call.get("text")?, capture).await
        }
    ),
];

const OFFER: &str = "gateway.session_prompt_suggestion:offer_after_idle";
const GUESS: &str = "gateway.session_prompt_suggestion:offer_after_idle.<locals>.run";

/// The chat that gets the text.
struct Offer<'a> {
    authority: Live<'a>,
    live: Live<'a>,
    id: Value,
}

impl<'a> Offer<'a> {
    /// Asks the model in another thread. An error only means that there is no text.
    async fn start(&self) -> Step<()> {
        let id = text(&self.id);
        // `ref` is an argument of the function.
        let agent = self.authority.make("agent", [self.authority.given("ref")]);
        let agent = match except(agent.await)? {
            Ok(agent) => agent,
            Err(error) => {
                tracing::debug!("prompt suggestion: no agent for {id}: {}", error.text());
                return Ok(());
            }
        };
        let Some(agent) = agent else {
            return Ok(());
        };
        if let Err(error) = except(self.ask(agent).await)? {
            tracing::warn!("prompt suggestion for {id} not started: {}", error.text());
        }
        Ok(())
    }

    async fn ask(&self, agent: Live<'a>) -> Step<()> {
        let take = "gateway.session_prompt_suggestion:take_capture";
        let Some(capture) = agent.made_by(take, [&agent]).await? else {
            return Ok(());
        };
        // It is gone when the next question started.
        let Some(anchor) = self.live.child("event_stream.settled_turn").await? else {
            return Ok(());
        };
        let has_viewers = self.live.call("event_stream.fanout.has_transports", ());
        if !is_true(&has_viewers.await?) {
            return Ok(());
        }
        let known = json!({
            "authority": self.authority, "live": self.live, "session_id": self.id, "capture": capture,
            "anchor": anchor,
        });
        let run = agent.callback(GUESS, known, &[]).await?;
        let id = text(&self.id);
        let name = format!("prompt-suggestion-{}", first_letters(&id, 12));
        let named = json!({"target": run, "name": name, "daemon": true});
        let thread = new("threading:Thread", (), named);
        agent
            .function::<Value>("threading:Thread.start", [thread])
            .await?;
        Ok(())
    }

    /// The request of the model has the settings of the question before it.
    async fn guess(&self, capture: &Live<'_>, anchor: &Live<'_>) -> Step<()> {
        let settings = capture.part_of("context.copy", ()).await?;
        let predict = capture.other("gateway.session_prompt_suggestion:predict");
        let guess: Value = settings.call("run", (predict, capture)).await?;
        if is_true(&guess) {
            let show = "gateway.session_prompt_suggestion:publish_suggestion";
            let args = (
                &self.authority,
                &self.id,
                &self.live,
                anchor,
                guess,
                capture,
            );
            self.live.function::<Value>(show, args).await?;
        }
        Ok(())
    }

    /// Shows the text, but only while the chat waits after this same answer.
    async fn publish(
        &self,
        anchor: &Live<'_>,
        guess: Value,
        capture: Option<Live<'_>>,
    ) -> Step<bool> {
        let publish = async {
            let now = self.authority.make("sessions.get", [&self.id]).await?;
            let last = self.live.child("event_stream.settled_turn").await?;
            let (Some(now), Some(last)) = (now, last) else {
                return Ok(false);
            };
            if !now.same(&self.live).await? || !last.same(anchor).await? {
                return Ok(false);
            }
            let turn: Option<Live<'_>> = anchor.item(1).await?;
            let turn = match turn {
                Some(turn) => turn.field("turn_id").await?,
                None => Value::Null,
            };
            let named = json!({"event_type": "prompt.suggestion"});
            let args = (&self.id, json!({"text": guess, "turn_id": turn}));
            let publish = "event_stream.publish";
            let is_shown = self.live.call_named(publish, args, named).await?;
            let is_shown = is_true(&is_shown);
            if let Some(capture) = capture.filter(|_| is_shown) {
                let note = "gateway.session_prompt_suggestion:note_published";
                capture.function::<Value>(note, (&capture, guess)).await?;
            }
            Ok(is_shown)
        };
        self.live.hold("event_stream.lock", publish).await
    }
}
