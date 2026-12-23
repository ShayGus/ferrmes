//! The turn of a message of the queue: what the gateway sets before it, the call of the handler, and what stays after
//! it.

use serde_json::{Value, json};

use super::{own, registry, reset, set};
use crate::gateway::{
    busy::{Step, session_of, values},
    rules::{
        Call, Rule,
        live::Live,
        macros::flow,
        values::{Dict, Tuple, is_true, is_word},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    flow!("gateway.session_ingress:row_turn_author", |call| async {
        // Only for the memory of the agent. It gives no rights.
        let row = Live::argument(call, "row");
        let payload = row.part_of("__getitem__", ["payload"]).await?;
        for key in ["local_automation_v1", "api_turn_v1", "cli_turn_v1"] {
            if let Some(part) = payload.make("get", [key]).await?
                && part.is_true().await?
                && let Some(author) = part.make("get", ["turn_author"]).await?
            {
                return Ok(Some(author));
            }
        }
        row.made_by("gateway.session_a2a:forward_author", [row.given("policy")])
            .await
    })
    .keeps(&["row"]),
    flow!("gateway.session_ingress:execute_admission", |call| async {
        let owner = Live::argument(call, "authority");
        let (near, row) = (Live::argument(call, "ref"), Live::argument(call, "row"));
        let [id, others]: [Value; 2] = values(&row, &["admission_id", "batch_ids"]).await?;
        let count = own(&owner, "busy_turn_started");
        count.call::<Value>("", [&id]).await?;
        let others = match others {
            Value::Array(others) => others,
            Value::Null => Vec::new(),
            others => count.function("builtins:list", [others]).await?,
        };
        for other in others {
            count.call::<Value>("", [other]).await?;
        }
        let session = session_of(&near).await?;
        let run = own(&owner, "_execute_claimed");
        let work = run.make("", (&owner, near, row));
        own(&owner, "claimed_turn_trace")
            .within("", (id, session), work)
            .await
    })
    .keeps(&["row"]),
    flow!("gateway.session_ingress:_execute_claimed", |call| async {
        execute(call).await
    })
    .keeps(&["row"]),
];

/// The turn of one message.
struct Turn<'a> {
    owner: Live<'a>,
    near: Live<'a>,
    row: Live<'a>,
    payload: Live<'a>,
    live: Live<'a>,
    gateway: Live<'a>,
    id: Value,
    /// An adapter waits for the answer.
    is_native: bool,
    is_api: bool,
}

async fn execute(call: &Call) -> Step<Option<Live<'_>>> {
    let owner = Live::argument(call, "authority");
    let (near, row) = (Live::argument(call, "ref"), Live::argument(call, "row"));
    let [id]: [Value; 1] = values(&row, &["admission_id"]).await?;
    let raw = owner.make("take_admission_raw", [&id]).await?;
    let note = "gateway.session_completion_notes:note_if_unviewed";
    if let Some(noted) = owner.made_by(note, (&owner, &near, &row)).await? {
        return Ok(Some(noted));
    }
    let gateway = owner.part("runner").await?;
    let live = owner
        .part_of("sessions.__getitem__", [session_of(&near).await?])
        .await?;
    let source = live.child("source").await?;
    let policy = "gateway.session_policy:policy_for_source";
    let policy = owner.made_by(policy, (&gateway, source)).await?;
    if let Some(policy) = &policy
        && policy.field::<Value>("source").await? == "cron"
    {
        let run = "gateway.session_cron:execute";
        return owner.made_by(run, (&owner, &near, &row, policy)).await;
    }
    let managed = "gateway.session_managed_worker:managed_policy";
    if let Some(policy) = owner.made_by(managed, (&owner, &near)).await? {
        let run = "gateway.session_managed_worker:admit_managed";
        return owner.made_by(run, (&owner, &near, &row, policy)).await;
    }
    let live = owner
        .part_of("sessions.__getitem__", [session_of(&near).await?])
        .await?;
    let app: Value = live.field("source.platform").await?;
    let is_native = owner.call("native_waiters.__contains__", [&id]).await?;
    owner.call::<()>("native_waiters.discard", [&id]).await?;
    let payload = row.part_of("__getitem__", ["payload"]).await?;
    let is_api = is_word(&app, "api_server");
    let turn = Turn {
        owner,
        near,
        row,
        payload,
        live,
        gateway,
        id,
        is_native,
        is_api,
    };
    let event = turn.event(raw).await?;
    turn.run(&event, is_word(&app, "local"), policy).await
}

