//! What the gateway keeps about each open conversation. It is `gateway/session_state.py` of Hermes, with the small
//! parts of `gateway/session_routing_state.py`, `gateway/session.py`, `gateway/turn_context.py` and
//! `gateway/run_topics.py` that hold such things.
//!
//! One part ends with each turn, one ends with the conversation, and one stays. Older code sees a dictionary for one
//! field of all conversations, and [`View`] is such a dictionary.

use serde_json::{Value, json};

use super::ask::{Done, things};
use crate::rules::{
    Answer, Call, HermesError, Rule,
    live::Live,
    macros::inner,
    values::{Object, Tuple},
};

const MODULE: &str = "gateway.session_state:_UNSET_TIER";
const NORMAL: &str = "gateway.session_state:_spec.<locals>.<lambda>:143";
const IS_PRESENT: &str = "gateway.session_state:_spec.<locals>.<lambda>:143:2";
const CHANGE_ALL: &str = "gateway.session_state:_legacy_property.<locals>.fset";
const FORGET_ALL: &str = "gateway.session_state:_legacy_property.<locals>.<lambda>:232";
const VIEW: &str = "gateway.session_state:legacy_dict_property.<locals>.<lambda>:239";
const FIELDS: &str = ":_STATE_FIELDS";

/// A function of `gateway/session_state.py`. The object stays where it is: a view looks like a dictionary, and to read
/// one asks the view again.
macro_rules! state {
    ($name:literal, |$near:ident, $call:ident| $work:expr) => {
        function!(concat!("gateway.session_state:", $name), &[], |$call| {
            let $near = Live::name(&$call, MODULE);
            $work.map(|done| json!(done))
        })
        .keeps(&["self"])
    };
}

