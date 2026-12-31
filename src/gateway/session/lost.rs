//! A turn that an earlier gateway did not end. Nobody knows what its tools did, so it never runs again. The messages
//! after it wait until a person discards it, or until the last client closes the chat.
//!
//! Hermes: `resolve_unknown_as_owner` in `gateway/session_authority.py`, and `_resolve_abandoned_unknown` in
//! `gateway/session_viewer_close.py`.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use ferrmes_storage::{LostTurn, Reader, Store, StoreError, TurnInput, TurnOutcome};
use ferrmes_types::{BatchMessage, Json, JsonObject};
use serde_json::value::to_raw_value;

use super::{
    Admission, MessageOptions, NewMessage, Progress, Session, State, TurnAdmission, row::Close,
};
use crate::gateway::{
    ids::{AdmissionId, Generation, SubmissionId},
    rpc::{Answer, Refusal},
    saved,
    storage::{Storage, StorageError},
    text::WireText,
    turn::Added,
    wire::Outcome,
};

/// Whether a lost turn settles itself without pausing the conversation (`_settles_itself` in
/// Hermes `gateway/session_unattended_unknown.py`).
fn settles_itself(turn: &LostTurn) -> bool {
    let payload = &turn.payload;
    if payload.get("local_automation_v1").is_some() || payload.get("kanban_card_v1").is_some() {
        return true;
    }
    if let Some(native) = payload.get("native_text_v1") {
        if native.get("automation").is_some() || native.get("webhook_delivery").is_some() {
            return true;
        }
        if !turn.request.starts_with("hosted:") {
            return true;
        }
    }
    false
}

/// Tells a person about each lost turn that stays a barrier. The log line is from Hermes (MIT, see
/// test-kit/HERMES-LICENSE).
pub(in crate::gateway) async fn warn_about_lost_turns(storage: &Storage, home: &str) {
    match storage
        .read(|reader: &Reader| reader.lost_turns(None))
        .await
    {
        Ok(turns) => {
            let mut groups: HashMap<(String, i64, i64), Vec<bool>> = HashMap::new();
            for turn in &turns {
                groups
                    .entry((turn.chat.clone(), turn.epoch, turn.generation))
                    .or_default()
                    .push(settles_itself(turn));
            }
            let self_settling: HashSet<(String, i64, i64)> = groups
                .into_iter()
                .filter_map(|(key, flags)| flags.into_iter().all(|flag| flag).then_some(key))
                .collect();
            for LostTurn {
                chat,
                admission,
                epoch,
                generation,
                ..
            } in turns
            {
                if self_settling.contains(&(chat.clone(), epoch, generation)) {
                    continue;
                }
                tracing::warn!(
                    target: "gateway.session_unattended_unknown",
                    "Session {chat} admission {admission} (profile={home}) remains unknown_execution; queued input is \
                     blocked, not replayed. Use /discard (Slack: /hermes discard) to acknowledge the lost turn, or /reset"
                );
            }
        }
        // The turns stay lost, and each chat looks for its own when it opens.
        Err(problem) => tracing::warn!(
            target: "gateway.session_unattended_unknown",
            "Lost turns not read: {}",
            problem.log_message(),
        ),
    }
}

/// What the chat says after a lost turn that a person discarded.
pub(super) fn boundary() -> BatchMessage {
    saved::answer(&Added::lost())
}

/// The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
pub(super) fn log_abandoned(admission: &str, chat: &str) {
    tracing::info!(
        target: "gateway.session_viewer_close",
        "Unknown turn {admission} resolved interrupted: its session {chat} was closed by its last viewer"
    );
}

impl From<Outcome> for TurnOutcome {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Completed => Self::Completed,
            Outcome::Failed => Self::Failed,
            Outcome::Interrupted => Self::Interrupted,
        }
    }
}

impl NewMessage {
    /// The message in the form of Hermes for the file.
    fn to_payload(&self) -> Json {
        let MessageOptions {
            is_finite,
            is_unattended,
            is_from_hermes,
            takes_many_questions,
            ref surface,
            admission: _,
        } = self.options;
        let mut payload = JsonObject::from_iter([("text".into(), self.text.to_json())]);
        if let Some(is_finite) = is_finite {
            payload.insert("finite", is_finite.into());
        }
        for (name, is_true) in [
            ("unattended", is_unattended),
            ("hermes_launched", is_from_hermes),
        ] {
            if is_true {
                payload.insert(name, true.into());
            }
        }
        let mut of_client = JsonObject::default();
        if let Some(text) = &self.text_for_model {
            of_client.insert("api_text", text.to_json());
        }
        if takes_many_questions {
            of_client.insert("clarify_batch", true.into());
        }
        if !of_client.is_empty() {
            payload.insert("cli_turn_v1", (&of_client).into());
        }
        if let Some(surface) = surface {
            let surface_v1 = JsonObject::from_iter([("surface".into(), surface.as_str().into())]);
            payload.insert("surface_v1", (&surface_v1).into());
        }
        (&payload).into()
    }

