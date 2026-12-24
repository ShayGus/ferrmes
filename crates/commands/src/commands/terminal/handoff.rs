//! A chat of the terminal moves to a chat app. The gateway only saves the wish; another part of it moves the chat.

use serde_json::{Value, json};

use super::{
    super::{
        discard::storage,
        loose::{plain, text},
        step::{Explain, Step, reason},
    },
    Params, authorize, bound, chat_id, check_names, in_thread,
};
use crate::{
    python::{first_letters, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::inner,
        values::{Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_handoff:handlers", |call| {
        let client = Live::argument(&call, "connection");
        let all = [
            ("handoff.request", REQUEST),
            ("handoff.state", STATE),
            ("handoff.fail", FAIL),
        ];
        Ok(bound(&client, &all))
    }),
    inner!(
        "gateway.session_handoff:HandoffRefusal.__init__",
        |call| async {
            let me = Live::argument(call, "self");
            let init = me.other("persistence.core.errors:AuthorityRefusal.__init__");
            let named = json!({"field": Live::argument(call, "field"), "detail": Live::argument(call, "detail")});
            init.call_named::<()>("", (&me, Live::argument(call, "reason")), named)
                .await?;
            me.set("wire_message", me.child("detail").await?).await
        }
    ),
    function!("gateway.session_handoff:check_settled", |call| {
        let checked = async {
            if let Some(store) = Live::optional(&call, "store") {
                check_settled(&store, call.get("session_id").unwrap_or_default()).await?;
            }
            Ok(Value::Null)
        };
        checked.await
    })
    .in_step(),
    function!(REQUEST, |call| {
        let wish = Request {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
        };
        wish.save().await
    })
    .in_step(),
    function!(SAVE, |call| {
        let store = Live::argument(&call, "coordination");
        save(
            &store,
            &call.get("id")?,
            &call.get::<String>("platform_name")?,
        )
        .await
    }),
    function!(STATE, |call| {
        let wish = Request {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
        };
        wish.state().await
    })
    .in_step(),
    function!(FAIL, |call| {
        let wish = Request {
            client: Live::argument(&call, "connection"),
            chat: Live::argument(&call, "ref"),
            params: call.get("params")?,
        };
        wish.fail().await
    })
    .in_step(),
    function!(SAVE_FAILURE, |call| {
        let store = Live::argument(&call, "coordination");
        save_failure(&store, &call.get("id")?, &call.get("reason")?).await
    }),
];

const REQUEST: &str = "gateway.session_handoff:request";
const SAVE: &str = "gateway.session_handoff:request.<locals>.write";
const STATE: &str = "gateway.session_handoff:state";
const FAIL: &str = "gateway.session_handoff:fail";
const SAVE_FAILURE: &str = "gateway.session_handoff:fail.<locals>.write";
const BUSY: &str = "wait for the current turn to finish, then retry the handoff";
/// How many letters of the reason of a client the gateway saves.
const REASON: usize = 500;

/// A refusal that says to a person what to do.
fn refused(reason: &str, why: String, field: Option<&str>) -> HermesError {
    HermesError::new("gateway.session_handoff:HandoffRefusal", reason)
        .with("reason", reason)
        .at(field)
        .explain(why.clone())
        .with("wire_message", why)
}

/// Another turn still belongs to the chat, so nobody can move it. It is `gateway.session_handoff:_unsettled` of Hermes.
fn unsettled(error: &HermesError) -> Option<HermesError> {
    if !error.is("persistence.core.errors:HandoffUnsettled") {
        return None;
    }
    let why = if reason(error) == Some("unknown_execution") {
        "a turn of this session did not finish when Hermes restarted; send /discard in it (or resume it) first, then \
         retry the handoff"
    } else {
        BUSY
    };
    let reason = error.field("reason").as_str().unwrap_or_default();
    Some(refused(reason, why.to_owned(), None))
}

/// The same check again, right before the chat moves.
async fn check_settled(store: &Live<'_>, id: Value) -> Step<()> {
    let check = "aio.coordination.check_handoff_settled";
    let named = json!({"session_id": id});
    let Err(error) = store.call_named::<Value>(check, (), named).await else {
        return Ok(());
    };
    match unsettled(&error) {
        Some(refusal) => {
            let why = refusal.field("detail").as_str().unwrap_or_default();
            Err(HermesError::new("builtins:RuntimeError", why))
        }
        None => Err(error),
    }
}

/// The chat of the app to which the chat goes. Without one it would wait without end.
///
/// It is `gateway.session_handoff:_destination` of Hermes.
async fn home<'a>(any: &Live<'a>, app: &str) -> Step<Live<'a>> {
    let find = any.other("gateway.handoff_target:resolve_handoff_home");
    let error = match find.part_of("", [app]).await {
        Err(error) if error.is("gateway.handoff_target:HandoffTargetError") => error,
        found => return found,
    };
    let why = match error.field("reason").as_str() {
        Some("unknown_platform") => format!("unknown platform '{app}'"),
        Some("platform_not_enabled") => {
            format!("platform '{app}' is not configured/enabled in the gateway")
        }
        _ => format!(
            "no home channel configured for {app}; set one with /sethome on the destination chat first"
        ),
    };
    Err(refused("invalid_params", why, Some("platform")))
}