pub(super) const RULES: &[Rule] = &[
    state!("TurnState.running_event", |near, _call| async {
        let turn = near.given("self");
        match turn.child("follow_up_event").await? {
            Some(event) => Ok(Some(event)),
            None => turn.child("event").await,
        }
    }
    .await),
    state!("TurnState.running_follow_up", |near, call| async {
        let (turn, event) = (near.given("self"), near.given("event"));
        let before = turn.child("follow_up_event").await?;
        turn.set("follow_up_event", &event).await?;
        let done = call.give::<Value>(Value::Null).await;
        // The turn can end meanwhile, and another one can begin.
        if let Some(now) = turn.child("follow_up_event").await?
            && now.same(&event).await?
        {
            turn.set("follow_up_event", before).await?;
        }
        done.map(drop)
    }
    .await),
    Rule::plain("gateway.session_state:TurnState.clear", &[], |_| {
        let nothing = [
            "agent",
            "lease",
            "event",
            "ctx",
            "follow_up_event",
            "setup_stop",
        ];
        let done = nothing
            .iter()
            .fold(Answer::from(Value::Null), |done, name| {
                done.changes(&format!("self.{name}"), Value::Null)
            });
        let done = done.changes("self.started_ts", 0.0);
        Some(done.changes("self.busy_ack_ts", 0.0))
    }),
    state!("ConversationState.clear", |near, _call| async {
        let new = near.other("gateway.session_state:ConversationState");
        let new = new.part_of("", ()).await?.part("__dict__").await?;
        near.given("self").run("__dict__.update", [new]).await
    }
    .await),
    state!("_spec", |near, call| {
        let (scope, name): (Value, Value) = (call.get("scope")?, call.get("name")?);
        async {
            let normal = near.given("default");
            let make = near.other("gateway.session_state:_FieldSpec");
            if normal.is_one_of(&["builtins:type"]).await? {
                let is_present = near.other("builtins:bool");
                return make.make("", (scope, name, normal, is_present)).await;
            }
            let known = json!({"default": normal});
            let is_present = near.callback(IS_PRESENT, known.clone(), &["v"]).await?;
            let normal = near.callback(NORMAL, known, &[]).await?;
            make.make("", (scope, name, normal, is_present)).await
        }
        .await
    }),
    Rule::plain(NORMAL, &[], |_| Answer::of(&Object::argument("default"))),
    inner!(IS_PRESENT, |call| async {
        let normal = Live::argument(call, "default");
        let is_normal = Live::argument(call, "v").same(&normal).await?;
        Ok(!is_normal)
    }),
    Rule::plain("gateway.session_state:_RunnerView.__init__", &[], |_| {
        Some(Answer::from(Value::Null).changes("self._runner", Object::argument("runner")))
    })
    .keeps(&["self"]),
    state!("_RunnerView._sessions", |near, _call| {
        chats(&near.given("self")).await
    }),
    state!("_RunnerView.__len__", |near, _call| {
        keys(&near.given("self")).await.map(|keys| keys.len())
    }),
    state!("_RunnerView.__eq__", |near, _call| async {
        let (this, other) = (near.given("self"), near.given("other"));
        let dictionaries = ["builtins:dict", "collections.abc:MutableMapping"];
        if !other.is_one_of(&dictionaries).await? {
            return Ok(json!(near.other("builtins:NotImplemented")));
        }
        let own = content(&this).await?;
        let other = near.made_by("builtins:dict", [other]).await?;
        Ok(json!(own.call::<bool>("__eq__", [other]).await?))
    }
    .await),
    Rule::plain(
        "gateway.session_state:SessionFieldView.__init__",
        &[],
        |_| {
            let [runner, spec] = ["runner", "spec"].map(Object::argument);
            let done = Answer::from(Value::Null).changes("self._runner", runner);
            Some(done.changes("self._spec", spec))
        },
    )
    .keeps(&["self"]),
    state!("SessionFieldView._value", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        view.value(&near.given("state")).await
    }
    .await),
    state!("SessionFieldView._set", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        view.set(&near.given("state"), near.given("value")).await
    }
    .await),
    state!("SessionFieldView._present", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        view.present(&near.given("key")).await
    }
    .await),
    state!("SessionFieldView._held", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        view.held(&near.given("key")).await
    }
    .await),
    state!("SessionFieldView.__getitem__", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        view.value(&view.held(&near.given("key")).await?).await
    }
    .await),
    state!("SessionFieldView.__setitem__", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        let state = "_runner._session_state";
        let state = view.this.part_of(state, [near.given("key")]).await?;
        view.set(&state, near.given("value")).await
    }
    .await),
    state!("SessionFieldView.__delitem__", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        view.forget(&view.held(&near.given("key")).await?).await
    }
    .await),
    state!("SessionFieldView.__iter__", |near, _call| async {
        let this = near.given("self");
        let all = near.made_by("builtins:list", [chats(&this).await?]).await?;
        // The caller can change the conversations while it goes through them.
        let is_present = this.part("__contains__").await?;
        near.made_by("builtins:filter", (is_present, all)).await
    }
    .await),
    state!("SessionFieldView.__contains__", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        let state = view.present(&near.given("key")).await?;
        Ok(state.is_some())
    }
    .await),
    state!("SessionFieldView.clear", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        let states = chats(&view.this).await?.part_of("values", ()).await?;
        for state in things(&near, json!(states)).await? {
            view.forget(&state).await?;
        }
        Ok(())
    }
    .await),
    state!("SessionFieldView.__repr__", |near, _call| async {
        let view = View::of(near.given("self")).await?;
        let content = content(&view.this).await?;
        let content: String = near.function("builtins:repr", [content]).await?;
        Ok(format!("SessionFieldView({}, {content})", view.place))
    }
    .await),
    state!("_legacy_property", |near, call| {
        let doc: Value = call.get("doc")?;
        async {
            let view = near.given("make_view");
            let known = json!({"make_view": view});
            let change = near.callback(CHANGE_ALL, known.clone(), &["self", "mapping"]);
            let change = change.await?;
            let forget = near.callback(FORGET_ALL, known, &["self"]).await?;
            let named = json!({"doc": doc});
            let property = near.other("builtins:property");
            property.make_named("", (view, change, forget), named).await
        }
        .await
    }),
    inner!(CHANGE_ALL, |call| async {
        let this = Live::argument(call, "self");
        let view = this.given("make_view").part_of("", [&this]).await?;
        view.run("clear", ()).await?;
        match this.given_or_none("mapping") {
            Some(new) => view.run("update", [new]).await,
            None => Ok(()),
        }
    })
    .keeps(&["mapping"]),
    inner!(FORGET_ALL, |call| async {
        let this = Live::argument(call, "self");
        let view = this.given("make_view").part_of("", [&this]).await?;
        view.run("clear", ()).await
    }),
    state!("legacy_dict_property", |near, call| {
        let name: Value = call.get("attr_name")?;
        async {
            let specs = near.other("gateway.session_state:LEGACY_FIELD_SPECS");
            let spec = specs.part_of("__getitem__", [name]).await?;
            let scope: String = spec.field("scope").await?;
            let field: String = spec.field("name").await?;
            let why = "(for pre-SessionState tests)";
            let doc = format!("Legacy dict view over SessionState.{scope}.{field} {why}.");
            let view = near
                .callback(VIEW, json!({"spec": spec}), &["self"])
                .await?;
            near.made_by("gateway.session_state:_legacy_property", (view, doc))
                .await
        }
        .await
    }),
    inner!(VIEW, |call| async {
        let this = Live::argument(call, "self");
        let view = this.other("gateway.session_state:SessionFieldView");
        view.make("", (&this, this.given("spec"))).await
    }),
    function!(
        "gateway.session_routing_state:_StateField.__set_name__",
        &[FIELDS],
        |call| {
            let field: String = call.get("attr")?;
            let name = field.strip_prefix('_').unwrap_or(&field).to_owned();
            name_field(&call, &field, &name).await
        }
    ),
    function!(
        "gateway.session_routing_state:_StateField.__get__",
        &["name"],
        |call| {
            let Some(store) = Live::optional(&call, "obj") else {
                return Some(Answer::from(json!(Object::argument("self"))));
            };
            let name: String = call.need("name")?;
            store
                .child(&format!("_state.{name}"))
                .await
                .map(|value| json!(value))
        }
    ),
    function!(
        "gateway.session_routing_state:_StateField.__set__",
        &["name"],
        |call| {
            let name: String = call.need("name")?;
            let state = Live::argument(&call, "obj");
            let value = state.given("value");
            state.set(&format!("_state.{name}"), value).await
        }
    ),
    function!(
        "gateway.session_routing_state:SessionStoreHost._state",
        &[],
        |call| routes(&Live::argument(&call, "self"))
            .await
            .map(|routes| json!(routes))
    ),
    Rule::plain("gateway.session:AsyncSessionStore.__init__", &[], |_| {
        Some(Answer::from(Value::Null).changes("self._store", Object::argument("store")))
    }),
    function!(
        "gateway.session:AsyncSessionStore.__getattr__",
        &[],
        |call| {
            let name: String = call.get("name")?;
            async {
                let store = Live::argument(&call, "self").part("_store").await?;
                let part = store.made_by("builtins:getattr", (&store, name)).await?;
                if !store.function("builtins:callable", [&part]).await? {
                    return Ok(part);
                }
                // The store waits for the disk, so it works in a thread of its own.
                let away = store.other("asyncio:to_thread");
                store.made_by("functools:partial", (away, part)).await
            }
            .await
            .map(|part| json!(part))
        }
    ),
    function!(
        "gateway.turn_context:TurnContext._status_adapter",
        &[],
        |call| {
            adapter_of_now(&Live::argument(&call, "self"))
                .await
                .map(|adapter| json!(adapter))
        }
    ),
    Rule::plain(
        "gateway.turn_context:TurnContext._status_adapter.setter",
        &[],
        |_| {
            let adapter = Object::argument("adapter");
            Some(Answer::from(Value::Null).changes("self._status_adapter_pinned", adapter))
        },
    ),
    function!(
        "gateway.turn_context:TurnContext.bind_status_adapter",
        &[],
        |call| async {
            let turn = Live::argument(&call, "self");
            let find = turn.given("resolve");
            let adapter = find.make("", ()).await?;
            turn.set("_status_adapter_pinned", adapter).await?;
            turn.set("_status_adapter_resolver", find).await
        }
        .await
        .map(Value::from)
    ),
    function!(
        "gateway.run_topics:GatewayTopicThreadsMixin._telegram_topic_publication",
        &[],
        |call| publish(&call).await.map(Value::from)
    ),
];

