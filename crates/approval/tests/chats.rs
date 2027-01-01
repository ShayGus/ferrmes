//! The open questions of a chat and the commands `/approve`, `/deny`, `/yolo` and `/approvals`, against Hermes Agent
//! v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).
//!
//! `test-kit/approval_gate_oracle.py` ran the steps in `hermes/chats.json` and the commands in `hermes/people.json` with
//! the gateway of Hermes and explains the fields. Here a thread waits for each question, as a tool does.

#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    cell::Cell,
    fs,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
};

use ferrmes_approval::{
    AnswerPolicy, Answerer, ApprovalConfig, ApprovalContext, ApprovalMode, ApprovalState,
    GatewayApprovalRequest, GatewayDecision, GatewayNotifyCb, PendingPrompts, PromptAnswer,
    PromptAuthority, PromptUpdate, SlashAccessPolicy,
    commands::{self, ModeNotSaved},
    reconcile_prompts_at_boot,
};
use ferrmes_yaml::{Yaml, safe_load};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

const ROUTE: &str = "agent:main:local:dm:chat";
/// The person of a case answers long before.
const LONGEST_WAIT: u64 = 60;

fn cases(name: &str) -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/hermes")
        .join(name);
    let mut file: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    serde_json::from_value(file["cases"].take()).unwrap()
}

fn yaml(value: &Value) -> Yaml {
    safe_load(&value.to_string()).unwrap()
}

/// A tool that waits for the answer to one question.
struct Wait {
    id: String,
    ctx: ApprovalContext,
    tool: Option<JoinHandle<GatewayDecision>>,
    /// The choice of the person and the reason, when the tool has them.
    got: (Option<String>, Option<String>),
}

impl Wait {
    /// Starts a tool and comes back when its question is open. `shown` tells the chat about it.
    fn start(
        state: &Arc<ApprovalState>,
        question: &Value,
        authority: PromptAuthority,
        limit: u64,
        shown: impl Fn(&GatewayApprovalRequest) + Send + Sync + 'static,
    ) -> Self {
        let text = |key: &str| question[key].as_str().unwrap_or_default().to_owned();
        let is_on = |key: &str, usual| question[key].as_bool().unwrap_or(usual);
        let request = GatewayApprovalRequest {
            request_id: String::new(),
            command: text("command"),
            pattern_key: text("pattern_key"),
            pattern_keys: vec![text("pattern_key")],
            description: text("description"),
            allow_permanent: is_on("allow_permanent", true),
            allow_session: is_on("allow_session", true),
            smart_denied: is_on("smart_denied", false),
            timeout_s: 0,
        };
        let ctx = ApprovalContext::gateway(ROUTE, "local");
        let (opened, opens) = mpsc::channel();
        let notify: GatewayNotifyCb = Arc::new(move |request| {
            shown(&request);
            opened.send(request.request_id).map_err(|e| e.to_string())
        });
        let (state, of_tool, name) = (Arc::clone(state), ctx.clone(), text("command"));
        let tool = thread::spawn(move || {
            state.await_gateway_decision(&of_tool, &notify, request, &name, &authority, limit)
        });
        Self {
            id: opens.recv().unwrap(),
            ctx,
            tool: Some(tool),
            got: (None, None),
        }
    }

    /// Goes on when the tool is at its end, unless its question is still open.
    fn end_answered(&mut self, state: &ApprovalState) {
        let open = state.list_gateway_approvals(ROUTE);
        if open.iter().all(|request| request.request_id != self.id) {
            self.end();
        }
    }

    fn end(&mut self) {
        let Some(tool) = self.tool.take() else {
            return;
        };
        let answer = tool.join().unwrap();
        // A stop also refuses the command, but nobody said so.
        if answer.cancelled.is_none() {
            self.got = (answer.choice, answer.reason);
        }
    }
}

/// What one run of the gateway holds about the chat.
struct Run {
    state: Arc<ApprovalState>,
    prompts: Arc<Mutex<PendingPrompts>>,
    seen: Arc<Mutex<Seen>>,
}

/// What the clients see, and the value in the database.
#[derive(Clone, Default)]
struct Seen {
    events: Vec<Value>,
    record: Option<String>,
}

impl Seen {
    fn add(&mut self, update: PromptUpdate) {
        let events = update.events.into_iter();
        self.events
            .extend(events.map(|(kind, payload)| json!([kind, payload])));
        self.record = update.ledger.or(self.record.take());
    }
}

struct Chat {
    run: Run,
    epoch: i64,
    turns: Vec<i64>,
    is_running: bool,
    waits: Vec<Wait>,
    config: Value,
    yolo: bool,
    now: f64,
}