impl<'a> Turn<'a> {
    /// The message as the handler gets it.
    async fn event(&self, raw: Option<Live<'a>>) -> Step<Live<'a>> {
        let Self {
            owner,
            near,
            row,
            payload,
            live,
            ..
        } = self;
        let is_from_app: bool = payload.call("__contains__", ["native_text_v1"]).await?;
        let event = if is_from_app {
            own(owner, "restore_native")
                .part_of("", (payload, &self.gateway))
                .await?
        } else if payload
            .call("__contains__", ["local_automation_v1"])
            .await?
        {
            let restore = "gateway.session_automation:restore_local_automation";
            owner.other(restore).part_of("", (owner, near, row)).await?
        } else {
            let files = "gateway.session_ingress_media:restore_attachments";
            let mut named: Dict = owner.function(files, [payload]).await?;
            let text = payload.make("__getitem__", ["text"]).await?;
            named.0.insert("text".into(), json!(text));
            named
                .0
                .insert("source".into(), json!(live.child("source").await?));
            named.0.insert("message_id".into(), self.id.clone());
            own(owner, "MessageEvent")
                .part_of_named("", (), Value::Object(named.0))
                .await?
        };
        let is_internal: Value = event.field("internal").await?;
        // The gateway took this message before its stop began. So a stop that begins now still runs it.
        event
            .set("_admitted_before_drain", is_internal == true)
            .await?;
        event.set("_adapter_drains_after", self.is_native).await?;
        event.set("_admission_raw", raw).await?;
        if is_true(&is_internal)
            && event
                .call("metadata.__contains__", ["gateway_session_id"])
                .await?
        {
            let proven = if is_from_app {
                owner.make("physical_target", [near]).await?
            } else {
                event
                    .make("metadata.__getitem__", ["gateway_session_id"])
                    .await?
            };
            event
                .put("metadata", "gateway_proven_session_id", proven)
                .await?;
        }
        Ok(event)
    }

    /// Sets what the turn must know, runs it, and clears all of it.
    async fn run(
        &self,
        event: &Live<'a>,
        is_local: bool,
        policy: Option<Live<'a>>,
    ) -> Step<Option<Live<'a>>> {
        let Self {
            owner,
            near,
            row,
            payload,
            live,
            ..
        } = self;
        // The place of the chat can change in the turn. What waits for the end of the turn is under this name.
        let route: Value = live.field("route").await?;
        let native = payload
            .part_of("get", ("native_text_v1", json!({})))
            .await?;
        let home = match native.make("get", ["provenance"]).await? {
            Some(from) => {
                let restore = "gateway.session_ingress_context:restore_provenance";
                let source = event.child("source").await?;
                owner
                    .made_by(restore, (&self.gateway, source, from))
                    .await?
            }
            None => None,
        };
        if !(event.is_on("internal").await? || self.is_api || is_local) {
            // A /new before the turn finds its chat must not give it the new conversation.
            let [turn]: [Value; 1] = values(row, &["generation"]).await?;
            let items = (session_of(near).await?, turn);
            event.set("_claimed_owner", Tuple { items }).await?;
        }
        let author = match event.make("metadata.get", ["turn_author"]).await? {
            Some(author) => Some(author),
            None => {
                own(owner, "row_turn_author")
                    .make("", (policy, row))
                    .await?
            }
        };
        let has_author = author.is_some();
        let author = set(owner, "admission_author", author).await?;
        let by_viewer = owner.other("gateway.session_operator:is_viewer_input");
        let is_by_viewer = by_viewer.says("", [row]).await?;
        let viewer = set(owner, "viewer_turn", is_by_viewer.then_some(live)).await?;
        self.keep_reply(event, has_author, is_by_viewer).await?;
        let api = owner.other("gateway.session_api_turn:api_execution");
        let api_token = api.part_of("set", [Value::Null]).await?;
        let captured = owner.other("builtins:dict").part_of("", ()).await?;
        let results = owner.other("gateway.session_results:execution_result");
        let result_token = results.part_of("set", [&captured]).await?;
        let token = set(owner, "executing_admission", true).await?;
        event.set("_turn_marker_handoff", true).await?;
        let mut has_mark = true;
        let answer = {
            let scope = own(owner, "_admission_scope");
            let known = (owner, near, &home, row, event, &captured);
            let work = self.answer(event, &captured, home.as_ref(), &mut has_mark);
            scope.within("", known, work).await
        };
        let clean = async {
            if !self.is_native {
                let take = own(owner, "_take_post_delivery");
                take.call::<Value>("", (owner, &self.id, event, route))
                    .await?;
            }
            if has_mark {
                own(owner, "_release_turn_marker")
                    .call::<Value>("", (owner, event))
                    .await?;
            }
            reset(owner, "executing_admission", token).await?;
            results.call::<()>("reset", [result_token]).await?;
            api.call::<()>("reset", [api_token]).await?;
            reset(owner, "admission_author", author).await?;
            reset(owner, "viewer_turn", viewer).await
        };
        clean.await?;
        answer
    }

