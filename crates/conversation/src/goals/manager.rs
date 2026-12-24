//! `GoalManager`: what a person and the judge change in the goal of a chat, and what comes after each turn.

use ferrmes_commands::function;
use serde_json::{Value, json};

use super::{Gate, Goal, MANAGER, extra_criteria, gates, judge, progress, store};
use crate::{
    held::{Held, as_dict, fields, fill, plural},
    loose::{Float, text, to_text},
    python::strip,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::inner,
        values::{Tuple, is_true},
    },
    step::Step,
};

const WAITS_FOR_PERSON: &str = "waiting on you: ";
const WAITS_HINT: &str = "waiting on you — resumes when you reply that it is done, or /goal resume";
const BUDGET: &str = "turn budget exhausted";
const UNACHIEVABLE: &str = "judged unachievable: ";
const RESUME_HINT: &str = "/goal resume to continue";
/// The seconds between the checks of something outside that the goal waits for.
const CHECKS: [f64; 3] = [120.0, 300.0, 600.0];
const LONGEST_WAIT: f64 = 1800.0;
const MOST_LETTERS: usize = 4000;

/// Reads arguments and calls a method of the manager.
macro_rules! method {
    ($name:literal, |$manager:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        function!(concat!("hermes_cli.goals.manager:GoalManager.", $name), |call| {
            $(let $param: $type = call.get(stringify!($param))?;)*
            let me = Live::argument(&call, "self");
            async {
                #[allow(unused_mut, reason = "some methods only read")]
                let mut $manager = Manager::read(me).await?;
                $work
            }
            .await
        })
    };
}