/// All open conversations of a gateway.
async fn chats<'a>(view: &Live<'a>) -> Done<Live<'a>> {
    let chats = view.make("_runner.__dict__.get", ["_sessions"]).await?;
    match chats {
        Some(chats) if chats.is_true().await? => Ok(chats),
        _ => view.other("builtins:dict").part_of("", ()).await,
    }
}

/// The names in a view. Python asks a view for its length before it makes a list of it, so this makes the list from an
/// iterator.
async fn keys<'a>(view: &Live<'a>) -> Done<Vec<Live<'a>>> {
    let keys = view.part_of("__iter__", ()).await?;
    things(view, json!(keys)).await
}

/// The view as a real dictionary.
async fn content<'a>(view: &Live<'a>) -> Done<Live<'a>> {
    let content = view.other("builtins:dict").part_of("", ()).await?;
    for key in keys(view).await? {
        let value = view.make("__getitem__", [&key]).await?;
        content.run("__setitem__", (key, value)).await?;
    }
    Ok(content)
}

/// One field of all conversations, as a dictionary with a row for each conversation that has the field.
struct View<'a> {
    this: Live<'a>,
    /// The part and the field, such as `turn.agent`.
    place: String,
}

impl<'a> View<'a> {
    async fn of(this: Live<'a>) -> Done<Self> {
        let spec = this.part("_spec").await?;
        let scope: String = spec.field("scope").await?;
        let name: String = spec.field("name").await?;
        let place = format!("{scope}.{name}");
        Ok(Self { this, place })
    }

