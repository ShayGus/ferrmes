//! The live text of an answer: one message in the chat that grows while the agent writes. It is the class
//! `GatewayStreamConsumer` of `gateway/stream_consumer.py` with its parts `stream_consumer_*.py`.
//!
//! The agent puts its text into a queue. [`LiveText`] takes it from there and sends it with the adapter of the chat app,
//! which is Python code. Other Python code reads the fields of the object while this goes on. So Python gets the new
//! values of the fields before each call, and [`LiveText`] gets what Python changed after it.

mod ceiling;
mod fallback;
mod queue;
mod start;
mod state;
mod think;
mod transport;
mod turn;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use self::{
    ceiling::FileEnd,
    state::{NEEDS, State},
    transport::cancel,
};
use super::{
    Result, caught,
    chunks::Measure,
    directives::without_images,
    fences::with_closed_blocks,
    filters::without_last_mark,
    python_text::strip,
    secrets::Secrets,
    sent::Sent,
    values::{dictionary, is_true},
};
use crate::gateway::{
    commands::loose::to_text,
    rules::{
        Answer, Call, Needs, Rule,
        live::Live,
        values::{Object, Tuple},
    },
};

/// The message is on the screen, but the chat app gave no number for it. So nobody can change it.
const NO_EDIT: &str = "__no_edit__";
const PARTIAL: &str = "__partial__";
const CANCELLED: &str = "asyncio.exceptions:CancelledError";
const ADAPTER: &str = "gateway.platforms.base:BasePlatformAdapter";
const CONSUMER: &str = "gateway.stream_consumer:GatewayStreamConsumer";
/// The methods that an object can have in a form of its own. Rust calls them then.
const OWN_METHODS: [&str; 3] = [
    "_drain_queue",
    "_fallback_flood_retry_delay",
    "_should_edit",
];
/// The modules with their own name for the clock.
const TURN_CLOCK: &str = "gateway.stream_consumer:time";
const TRANSPORT_CLOCK: &str = "gateway.stream_consumer_transport:time";

/// A method of the object. The parameters have the names of Hermes.
macro_rules! method {
    ($name:literal, |$live:ident $(, $argument:ident: $type:ty)*| $work:expr) => {
        Rule::flow($name, NEEDS, |call| {
            Box::pin(async move {
                $(let $argument: $type = call.get(stringify!($argument).trim_start_matches("r#"))?;)*
                let mut live = LiveText::of(&call).await?;
                let $live = &mut live;
                let result: Result<Value> = async { Ok(json!($work)) }.await;
                Some(live.answer(result))
            })
        })
    };
}
use method;

pub(super) const RULES: &[&[Rule]] = &[
    fallback::RULES,
    start::RULES,
    think::RULES,
    transport::RULES,
    turn::RULES,
    &[method!(
        "gateway.stream_consumer:GatewayStreamConsumer._append_accumulated",
        |live, text: String| live.append(&text)
    )],
];

/// Does the work while the adapter itself makes a file from a text that is too long, or while it does not.
/// `reply_file_off` of Hermes says the opposite.
async fn with_file<T>(
    call: &Call,
    does_make: bool,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    let scope = Live::name(call, "gateway.platforms.helpers:reply_file_off");
    scope.within("", [!does_make], work).await
}

/// `str(value)`.
pub(super) fn text_of(value: &Value) -> String {
    to_text(value)
}

/// Whether Python can call it.
fn is_callable(value: Option<&Value>) -> bool {
    value.is_some_and(|value| value.get("$ref").is_some() || value.get("$class").is_some())
}

struct LiveText<'c> {
    call: &'c Call,
    /// Those of [`OWN_METHODS`] that this object has in a form of its own.
    own_methods: Vec<&'static str>,
    state: State,
    /// The state as Python has it.
    known: State,
    measure: Measure,
    secrets: Secrets<'c>,
    /// A cancel does not stop the work now, see [`LiveText::wait_for`].
    is_shielded: bool,
    /// Whether the adapter is a real one and no object of a test.
    is_real: Option<bool>,
    /// Whether the edit of the adapter takes `metadata`.
    edit_has_metadata: Option<bool>,
    /// How the file for this answer ended.
    file: Option<FileEnd>,
}

