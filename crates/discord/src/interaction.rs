//! What comes in when somebody uses a button, a form or a slash command, and the answers to it.

use crate::{
    client::Core,
    error::{Error, Result},
    http::Route,
    message::{Message, Origin},
    model::{Channel, Guild, Id, Member, Person, id_in},
    net::Body,
    send::{Draft, Field, flags},
    ui::{EPHEMERAL_TIME, View},
};
use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex, PoisonError, Weak};

/// The kinds of answers, with the numbers of Discord.
mod answer {
    pub const MESSAGE: u64 = 4;
    pub const LATER: u64 = 5;
    pub const LATER_CHANGE: u64 = 6;
    pub const CHANGE: u64 = 7;
    pub const CHOICES: u64 = 8;
    pub const FORM: u64 = 9;
}

const COMMAND: u64 = 2;
const BUTTON: u64 = 3;
const TYPING: u64 = 4;
const FORM: u64 = 5;

pub struct Interaction {
    pub id: Id,
    /// 2: a command, 3: a button or a list, 4: somebody still types a command, 5: a form.
    pub kind: u64,
    pub data: Value,
    /// Whoever has it can answer. It must not go to a log.
    token: String,
    pub application_id: Id,
    pub guild_id: Option<Id>,
    pub guild: Option<Arc<Guild>>,
    pub channel: Option<Arc<Channel>>,
    pub message: Option<Arc<Message>>,
    pub user: Option<Person>,
    /// The kind of the first answer.
    answered: Mutex<Option<u64>>,
    core: Arc<Core>,
    /// This object itself, for its parts.
    pub(crate) me: Weak<Self>,
}

impl std::fmt::Debug for Interaction {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.debug_struct("Interaction")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl Interaction {
    pub fn new(core: &Arc<Core>, data: &Value) -> Arc<Self> {
        let guild_id = id_in(data, "guild_id");
        let guild = guild_id.map(|id| core.guild(id).unwrap_or_else(|| core.empty_guild(id)));
        let place = &data["channel"];
        let known = || guild.as_ref()?.channel_or_thread(id_in(place, "id")?);
        let channel = known().or_else(|| core.make_channel(place, guild.as_ref()));
        let message = data
            .get("message")
            .filter(|message| message.is_object())
            .map(|message| {
                let channel = channel
                    .clone()
                    .unwrap_or_else(|| core.place_of(message, guild_id));
                Message::new(core, &channel, message)
            });
        let user = if let Some(guild) = &guild {
            let member = data.get("member").filter(|member| member.is_object());
            member.map(|member| Person::Member(Arc::new(core.member(guild, member))))
        } else {
            let user = data.get("user").filter(|user| user.is_object());
            user.map(|user| Person::User(core.user(user, true)))
        };
        Arc::new_cyclic(|me| Self {
            id: id_in(data, "id").unwrap_or_default(),
            kind: data["type"].as_u64().unwrap_or(0),
            data: data["data"].clone(),
            token: data["token"].as_str().unwrap_or_default().to_owned(),
            application_id: id_in(data, "application_id").unwrap_or_default(),
            guild_id,
            guild,
            channel,
            message,
            user,
            answered: Mutex::default(),
            core: Arc::clone(core),
            me: Weak::clone(me),
        })
    }

    /// The value that somebody gave to an option of a command.
    pub fn options(&self) -> Map<String, Value> {
        let options = self.data["options"].as_array().into_iter().flatten();
        options
            .filter_map(|option| {
                Some((option["name"].as_str()?.to_owned(), option["value"].clone()))
            })
            .collect()
    }