pub const RULES: &[Rule] = &[
    crate::rules::macros::plain!(
        "hermes_cli.goals.manager:_decision",
        &[],
        |call,
         status: Value,
         should_continue: bool,
         prompt: Option<String>,
         verdict: String,
         reason: String,
         message: String| {
            json!({
                "status": status,
                "should_continue": should_continue,
                "continuation_prompt": prompt,
                "verdict": verdict,
                "reason": reason,
                "message": message,
            })
        }
    ),
    function!("hermes_cli.goals.manager:_identity", |call| {
        judged_dict(&Live::argument(&call, "state")).await
    }),
    function!("hermes_cli.goals.manager:GoalManager.__init__", |call| {
        let (id, turns): (Value, Value) = (call.get("session_id")?, call.get("default_max_turns")?);
        let me = Live::argument(&call, "self");
        async {
            let turns = crate::held::int(Some(&turns))?;
            me.set("session_id", &id).await?;
            me.set(
                "default_max_turns",
                if turns == 0 { super::MAX_TURNS } else { turns },
            )
            .await?;
            let goal = own(&me, "load_goal").make("", [id]).await?;
            me.set("_state", goal).await?;
            me.set("_judged", Value::Null).await?;
            me.set("superseded", false).await
        }
        .await
    }),
    inner!(
        "hermes_cli.goals.manager:GoalManager.unless_replaced",
        |call| async {
            let me = Live::argument(call, "self");
            let judged = match me.child("_state").await? {
                Some(goal) => judged_dict(&goal).await?,
                None => Value::Null,
            };
            me.set("_judged", judged).await?;
            let done = call.give::<Value>(Value::Null).await;
            me.set("_judged", Value::Null).await?;
            done.map(drop)
        }
    ),
    function!("hermes_cli.goals.manager:GoalManager.refresh", |call| {
        refresh(&Live::argument(&call, "self")).await
    }),
    function!("hermes_cli.goals.manager:GoalManager.state", |call| {
        Live::argument(&call, "self").child("_state").await
    }),
    method!("is_active", |manager| Ok(manager.is("active"))),
    method!("has_goal", |manager| Ok(manager.has_goal())),
    method!("awaiting_user", |manager| Ok(manager.waits_for_person())),
    method!("judges_after_turn", |manager| Ok(
        manager.is("active") || manager.waits_for_person()
    )),
    method!("blocker_check_due", |manager| manager.is_check_due().await),
    method!("has_contract", |manager| Ok(manager
        .now()
        .is_some_and(Goal::has_contract))),
    method!("status_line", |manager| manager.status_line().await),
    method!("_save", |manager, new_blocker: bool| {
        manager.save(new_blocker).await?;
        Ok(manager.live())
    }),
    method!("_require_goal", |manager| {
        manager.open()?;
        Ok(manager.live())
    }),
    method!("_require_active", |manager| {
        manager.active()?;
        Ok(manager.live())
    }),
    method!("_pause_state", |manager, reason: String| manager
        .pause_with(&reason)
        .await),
    method!(
        "_pause_decision",
        |manager, paused_reason: String, verdict: String, reason: String, message: String| {
            manager
                .pause_as(&paused_reason, &verdict, &reason, message)
                .await
        }
    ),
    method!("set", |manager,
                    goal: Option<String>,
                    max_turns: Option<i64>| {
        let contract = manager.me.given_or_none("contract");
        manager
            .start(&goal.unwrap_or_default(), max_turns, contract)
            .await?;
        Ok(manager.live())
    }),
    method!("edit", |manager, text: String, expected_title: String| {
        manager.edit(&text, &expected_title).await?;
        Ok(manager.live())
    }),
    method!("continue_after_edit", |manager, decision: Value| manager
        .go_on_after_edit(decision)
        .await),
    method!("set_contract", |manager| {
        let contract = manager.me.given_or_none("contract");
        let contract = match contract {
            Some(contract) => contract,
            None => own(&manager.me, "GoalContract").part_of("", ()).await?,
        };
        let Some(goal) = &mut manager.goal else {
            return Ok(None);
        };
        goal.live.set("contract", contract).await?;
        goal.live.call::<Value>("evidence.clear", ()).await?;
        manager.read_again().await?;
        manager.save(false).await?;
        Ok(manager.live())
    }),
    method!("pause", |manager, reason: Option<String>| {
        let Some(goal) = &mut manager.goal else {
            return Ok(None);
        };
        goal.now.status = "paused".to_owned();
        goal.now.paused_reason = reason;
        goal.now.clear_wait();
        manager.save(false).await?;
        Ok(manager.live())
    }),
    method!("resume", |manager,
                       reset_budget: Option<bool>,
                       max_turns: Option<i64>| {
        manager.resume(reset_budget, max_turns).await?;
        Ok(manager.live())
    }),
    method!("clear", |manager| {
        let Some(goal) = &mut manager.goal else {
            return Ok(());
        };
        goal.now.status = "cleared".to_owned();
        manager.save(false).await?;
        manager.me.set("_state", Value::Null).await
    }),
    method!("mark_done", |manager, reason: Option<String>| {
        let Some(goal) = &mut manager.goal else {
            return Ok(());
        };
        goal.now.status = "done".to_owned();
        goal.now.last_verdict = Some("done".to_owned());
        goal.now.last_reason = reason;
        manager.save(false).await
    }),
    method!("add_subgoal", |manager, text: Option<String>| {
        let text = strip(&text.unwrap_or_default()).to_owned();
        let goal = manager.open()?;
        if text.is_empty() {
            return Err(wrong("subgoal text is empty"));
        }
        goal.live.call::<Value>("subgoals.append", [&text]).await?;
        manager.read_again().await?;
        manager.save(false).await?;
        Ok(text)
    }),
    method!("_pop_item", |manager, attr: String, index_1based: Value| {
        manager.take_out(&attr, &index_1based).await
    }),
    method!("_clear_items", |manager, attr: String| manager
        .empty(&attr)
        .await),
    method!("remove_subgoal", |manager, index_1based: Value| manager
        .take_out("subgoals", &index_1based)
        .await),
    method!("clear_subgoals", |manager| manager.empty("subgoals").await),
    method!("render_subgoals", |manager| Ok(match manager.now() {
        None => "(no active goal)".to_owned(),
        Some(goal) if goal.subgoals.is_empty() => {
            "(no subgoals — use /goal add <criterion> to add criteria)".to_owned()
        }
        Some(goal) => goal.subgoals_block(),
    })),
    method!(
        "add_gate",
        |manager,
         command: Option<String>,
         timeout_seconds: Option<i64>,
         max_retries: Option<i64>,
         freeze: Option<Vec<String>>| {
            let paths = freeze.unwrap_or_default();
            manager
                .add_gate(
                    &command.unwrap_or_default(),
                    timeout_seconds,
                    max_retries,
                    paths,
                )
                .await
        }
    ),
    method!("remove_gate", |manager, index_1based: Value| {
        let gate = manager.take_out("gates", &index_1based).await?;
        match gate {
            Some(gate) => gate.field::<Value>("command").await,
            None => Ok(Value::Null),
        }
    }),
    method!("clear_gates", |manager| manager.empty("gates").await),
    method!("render_gates", |manager| Ok(manager.gates_text())),
    method!("_check_gates", |manager| manager.check_gates().await),
    method!("wait_on", |manager, pid: Value, reason: Option<String>| {
        let number = crate::held::int(Some(&pid))?;
        manager.active()?;
        if number <= 0 {
            return Err(wrong("pid must be a positive integer"));
        }
        if !own(&manager.me, "_pid_alive")
            .call::<bool>("", [number])
            .await?
        {
            return Err(wrong("pid is not alive on this host"));
        }
        let goal = manager.wait(reason).await?;
        goal.now.waiting_on_pid = Some(number);
        manager.save(false).await?;
        Ok(manager.live())
    }),
    method!(
        "wait_on_session",
        |manager, session_id: Value, reason: Option<String>| {
            manager.active()?;
            let id = text(&session_id);
            let id = strip(&id);
            if id.is_empty() {
                return Err(wrong("session_id must be a non-empty string"));
            }
            let goal = manager.wait(reason).await?;
            goal.now.waiting_on_session = Some(id.to_owned());
            manager.save(false).await?;
            Ok(manager.live())
        }
    ),
    method!(
        "wait_for_seconds",
        |manager, seconds: Value, reason: Option<String>, on_delegations: Value| {
            let units = crate::held::int(Some(&on_delegations))?;
            manager
                .wait_for(crate::held::int(Some(&seconds))?, reason, units)
                .await?;
            Ok(manager.live())
        }
    ),
    method!("stop_waiting", |manager| manager.stop_waiting().await),
    method!("is_waiting", |manager, resuming: bool| manager
        .is_waiting(resuming)
        .await),
    method!("_waiting_decision", |manager| manager.waiting().await),
    method!(
        "_apply_wait_directive",
        |manager, wait_directive: Value, reason: String| {
            manager.wait_as_told(&wait_directive, &reason).await
        }
    ),
    method!("_subagents_decision", |manager, live: i64| Ok(
        manager.holds(live)
    )),
    method!(
        "_budget_pause",
        |manager, verdict: String, reason: String, note: String| {
            manager.pause_for_budget(&verdict, &reason, &note).await
        }
    ),
    method!("start_blocker_verify", |manager| manager
        .start_check()
        .await),
    method!("abandon_blocker_verify", |manager, verify_at: Float| {
        manager.give_up_check(verify_at.0).await
    }),
    method!(
        "_blocker_miss",
        |manager, blocker: String, reason: String| manager.missed(&blocker, &reason).await
    ),
    method!(
        "check_blocker",
        |manager,
         last_response: Option<String>,
         user_message: Value,
         verify_at: Float,
         count_miss: bool| {
            let reply = Reply {
                report: last_response.unwrap_or_default(),
                message: user_message.as_str().unwrap_or_default().to_owned(),
                check: verify_at.0,
                counts: count_miss,
            };
            manager.check(&reply).await
        }
    ),
    method!(
        "evaluate_after_turn",
        |manager,
         last_response: String,
         user_initiated: bool,
         active_delegations: Value,
         count_reply_misses: bool,
         user_message: Value,
         verify_at: Float| {
            let message = user_message
                .as_str()
                .filter(|_| user_initiated)
                .unwrap_or_default();
            let reply = Reply {
                report: last_response,
                message: message.to_owned(),
                check: verify_at.0,
                counts: count_reply_misses,
            };
            manager
                .after_turn(&reply, crate::held::int(Some(&active_delegations))?)
                .await
        }
    ),
    method!(
        "next_continuation_prompt",
        |manager, queued: Option<String>| {
            manager.next_prompt(&queued.unwrap_or_default()).await
        }
    ),
    method!("render_contract", |manager| {
        Ok(match manager.now() {
        None => "(no active goal)".to_owned(),
        Some(goal) => match goal.contract() {
            Some(contract) => contract.block(),
            None => "(no completion contract — set one with /goal draft <objective> or inline field: value lines)"
                .to_owned(),
        },
    })
    }),
];

fn own<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{MANAGER}:{name}"))
}

fn wrong(text: impl Into<String>) -> HermesError {
    HermesError::new("builtins:ValueError", text.into())
}

fn refused(text: &str) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

/// The whole goal as a dictionary, to see later whether someone else changed it.
pub fn judged_dict<'b>(goal: &'b Live<'_>) -> impl Future<Output = Step<Value>> + 'b {
    async { fields(goal).await.map(as_dict) }
}

async fn refresh(me: &Live<'_>) -> Step<()> {
    let id: Value = me.field("session_id").await?;
    let goal = own(me, "load_goal").make("", [id]).await?;
    me.set("_state", goal).await
}

/// What comes after a turn.
struct Decision<'b> {
    status: Option<&'b str>,
    prompt: Option<String>,
    verdict: &'b str,
    reason: &'b str,
    message: String,
}

impl Decision<'_> {
    /// Nothing happens. The goal stays as it is.
    fn none(status: Option<&str>, verdict: &str, reason: &str) -> Value {
        Decision {
            status,
            prompt: None,
            verdict,
            reason,
            message: String::new(),
        }
        .value()
    }

    fn value(self) -> Value {
        json!({
            "status": self.status,
            "should_continue": self.prompt.is_some(),
            "continuation_prompt": self.prompt,
            "verdict": self.verdict,
            "reason": self.reason,
            "message": self.message,
        })
    }
}