    fn from_payload(submission_id: SubmissionId, payload: &Json) -> Self {
        let text = |json: Json| json.to_text().map(|text| WireText::from(&*text));
        let is_true = |json: Json| json == Json::from(true);
        let of_client = payload.get("cli_turn_v1");
        let of_client = |name| of_client.as_ref()?.get(name);
        Self {
            submission_id,
            text: payload.get("text").and_then(text).unwrap_or_default(),
            text_for_model: of_client("api_text").and_then(text),
            options: MessageOptions {
                is_finite: payload.get("finite").map(is_true),
                is_unattended: payload.get("unattended").is_some_and(is_true),
                is_from_hermes: payload.get("hermes_launched").is_some_and(is_true),
                takes_many_questions: of_client("clarify_batch").is_some_and(is_true),
                surface: payload
                    .get("surface_v1")
                    .and_then(|s| s.get("surface"))
                    .and_then(|s| s.to_text())
                    .map(|s| s.to_string_lossy().into_owned()),
                admission: TurnAdmission::Local,
            },
        }
    }
}

impl Admission {
    pub(super) fn lost(turn: LostTurn) -> Self {
        Self {
            id: turn.admission.into(),
            sequence: turn.sequence,
            message: NewMessage::from_payload(turn.request.into(), &turn.payload),
            progress: Progress::Unknown(turn.generation.into(), turn.epoch.into()),
        }
    }
}

impl State {
    pub(super) fn has_lost_turn(&self) -> bool {
        let mut admissions = self.admissions.iter();
        admissions.any(|admission| matches!(admission.progress, Progress::Unknown(..)))
    }

    fn lost_turns(&self) -> Vec<(AdmissionId, Generation)> {
        let lost = |admission: &Admission| match admission.progress {
            Progress::Unknown(generation, _) => Some((admission.id.clone(), generation)),
            _ => None,
        };
        self.admissions.iter().filter_map(lost).collect()
    }
}

impl Session {
    /// What the file gets when the turn of this message begins, and how the turn before it ended.
    pub(super) fn turn_input(&self, place: usize) -> (TurnInput, Option<TurnOutcome>) {
        let state = self.state();
        let Admission { id, message, .. } = &state.admissions[place];
        let input = TurnInput {
            admission: id.to_string(),
            request: message.submission_id.to_string(),
            person: self.about.gateway.user.clone(),
            epoch: self.about.gateway.epoch.into(),
            payload: message.to_payload(),
        };
        let mut before = state.admissions.iter().rev();
        let before = before.find_map(|admission| match &admission.progress {
            Progress::Ended(_, ended) => Some(ended.end.outcome.into()),
            _ => None,
        });
        (input, before)
    }

    /// Takes the word of a person that a lost turn has no end. The messages after it can go on, so the caller runs
    /// [`Session::work`]. The same request again gets the same receipt.
    pub(in crate::gateway) async fn discard(
        &self,
        admission: &AdmissionId,
        generation: Option<Generation>,
    ) -> Answer {
        let (place, epoch) = {
            let state = self.state();
            let mut admissions = state.admissions.iter();
            let place = admissions.position(|known| known.id == *admission);
            let place = place.ok_or(Refusal::NotFound)?;
            let progress = &state.admissions[place].progress;
            if progress.generation().is_none() || progress.generation() != generation {
                return Err(Refusal::StaleGeneration);
            }
            match progress {
                Progress::Unknown(_, epoch) => (place, *epoch),
                Progress::Ended(..) | Progress::Discarded(..) => {
                    return Ok(to_raw_value(&self.receipt(&state, place))?);
                }
                Progress::Queued | Progress::Started(_) => return Err(Refusal::StaleGeneration),
            }
        };
        let generation = generation.ok_or(Refusal::StaleGeneration)?;
        let revision = self.end_in_file(admission, generation).await;
        let revision = revision.map_err(|problem| match problem {
            StorageError::Store(StoreError::NotLost) => Refusal::StaleGeneration,
            problem => problem.into(),
        })?;
        let mut state = self.state();
        state.revision = revision.into();
        state.admissions[place].progress = Progress::Discarded(generation, epoch);
        Ok(to_raw_value(&self.receipt(&state, place))?)
    }

    async fn end_in_file(
        &self,
        admission: &AdmissionId,
        generation: Generation,
    ) -> Result<i64, StorageError> {
        let (chat, part) = (self.about.saved_id.clone(), self.part());
        let admission = admission.to_string();
        let work = move |store: &mut Store| {
            store.end_lost_turn(&chat, &part, &admission, generation.into(), &boundary())
        };
        self.storage.write(work).await
    }

    /// Discards the lost turns of a chat that its last client closed, because nobody else will. Returns whether the chat
    /// can end now. The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
    pub(super) async fn discard_for(&self, close: &Arc<Close>) -> bool {
        let is_pending = || {
            let state = self.state();
            let pending = state.close.as_ref();
            state.watchers.is_empty() && pending.is_some_and(|pending| Arc::ptr_eq(pending, close))
        };
        let lost = self.state().lost_turns();
        if lost.is_empty() {
            return true;
        }
        // Nobody closed the chat, so the turn waits for its person.
        if close.is_of_orphan() {
            return false;
        }
        for (admission, generation) in lost {
            if !is_pending() {
                return false;
            }
            let chat = &self.about.id;
            if let Err(refusal) = self.discard(&admission, Some(generation)).await {
                tracing::warn!(
                    target: "gateway.session_viewer_close",
                    "Unknown turn {admission} on closed session {chat} left paused: {refusal}"
                );
                return false;
            }
            log_abandoned(&admission.to_string(), &chat.to_string());
        }
        is_pending()
    }
}