    async fn value(&self, state: &Live<'a>) -> Done<Option<Live<'a>>> {
        state.child(&self.place).await
    }

    async fn set(&self, state: &Live<'a>, value: impl serde::Serialize) -> Done<()> {
        state.set(&self.place, value).await
    }

    /// The conversation with this name, if it has the field.
    async fn present(&self, key: &Live<'a>) -> Done<Option<Live<'a>>> {
        let state = chats(&self.this).await?.make("get", [key]).await?;
        let Some(state) = state else {
            return Ok(None);
        };
        let value = self.value(&state).await?;
        let is_present = self.this.says("_spec.is_present", [value]).await?;
        Ok(is_present.then_some(state))
    }

    async fn held(&self, key: &Live<'a>) -> Done<Live<'a>> {
        let state = self.present(key).await?;
        state.ok_or_else(|| HermesError::new("builtins:KeyError", json!(key)))
    }

    /// Gives the field the value that it has at the start.
    async fn forget(&self, state: &Live<'a>) -> Done<()> {
        let normal = self.this.make("_spec.default", ()).await?;
        self.set(state, normal).await
    }
}

/// A field of the store that is really in its state gets its name from the class.
async fn name_field(call: &Call, field: &str, name: &str) -> Done<()> {
    let known: crate::rules::values::Set<String> = call
        .need(FIELDS)
        .ok_or_else(|| HermesError::new("builtins:TypeError", "the state has no fields"))?;
    let this = Live::argument(call, "self");
    this.set("name", name).await?;
    if known.items.iter().any(|known| known == name) {
        return Ok(());
    }
    let owner: String = this.given("owner").field("__name__").await?;
    let text = format!("{owner}.{field} names no RoutingIndexState field");
    Err(HermesError::new("builtins:TypeError", text))
}

/// The state of a store. The first one who asks makes it, because a test can have a store without a constructor.
async fn routes<'a>(store: &Live<'a>) -> Done<Option<Live<'a>>> {
    const FIELD: &str = "_routing_state";
    if let Some(state) = store.make("__dict__.get", [FIELD]).await? {
        return Ok(Some(state));
    }
    let state = store.other("gateway.session_routing_state:RoutingIndexState");
    let state = state.part_of("", ()).await?;
    store.make("__dict__.setdefault", (FIELD, state)).await
}

/// The bot that can answer now. After a new connection it is another one than at the start of the turn.
async fn adapter_of_now<'a>(turn: &Live<'a>) -> Done<Option<Live<'a>>> {
    let find = turn.child("_status_adapter_resolver").await?;
    let now = match find {
        Some(find) => find.make("", ()).await?,
        None => None,
    };
    match now {
        Some(adapter) => Ok(Some(adapter)),
        None => turn.child("_status_adapter_pinned").await,
    }
}

/// Marks that a command gives a topic of Telegram another conversation. Between its two steps, nobody may repair the
/// topic.
async fn publish(call: &Call) -> Done<()> {
    let gateway = Live::argument(call, "self");
    let topics = ("_topic_publications", json!({}));
    let topics = gateway.part_of("__dict__.setdefault", topics).await?;
    let topic: Tuple<Vec<Value>> = gateway
        .call("_telegram_topic_key", [gateway.given("source")])
        .await?;
    let topic = topics.part_of("setdefault", (topic, [0, 0])).await?;
    let change = async |place: usize, by: i64| {
        let number: i64 = topic.value(place).await?;
        topic.put("", place, number + by).await
    };
    change(0, 1).await?;
    change(1, 1).await?;
    let done = call.give::<Value>(Value::Null).await;
    change(0, -1).await?;
    done.map(drop)
}
