//! Gives the steps of a turn to the one caller whose request started it.
//!
//! Hermes: `run_api_turn` in `gateway/session_api_turn.py` and `_abandon_agent_task` in `gateway/platforms/api_server.py`
//! (MIT, see test-kit/HERMES-LICENSE).

use std::sync::Arc;

use ferrmes_approval::redact_approval_display;
use serde_json::{Value, json};
use tokio::{select, sync::mpsc};

use super::{
    Api,
    request::field,
    run_table::{Fields, event, fields},
    turns::{Admitted, ApiRefusal, ApiResult, NewTurn, Seen},
};
use crate::gateway::{
    home::root_of,
    is_python_truthy,
    media_extract::{MediaPolicy, with_pictures_inside},
    plugins::live_settings,
    session::{Observed, Wants},
};

/// A turn that is a run too, so that its caller can answer the questions of the turn.
pub(super) struct AsRun {
    pub(super) id: String,
    /// What each question says about the request.
    pub(super) about: Fields,
    /// The turn stops when its caller goes away.
    pub(super) ends_with_caller: bool,
}

impl Api {
    /// Runs a turn and sends its steps. `None`: the caller went away.
    pub(super) async fn follow(
        self: &Arc<Self>,
        turn: NewTurn,
        run: Option<&AsRun>,
        steps: &mpsc::UnboundedSender<Seen>,
    ) -> Option<Result<ApiResult, ApiRefusal>> {
        // A caller that leaves during this still has a saved request.
        let admitted = match self.admit(turn).await {
            Ok(admitted) => admitted,
            Err(refusal) => return Some(Err(refusal)),
        };
        let Some(run) = run else {
            return self.follow_admitted(admitted, None, steps).await;
        };
        let admission = admitted.row.admission_id.clone();
        self.runs.name_admission(&run.id, Some(admission));
        let end = self.follow_admitted(admitted, Some(run), steps).await;
        self.runs.name_admission(&run.id, None);
        end
    }

    /// The same for a turn that `state.db` has already.
    pub(super) async fn follow_admitted(
        self: &Arc<Self>,
        admitted: Admitted,
        run: Option<&AsRun>,
        steps: &mpsc::UnboundedSender<Seen>,
    ) -> Option<Result<ApiResult, ApiRefusal>> {
        let wants = if run.is_some() {
            Wants::Questions
        } else {
            Wants::Text
        };
        let mut turn = match self.watch(admitted, wants).await {
            Ok(turn) => turn,
            Err(refusal) => return Some(Err(refusal)),
        };
        loop {
            let seen = select! {
                biased;
                () = steps.closed() => break,
                seen = turn.next() => seen,
            };
            let step = match (seen, run) {
                (Seen::End(end), _) => return Some(end),
                (
                    Seen::Step(Observed::Question {
                        kind: kind @ "approval.request",
                        payload,
                    }),
                    Some(run),
                ) => {
                    let question = question_of(run, payload);
                    let about = json!({"last_event": kind, "approval": question});
                    self.set_run_status(&run.id, "waiting_for_approval", fields(about))
                        .await;
                    Seen::Step(Observed::Question {
                        kind,
                        payload: question,
                    })
                }
                (Seen::Step(Observed::Question { .. }), _) => continue,
                (step, _) => step,
            };
            if steps.send(step).is_err() {
                break;
            }
        }
        if let Some(run) = run.filter(|run| run.ends_with_caller && !turn.is_shared()) {
            drop(turn);
            // The turn can have ended already. Then nothing is left to stop.
            self.stop_admission(&run.id).await.ok();
            self.runs.forget_stop(&run.id);
        }
        None
    }

    /// The text for a program on another computer, with the pictures that the agent made in it.
    pub(super) async fn with_pictures(&self, text: &str) -> String {
        if !text.contains("MEDIA:") {
            return text.to_owned();
        }
        let now = self.live.now();
        let (home, whole) = (self.gateway.home.path().to_owned(), text.to_owned());
        let with_pictures = tokio::task::spawn_blocking(move || {
            let settings = live_settings().all(&home);
            let root = root_of(&home);
            let policy = MediaPolicy::from_config_and_env(
                settings.get("gateway"),
                |name| now.variable(name).map(str::to_owned),
                home,
                root,
                std::env::home_dir(),
            );
            with_pictures_inside(&whole, &policy)
        });
        with_pictures
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| text.to_owned())
    }
}

/// A question in the form that the streams have (`_approval_request_event`).
fn question_of(run: &AsRun, question: Value) -> Value {
    let question = fields(question);
    let choices = field(&question, "choices").as_array().cloned();
    let has = |choice: &str| choices.iter().flatten().any(|one| one == choice);
    let (for_chat, for_ever) = (has("session"), has("always"));
    let id = field(&question, "prompt_id").clone();
    let is_shown = |name: &str| !matches!(name, "kind" | "prompt_id" | "choices");
    let parts = question.into_iter().filter(|(name, _)| is_shown(name));
    let mut shown: Fields = parts.collect();
    shown.extend(fields(json!({
        "request_id": id, "allow_session": for_chat, "allow_permanent": for_ever,
    })));
    for name in ["command", "description"] {
        if let Some(text) = shown.get_mut(name) {
            let hidden = match &*text {
                text if is_python_truthy(text) => {
                    redact_approval_display(&ferrmes_channels::python_text(text), true)
                }
                _ => String::new(),
            };
            *text = hidden.into();
        }
    }
    let was_refused = is_python_truthy(field(&shown, "smart_denied"));
    let choices: &[&str] = match (was_refused || !for_chat, for_ever) {
        (true, _) => &["once", "deny"],
        (false, true) => &["once", "session", "always", "deny"],
        (false, false) => &["once", "session", "deny"],
    };
    let mut about = run.about.clone();
    about.insert("choices".to_owned(), choices.into());
    shown.extend(fields(event(&run.id, "approval.request", about)));
    shown.into()
}
