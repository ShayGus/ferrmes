//! A card with buttons that a command shows: who may tap it, and the command that a tap runs.
//!
//! The rules are from `gateway/approval_actor.py` and `gateway/slash_commands_model.py` of Hermes Agent v1.0.8 (MIT,
//! see test-kit/HERMES-LICENSE).

use std::sync::{Arc, Weak};

use ferrmes_approval::{
    AnswerPolicy, Answerer, PromptAuthority, SlashAccessPolicy, answer_refusal,
};
use ferrmes_channels::{MessageEvent, Picker, SendResult};
use ferrmes_tools::BoxFuture;
use serde_json::Value;
use tokio::task::spawn_blocking;

use super::{
    chats::Place,
    commands::Order,
    confirm::authority_of,
    connection::Connection,
    delivery::recipient_of_notice,
    live::Moment,
    model::{self, Pick},
    runner::{Bot, both},
    talk::Talk,
    telegram::topics::Area,
};
use crate::gateway::Gateway;

/// A card that goes to the chat, and the answer for a chat that does not get it.
pub(super) struct Card {
    pub(super) shows: Shows,
    pub(super) opened: Opened,
    pub(super) text: String,
}

pub(super) enum Shows {
    Choices {
        title: String,
        choices: Vec<Value>,
    },
    Models {
        providers: Vec<Value>,
        model: String,
        provider: String,
    },
}

/// What a tap does.
pub(super) enum Does {
    /// `is_for_all`: the person wrote `--global`.
    Think {
        is_for_all: bool,
    },
    Switch(Box<Pick>),
}

/// The command that opened a card. A tap comes later, so nothing here keeps the bot alive.
pub(super) struct Opened {
    gateway: Weak<Gateway>,
    bot: Weak<Bot>,
    place: Place,
    talk: Arc<Talk>,
    event: MessageEvent,
    user: String,
    /// `None`: nobody knows who opened it, so each person whom the bot let in may tap.
    opener: Option<PromptAuthority>,
    does: Does,
}

/// What a tap reads again.
struct Now {
    gateway: Arc<Gateway>,
    bot: Arc<Bot>,
    moment: Moment,
    area: Area,
    policy: SlashAccessPolicy,
}

impl Order<'_> {
    pub(super) fn card(&self, shows: Shows, does: Does, text: String) -> Card {
        let asker = authority_of(self.event, Vec::new());
        let opened = Opened {
            gateway: Arc::downgrade(self.gateway),
            bot: Arc::downgrade(self.bot),
            place: self.place.clone(),
            talk: Arc::clone(self.talk),
            event: self.event.clone(),
            user: self.user.to_owned(),
            opener: (!asker.requester_id.is_empty()).then_some(asker),
            does,
        };
        Card {
            shows,
            opened,
            text,
        }
    }
}

impl Card {
    /// Returns what the chat gets as a text, because no card reached it.
    pub(super) async fn show(self, channel: &Connection) -> Option<String> {
        let to = recipient_of_notice(&self.opened.event);
        let picker = Arc::new(self.opened);
        let sent: SendResult = match self.shows {
            Shows::Choices { title, choices } => {
                channel
                    .send_choice_picker(&to, &title, choices, picker)
                    .await
            }
            Shows::Models {
                providers,
                model,
                provider,
            } => {
                channel
                    .send_model_picker(&to, providers, &model, &provider, picker)
                    .await
            }
        };
        sent.is_err().then_some(self.text)
    }
}

impl Opened {
    async fn now(&self) -> Option<Now> {
        let (gateway, bot) = both(&self.gateway, &self.bot)?;
        let of_read = Arc::clone(&bot);
        let source = self.event.source.clone();
        let moment = spawn_blocking(move || of_read.live_of(&source).now());
        let moment = moment.await.ok()?;
        let policy = bot.access.commands(&self.event.source).ok()?;
        Some(Now {
            area: Area::of(&gateway, &self.event.source).await,
            gateway,
            bot,
            moment,
            policy,
        })
    }

    async fn run(&self, provider: Option<&str>, value: &str) -> Result<String, String> {
        // The gateway ends, so nothing can take the choice.
        let now = self.now().await.ok_or("the gateway is stopping")?;
        let order = Order {
            gateway: &now.gateway,
            bot: &now.bot,
            now: &now.moment,
            area: &now.area,
            place: &self.place,
            talk: &self.talk,
            event: &self.event,
            user: &self.user,
            policy: &now.policy,
        };
        match &self.does {
            Does::Think { is_for_all } => Ok(order.think(value, *is_for_all).await),
            Does::Switch(pick) => Ok(order.pick_model(pick, value, provider).await),
        }
    }
}

impl Picker for Opened {
    fn refusal(&self, actor: &str) -> Option<String> {
        let opener = self.opener.as_ref()?;
        let bot = self.bot.upgrade()?;
        let policy = match bot.access.commands(&self.event.source) {
            Ok(policy) => policy,
            Err(problem) => return Some(problem.to_string()),
        };
        let answerer = Answerer {
            actor_id: actor,
            policy: AnswerPolicy::Chat(&policy),
            admitted: true,
        };
        answer_refusal(opener, &answerer, "once")
    }

    fn warning(&self, _: &str, model: &str) -> Option<(String, String)> {
        model::warning(model)
    }

    fn pick<'p>(
        &'p self,
        provider: Option<&'p str>,
        value: &'p str,
    ) -> BoxFuture<'p, Result<String, String>> {
        Box::pin(self.run(provider, value))
    }
}
