//! The start, the stop and the receipts of the turns on one other gateway. A receipt has the id of the turn there. It is
//! also in the database, so this gateway finds the turn again after a restart.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::{
    KEPT,
    http::{ERROR, Refusal, START, changed, permit, refused},
    poll::HAS_ENDED,
};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    automation::{
        rooms::links::{address, catalog::Catalog, task},
        tools::{fallible, with_all},
    },
    python::str_of,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Record, Set, Tuple, is_true},
    },
    turn::tools::{inside, or_nothing, set_all, tell},
};

/// The parts of a turn that a receipt has too. They say whose turn it is.
const SCOPE: [&str; 7] = [
    "room_id",
    "home_install_id",
    "authority_gateway_id",
    "authority_epoch",
    "member_id",
    "target_install_id",
    "target_profile",
];
const EPOCH: &str = "authority_epoch";
const GENERATION: &str = "execution_generation";
const ENDED: &str = "_terminal_receipts";
const NO_IDENTITY: &str = "peer observation identity is invalid";
const SHORTEST_KEY: usize = 16;

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.__init__",
        |call,
         base_url: Value,
         api_key: Value,
         timeout_seconds: f64,
         total_deadline: Value,
         receipt_placement: Value,
         poll_min_seconds: f64,
         poll_max_seconds: f64| async {
            let (url, security) = address::checked(&base_url)?;
            let wrong = |text: &str| Err(HermesError::new("builtins:ValueError", text));
            let key = or_nothing(&api_key);
            if !key.is_empty() && key.chars().count() < SHORTEST_KEY {
                return wrong("peer API key is missing or too short");
            }
            if poll_min_seconds <= 0.0 || poll_max_seconds < poll_min_seconds {
                return wrong("peer polling bounds are invalid");
            }
            let rows = [
                ("base_url", json!(url)),
                ("transport_security", json!(security)),
                ("api_key", api_key),
                ("clock", json!(Live::argument(call, "clock"))),
                ("timeout_seconds", json!(timeout_seconds)),
                ("total_deadline", total_deadline),
                ("receipt_store", json!(Object::argument("receipt_store"))),
                ("receipt_placement", receipt_placement),
                ("poll_min_seconds", json!(poll_min_seconds)),
                ("poll_max_seconds", json!(poll_max_seconds)),
                ("_runs", json!({})),
                ("_observation_key", Value::Null),
                ("_status_cache", json!({})),
                ("_recovery_backoff", json!({})),
                (
                    ENDED,
                    json!(Set::<Value> {
                        items: Vec::new(),
                        is_frozen: false
                    }),
                ),
                ("_room_scope", Value::Null),
            ];
            set_all(&Live::argument(call, "self"), &rows).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.bind_receipt_store",
        |call, placement: Value| async {
            let client = Client::of(call).0;
            let store = Live::argument(call, "store");
            if let Some(known) = client.child("receipt_store").await? {
                let known_place: Value = client.field("receipt_placement").await?;
                let is_same: bool = store.function("operator:eq", (&known, &store)).await?;
                if !is_same || known_place != placement {
                    return Err(refused("peer receipt store changed"));
                }
            }
            let rows = [
                ("receipt_store", json!(store)),
                ("receipt_placement", placement),
            ];
            set_all(&client, &rows).await
        }
    )
    .keeps(KEPT),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.bind_room_scope",
        |call| async {
            let mut scope = Dictionary::default();
            for name in SCOPE {
                scope.put(name, call.get::<Value>(name).unwrap_or_default());
            }
            Client::of(call).bind(&scope).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.bind_observation",
        |call, task_id: Value, execution_generation: Value| async {
            Client::of(call)
                .watch(&key_of(&task_id, &execution_generation)?)
                .await
        }
    ),
    fallible!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.prepare",
        |_call,
         room_id: Value,
         profile: Value,
         source: String,
         grant: Value,
         expected_session_id: Option<String>| {
            prepare(
                &room_id,
                &profile,
                &source,
                &grant,
                expected_session_id.as_deref(),
            )
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.dispatch",
        |call, dispatch: Value, grant: Value| async {
            let client = Client::of(call);
            let task = client.checked(&dispatch, &grant).await?;
            client.start(&task, &grant).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.recover_dispatch",
        |call, dispatch: Value, grant: Value| async {
            let client = Client::of(call);
            let task = client.checked(&dispatch, &grant).await?;
            client.find_again(&task, &grant).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.close_admission",
        |call, dispatch: Value, grant: Value| async {
            let client = Client::of(call);
            let task = client.checked(&dispatch, &grant).await?;
            client.close(&task, &grant).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._save_receipt",
        |call, checked: Record<Dictionary>, run_id: String, session_id: String| async {
            Client::of(call)
                .save(&checked.fields, &run_id, &session_id)
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.stop",
        |call, dispatch: Value, grant: Value| async {
            let client = Client::of(call);
            let task = task::task(&dispatch)?;
            client.bind(&task).await?;
            client.stop(&Key::of(&task), &grant).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.stop_receipt",
        |call, task_id: String, execution_generation: i64, grant: Value| async {
            let key = Key(task_id, execution_generation);
            Client::of(call).stop(&key, &grant).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.forget_receipt",
        |call, task_id: Value, execution_generation: i64, run_id: String| async {
            let key = Key(str_of(&task_id), execution_generation);
            Client::of(call).forget(&key, &run_id).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.refresh_receipt",
        |call, dispatch: Value, grant: Value| async {
            let client = Client::of(call);
            // A client that is new after a restart does not know the room yet.
            let task = client.checked(&dispatch, &grant).await?;
            client.look_again(&Key::of(&task), &grant).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.issue_invitation",
        |call, ttl_seconds: Value, status_ttl_seconds: Value| async {
            let client = Client::of(call);
            if !is_true(&client.0.field("api_key").await?) {
                let text = "issuing an invitation requires the target gateway API key";
                return Err(refused(text));
            }
            let mut body = Dictionary::default();
            let names = [
                "room_id",
                "home_install_id",
                "authority_gateway_id",
                EPOCH,
                "member_id",
            ];
            for name in names.into_iter().chain(["grant_id"]) {
                body.put(name, call.get::<Value>(name).unwrap_or_default());
            }
            body.put("ttl_seconds", ttl_seconds);
            if !status_ttl_seconds.is_null() {
                body.put("status_ttl_seconds", status_ttl_seconds);
            }
            let named = json!({"method": "POST", "body": body});
            client
                .request::<Value>("/v1/room-members/invitations", named)
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.refresh_grant",
        |call,
         grant: Value,
         ttl_seconds: Value,
         capability_digest: Option<String>,
         execution_policy_digest: Option<String>| async {
            let (catalog, policy) = (capability_digest.as_deref(), execution_policy_digest);
            let client = Client::of(call);
            client
                .renew(&grant, &ttl_seconds, catalog, policy.as_deref())
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.revoke_grant",
        |call, grant: Value| async {
            let client = Client::of(call);
            client
                .send("/v1/room-members/grants/revoke", &grant, json!({}))
                .await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.probe",
        |call, grant: Value| async {
            let named = json!({"room_grant": permit(&grant)?});
            Client::of(call)
                .request::<Value>("/v1/room-members/capabilities", named)
                .await
        }
    ),
];

/// One attempt of a turn: the id of the task and the number of the attempt.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Key(pub(super) String, pub(super) i64);

impl Key {
    fn of(task: &Dictionary) -> Self {
        let generation = task.value(GENERATION).as_i64().unwrap_or_default();
        Self(str_of(&task.value("task_id")), generation)
    }

    /// The key in the lists of Python.
    pub(super) fn tuple(&self) -> Value {
        json!(Tuple {
            items: (&self.0, self.1)
        })
    }
}

/// The key that the caller gives. An empty name or a number under 1 is no attempt.
pub(super) fn key_of(task: &Value, generation: &Value) -> Done<Key> {
    let key = Key(or_nothing(task), generation.as_i64().unwrap_or_default());
    if key.0.is_empty() || key.1 < 1 {
        return Err(refused(NO_IDENTITY));
    }
    Ok(key)
}

/// The path of a turn on the other gateway. `tui_gateway.hosted_room_peer_http:_run_path` of Hermes.
pub(super) fn path_of(receipt: &Dictionary, step: &str) -> String {
    const NAME: percent_encoding::AsciiSet = percent_encoding::NON_ALPHANUMERIC
        .remove(b'_')
        .remove(b'.')
        .remove(b'-')
        .remove(b'~');
    let id = run_of(receipt);
    let id = percent_encoding::utf8_percent_encode(&id, &NAME);
    let slash = if step.is_empty() { "" } else { "/" };
    format!("{START}/{id}{slash}{step}")
}

pub(super) fn run_of(receipt: &Dictionary) -> String {
    str_of(&receipt.value("run_id"))
}

/// The chat of the member has the same name for the same room, so both gateways know it without a message.
fn prepare(
    room: &Value,
    profile: &Value,
    source: &str,
    grant: &Value,
    expected: Option<&str>,
) -> Done<Value> {
    if source != "bot_room" {
        return Err(refused("peer room source must be bot_room"));
    }
    permit(grant)?;
    let id = chat_of(room, profile);
    if expected.is_some_and(|expected| !expected.is_empty() && expected != id) {
        return Err(refused("peer room session identity changed"));
    }
    let title = format!("Group: {}", str_of(room));
    Ok(json!({"session_id": id, "title": title, "source": source}))
}

fn chat_of(room: &Value, profile: &Value) -> String {
    let hash = Sha256::digest(format!("{}\0{}", str_of(room), str_of(profile)));
    format!("roomlink_{}", &base16ct::lower::encode_string(&hash)[..32])
}

/// The answer for a turn that the other gateway took. `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._accepted`
/// of Hermes.
/// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._accepted` of Hermes.
fn accepted(task: &Dictionary, run: &str, chat: &str, was_there: bool) -> Value {
    json!({
        "status": "accepted",
        "task_id": task.value("task_id"),
        GENERATION: task.value(GENERATION),
        "run_id": run,
        "session_id": chat,
        "replayed": was_there,
    })
}

/// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient` of Hermes. Python has its state.
#[derive(Clone)]
pub(super) struct Client<'a>(pub(super) Live<'a>);

impl<'a> Client<'a> {
    pub(super) fn of(call: &'a Call) -> Self {
        Self(Live::argument(call, "self"))
    }

    pub(super) async fn request<T: DeserializeOwned>(&self, path: &str, named: Value) -> Done<T> {
        self.0.call_named("_request", [path], named).await
    }

    /// Sends something with the permit of a room.
    /// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._scoped_post` of Hermes.
    pub(super) async fn send(&self, path: &str, grant: &Value, body: Value) -> Done<Dictionary> {
        let named = json!({"method": "POST", "body": body, "room_grant": permit(grant)?});
        self.request(path, named).await
    }

    /// Calls a function that keeps the receipts in the database.
    async fn in_store<T: DeserializeOwned>(
        &self,
        store: &Live<'a>,
        what: &str,
        receipt: &Dictionary,
        more: Value,
    ) -> Done<T> {
        let named = json!({
            "placement": inside(&self.0, "receipt_placement"),
            "record": receipt,
        });
        let work = store.other(&format!("gateway.hosted_rooms:{what}"));
        work.call_named("", [store], with_all(named, more)).await
    }

    /// Binds all receipts to one room. The receipts of another room go away from the memory.
    async fn bind(&self, given: &Dictionary) -> Done<()> {
        let mut scope = Dictionary::default();
        let mut has_all = true;
        for name in SCOPE {
            let value = given.value(name);
            if name == EPOCH {
                scope.put(name, value.as_i64().unwrap_or_default());
            } else {
                let value = or_nothing(&value);
                has_all &= !value.is_empty();
                scope.put(name, value);
            }
        }
        if !has_all {
            return Err(refused("peer room receipt scope is incomplete"));
        }
        if scope.value(EPOCH).as_i64() < Some(1) {
            return Err(refused("peer room receipt authority epoch is invalid"));
        }
        let known: Option<Dictionary> = self.0.field("_room_scope").await?;
        if known.as_ref() == Some(&scope) {
            return Ok(());
        }
        let rows = [
            ("_room_scope", json!(scope)),
            ("_observation_key", Value::Null),
        ];
        set_all(&self.0, &rows).await?;
        for table in ["_runs", "_status_cache", "_recovery_backoff", ENDED] {
            tell(&self.0, &format!("{table}.clear"), ()).await?;
        }
        Ok(())
    }

    /// Only this attempt counts from now on. The receipts of ended turns can go.
    async fn watch(&self, key: &Key) -> Done<()> {
        let watched: Value = self.0.field("_observation_key").await?;
        if watched == key.tuple() {
            return Ok(());
        }
        let ended: Set<Value> = self.0.field(ENDED).await?;
        for ended in ended.items.iter().filter(|ended| **ended != key.tuple()) {
            tell(&self.0, "_runs.pop", (ended, Value::Null)).await?;
        }
        let only = Set {
            items: vec![key.tuple()],
            is_frozen: false,
        };
        let keep = format!("{ENDED}.intersection_update");
        tell(&self.0, &keep, [only]).await?;
        self.0.set("_observation_key", key.tuple()).await?;
        tell(&self.0, "_status_cache.clear", ()).await?;
        tell(&self.0, "_recovery_backoff.clear", ()).await
    }

    /// A turn after all checks. The client works only for its room from now on.
    /// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._checked_dispatch` of Hermes.
    async fn checked(&self, dispatch: &Value, grant: &Value) -> Done<Dictionary> {
        let task = task::task(dispatch)?;
        permit(grant)?;
        self.bind(&task).await?;
        self.watch(&key_of(&task.value("task_id"), &task.value(GENERATION))?)
            .await?;
        Ok(task)
    }

    /// The receipt of an attempt, from the memory or from the database.
    /// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._receipt` of Hermes.
    pub(super) async fn receipt(&self, key: &Key) -> Done<Option<Dictionary>> {
        let known: Option<Dictionary> = self.0.call("_runs.get", [key.tuple()]).await?;
        if known.is_some() {
            return Ok(known);
        }
        let Some((store, scope)) = self.scope_in_store(key).await? else {
            return Ok(None);
        };
        self.in_store(&store, "remote_run_receipt", &scope, json!({}))
            .await
    }

    /// The database, and what it needs to find the receipt of an attempt.
    async fn scope_in_store(&self, key: &Key) -> Done<Option<(Live<'a>, Dictionary)>> {
        let Some(store) = self.0.child("receipt_store").await? else {
            return Ok(None);
        };
        let scope: Option<Dictionary> = self.0.field("_room_scope").await?;
        Ok(scope.map(|mut scope| {
            scope.put("task_id", key.0.clone());
            scope.put(GENERATION, key.1);
            (store, scope)
        }))
    }

    async fn save(&self, task: &Dictionary, run: &str, chat: &str) -> Done<()> {
        let mut receipt = Dictionary::default();
        receipt.put("run_id", run);
        receipt.put("session_id", chat);
        for name in SCOPE.into_iter().chain(["task_id", GENERATION]) {
            receipt.put(name, task.value(name));
        }
        if let Some(store) = self.0.child("receipt_store").await? {
            let save = "upsert_remote_run_receipt";
            let _: serde::de::IgnoredAny = self.in_store(&store, save, &receipt, json!({})).await?;
        }
        self.0.put("_runs", Key::of(task).tuple(), receipt).await?;
        self.forget_status(run).await
    }

    pub(super) async fn forget_status(&self, run: &str) -> Done<()> {
        tell(&self.0, "_status_cache.pop", (run, Value::Null)).await
    }

    /// The chat of the member for this turn.
    /// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._session_id` of Hermes.
    async fn chat(&self, task: &Dictionary, grant: &Value) -> Done<String> {
        if let Some(receipt) = self.receipt(&Key::of(task)).await? {
            return Ok(str_of(&receipt.value("session_id")));
        }
        let (room, profile) = (task.value("room_id"), task.value("target_profile"));
        permit(grant)?;
        Ok(chat_of(&room, &profile))
    }

    /// Starts the turn. When nobody knows if the start arrived, the same key goes out one more time.
    /// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._admit_dispatch` of Hermes.
    async fn start(&self, task: &Dictionary, grant: &Value) -> Done<Value> {
        let chat = self.chat(task, grant).await?;
        let Key(id, generation) = Key::of(task);
        let named = json!({
            "method": "POST",
            "body": {"input": task.value("prompt"), "hosted_room_dispatch": task},
            "headers": {"Idempotency-Key": format!("room:{id}:{generation}")},
            "room_grant": grant,
        });
        let start = async || {
            let answer: Dictionary = self.request(START, named.clone()).await?;
            if answer.some("run_id").is_none() {
                let refusal = Refusal {
                    is_retryable: true,
                    is_ambiguous: true,
                    ..Refusal::default()
                };
                return Err(refusal.error("peer did not return a run id"));
            }
            Ok(answer)
        };
        let says = |error: &HermesError, what: &str| error.is(ERROR) && error.field(what) == true;
        let answer = match start().await {
            Err(first) if says(&first, "ambiguous") => start().await.map_err(|second| {
                if !second.is(ERROR) {
                    return second;
                }
                let status = second.field("status_code").as_u64();
                let refusal = Refusal {
                    is_retryable: says(&first, "retryable") || says(&second, "retryable"),
                    is_ambiguous: true,
                    never_started: false,
                    status: status.and_then(|status| u16::try_from(status).ok()),
                    code: second.field("error_code").as_str().map(str::to_owned),
                };
                refusal.error(second.text()).because(&second)
            }),
            answer => answer,
        }?;
        let run = run_of(&answer);
        self.save(task, &run, &chat).await?;
        Ok(accepted(
            task,
            &run,
            &chat,
            answer.some("replayed").is_some(),
        ))
    }

    /// Finds a turn again that perhaps started. The same key cannot start it two times.
    async fn find_again(&self, task: &Dictionary, grant: &Value) -> Done<Value> {
        let key = Key::of(task);
        if let Some(receipt) = self.receipt(&key).await? {
            if SCOPE
                .iter()
                .any(|name| receipt.value(name) != task.value(name))
            {
                return Err(refused(
                    "peer run receipt conflicts with the recovered dispatch",
                ));
            }
            return Ok(from_receipt(task, &receipt));
        }
        let now: f64 = self.0.call("clock", ()).await?;
        let pause: Option<Dictionary> = self.0.call("_recovery_backoff.get", [key.tuple()]).await?;
        let next = pause.as_ref().map(|pause| pause.value("next_attempt_at"));
        if next.is_some_and(|next| Some(now) < next.as_f64()) {
            let refusal = Refusal {
                is_retryable: true,
                is_ambiguous: true,
                ..Refusal::default()
            };
            return Err(refusal.error("peer admission recovery is backing off"));
        }
        let found = self.start(task, grant).await;
        match &found {
            Ok(_) => tell(&self.0, "_recovery_backoff.pop", (key.tuple(), Value::Null)).await?,
            Err(error)
                if error.is(ERROR)
                    && (error.field("retryable") == true || error.field("ambiguous") == true) =>
            {
                let delay = self.next_delay(pause.as_ref()).await?;
                let pause = json!({"delay": delay, "next_attempt_at": now + delay});
                let pauses = json!({"$map": [[key.tuple(), pause]]});
                self.0.set("_recovery_backoff", pauses).await?;
            }
            Err(_) => {}
        }
        found
    }

    /// Finds the turn of a key, or closes the key so that no turn can start with it. It never starts the turn.
    ///
    /// A gateway that is too old for this question gives an error. Then the turn stays, because to ask with the key
    /// itself could start it.
    async fn close(&self, task: &Dictionary, grant: &Value) -> Done<Value> {
        let key = Key::of(task);
        if let Some(receipt) = self.receipt(&key).await? {
            return Ok(from_receipt(task, &receipt));
        }
        let body = json!({"task_id": key.0, GENERATION: key.1});
        let answer = self
            .send("/v1/room-members/runs/close", grant, body)
            .await?;
        if answer.value("closed") == true {
            return Ok(json!({"closed": true}));
        }
        let run = or_nothing(&answer.value("run_id"));
        if run.is_empty() {
            return Err(refused("peer answered a run close with no run"));
        }
        let chat = self.chat(task, grant).await?;
        self.save(task, &run, &chat).await?;
        Ok(accepted(task, &run, &chat, true))
    }

    /// Stops exactly this turn.
    async fn stop(&self, key: &Key, grant: &Value) -> Done<Option<Dictionary>> {
        let Some(receipt) = self.receipt(key).await? else {
            return Ok(None);
        };
        let answer = self
            .act(&receipt, "stop", json!({}), &json!(permit(grant)?))
            .await;
        let answer = match answer {
            Err(error) if error.is(ERROR) && error.field("error_code") == "unknown_execution" => {
                // The stop needs a new answer, also in a pause between two looks.
                self.forget_status(&run_of(&receipt)).await?;
                return self.look(&receipt, grant).await.map(Some);
            }
            answer => answer?,
        };
        if answer
            .named("status")
            .and_then(Value::as_str)
            .is_some_and(|state| HAS_ENDED.contains(&state))
        {
            self.has_ended(key).await?;
        }
        Ok(Some(answer))
    }

    pub(super) async fn has_ended(&self, key: &Key) -> Done<()> {
        tell(&self.0, &format!("{ENDED}.add"), [key.tuple()]).await
    }

    /// Does something with a turn. `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._post_run_action` of Hermes.
    pub(super) async fn act(
        &self,
        receipt: &Dictionary,
        what: &str,
        body: Value,
        grant: &Value,
    ) -> Done<Dictionary> {
        let named = json!({"method": "POST", "body": body, "room_grant": grant});
        let answer = self.request(&path_of(receipt, what), named).await?;
        self.forget_status(&run_of(receipt)).await?;
        Ok(answer)
    }

    /// Takes the receipt away if it still names this turn, which the other gateway does not have.
    async fn forget(&self, key: &Key, run: &str) -> Done<Value> {
        let known: Option<Dictionary> = self.0.call("_runs.get", [key.tuple()]).await?;
        let known = known.unwrap_or_default();
        if or_nothing(&known.value("run_id")) == run {
            tell(&self.0, "_runs.pop", (key.tuple(), Value::Null)).await?;
        }
        self.forget_status(run).await?;
        tell(&self.0, &format!("{ENDED}.discard"), [key.tuple()]).await?;
        let Some((store, scope)) = self.scope_in_store(key).await? else {
            return Ok(true.into());
        };
        let more = json!({"run_id": run});
        self.in_store(&store, "drop_remote_run_receipt", &scope, more)
            .await
    }

    /// Before a person tries again, the turn of the receipt must still be there.
    async fn look_again(&self, key: &Key, grant: &Value) -> Done<()> {
        let Some(receipt) = self.receipt(key).await? else {
            return Ok(());
        };
        let named = json!({"room_grant": permit(grant)?});
        let answer: Done<Dictionary> = self.request(&path_of(&receipt, ""), named).await;
        let Err(error) = except(answer)? else {
            return Ok(());
        };
        let is_gone = error.is(ERROR)
            && error.field("status_code") == 404
            && error.field("error_code") == "run_not_found";
        if !is_gone {
            return Err(error);
        }
        let named = json!({
            "task_id": key.0, GENERATION: key.1, "run_id": run_of(&receipt),
        });
        let _: serde::de::IgnoredAny = self.0.call_named("forget_receipt", (), named).await?;
        Ok(())
    }

    /// A new permit, if the other gateway is still the same.
    async fn renew(
        &self,
        grant: &Value,
        seconds: &Value,
        catalog: Option<&str>,
        policy: Option<&str>,
    ) -> Done<Dictionary> {
        let body = json!({"ttl_seconds": seconds});
        let mut answer = self
            .send("/v1/room-members/grants/refresh", grant, body)
            .await?;
        let grant = or_nothing(&answer.value("grant"));
        if grant.is_empty() {
            return Err(refused("peer returned no refreshed room grant"));
        }
        // The new permit must work before anybody keeps it.
        let probe: Dictionary = self
            .0
            .call_named("probe", (), json!({"grant": grant}))
            .await?;
        let now = probe.value("catalog");
        if let Some(error) = changed(&Catalog::of(&now)?, catalog, policy) {
            return Err(error);
        }
        answer.put("catalog", now);
        Ok(answer)
    }
}

fn from_receipt(task: &Dictionary, receipt: &Dictionary) -> Value {
    let chat = str_of(&receipt.value("session_id"));
    accepted(task, &run_of(receipt), &chat, true)
}