    pub fn is_answered(&self) -> bool {
        self.answered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    fn check(&self) -> Result<()> {
        if self.is_answered() {
            Err(Error::already_responded())
        } else {
            Ok(())
        }
    }

    /// Sends the first answer. The value is the message that it made or changed.
    async fn answer(self: &Arc<Self>, kind: u64, body: Body) -> Result<Option<Arc<Message>>> {
        const PATH: &str = "/interactions/{webhook_id}/{webhook_token}/callback";
        let id = self.id.to_string();
        let route = Route::new(
            "POST",
            PATH,
            &[("webhook_id", &id), ("webhook_token", &self.token)],
        );
        let data = self
            .core
            .http
            .webhook(&route, &body, "?with_response=1")
            .await?;
        *self.answered.lock().unwrap_or_else(PoisonError::into_inner) = Some(kind);
        let message = data["resource"]
            .get("message")
            .filter(|message| message.is_object());
        Ok(message.map(|message| self.message_of(message, Origin::Answer(Arc::clone(self)))))
    }

    fn message_of(&self, data: &Value, origin: Origin) -> Arc<Message> {
        let channel = self
            .channel
            .clone()
            .unwrap_or_else(|| self.core.place_of(data, self.guild_id));
        Message::from(&self.core, &channel, data, origin)
    }

    /// Tells Discord that the answer comes later.
    pub async fn defer(self: &Arc<Self>, ephemeral: bool, thinking: bool) -> Result<()> {
        self.check()?;
        let kind = match self.kind {
            BUTTON | FORM if !thinking => answer::LATER_CHANGE,
            BUTTON | FORM | COMMAND => answer::LATER,
            _ => return Ok(()),
        };
        let mut payload = json!({"type": kind});
        if ephemeral && kind == answer::LATER {
            payload["data"] = json!({"flags": flags::EPHEMERAL});
        }
        self.answer(kind, Body::Json(payload)).await?;
        Ok(())
    }

    fn payload(&self, kind: u64, draft: &Draft) -> Result<Body> {
        let data = draft.to_answer(self.core.allowed_mentions.as_ref())?;
        Ok(draft.body(json!({"type": kind, "data": data})))
    }

    /// Answers with a new message. Only the person sees an `ephemeral` one.
    pub async fn send(
        self: &Arc<Self>,
        mut draft: Draft,
        ephemeral: bool,
    ) -> Result<Option<Arc<Message>>> {
        self.check()?;
        if ephemeral {
            draft.flags = Some(draft.flags.unwrap_or(0) | flags::EPHEMERAL);
        }
        let message = self
            .answer(answer::MESSAGE, self.payload(answer::MESSAGE, &draft)?)
            .await?;
        if let Some(view) = draft.view.value()
            && !view.is_finished()
        {
            limit(view, ephemeral);
            self.core
                .views
                .add(view, message.as_ref().map(|message| message.id));
        }
        Ok(message)
    }

    /// Changes the message with the button that somebody used.
    pub async fn change(self: &Arc<Self>, draft: Draft) -> Result<Option<Arc<Message>>> {
        self.check()?;
        if !matches!(self.kind, BUTTON | FORM) {
            return Ok(None);
        }
        let own = self.message.as_ref().map(|message| message.id);
        if !draft.view.is_missing()
            && let Some(own) = own
        {
            self.core.views.forget_message(own);
        }
        let message = self
            .answer(answer::CHANGE, self.payload(answer::CHANGE, &draft)?)
            .await?;
        if let Some(id) = own.or_else(|| message.as_ref().map(|message| message.id)) {
            self.core.keep_view(&draft, id);
        }
        Ok(message)
    }

    /// Shows a form to the person.
    pub async fn show(self: &Arc<Self>, form: &Arc<View>) -> Result<()> {
        self.check()?;
        self.answer(
            answer::FORM,
            Body::Json(json!({"type": answer::FORM, "data": form.to_form()})),
        )
        .await?;
        if !form.is_finished() {
            self.core.views.add(form, None);
        }
        Ok(())
    }

    /// Shows what the person can choose for the option that they type.
    pub async fn offer(self: &Arc<Self>, choices: &[(String, Value)]) -> Result<()> {
        self.check()?;
        if self.kind != TYPING {
            let text = "cannot respond to this interaction with autocomplete.";
            return Err(Error::new(crate::error::Kind::Value, text));
        }
        let choices: Vec<_> = choices
            .iter()
            .map(|(name, value)| json!({"name": name, "value": value}))
            .collect();
        let payload = json!({"type": answer::CHOICES, "data": {"choices": choices}});
        self.answer(answer::CHOICES, Body::Json(payload)).await?;
        Ok(())
    }

    fn webhook(&self, method: &'static str, path: &'static str, message: &str) -> Route {
        let id = self.application_id.to_string();
        let values = [
            ("webhook_id", id.as_str()),
            ("webhook_token", &self.token),
            ("message_id", message),
        ];
        Route::new(method, path, &values)
    }

    /// Sends one more message after the first answer.
    pub async fn follow(
        self: &Arc<Self>,
        mut draft: Draft,
        ephemeral: bool,
    ) -> Result<Arc<Message>> {
        if ephemeral {
            draft.flags = Some(draft.flags.unwrap_or(0) | flags::EPHEMERAL);
        }
        if matches!(draft.content, Field::Nothing) {
            draft.content = Field::Missing;
        }
        if let Some(view) = draft.view.value().filter(|view| view.is_active()) {
            limit(view, ephemeral);
        }
        let body = draft.body(draft.to_json(self.core.allowed_mentions.as_ref())?);
        let route = self.webhook("POST", "/webhooks/{webhook_id}/{webhook_token}", "");
        let with_view = if draft.view.is_missing() {
            "?wait=1&with_components=0"
        } else {
            "?wait=1&with_components=1"
        };
        let data = self.core.http.webhook(&route, &body, with_view).await?;
        let message = self.message_of(&data, Origin::Later(Arc::clone(self)));
        self.core.keep_view(&draft, message.id);
        Ok(message)
    }

    const MESSAGE: &'static str = "/webhooks/{webhook_id}/{webhook_token}/messages/{message_id}";
    const FIRST: &'static str = "/webhooks/{webhook_id}/{webhook_token}/messages/@original";

    /// Changes the first answer, or a later one.
    pub async fn edit_answer(
        self: &Arc<Self>,
        draft: Draft,
        later: Option<Id>,
    ) -> Result<Arc<Message>> {
        let body = draft.body(draft.to_json(self.core.allowed_mentions.as_ref())?);
        let (route, origin) = match later {
            None => (
                self.webhook("PATCH", Self::FIRST, ""),
                Origin::Answer(Arc::clone(self)),
            ),
            Some(id) => (
                self.webhook("PATCH", Self::MESSAGE, &id.to_string()),
                Origin::Later(Arc::clone(self)),
            ),
        };
        if let Some(id) = later.filter(|_| !draft.view.is_missing()) {
            self.core.views.forget_message(id);
        }
        let with_view = match later {
            None => "",
            Some(_) if draft.view.is_missing() => "?with_components=0",
            Some(_) => "?with_components=1",
        };
        let data = self.core.http.webhook(&route, &body, with_view).await?;
        let message = self.message_of(&data, origin);
        self.core.keep_view(&draft, message.id);
        Ok(message)
    }

    /// Deletes the first answer, or a later one.
    pub async fn delete_answer(&self, later: Option<Id>) -> Result<()> {
        let route = match later {
            None => self.webhook("DELETE", Self::FIRST, ""),
            Some(id) => self.webhook("DELETE", Self::MESSAGE, &id.to_string()),
        };
        self.core.http.webhook(&route, &Body::Empty, "").await?;
        Ok(())
    }

    /// The person who used the button, if Discord said it in a server.
    pub fn member(&self) -> Option<&Arc<Member>> {
        self.user.as_ref()?.member()
    }
}

/// Discord forgets a message that only one person sees after 15 minutes.
fn limit(view: &View, ephemeral: bool) {
    if ephemeral && view.timeout().is_none() {
        view.set_timeout(Some(EPHEMERAL_TIME.as_secs_f64()));
    }
}