impl<'c> LiveText<'c> {
    /// `None` means that Python must do it: an object with an own form of a method.
    async fn of(call: &'c Call) -> Option<Self> {
        let Tuple::<Vec<Object>> { items: classes } = call.need("__class__.__mro__")?;
        let list = Object::need("builtins:list");
        let args = json!([Object::argument("self.__dict__")]);
        let mut names: Vec<String> = call.python(&list, "", args, json!({})).await.ok()?;
        let is_consumer =
            |class: &Object| matches!(class, Object::Name { name } if name == CONSUMER);
        let mut class = "self.__class__".to_owned();
        for _ in 0..classes.iter().position(is_consumer)? {
            let object = Object::argument(&class);
            let copy = call.python(&object, "__dict__.copy", json!([]), json!({}));
            let fields: Map<String, Value> = copy.await.ok()?;
            names.extend(fields.into_iter().map(|(name, _)| name));
            class += ".__base__";
        }
        if names
            .iter()
            .any(|name| state::METHODS.contains(&name.as_str()))
        {
            return None;
        }
        let is_own = |name: &&str| names.iter().any(|own| own == name);
        let own_methods = OWN_METHODS.into_iter().filter(is_own).collect();
        let state = State::of(call)?;
        let measure = match &state.len_fn {
            Value::Null => Measure::default(),
            function => {
                Measure::from(call, serde_json::from_value(function.clone()).ok().as_ref())?
            }
        };
        Some(Self {
            call,
            own_methods,
            known: state.clone(),
            state,
            measure,
            secrets: Secrets::of(call)?,
            is_shielded: false,
            is_real: None,
            edit_has_metadata: None,
            file: None,
        })
    }

    fn has_own(&self, method: &str) -> bool {
        self.own_methods.contains(&method)
    }

    fn answer(&self, result: Result<Value>) -> Answer {
        let changes = self.state.changes(&self.known);
        let answer = Answer::result(result);
        changes
            .into_iter()
            .fold(answer, |answer, (name, value)| answer.changes(&name, value))
    }

    fn refresh(&mut self, needs: &Needs) {
        self.state.update(needs);
        self.known.update(needs);
    }

    /// Calls Python. It sees the state as it is now, and the state gets what Python changed.
    async fn python<T: DeserializeOwned>(
        &mut self,
        on: &Object,
        method: &str,
        args: Value,
        named: Value,
    ) -> Result<T> {
        let changes = self.state.changes(&self.known);
        if !changes.is_empty() {
            self.known = self.state.clone();
        }
        let (result, needs) = self
            .call
            .python_with(changes, on, method, args, named)
            .await;
        self.refresh(&needs);
        result
    }

    /// The same for a function that takes time, such as a message to a chat app. A cancel stops it, and the work ends
    /// with the error for that, as in Python.
    async fn wait_for<T: DeserializeOwned>(
        &mut self,
        on: &Object,
        method: &str,
        args: Value,
        named: Value,
    ) -> Result<T> {
        if self.is_shielded {
            return self.python(on, method, args, named).await;
        }
        let call = self.call;
        tokio::select! {
            biased;
            result = self.python(on, method, args, named) => result,
            () = call.cancelled() => Err(cancel()),
        }
    }

    /// `await self.adapter.method(...)`.
    async fn chat<T: DeserializeOwned>(
        &mut self,
        method: &str,
        args: Value,
        named: Value,
    ) -> Result<T> {
        self.wait_for(&Object::argument("self.adapter"), method, args, named)
            .await
    }

    /// `self.adapter.method(...)`.
    async fn adapter<T: DeserializeOwned>(
        &mut self,
        method: &str,
        args: Value,
        named: Value,
    ) -> Result<T> {
        self.python(&Object::argument("self.adapter"), method, args, named)
            .await
    }

    /// `getattr(self.adapter, name, None)`.
    async fn adapter_field(&self, name: &str) -> Result<Option<Value>> {
        self.call
            .field(&Object::argument("self.adapter"), name)
            .await
    }

    /// `getattr(type(self.adapter), name, None)`.
    async fn adapter_class_field(&self, name: &str) -> Result<Option<Value>> {
        self.call
            .field(&Object::argument("self.adapter.__class__"), name)
            .await
    }

    /// `callable(getattr(type(self.adapter), name, None))`.
    async fn can_call_class(&self, name: &str) -> Result<bool> {
        Ok(is_callable(self.adapter_class_field(name).await?.as_ref()))
    }

    /// Whether the class of the adapter has a method that is not the one of the base class.
    async fn has_own_method(&self, name: &str) -> Result<bool> {
        let own = self
            .adapter_class_field(name)
            .await?
            .filter(|own| !own.is_null());
        Ok(own.is_some() && own != self.call.field(&Object::need(ADAPTER), name).await?)
    }

    /// `getattr(self.adapter, name, False) is True`.
    async fn adapter_is(&self, name: &str) -> Result<bool> {
        Ok(self.adapter_field(name).await? == Some(Value::Bool(true)))
    }

    /// `isinstance(self.adapter, BasePlatformAdapter)`.
    async fn has_real_adapter(&mut self) -> Result<bool> {
        if let Some(is_real) = self.is_real {
            return Ok(is_real);
        }
        let adapter = Object::argument("self.adapter.__class__");
        let classes = self
            .call
            .field::<Tuple<Vec<Object>>>(&adapter, "__mro__")
            .await?;
        let is_base = |class: &Object| matches!(class, Object::Name { name } if name == ADAPTER);
        let is_real = classes.is_some_and(|classes| classes.items.iter().any(is_base));
        self.is_real = Some(is_real);
        Ok(is_real)
    }