impl Chat {
    fn new(config: Value) -> Self {
        Self {
            run: Run::new(1, Seen::default()),
            epoch: 1,
            turns: Vec::new(),
            is_running: false,
            waits: Vec::new(),
            config,
            yolo: false,
            now: 0.0,
        }
    }

    fn running(&self) -> Option<i64> {
        self.turns.last().copied().filter(|_| self.is_running)
    }

    fn open(&mut self, question: &Value, limit: u64, is_local: bool, longest_wait: u64) {
        let (generation, now) = (self.running().unwrap(), self.now);
        let state = Arc::downgrade(&self.run.state);
        let (prompts, seen) = (Arc::clone(&self.run.prompts), Arc::clone(&self.run.seen));
        let shown = move |request: &GatewayApprovalRequest| {
            let mut request = request.clone();
            request.timeout_s = limit;
            let update = prompts
                .lock()
                .unwrap()
                .register(generation, &request, is_local, now);
            seen.lock().unwrap().add(update);
            let (prompts, seen, id) = (
                Arc::clone(&prompts),
                Arc::clone(&seen),
                request.request_id.clone(),
            );
            let end = Box::new(move |_: &str| {
                let mut prompts = prompts.lock().unwrap();
                let ledger = prompts.settle(&id);
                seen.lock().unwrap().add(PromptUpdate {
                    ledger,
                    ..PromptUpdate::default()
                });
            });
            let state = state.upgrade().unwrap();
            assert!(state.observe_gateway_settle(ROUTE, &request.request_id, end));
        };
        let wait = Wait::start(
            &self.run.state,
            question,
            PromptAuthority::default(),
            longest_wait,
            shown,
        );
        self.waits.push(wait);
    }

    /// Goes on when each tool that has its answer is at its end.
    fn end_answered(&mut self) {
        for wait in &mut self.waits {
            wait.end_answered(&self.run.state);
        }
    }

    fn snapshot(&self, generation: Option<i64>) -> Vec<Value> {
        let mut prompts = self.run.prompts.lock().unwrap();
        let (open, update) = prompts.snapshot(&self.run.state, generation, self.now);
        self.run.seen.lock().unwrap().add(update);
        open
    }

    fn answer(&self, step: &Value) -> Value {
        let generation = match step["turn"].as_u64() {
            Some(number) => self.turns[usize::try_from(number).unwrap()],
            None => *self.turns.last().unwrap(),
        };
        let id = match step["of"].as_u64() {
            Some(number) => json!(self.waits[usize::try_from(number).unwrap()].id),
            None => step["of"].clone(),
        };
        let answer = PromptAnswer {
            execution_generation: &generation.into(),
            prompt_id: &id,
            choice: &step["answer"],
        };
        let mut prompts = self.run.prompts.lock().unwrap();
        let (result, update) = prompts.respond(&self.run.state, answer, self.running(), self.now);
        self.run.seen.lock().unwrap().add(update);
        result.unwrap_or_else(|refusal| refusal.to_error())
    }

    fn type_command(&mut self, text: &str) -> Value {
        let everyone = SlashAccessPolicy::default();
        let owner = Answerer {
            actor_id: "test-owner",
            policy: AnswerPolicy::Chat(&everyone),
            admitted: true,
        };
        let text = text.trim_start_matches('/');
        let (name, args) = text.split_once(' ').unwrap_or((text, ""));
        let state = &self.run.state;
        let output = match name {
            "approve" => commands::approve(state, ROUTE, &owner, args),
            "deny" => commands::deny(state, ROUTE, &owner, args),
            "yolo" => {
                let is_on = &mut self.yolo;
                commands::yolo(state, ROUTE, &owner, *is_on, |on| {
                    *is_on = on;
                    Ok(())
                })
            }
            _ => {
                let config = Mutex::new(&mut self.config);
                let read = || ApprovalConfig::from_yaml(&yaml(&config.lock().unwrap())).mode;
                let save = |mode: ApprovalMode| {
                    config.lock().unwrap()["approvals"]["mode"] = mode.as_str().into();
                    Ok(())
                };
                commands::approvals(&owner, args, read, save)
            }
        };
        self.end_answered();
        if matches!(name, "approve" | "deny") {
            self.snapshot(self.running());
        }
        json!({"type": "exec", "output": output})
    }

    fn restart(&mut self, epoch: i64) {
        // The database stays. The threads of the first run end without a word in it.
        let mut seen = self.run.seen.lock().unwrap().clone();
        if let Some(record) = &seen.record {
            let changed = reconcile_prompts_at_boot(record, epoch, self.now);
            seen.record = changed.or(seen.record);
        }
        let before = std::mem::replace(&mut self.run, Run::new(epoch, seen));
        before.state.unregister_gateway_notify(ROUTE);
        self.epoch = epoch;
        self.is_running = false;
    }