    /// Keeps the text of a person, before the handler adds more to it.
    async fn keep_reply(&self, event: &Live<'_>, has_author: bool, by_viewer: bool) -> Step<()> {
        let Self {
            owner,
            row,
            payload,
            ..
        } = self;
        let is_from_person = !has_author
            && !is_true(&payload.call("get", ["unattended"]).await?)
            && !payload
                .call::<bool>("__contains__", ["kanban_card_v1"])
                .await?
            && (by_viewer || payload.call("__contains__", ["native_text_v1"]).await?);
        if is_from_person {
            let reply = "gateway.session_queue_batch:claimed_goal_reply";
            let reply = owner.made_by(reply, [row]).await?;
            return event.set("_goal_reply", reply).await;
        }
        event.set("_goal_reply", json!({"$tuple": []})).await
    }

    /// The call of the handler, and what the queue and the chat get from it.
    async fn answer(
        &self,
        event: &Live<'a>,
        captured: &Live<'a>,
        home: Option<&Live<'a>>,
        has_mark: &mut bool,
    ) -> Step<Option<Live<'a>>> {
        let Self {
            owner,
            near,
            row,
            live,
            gateway,
            id,
            ..
        } = self;
        if self.is_api {
            self.prepare_api(event).await?;
        }
        let source = event.child("source").await?;
        let app = gateway.make("_adapter_for_source", [source]).await?;
        let turn = own(owner, "_adapter_turn")
            .part_of("", (app, event))
            .await?;
        let known = (owner, near, row, live.child("source").await?, event);
        let waits = own(owner, "_wait_evidence").part_of("", known).await?;
        let work = waits.hold("", gateway.make("_handle_message", [event]));
        let response = turn.hold("", work).await?;
        let has_text = match &response {
            Some(response) => response.is_true().await?,
            None => false,
        };
        let result = self
            .result(event, captured, response.as_ref().filter(|_| has_text))
            .await?;
        let known = ("usage", json!({}));
        let mut done = json!({"result": result, "usage": captured.make("get", known).await?});
        if captured.call("__contains__", ["session_usage"]).await? {
            done["session_usage"] = json!(captured.make("get", ["session_usage"]).await?);
        }
        owner.put("pending_results", id, done).await?;
        if !self.is_api && has_text {
            let source = event.child("source").await?;
            if let Some(app) = gateway.make("_adapter_for_source", [source]).await? {
                // The answer goes out only after the end of the turn is saved.
                let route: Value = live.field("route").await?;
                let items = (app, event, route, &response, home);
                let waiting = if self.is_native {
                    registry(owner, "waiter_replies").await?
                } else {
                    owner.part("pending_deliveries").await?
                };
                waiting.put("", id, Tuple { items }).await?;
            }
        }
        *has_mark = false;
        own(owner, "_hand_over_turn_marker")
            .call::<Value>("", (owner, id, event))
            .await?;
        Ok(response)
    }

    /// What the queue saves as the result of the turn. A handler can answer without a turn of the agent.
    async fn result(
        &self,
        event: &Live<'a>,
        captured: &Live<'a>,
        response: Option<&Live<'a>>,
    ) -> Step<Value> {
        for key in ["terminal_result", "result"] {
            if captured.call("__contains__", [key]).await? {
                if let Some(result) = captured.make("get", [key]).await? {
                    return Ok(json!(result));
                }
                break;
            }
        }
        let is_finite: Value = self.payload.call("get", ["finite"]).await?;
        if self.is_api || is_finite == true && !is_true(&event.call("get_command", ()).await?) {
            // Who asked for work gets a failure, and not a nice text.
            let error = response.map_or(json!("The admitted turn failed."), |text| json!(text));
            return Ok(json!({
                "final_response": "", "messages": [], "failed": true, "completed": false, "error": error,
            }));
        }
        let text = response.map_or(json!(""), |text| json!(text));
        Ok(json!({"final_response": text, "messages": []}))
    }

    /// The content of an HTTP request, with its files.
    async fn prepare_api(&self, event: &Live<'_>) -> Step<()> {
        let Self {
            owner,
            near,
            payload,
            ..
        } = self;
        let prepare = owner.other("gateway.session_api_turn:prepare_api_execution");
        let prepared = prepare.part_of("", (owner, near, payload)).await?;
        let api = owner.other("gateway.session_api_turn:api_execution");
        api.part_of("set", [&prepared]).await?;
        if let Some(text) = event.child("text").await?
            && text.is_one_of(&["builtins:list"]).await?
        {
            // The conversation keeps the names of the files, and not only the text beside them.
            let mut lines = Vec::new();
            for part in prepared
                .part_of("__getitem__", ["content"])
                .await?
                .items()
                .await?
            {
                if part.call::<Value>("get", ["type"]).await? == "text" {
                    lines.push(part.make("__getitem__", ["text"]).await?);
                }
            }
            let line = owner
                .other("operator:methodcaller")
                .part_of("", ("join", lines))
                .await?;
            event.set("text", line.make("", ["\n"]).await?).await?;
        }
        event.set("allow_gateway_control", false).await?;
        event.set("internal", true).await
    }
}