async fn save(store: &Live<'_>, id: &Value, app: &str) -> Step<Value> {
    let home = home(store, app).await?;
    let named = json!({"session_id": id, "platform": app, "require_settled": true});
    let saved = store.call_named::<Value>("request_handoff", (), named);
    match saved.await {
        Err(error) => Err(unsettled(&error).unwrap_or(error)),
        Ok(saved) if is_true(&saved) => Ok(json!(home)),
        Ok(_) => {
            let why = "a handoff of this session is already in flight; wait for it to settle";
            Err(refused("session_busy", why.to_owned(), Some("handoff")))
        }
    }
}

/// Whether the wish failed now, and else what it does. Only a wish that nobody works on can fail here.
async fn save_failure(store: &Live<'_>, id: &Value, reason: &Value) -> Step<Value> {
    let waits = store.other("persistence.authority.coordination:HandoffStatus.PENDING");
    let named = json!({
        "session_id": id, "error": reason, "only_states": Tuple { items: [waits] },
    });
    let failed: Value = store.call_named("fail_handoff", (), named).await?;
    let named = json!({"session_id": id});
    let now = match store.make_named("get_handoff", (), named).await? {
        Some(record) => text(plain(&record.field("state").await?)),
        None => String::new(),
    };
    let items = (failed, now);
    Ok(json!(Tuple { items }))
}

struct Request<'a> {
    client: Live<'a>,
    chat: Live<'a>,
    params: Params,
}

impl<'a> Request<'a> {
    /// The id of the chat, when the client may do this with it. It is `gateway.session_handoff:_session` of Hermes.
    async fn check(&self, names: &[&str], capability: &str) -> Step<Value> {
        check_names(&self.params, names)?;
        let id = chat_id(&self.chat).await?;
        authorize(&self.client, &self.chat, &self.params, capability).await?;
        Ok(id)
    }

    async fn store(&self) -> Step<Live<'a>> {
        let store = storage(&self.client.part("authority").await?).await?;
        store.part("coordination").await
    }

    async fn save(&self) -> Step<Value> {
        let names = ["session_id", "profile", "platform"];
        let id = self.check(&names, "session:control").await?;
        let app = self.params.get("platform").and_then(Value::as_str);
        let app = app.map(|app| strip(app).to_lowercase());
        let Some(app) = app.filter(|app| !app.is_empty()) else {
            let why = "platform required".to_owned();
            return Err(refused("invalid_params", why, Some("platform")));
        };
        let live = self.client.part("authority.sessions").await?;
        let live = live.part_of("__getitem__", [&id]).await?;
        let task = live.later("__getattribute__", ["task"]).await?;
        if let Some(task) = task
            && !task.call::<bool>("done", ()).await?
        {
            return Err(refused("session_busy", BUSY.to_owned(), None));
        }
        let store = self.store().await?;
        let known = json!({"coordination": store, "id": id, "platform_name": app});
        let write = self.client.callback(SAVE, known, &[]).await?;
        let thread = self.client.other("asyncio:to_thread");
        let home = thread.part_of("", [write]).await?;
        let name: Value = home.field("name").await?;
        Ok(json!({"queued": true, "session_key": id, "platform": app, "home_name": name}))
    }

    async fn state(&self) -> Step<Value> {
        let id = self
            .check(&["session_id", "profile"], "session:read")
            .await?;
        let store = self.store().await?;
        let thread = self.client.other("asyncio:to_thread");
        let named = json!({"session_id": id});
        let read = [store.part("get_handoff").await?];
        let record = thread.make_named("", read, named).await?;
        let mut state = Params::new();
        for name in ["state", "platform", "error"] {
            let value: Value = match &record {
                Some(record) => match record.child(name).await? {
                    Some(value) => value.field("").await?,
                    None => Value::Null,
                },
                None => Value::Null,
            };
            state.insert(name.to_owned(), text(plain(&value)).into());
        }
        Ok(state.into())
    }

    /// The client does not wait any more.
    async fn fail(&self) -> Step<Value> {
        let names = ["session_id", "profile", "error"];
        let id = self.check(&names, "session:control").await?;
        let why = self.params.get("error").and_then(Value::as_str);
        let why = first_letters(strip(why.unwrap_or_default()), REASON);
        let why = if why.is_empty() {
            "handoff failed"
        } else {
            why
        };
        let store = self.store().await?;
        let known = json!({"coordination": store, "id": id, "reason": why});
        let write = self.client.callback(SAVE_FAILURE, known, &[]).await?;
        let written: Tuple<(Value, String)> = in_thread(&self.client, [write]).await?;
        let (failed, now) = written.items;
        let has_failed = is_true(&failed);
        let now = if has_failed { "failed".to_owned() } else { now };
        Ok(json!({"failed": has_failed, "state": now}))
    }
}