/// The end of a turn, for a goal that waits for something.
struct Reply {
    /// What the agent said.
    report: String,
    /// What the person said.
    message: String,
    /// The time that names the check which this turn was, or 0.
    check: f64,
    /// Whether an answer that does not help counts as a missed check.
    counts: bool,
}

pub struct Manager<'a> {
    me: Live<'a>,
    goal: Option<Held<'a, Goal>>,
}

impl<'a> Manager<'a> {
    pub async fn read(me: Live<'a>) -> Step<Self> {
        let goal = Held::of(&me, "_state").await?;
        Ok(Self { me, goal })
    }

    async fn read_again(&mut self) -> Step<()> {
        self.goal = Held::of(&self.me, "_state").await?;
        Ok(())
    }

    pub fn now(&self) -> Option<&Goal> {
        self.goal.as_ref().map(|goal| &goal.now)
    }

    fn live(&self) -> Option<Live<'a>> {
        self.goal.as_ref().map(|goal| goal.live.clone())
    }

    fn is(&self, status: &str) -> bool {
        self.now().is_some_and(|goal| goal.status == status)
    }

    fn status(&self) -> Option<&str> {
        self.now().map(|goal| goal.status.as_str())
    }

    pub fn has_goal(&self) -> bool {
        self.is("active") || self.is("paused")
    }

    /// The goal is paused because the person must do something first.
    fn waits_for_person(&self) -> bool {
        self.now().is_some_and(|goal| {
            goal.status == "paused" && goal.paused().starts_with(WAITS_FOR_PERSON)
        })
    }

    /// What the person must do.
    fn blocker(&self) -> String {
        let reason = self.now().map_or("", Goal::paused);
        reason
            .strip_prefix(WAITS_FOR_PERSON)
            .unwrap_or_default()
            .to_owned()
    }

    /// The goal that is active or paused.
    fn open(&mut self) -> Step<&mut Held<'a, Goal>> {
        let has_goal = self.has_goal();
        self.goal
            .as_mut()
            .filter(|_| has_goal)
            .ok_or_else(|| refused("no active goal"))
    }

    fn active(&mut self) -> Step<&mut Held<'a, Goal>> {
        let is_active = self.is("active");
        self.goal
            .as_mut()
            .filter(|_| is_active)
            .ok_or_else(|| refused("no active goal to park"))
    }

    /// The goal of a method that has one for sure.
    fn held(&mut self) -> Step<&mut Held<'a, Goal>> {
        self.goal
            .as_mut()
            .ok_or_else(|| HermesError::new("builtins:AssertionError", ""))
    }

    async fn time(&self) -> Step<f64> {
        own(&self.me, "time.time")
            .call::<Float>("", ())
            .await
            .map(|time| time.0)
    }

    async fn is_check_due(&self) -> Step<bool> {
        let at = self
            .now()
            .filter(|goal| goal.last_verdict.as_deref() == Some("needs_external"));
        let at = at.map_or(0.0, |goal| goal.next_blocker_check_at);
        Ok(self.waits_for_person() && at > 0.0 && at <= self.time().await?)
    }

    async fn save(&mut self, is_new_blocker: bool) -> Step<()> {
        let me = self.me.clone();
        store::save_checked(&me, self.held()?, is_new_blocker).await
    }

    async fn is_superseded(&self) -> Step<bool> {
        self.me.field("superseded").await
    }

    /// The number of parts of the agent that still work for this chat.
    async fn helpers(&self) -> Step<i64> {
        let id: Value = self.me.field("session_id").await?;
        own(&self.me, "count_active_delegations")
            .call("", [id])
            .await
    }

    async fn status_line(&self) -> Step<String> {
        let Some(goal) = self.now().filter(|goal| goal.status != "cleared") else {
            return Ok("No active goal. Set one with /goal <text>.".to_owned());
        };
        let mut meta = format!("{}/{} turns", goal.turns_used, goal.max_turns);
        for (count, name) in [
            (goal.subgoals.len(), "subgoal"),
            (0, "contract"),
            (goal.gates.len(), "gate"),
        ] {
            if name == "contract" && goal.has_contract() {
                meta += ", contract";
            } else if count > 0 {
                meta += &format!(", {count} {name}{}", plural(count));
            }
        }
        let title = &goal.goal;
        Ok(match goal.status.as_str() {
            "active" => match self.parked(goal).await? {
                Some(parked) => format!("⏳ Goal ({parked}, {meta}): {title}"),
                None => format!("⊙ Goal (active, {meta}): {title}"),
            },
            "paused" if self.waits_for_person() => {
                format!(
                    "⏸ Goal ({WAITS_HINT}, {meta} — {}): {title}",
                    self.blocker()
                )
            }
            "paused" => {
                let reason = goal.paused();
                let more = if reason.is_empty() {
                    String::new()
                } else {
                    format!(" — {reason}")
                };
                let hint = if reason.starts_with(BUDGET) {
                    format!("/goal continue for {} more turns", goal.max_turns)
                } else {
                    RESUME_HINT.to_owned()
                };
                format!("⏸ Goal (paused — {hint}, {meta}{more}): {title}")
            }
            "done" => format!("✓ Goal done ({meta}): {title}"),
            status => format!("Goal ({status}, {meta}): {title}"),
        })
    }

    /// What an active goal waits for, if it still waits.
    async fn parked(&self, goal: &Goal) -> Step<Option<String>> {
        let reason = goal
            .waiting_reason
            .as_ref()
            .filter(|reason| !reason.is_empty());
        let on = |usual: String| format!("parked on {}", reason.unwrap_or(&usual));
        if let Some(id) = goal.waiting_on_session.as_ref().filter(|id| !id.is_empty())
            && own(&self.me, "_session_waiting").call("", [id]).await?
        {
            return Ok(Some(on(format!("session {id}"))));
        }
        if let Some(number) = goal.waiting_on_pid.filter(|number| *number != 0)
            && own(&self.me, "_pid_alive").call("", [number]).await?
        {
            return Ok(Some(on(format!("pid {number}"))));
        }
        if goal.waiting_until == 0.0 {
            return Ok(None);
        }
        let now = self.time().await?;
        Ok((now < goal.waiting_until).then(|| {
            let rest = seconds(goal.waiting_until - now);
            let usual = format!("{rest}s");
            format!("parked {rest}s — {}", reason.unwrap_or(&usual))
        }))
    }

    async fn pause_with(&mut self, reason: &str) -> Step<()> {
        let Some(goal) = &mut self.goal else {
            return Ok(());
        };
        goal.now.status = "paused".to_owned();
        goal.now.paused_reason = Some(reason.to_owned());
        self.save(reason.starts_with(WAITS_FOR_PERSON)).await
    }

    async fn pause_as(
        &mut self,
        paused: &str,
        verdict: &str,
        reason: &str,
        message: String,
    ) -> Step<Value> {
        self.pause_with(paused).await?;
        Ok(Decision {
            status: Some("paused"),
            prompt: None,
            verdict,
            reason,
            message,
        }
        .value())
    }

    pub async fn start(
        &mut self,
        goal: &str,
        turns: Option<i64>,
        contract: Option<Live<'a>>,
    ) -> Step<()> {
        let goal = strip(goal);
        if goal.is_empty() {
            return Err(wrong("goal text is empty"));
        }
        let turns = match turns.filter(|turns| *turns != 0) {
            Some(turns) => turns,
            None => self.me.field("default_max_turns").await?,
        };
        let contract = match contract {
            Some(contract) => contract,
            None => own(&self.me, "GoalContract").part_of("", ()).await?,
        };
        let new = Goal::new(goal);
        let named = json!({
            "goal": new.goal,
            "status": new.status,
            "turns_used": 0,
            "max_turns": turns,
            "created_at": self.time().await?,
            "last_turn_at": 0.0,
            "contract": contract,
        });
        let goal = own(&self.me, "GoalState")
            .part_of_named("", (), named)
            .await?;
        self.me.set("_state", &goal).await?;
        self.goal = Some(Held::read(goal).await?);
        self.save(false).await
    }

    /// Changes the words of the goal. The turns that it used stay.
    async fn edit(&mut self, text: &str, known: &str) -> Step<()> {
        let goal = self.open()?;
        if goal.now.goal != known {
            return Err(wrong(
                "Goal changed. Reopen the editor to see the current goal.",
            ));
        }
        if strip(text).is_empty() {
            return Err(wrong("goal text is empty"));
        }
        let key: String = goal
            .live
            .function("hermes_cli.goals.manager:goal_round_key", [&goal.live])
            .await?;
        let judged = judged_dict(&goal.live).await?;
        self.me.set("_judged", judged).await?;
        let goal = self.held()?;
        goal.now.edited_round_key = key;
        goal.now.goal = strip(text).to_owned();
        let done = self.save(false).await;
        self.me.set("_judged", Value::Null).await?;
        done?;
        if self.is_superseded().await? {
            refresh(&self.me).await?;
            return Err(refused("Goal changed while saving. Try again."));
        }
        Ok(())
    }

    /// The person changed the words of the goal during the turn. The answer of the judge is then about the old words,
    /// but the turn still counts.
    async fn go_on_after_edit(&mut self, mut decision: Value) -> Step<Option<Value>> {
        let before: Value = self.me.field("_judged").await?;
        let id: Value = self.me.field("session_id").await?;
        let current = own(&self.me, "load_goal").make("", [id]).await?;
        let (Some(old), Some(current), false) = (self.goal.take(), current, before.is_null())
        else {
            return Ok(None);
        };
        let judged = judged_dict(&current).await?;
        if !progress::only_goal_changed(&before, &judged) {
            return Ok(None);
        }
        self.me.set("_judged", judged).await?;
        self.me.set("superseded", false).await?;
        let mut goal = Held::<Goal>::read(current).await?;
        goal.now.turns_used = old.now.turns_used;
        goal.now.last_turn_at = old.now.last_turn_at;
        goal.live
            .set("gates", old.live.part("gates").await?)
            .await?;
        goal.now.gates = old.now.gates;
        let has_failed = decision["verdict"] == "gate_failed";
        if has_failed {
            goal.now.status = old.now.status;
            goal.now.paused_reason = old.now.paused_reason;
        }
        self.me.set("_state", &goal.live).await?;
        let is_used = goal.now.turns_used >= goal.now.max_turns;
        self.goal = Some(goal);
        if has_failed {
            self.save(false).await?;
            let queued = decision["continuation_prompt"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            decision["continuation_prompt"] = self.next_prompt(&queued).await?.into();
            return Ok(Some(decision));
        }
        if is_used {
            return self
                .pause_for_budget("continue", "goal edited", "")
                .await
                .map(Some);
        }
        self.save(false).await?;
        let prompt = self.next_prompt("").await?;
        let mut decision = Decision {
            status: Some("active"),
            prompt,
            verdict: "continue",
            reason: "goal edited",
            message: String::new(),
        }
        .value();
        decision["should_continue"] = true.into();
        Ok(Some(decision))
    }

    pub async fn resume(&mut self, reset: Option<bool>, turns: Option<i64>) -> Step<()> {
        let now = self.time().await?;
        let Some(goal) = &mut self.goal else {
            return Ok(());
        };
        let goal = &mut goal.now;
        let turns = turns.filter(|turns| *turns != 0);
        if let Some(turns) = turns {
            goal.max_turns = turns;
        }
        goal.status = "active".to_owned();
        goal.paused_reason = None;
        goal.resumed_at = now;
        goal.clear_wait();
        goal.blocker_checks = 0;
        goal.next_blocker_check_at = 0.0;
        goal.blocker_verify_pending = false;
        // When the person goes on, no older answer of the judge counts.
        if reset != Some(false) {
            goal.round += 1;
            goal.edited_round_key = String::new();
            if reset == Some(true) || turns.is_some() || goal.turns_used >= goal.max_turns {
                goal.turns_used = 0;
            }
        }
        self.save(false).await
    }

    /// Takes a subgoal or a gate out by its number.
    async fn take_out(&mut self, list: &str, number: &Value) -> Step<Option<Live<'a>>> {
        let goal = self.open()?.live.clone();
        let items = goal.part(list).await?;
        let count = items.length().await?;
        let place = crate::python::whole_number(number).ok_or_else(|| {
            let text = format!(
                "invalid literal for int() with base 10: {}",
                crate::python::repr(number)
            );
            wrong(text)
        })?;
        let place = usize::try_from(place)
            .ok()
            .and_then(|place| place.checked_sub(1))
            .filter(|place| *place < count);
        let Some(place) = place else {
            let text = format!("index out of range (1..{count})");
            return Err(HermesError::new("builtins:IndexError", text));
        };
        let item = items.make("pop", [place]).await?;
        if list == "subgoals" {
            goal.call::<Value>("evidence.pop", (&item, Value::Null))
                .await?;
            goal.set("criteria_initialized", true).await?;
        }
        self.read_again().await?;
        self.save(false).await?;
        Ok(item)
    }

    async fn empty(&mut self, list: &str) -> Step<usize> {
        let goal = self.open()?.live.clone();
        let count = goal.part(list).await?.length().await?;
        goal.set(list, json!([])).await?;
        if list == "subgoals" {
            goal.call::<Value>("evidence.clear", ()).await?;
            goal.set("criteria_initialized", true).await?;
        }
        self.read_again().await?;
        self.save(false).await?;
        Ok(count)
    }

    async fn add_gate(
        &mut self,
        command: &str,
        timeout: Option<i64>,
        retries: Option<i64>,
        paths: Vec<String>,
    ) -> Step<Live<'a>> {
        let goal = self.open()?.live.clone();
        let command = strip(command);
        if command.is_empty() {
            return Err(wrong("gate command is empty"));
        }
        let mut frozen = serde_json::Map::new();
        if !paths.is_empty() {
            let place: Tuple<(Value, Option<String>)> =
                own(&self.me, "_gate_workspace").call("", ()).await?;
            let (folder, refusal) = place.items;
            if let Some(refusal) = refusal.filter(|refusal| !refusal.is_empty()) {
                return Err(wrong(format!("cannot freeze: {refusal}")));
            }
            for path in paths {
                let digest = own(&self.me, "freeze_digest");
                let digest = digest
                    .call_named::<Value>("", (&path, &folder), json!({"adding": true}))
                    .await;
                let digest = digest.map_err(|error| {
                    if error.field("errno").is_null() && error.class_name() != "FileNotFoundError" {
                        return error;
                    }
                    wrong(format!("cannot freeze {path}: {}", error.text())).because(&error)
                })?;
                frozen.insert(path, digest);
            }
        }
        let named = json!({
            "command": command,
            "timeout_seconds": timeout.filter(|time| *time != 0).unwrap_or(super::GATE_TIMEOUT),
            "max_retries": retries.filter(|count| *count != 0).unwrap_or(super::GATE_RETRIES),
            "frozen": frozen,
        });
        let gate = own(&self.me, "GoalGate")
            .part_of_named("", (), named)
            .await?;
        goal.call::<Value>("gates.append", [&gate]).await?;
        self.read_again().await?;
        self.save(false).await?;
        Ok(gate)
    }

    fn gates_text(&self) -> String {
        let Some(goal) = self.now() else {
            return "(no active goal)".to_owned();
        };
        if goal.gates.is_empty() {
            return "(no quality gates — use /goal gate add <command> to require one)".to_owned();
        }
        let lines = (1..).zip(&goal.gates).map(|(number, gate): (usize, _)| {
            let gate = &gate.fields;
            let status = match gate.last_exit_code {
                Some(0) => " ✓ passing".to_owned(),
                Some(code) => format!(
                    " ✗ failing (exit {code}, attempt {}/{})",
                    gate.attempts, gate.max_retries
                ),
                None => String::new(),
            };
            let frozen = if gate.frozen.is_empty() {
                String::new()
            } else {
                format!(" (frozen: {})", paths(gate))
            };
            format!("- {number}. $ {}{frozen}{status}", gate.command)
        });
        lines.collect::<Vec<_>>().join("\n")
    }

    /// Runs the gates one after another. A gate that fails gives the next prompt.
    async fn check_gates(&mut self) -> Step<Option<Value>> {
        let Some(goal) = self.goal.as_ref().filter(|goal| !goal.now.gates.is_empty()) else {
            return Ok(None);
        };
        let list = goal.live.part("gates").await?;
        let count = goal.now.gates.len();
        let place: Tuple<(Value, Option<String>)> =
            own(&self.me, "_gate_workspace").call("", ()).await?;
        let (folder, refusal) = place.items;
        if let Some(refusal) = refusal.filter(|refusal| !refusal.is_empty()) {
            let message = format!(
                "⏸ Goal paused — quality gates not run: {refusal}. Fix the workspace or /goal gate remove the gates, \
                 then /goal resume."
            );
            let reason = format!("gates not run: {refusal}");
            let paused = format!("quality {reason}");
            return self
                .pause_as(&paused, "gate_failed", &reason, message)
                .await
                .map(Some);
        }
        for place in 0..count {
            let gate = list
                .item(place)
                .await?
                .ok_or_else(|| wrong("the gate is gone"))?;
            let mut gate = Held::<Gate>::read(gate).await?;
            let (is_passed, code, output, changed) = self.run_gate(&gate, &folder).await?;
            gate.now.last_exit_code = Some(code);
            gate.now.last_output_tail = output;
            gate.now.attempts = if is_passed { 0 } else { gate.now.attempts + 1 };
            gate.write().await?;
            self.read_again().await?;
            if !is_passed {
                return self
                    .gate_failed(&gate.now, &gate.live, code, &changed)
                    .await
                    .map(Some);
            }
        }
        self.save(false).await?;
        Ok(None)
    }

    async fn run_gate(
        &self,
        gate: &Held<'_, Gate>,
        folder: &Value,
    ) -> Step<(bool, i64, String, Vec<String>)> {
        let digest = own(&self.me, "freeze_digest");
        let changed = gates::changed(&digest, &gate.now, folder).await?;
        if !changed.is_empty() {
            let text = format!(
                "[gate not run: frozen path(s) changed since the gate was added: {}. Restore them exactly (for \
                 example `git checkout -- <path>`); this gate cannot pass while a file it freezes differs. Fix the \
                 code under test, not the check.]",
                changed.join(", ")
            );
            return Ok((false, -1, text, changed));
        }
        let run = own(&self.me, "run_gate").call_named("", [&gate.live], json!({"cwd": folder}));
        let done: Tuple<(bool, i64, String)> = run.await?;
        let (is_passed, code, output) = done.items;
        if is_passed {
            let changed = gates::changed(&digest, &gate.now, folder).await?;
            if !changed.is_empty() {
                let text = format!(
                    "[gate result discarded: frozen path(s) changed while it ran: {}. Restore them exactly and stop \
                     anything that rewrites them.]",
                    changed.join(", ")
                );
                return Ok((false, -1, text, changed));
            }
        }
        Ok((is_passed, code, output, Vec::new()))
    }

    async fn gate_failed(
        &mut self,
        gate: &Gate,
        live: &Live<'_>,
        code: i64,
        changed: &[String],
    ) -> Step<Value> {
        let command = &gate.command;
        let failure = if changed.is_empty() {
            format!("exit {code}")
        } else {
            format!("frozen path(s) changed: {}", changed.join(", "))
        };
        if gate.attempts > gate.max_retries {
            let paused = format!(
                "quality gate exhausted {} retries: $ {command}",
                gate.attempts - 1
            );
            let message = format!(
                "⏸ Goal paused — quality gate still failing after {} retries: $ {command} ({failure}). Fix it manually \
                 or /goal gate remove it, then /goal resume.",
                gate.max_retries
            );
            let reason = format!("gate exhausted retries: $ {command}");
            return self
                .pause_as(&paused, "gate_failed", &reason, message)
                .await;
        }
        self.save(false).await?;
        let goal = &self.held()?.now;
        let prompt = gate.failure(live, &goal.goal).await?;
        let message = format!(
            "✗ Quality gate failed ({failure}; {}/{} turns, attempt {}/{}): $ {command}",
            goal.turns_used, goal.max_turns, gate.attempts, gate.max_retries
        );
        let reason = format!("gate failed ({failure}): $ {command}");
        let (status, prompt) = (Some("active"), Some(prompt));
        Ok(Decision {
            status,
            prompt,
            verdict: "gate_failed",
            reason: &reason,
            message,
        }
        .value())
    }

    /// Lets the goal wait. The caller says for what.
    async fn wait(&mut self, reason: Option<String>) -> Step<&mut Held<'a, Goal>> {
        let now = self.time().await?;
        let goal = self.active()?;
        goal.now.clear_wait();
        let reason = reason.map(|reason| strip(&reason).to_owned());
        goal.now.waiting_reason = reason.filter(|reason| !reason.is_empty());
        goal.now.waiting_since = now;
        Ok(goal)
    }

    async fn wait_for(&mut self, seconds: i64, reason: Option<String>, units: i64) -> Step<()> {
        self.active()?;
        if seconds <= 0 {
            return Err(wrong("seconds must be a positive integer"));
        }
        #[expect(clippy::cast_precision_loss, reason = "a wait is short")]
        let until = self.time().await? + seconds as f64;
        let goal = self.wait(reason).await?;
        goal.now.waiting_until = until;
        goal.now.waiting_on_delegations = units.max(0);
        self.save(false).await
    }

    async fn stop_waiting(&mut self) -> Step<bool> {
        let waits = self.goal.as_mut().filter(|goal| {
            let goal = &goal.now;
            goal.waiting_on_pid.is_some()
                || goal.waiting_on_session.is_some()
                || goal.waiting_until != 0.0
        });
        let Some(goal) = waits else {
            return Ok(false);
        };
        goal.now.clear_wait();
        self.save(false).await?;
        Ok(true)
    }

    /// Whether the goal still waits. When the wait is over, this ends it.
    async fn is_waiting(&mut self, resuming: bool) -> Step<bool> {
        let Some(goal) = self.now().cloned() else {
            return Ok(false);
        };
        if resuming && self.helpers().await? != 0 {
            return Ok(true);
        }
        let mut waits = if let Some(id) = &goal.waiting_on_session {
            own(&self.me, "_session_waiting").call("", [id]).await?
        } else if let Some(number) = goal.waiting_on_pid {
            own(&self.me, "_pid_alive").call("", [number]).await?
        } else if goal.waiting_until != 0.0 {
            // When one of the helpers is ready, there is something to do.
            self.time().await? < goal.waiting_until
                && (goal.waiting_on_delegations <= 0
                    || self.helpers().await? >= goal.waiting_on_delegations)
        } else {
            return Ok(false);
        };
        let is_long = waits && goal.waiting_since != 0.0 && goal.waiting_until == 0.0;
        if is_long && self.time().await? - goal.waiting_since > LONGEST_WAIT {
            let id: Value = self.me.field("session_id").await?;
            let on = goal
                .waiting_on_session
                .filter(|id| !id.is_empty())
                .map_or_else(|| json!(goal.waiting_on_pid), Into::into);
            let text = "goal %s: wait barrier on %s exceeded %ds; resuming judging";
            own(&self.me, "logger")
                .call::<()>("info", (text, id, on, 1800))
                .await?;
            waits = false;
        }
        if !waits {
            self.stop_waiting().await?;
        }
        Ok(waits)
    }

    async fn waiting(&mut self) -> Step<Value> {
        let now = self.time().await?;
        let goal = &self.held()?.now;
        let target = match (&goal.waiting_on_session, goal.waiting_on_pid) {
            (Some(id), _) => format!("session {id}"),
            (None, Some(number)) => format!("pid {number}"),
            (None, None) => format!("{}s remaining", seconds(goal.waiting_until - now).max(0)),
        };
        let reason = goal
            .waiting_reason
            .as_ref()
            .filter(|reason| !reason.is_empty())
            .unwrap_or(&target);
        let message = format!("⏳ Goal parked — waiting on {target}: {reason}");
        Ok(Decision {
            status: Some("active"),
            prompt: None,
            verdict: "waiting",
            reason,
            message,
        }
        .value())
    }

    async fn wait_as_told(&mut self, told: &Value, reason: &str) -> Step<Option<Value>> {
        let time = crate::held::int(told.get("seconds"))?;
        if time <= 0 {
            return Ok(None);
        }
        self.wait_for(time, Some(reason.to_owned()), 0).await?;
        let message = format!("⏳ Goal parked (judge) — waiting on {time}s: {reason}");
        Ok(Some(
            Decision {
                status: Some("active"),
                prompt: None,
                verdict: "wait",
                reason,
                message,
            }
            .value(),
        ))
    }

    #[expect(clippy::unused_self, reason = "a method in Hermes")]
    fn holds(&self, count: i64) -> Value {
        let reason = format!("{count} subagent batch(es) still running");
        let message = format!("⏳ Goal holding — {reason}; it resumes when their results arrive.");
        Decision {
            status: Some("active"),
            prompt: None,
            verdict: "subagents",
            reason: &reason,
            message,
        }
        .value()
    }

    async fn pause_for_budget(&mut self, verdict: &str, reason: &str, note: &str) -> Step<Value> {
        let goal = &self.held()?.now;
        let (used, most) = (goal.turns_used, goal.max_turns);
        let message = format!(
            "⏸ Goal paused — {used}/{most} turns used{note}. Use /goal continue for {most} more turns (or /goal \
             continue <N>), or /goal clear to stop."
        );
        self.pause_as(
            &format!("{BUDGET} ({used}/{most})"),
            verdict,
            reason,
            message,
        )
        .await
    }

    /// Starts a short turn in which the agent checks whether the goal can go on.
    async fn start_check(&mut self) -> Step<Value> {
        if !self.is_check_due().await? {
            return Ok(Decision::none(
                self.status(),
                "inactive",
                "no blocker check due",
            ));
        }
        if self.helpers().await? != 0 {
            return Ok(Decision::none(
                Some("paused"),
                "subagents",
                "waiting for results",
            ));
        }
        let (blocker, now) = (self.blocker(), self.time().await?);
        let goal = &mut self.held()?.now;
        if goal.blocker_verify_pending {
            return self
                .missed(&blocker, "the verify turn never reported")
                .await;
        }
        if goal.turns_used >= goal.max_turns {
            return self
                .pause_for_budget("needs_user", "no turn left to check the blocker", "")
                .await;
        }
        goal.blocker_verify_pending = true;
        goal.next_blocker_check_at = now + wait_after(goal.blocker_checks);
        let (title, number) = (goal.goal.clone(), goal.blocker_checks + 1);
        self.save(false).await?;
        let template: String = own(&self.me, "BLOCKER_VERIFY_PROMPT_TEMPLATE")
            .field("")
            .await?;
        let prompt = fill(&template, &[("goal", &title), ("blocker", &blocker)]);
        let message = format!(
            "⟳ Checking whether the blocker is cleared ({number}/{})…",
            CHECKS.len()
        );
        let (status, prompt) = (Some("paused"), Some(prompt));
        Ok(Decision {
            status,
            prompt,
            verdict: "verify",
            reason: &blocker,
            message,
        }
        .value())
    }

    /// Whether this turn is the check that the goal waits for.
    fn is_check(&self, at: f64) -> bool {
        self.now().is_some_and(|goal| {
            let waits = goal.last_verdict.as_deref() == Some("needs_external")
                && goal.blocker_verify_pending;
            #[expect(clippy::float_cmp, reason = "the time is the name of the check")]
            let is_same = at == goal.next_blocker_check_at;
            waits && at > 0.0 && is_same
        })
    }

    async fn give_up_check(&mut self, at: f64) -> Step<Value> {
        if !self.waits_for_person() || !self.is_check(at) {
            return Ok(Decision::none(
                self.status(),
                "inactive",
                "no verify turn pending",
            ));
        }
        let blocker = self.blocker();
        self.missed(&blocker, "the verify turn did not finish")
            .await
    }

    /// A check did not help. The next one comes later, and after the last one the goal waits for the person.
    async fn missed(&mut self, blocker: &str, reason: &str) -> Step<Value> {
        let now = self.time().await?;
        let goal = &mut self.held()?.now;
        goal.blocker_verify_pending = false;
        goal.blocker_checks += 1;
        let count = goal.blocker_checks;
        if usize::try_from(count).is_ok_and(|count| count >= CHECKS.len()) {
            goal.next_blocker_check_at = 0.0;
            let paused = format!("still blocked after {count} checks: {blocker}");
            let message = format!(
                "⏸ Still waiting on you after {count} checks — the goal holds until /goal resume."
            );
            return self.pause_as(&paused, "needs_user", reason, message).await;
        }
        if goal.last_verdict.as_deref() == Some("needs_external") {
            goal.next_blocker_check_at = now + wait_after(count);
        }
        self.save(false).await?;
        Ok(Decision::none(Some("paused"), "needs_user", reason))
    }

    /// Asks the judge whether the person or the check removed what stopped the goal.
    async fn check(&mut self, reply: &Reply) -> Step<Value> {
        if !self.waits_for_person() {
            return Ok(Decision::none(
                self.status(),
                "inactive",
                "not waiting on the user",
            ));
        }
        let (blocker, is_check) = (self.blocker(), self.is_check(reply.check));
        if reply.check != 0.0 && !is_check {
            return Ok(Decision::none(
                self.status(),
                "superseded",
                "external check no longer current",
            ));
        }
        let (criterion, evidence) = if is_check {
            (
                "A read-only tool check proves this external condition. No user replied; never infer approval",
                format!("External check report:\n{}", reply.report),
            )
        } else if strip(&reply.message).is_empty() {
            return Ok(Decision::none(Some("paused"), "needs_user", &blocker));
        } else {
            let evidence = format!("User's reply:\n{}", reply.message);
            // The part that the judge would not see could turn a yes into a no.
            if evidence.chars().count() > MOST_LETTERS {
                let message =
                    "Goal still paused. Send a short answer or use /goal resume.".to_owned();
                let (status, prompt) = (Some("paused"), None);
                return Ok(Decision {
                    status,
                    prompt,
                    verdict: "needs_user",
                    reason: &blocker,
                    message,
                }
                .value());
            }
            (
                "This user's reply explicitly resolves the blocker. Never infer an answer or permission",
                evidence,
            )
        };
        let question = format!(
            "Evaluate ONLY this prerequisite: {criterion}: {blocker}\nReturn done if the prerequisite alone is \
             satisfied, even if the underlying work is unfinished. Otherwise return needs_user. Do not assess the \
             whole project."
        );
        let before = judged_dict(&self.held()?.live).await?;
        let judged: Tuple<Vec<Value>> = own(&self.me, "judge_goal")
            .call("", (question, evidence))
            .await?;
        let word = |place: usize| judged.items.get(place).map_or_default(to_text);
        let (verdict, reason) = (word(0), word(1));
        let id: Value = self.me.field("session_id").await?;
        let current = own(&self.me, "load_goal").make("", [id]).await?;
        let is_same = match &current {
            Some(current) => crate::python::equal(&judged_dict(current).await?, &before),
            None => false,
        };
        if !is_same {
            self.me.set("_state", &current).await?;
            self.me.set("superseded", true).await?;
            self.read_again().await?;
            let reason = "the goal changed while its blocker was checked";
            return Ok(Decision::none(self.status(), "superseded", reason));
        }
        let judged = judged_dict(&self.held()?.live).await?;
        self.me.set("_judged", judged).await?;
        let done = self
            .apply(&blocker, &verdict, &reason, is_check, reply.counts)
            .await;
        self.me.set("_judged", Value::Null).await?;
        done
    }

    async fn apply(
        &mut self,
        blocker: &str,
        verdict: &str,
        reason: &str,
        is_check: bool,
        counts: bool,
    ) -> Step<Value> {
        let now = self.time().await?;
        let goal = &mut self.held()?.now;
        goal.last_reason = Some(reason.to_owned());
        if is_check {
            goal.blocker_verify_pending = false;
            goal.turns_used += 1;
            goal.last_turn_at = now;
        }
        if verdict != "done" {
            if is_check || counts {
                return self.missed(blocker, reason).await;
            }
            self.save(false).await?;
            return Ok(Decision::none(Some("paused"), "needs_user", reason));
        }
        self.resume(Some(false), None).await?;
        if self.is_superseded().await? {
            let reason = "the goal changed while its blocker was checked";
            return Ok(Decision::none(None, "superseded", reason));
        }
        let goal = &self.held()?.now;
        if goal.turns_used >= goal.max_turns {
            return self
                .pause_for_budget("cleared", reason, " (blocker cleared)")
                .await;
        }
        let count = self.helpers().await?;
        if count != 0 {
            return Ok(self.holds(count));
        }
        let message = "▶ Blocker cleared, resuming the goal.".to_owned();
        let prompt = self.next_prompt("").await?;
        Ok(Decision {
            status: Some("active"),
            prompt,
            verdict: "cleared",
            reason,
            message,
        }
        .value())
    }

    /// What comes after a turn: the gates run, and then the judge says whether the goal is reached.
    async fn after_turn(&mut self, reply: &Reply, helpers: i64) -> Step<Value> {
        if reply.check != 0.0 && !self.waits_for_person() {
            return Ok(Decision::none(
                self.status(),
                "superseded",
                "external check no longer current",
            ));
        }
        if self.waits_for_person() {
            return self.check(reply).await;
        }
        if !self.is("active") {
            return Ok(Decision::none(self.status(), "inactive", "no active goal"));
        }
        if self.is_waiting(false).await? {
            return self.waiting().await;
        }
        let count = helpers.max(self.helpers().await?);
        if count > 0 {
            return Ok(self.holds(count));
        }
        let now = self.time().await?;
        let goal = self.held()?;
        goal.now.turns_used += 1;
        goal.now.last_turn_at = now;
        goal.write().await?;
        if let Some(decision) = self.check_gates().await? {
            let goal = &self.held()?.now;
            if is_true(&decision["should_continue"]) && goal.turns_used >= goal.max_turns {
                let reason = to_text(&decision["reason"]);
                let note = " (a quality gate is still failing)";
                return self.pause_for_budget("gate_failed", &reason, note).await;
            }
            return Ok(decision);
        }
        let goal = self.held()?;
        let live = goal.live.clone();
        let named = json!({
            "subgoals": if goal.now.subgoals.is_empty() { Value::Null } else { json!(goal.now.subgoals) },
            "progress_state": live,
            "contract": if goal.now.has_contract() { live.child("contract").await? } else { None },
        });
        let judged = live.other("hermes_cli.goals.manager:judge_goal");
        let judged: judge::Judged = judged
            .call_named("", (&goal.now.goal, &reply.report), named)
            .await?;
        self.read_again().await?;
        self.judged(judged).await
    }

    /// Takes what the judge said into the goal.
    async fn judged(&mut self, judged: judge::Judged) -> Step<Value> {
        let (verdict, reason, is_unclear, wait, is_offline) = judged.items;
        let now = self.time().await?;
        let goal = &mut self.held()?.now;
        goal.last_verdict = Some(verdict.clone());
        goal.last_reason = Some(reason.clone());
        let next = |count: i64, has_failed: bool| if has_failed { count + 1 } else { 0 };
        goal.consecutive_parse_failures = next(goal.consecutive_parse_failures, is_unclear);
        goal.consecutive_transport_failures = next(goal.consecutive_transport_failures, is_offline);
        let (offline, unclear) = (
            goal.consecutive_transport_failures,
            goal.consecutive_parse_failures,
        );
        if let Some(wait) = wait.filter(|wait| verdict == "wait" && is_true(wait))
            && let Some(decision) = self.wait_as_told(&wait, &reason).await?
        {
            return Ok(decision);
        }
        let goal = &mut self.held()?.now;
        match verdict.as_str() {
            "needs_user" | "needs_external" => {
                goal.blocker_checks = 0;
                goal.blocker_verify_pending = false;
                goal.next_blocker_check_at = if verdict == "needs_external" {
                    now + CHECKS[0]
                } else {
                    0.0
                };
                let message = format!(
                    "⏸ Goal waiting on you — paused: {reason} Reply once it's done and I'll check and resume, or \
                     /goal resume."
                );
                return self
                    .pause_as(
                        &format!("{WAITS_FOR_PERSON}{reason}"),
                        &verdict,
                        &reason,
                        message,
                    )
                    .await;
            }
            "blocked" => {
                let message = format!(
                    "🚫 Goal judged unachievable — paused: {reason} It stays paused until you /goal resume (e.g. once \
                     you've unblocked it), or /goal <new objective> to replace it."
                );
                return self
                    .pause_as(
                        &format!("{UNACHIEVABLE}{reason}"),
                        "blocked",
                        &reason,
                        message,
                    )
                    .await;
            }
            "done" => {
                goal.status = "done".to_owned();
                self.save(false).await?;
                let message = format!("✓ Goal achieved: {reason}");
                let (status, prompt) = (Some("done"), None);
                return Ok(Decision {
                    status,
                    prompt,
                    verdict: "done",
                    reason: &reason,
                    message,
                }
                .value());
            }
            _ => {}
        }
        if offline >= 5 {
            let paused = format!(
                "judge API unreachable {offline} turns in a row (check auxiliary.goal_judge provider/key in config.yaml)"
            );
            let message = format!(
                "⏸ Goal paused — judge API returned errors ({offline} turns). Check the goal_judge provider/key in {}",
                self.hint("deepseek", "deepseek-flash").await?
            );
            return self.pause_as(&paused, "continue", &reason, message).await;
        }
        if unclear >= 3 {
            let paused =
                format!("judge model returned unparseable output {unclear} turns in a row");
            let message = format!(
                "⏸ Goal paused — the judge model ({unclear} turns) isn't returning the required JSON verdict. Route \
                 the judge to a stricter model in {}",
                self.hint("openrouter", "google/gemini-3-flash-preview")
                    .await?
            );
            return self.pause_as(&paused, "continue", &reason, message).await;
        }
        let (used, most) = (goal.turns_used, goal.max_turns);
        if used >= most {
            return self.pause_for_budget("continue", &reason, "").await;
        }
        self.save(false).await?;
        let message = format!("↻ Continuing toward goal ({used}/{most}): {reason}");
        let prompt = self.next_prompt("").await?;
        Ok(Decision {
            status: Some("active"),
            prompt,
            verdict: "continue",
            reason: &reason,
            message,
        }
        .value())
    }

    async fn hint(&self, provider: &str, model: &str) -> Step<String> {
        let template: String = own(&self.me, "_JUDGE_CONFIG_HINT").field("").await?;
        Ok(fill(&template, &[("provider", provider), ("model", model)]))
    }

    /// The prompt for the next turn of an active goal.
    pub async fn next_prompt(&self, queued: &str) -> Step<Option<String>> {
        let Some(goal) = self.now().filter(|goal| goal.status == "active") else {
            return Ok(None);
        };
        let template = async |name: &str| own(&self.me, name).field::<String>("").await;
        if !queued.is_empty() {
            let failed = template("CONTINUATION_PROMPT_GATE_FAILED_TEMPLATE").await?;
            let start = failed
                .split_once("{goal}")
                .map_or(failed.as_str(), |(start, _)| start);
            let gate = goal.gates.iter().find(|gate| gate.fields.attempts != 0);
            if let Some(gate) = gate.filter(|_| queued.starts_with(start)) {
                return gate.fields.failure(&self.me, &goal.goal).await.map(Some);
            }
        }
        let title = ("goal", goal.goal.as_str());
        let prompt = if let Some(contract) = goal.contract() {
            let mut block = contract.block();
            if !goal.subgoals.is_empty() {
                block = format!("{block}\n{}", extra_criteria(&goal.shown_subgoals()));
            }
            let text = template("CONTINUATION_PROMPT_WITH_CONTRACT_TEMPLATE").await?;
            fill(&text, &[title, ("contract_block", &block)])
        } else if goal.subgoals.is_empty() {
            fill(&template("CONTINUATION_PROMPT_TEMPLATE").await?, &[title])
        } else {
            let text = template("CONTINUATION_PROMPT_WITH_SUBGOALS_TEMPLATE").await?;
            fill(&text, &[title, ("subgoals_block", &goal.subgoals_block())])
        };
        Ok(Some(prompt))
    }
}

fn paths(gate: &Gate) -> String {
    gate.frozen
        .keys()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The wait before the next check of a goal that already had this many.
fn wait_after(checks: i64) -> f64 {
    let place = usize::try_from(checks)
        .unwrap_or_default()
        .min(CHECKS.len() - 1);
    CHECKS[place]
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Python cuts the number in the same way"
)]
fn seconds(time: f64) -> i64 {
    time as i64
}