    /// Does one step and gives the answer for the client. `expected` has the numbers of the turns, which other parts of
    /// the gateway give.
    fn step(&mut self, step: &Value, expected: &Value) -> Value {
        self.now = step["at"].as_f64().unwrap();
        if step["turn"] == "starts" {
            self.turns.push(expected["generation"].as_i64().unwrap());
            self.is_running = true;
            return expected.clone();
        }
        if step["turn"] == "ends" {
            self.run.state.unregister_gateway_notify(ROUTE);
            self.end_answered();
            self.is_running = false;
            self.snapshot(None);
        } else if step["open"].is_object() {
            let limit = step["limit"].as_u64().unwrap();
            self.open(&step["open"], limit, step["remote"] != true, LONGEST_WAIT);
        } else if let Some(count) = step["many"].as_u64() {
            for number in 0..count {
                let question =
                    json!({"command": format!("rm -rf old-{number}"), "description": "delete"});
                self.open(&question, 300, true, 0);
                self.waits.last_mut().unwrap().end();
            }
            self.run.seen.lock().unwrap().events.clear();
        } else if step["join"] == true {
            return json!(self.snapshot(self.running()));
        } else if step["answer"].is_string() {
            let reply = self.answer(step);
            self.end_answered();
            return reply;
        } else if let Some(text) = step["type"].as_str() {
            if self.is_running && text.starts_with("approvals") {
                // The gateway refuses it before it gets here.
                return expected.clone();
            }
            return self.type_command(text);
        } else if let Some(number) = step["ends"].as_u64() {
            let wait = &mut self.waits[usize::try_from(number).unwrap()];
            wait.ctx.interrupt.stop(None);
            wait.end();
        } else {
            self.restart(expected["epoch"].as_i64().unwrap());
            return expected.clone();
        }
        Value::Null
    }

    /// The text with a sign for each id that is new in each run.
    fn shown(&self, value: &Value) -> Value {
        let ids = self.waits.iter().enumerate();
        let text = ids.fold(value.to_string(), |text, (number, wait)| {
            text.replace(&wait.id, &format!("<question {number}>"))
        });
        serde_json::from_str(&text).unwrap()
    }
}

impl Run {
    fn new(epoch: i64, seen: Seen) -> Self {
        let prompts = PendingPrompts::new("<chat>", ROUTE, epoch, seen.record.as_deref());
        Self {
            state: Arc::new(ApprovalState::new(false)),
            prompts: Arc::new(Mutex::new(prompts)),
            seen: Arc::new(Mutex::new(seen)),
        }
    }
}

#[test]
fn a_client_sees_and_answers_the_questions_as_in_hermes() {
    for case in cases("chats.json") {
        let config = case.get("config").cloned().unwrap_or_else(|| json!({}));
        let mut chat = Chat::new(config);
        let mut last = None;
        let steps = case["steps"].as_array().unwrap();
        for (number, step) in steps.iter().enumerate() {
            let expected = &case["expected"]["steps"][number];
            let reply = chat.step(step, &expected["reply"]);
            let mut seen = chat.run.seen.lock().unwrap();
            let events = std::mem::take(&mut seen.events);
            let mut answer = json!({"reply": reply, "events": events});
            if seen.record != last {
                last.clone_from(&seen.record);
                answer["record"] = json!(last);
            }
            drop(seen);
            let name = &case["name"];
            assert_eq!(chat.shown(&answer), *expected, "{name}: {step}");
        }
        chat.run.state.unregister_gateway_notify(ROUTE);
        chat.end_answered();
        let answers: Vec<_> = chat.waits.iter().map(|wait| &wait.got).collect();
        let is_yolo = chat.run.state.is_session_yolo_enabled(ROUTE);
        let ended = json!({"answers": answers, "yolo": chat.yolo, "is_yolo": is_yolo});
        for (key, value) in ended.as_object().unwrap() {
            assert_eq!(*value, case["expected"][key], "{}: {key}", case["name"]);
        }
    }
}