    /// Reads the answer of a chat app.
    async fn read(&self, object: Value) -> Result<Sent> {
        Sent::read(self.call, object).await
    }

    async fn send(&mut self, message: Value) -> Result<Sent> {
        let result = self.chat("send", json!([]), message).await?;
        self.read(result).await
    }

    async fn now(&self, clock: &str) -> Result<f64> {
        self.call
            .python(&Object::need(clock), "monotonic", json!([]), json!({}))
            .await
    }

    async fn sleep(&mut self, seconds: f64) -> Result<()> {
        let asyncio = Object::need("gateway.stream_consumer:asyncio");
        self.wait_for::<Value>(&asyncio, "sleep", json!([seconds]), json!({}))
            .await?;
        Ok(())
    }

    /// Whether `/stop` or `/new` ended this turn. Each step that sends something asks this after it waited.
    /// It is `gateway.stream_consumer_fallback:StreamFallbackMixin._turn_reset` of Hermes.
    async fn is_over(&mut self) -> Result<bool> {
        if self.state.run_still_current.is_null() {
            return Ok(false);
        }
        let this = Object::argument("self");
        let is_current: Value = self
            .python(&this, "_run_still_current", json!([]), json!({}))
            .await?;
        Ok(!is_true(&is_current))
    }

    fn has_cursor(&self, text: &str) -> bool {
        !self.state.cursor.is_empty() && text.contains(&self.state.cursor)
    }

    /// The text without the sign for "I still write" at its end.
    fn without_cursor<'t>(&self, text: &'t str) -> &'t str {
        let cursor = &self.state.cursor;
        text.strip_suffix(cursor.as_str())
            .filter(|_| !cursor.is_empty())
            .unwrap_or(text)
    }

    /// Hides the names of files and images, which go to the chat as attachments, and a last `[SILENT]`.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._display_text` of Hermes.
    async fn shown_text(&mut self, text: &str) -> Result<String> {
        const SIGNS: [&str; 3] = ["MEDIA:", "[[audio_as_voice]]", "[[as_document]]"];
        let text = if SIGNS.iter().any(|sign| text.contains(sign)) {
            let base = Object::need(ADAPTER);
            self.python(
                &base,
                "strip_media_directives_for_display",
                json!([text]),
                json!({}),
            )
            .await?
        } else {
            text.to_owned()
        };
        Ok(without_last_mark(&without_images(text)).to_owned())
    }

    /// The same, and it hides secrets too. Each text for the chat goes through here.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._clean_for_display` of Hermes.
    async fn clean(&mut self, text: &str) -> Result<String> {
        let text = self.shown_text(text).await?;
        self.secrets.hide_all(text).await
    }

    /// The text of a message as a person sees it.
    /// It is `gateway.stream_consumer:GatewayStreamConsumer._display_payload` of Hermes.
    async fn as_seen(&mut self, text: &str) -> Result<String> {
        let text = with_closed_blocks(&self.clean(text).await?);
        Ok(strip(&text).to_owned())
    }

    /// Adds text to the message.
    fn append(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let state = &mut self.state;
        if !state.tool_progress_lines.is_empty() {
            state.tool_progress_lines.clear();
            state.tool_progress_active = false;
        }
        // An answer that goes out as a file shows nothing more.
        if !state.ceiling_hit {
            state.accumulated += text;
        }
        state.stream_ledger += text;
    }

    /// Whether the chat has a message that can be changed and deleted.
    /// It is `gateway.stream_consumer_transport:StreamTransportMixin._has_real_preview` of Hermes.
    fn has_message(&self) -> bool {
        is_real_id(&self.state.message_id)
    }

    /// It is `gateway.stream_consumer:GatewayStreamConsumer._metadata_for_send` of Hermes.
    fn metadata(&self, is_final: bool, is_edited_later: bool) -> Value {
        let mut data = dictionary(&self.state.metadata)
            .cloned()
            .unwrap_or_default();
        if is_true(&self.state.initial_reply_to_id) {
            data.insert(
                "reply_to_message_id".to_owned(),
                self.state.initial_reply_to_id.clone(),
            );
        }
        if is_edited_later {
            data.insert("expect_edits".to_owned(), true.into());
        }
        if is_final {
            data.insert("notify".to_owned(), true.into());
        }
        if data.is_empty() {
            Value::Null
        } else {
            Value::Object(data)
        }
    }
}

fn is_real_id(id: &Value) -> bool {
    is_true(id) && *id != NO_EDIT
}