#[test]
fn only_the_right_person_answers_with_a_command() {
    for case in cases("people.json") {
        let state = Arc::new(ApprovalState::new(false));
        let mut waits = Vec::new();
        for question in case["waiting"].as_array().into_iter().flatten() {
            let mut authority = json!(PromptAuthority::default());
            for (key, value) in question["authority"].as_object().unwrap() {
                authority[key] = value.clone();
            }
            let authority = serde_json::from_value(authority).unwrap();
            let wait = Wait::start(&state, question, authority, LONGEST_WAIT, |_| {});
            if question["text_deny_only"] == true {
                state.restrict_gateway_approval_text_to_deny(ROUTE, &wait.id);
            }
            waits.push(wait);
        }
        let extra = case.get("extra").map_or(Yaml::Null, yaml);
        let policy =
            SlashAccessPolicy::for_chat_type(&extra, case["chat_type"].as_str().unwrap_or("group"));
        let sender = Answerer {
            actor_id: case["sender"].as_str().unwrap_or("ann"),
            policy: AnswerPolicy::Chat(&policy),
            admitted: true,
        };
        let text = case["text"].as_str().unwrap();
        let (command, args) = text.split_once(' ').unwrap_or((text, ""));
        let config = case.get("config").map(yaml);
        let config = config.map_or_else(ApprovalConfig::default, |config| {
            ApprovalConfig::from_yaml(&config)
        });
        let mode = Cell::new(config.mode);
        let save = |new| {
            // Hermes only prints a line about a package manager, and the file stays.
            if case["managed"] != true {
                mode.set(new);
            }
            Ok(())
        };
        let text = match command {
            "/approve" => commands::approve(&state, ROUTE, &sender, args),
            "/deny" => commands::deny(&state, ROUTE, &sender, args),
            "/yolo" => commands::yolo(&state, ROUTE, &sender, false, |_| Ok(())),
            _ => commands::approvals(&sender, args, || mode.get(), save),
        };
        for wait in &mut waits {
            wait.end_answered(&state);
        }
        let answers: Vec<_> = waits.iter().map(|wait| &wait.got).collect();
        let is_yolo = state.is_session_yolo_enabled(ROUTE);
        let given = json!({"text": text, "answers": answers, "yolo": is_yolo});
        assert_eq!(given, case["expected"], "{}", case["name"]);
        state.unregister_gateway_notify(ROUTE);
        for mut wait in waits {
            wait.end();
        }
    }
}

/// The start of the gateway makes such a record void. If that did not happen, the answer still must not count.
#[test]
fn a_question_of_an_earlier_run_is_void_in_any_case() {
    let question = GatewayApprovalRequest {
        request_id: "question".to_owned(),
        command: "rm -rf a".to_owned(),
        pattern_key: String::new(),
        pattern_keys: Vec::new(),
        description: String::new(),
        allow_permanent: true,
        allow_session: true,
        smart_denied: false,
        timeout_s: 300,
    };
    let state = ApprovalState::new(false);
    let opened = PendingPrompts::new("chat", ROUTE, 1, None).register(1, &question, true, 1000.0);
    let mut next = PendingPrompts::new("chat", ROUTE, 2, opened.ledger.as_deref());
    let answer = PromptAnswer {
        execution_generation: &1.into(),
        prompt_id: &"question".into(),
        choice: &"once".into(),
    };
    let (result, update) = next.respond(&state, answer, Some(1), 1001.0);
    assert_eq!(result.unwrap_err().reason, "stale_epoch");
    let record: Value = serde_json::from_str(&update.ledger.unwrap()).unwrap();
    assert_eq!(record[0]["state"], "invalidated");
}

/// The texts of `hermes_cli/approval_mode.py` for a `config.yaml` that does not take the mode.
#[test]
fn a_mode_that_was_not_saved_is_told() {
    let everyone = SlashAccessPolicy::default();
    let owner = Answerer {
        actor_id: "test-owner",
        policy: AnswerPolicy::Chat(&everyone),
        admitted: true,
    };
    let text = str::to_owned;
    for (why, told) in [
        (
            ModeNotSaved::Managed(text(" The key is pinned.\n")),
            "The key is pinned.",
        ),
        (
            ModeNotSaved::Managed(text("\n")),
            "Approval mode is managed and cannot be changed.",
        ),
        (
            ModeNotSaved::Failed(text("no such file")),
            "Failed to save approval mode: no such file",
        ),
    ] {
        let read = || ApprovalMode::Manual;
        let output = commands::approvals(&owner, "off", read, |_| Err(why));
        assert_eq!(output, told);
    }
}

/// The chat app can refuse a question after it took it. Then the tool must not wait until the time is over.
#[test]
fn a_question_that_the_chat_refuses_late_ends_as_not_delivered() {
    let state = Arc::new(ApprovalState::new(false));
    let question = json!({"command": "rm -rf old", "pattern_key": "recursive delete"});
    let mut wait = Wait::start(&state, &question, PromptAuthority::default(), 300, |_| ());
    state.give_up_gateway_approval(ROUTE, &wait.id, "the chat refused it");
    let decision = wait.tool.take().unwrap().join().unwrap();
    assert!(decision.notify_failed && !decision.resolved);
    assert_eq!(state.pending_gateway_approval_count(), 0);
}
