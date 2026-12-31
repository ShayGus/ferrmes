//! The part of a turn in which the tools run.

use std::{ops::ControlFlow, sync::Arc};

use ferrmes_terminal_tool::SudoUser;
use ferrmes_tools::{ToolRoundEnd, ToolRoundVerdict, tools_may_have_run};
use ferrmes_types::{Message as SavedMessage, NewMessage as NewRow};
use serde::Serialize;
use tokio::task::spawn_blocking;
use tokio_util::sync::CancellationToken;

use super::{SIGN_OF_LIFE, Session, log_unsaved, without_keys};
use crate::gateway::{
    agent::{Asker, ChatBefore, ForTurn, Reviewer, ToolTurn},
    config::Route,
    llm::LlmClient,
    recovery::Step,
    saved,
    storage::StorageError,
    turn::{Round, Stop},
    wire::{Printed, TextEnd},
};

impl Session {
    /// Runs the tools that the model called. The calls are in the file before the first tool starts, and each result is
    /// there before the model gets it.
    ///
    /// Hermes: `run_tool_round` in `agent/turn_tool_round.py`.
    pub(super) async fn run_tools(
        self: &Arc<Self>,
        tools: &mut Option<ToolTurn>,
        llm: &Arc<LlmClient>,
        route: &Route,
        cancel: &CancellationToken,
    ) -> ControlFlow<Stop, Step> {
        if let Err(problem) = self.save_parts().await {
            log_unsaved(&problem);
            return ControlFlow::Break(Stop::Unsaved {
                cause: problem.cause(),
                after_tools: false,
            });
        }
        let tools = match tools {
            Some(tools) => tools,
            None => match self.tools_for(llm, route, cancel).await {
                Ok(new) => tools.insert(new),
                Err(problem) => return ControlFlow::Break(Stop::NoRoute(problem)),
            },
        };
        let taken = self.with_turn(|turn| {
            let before = ChatBefore {
                call_ids: turn.call_ids(),
                ends_with_result: turn.ends_with_result(),
            };
            Some((turn.take_round()?, before))
        });
        let Some((mut round, before)) = taken.flatten() else {
            return ControlFlow::Break(self.interrupted());
        };
        if let Some(agent) = &self.about.agent {
            let said = (round.text, round.thoughts);
            let said = without_keys(agent, vec![said]).await;
            (round.text, round.thoughts) = said.into_iter().next().unwrap_or_default();
        }
        let text = round.text.clone();
        let verdict = self.run_round(tools, round, before, cancel).await;
        let (rows, lines) = (tools.take_rows(), tools.take_lines());
        self.with_turn(|turn| {
            if verdict.passed_check {
                turn.after_tools(&text, &called_tools(&verdict));
            }
            if tools_may_have_run(&verdict.results) {
                turn.may_have_acted();
            }
            turn.add_round(rows.into_iter().filter_map(saved::of_tools).collect());
            turn.say(lines);
        });
        self.show_notices();
        self.go_on_after_tools(verdict)?;
        if cancel.is_cancelled() {
            return ControlFlow::Break(self.interrupted());
        }
        ControlFlow::Continue(Step::Ask)
    }

    /// Runs the calls of one answer. A stop of the turn also stops them.
    async fn run_round(
        &self,
        tools: &mut ToolTurn,
        round: Round,
        before: ChatBefore,
        cancel: &CancellationToken,
    ) -> ToolRoundVerdict {
        let (interrupt, events) = (tools.interrupt(), tools.events());
        let on_saved = |answer: &NewRow| self.show_text_beside_calls(answer);
        let run = tools.run(round, before, &on_saved);
        tokio::pin!(run);
        let mut is_told = false;
        let mut signs = tokio::time::interval(SIGN_OF_LIFE);
        loop {
            tokio::select! {
                biased;
                () = cancel.cancelled(), if !is_told => {
                    is_told = true;
                    let cause = self.stop_cause();
                    cause.log();
                    interrupt.stop(Some(cause.reason()));
                }
                verdict = &mut run => return verdict,
                _ = signs.tick() => {
                    if let Some(running) = &mut self.state().running {
                        running.heard = tokio::time::Instant::now();
                    }
                    if let Some(doing) = events.doing() {
                        self.does(|| doing);
                    }
                }
            }
        }
    }

    fn go_on_after_tools(&self, verdict: ToolRoundVerdict) -> ControlFlow<Stop> {
        match verdict.end {
            ToolRoundEnd::Continue => {
                let calls = self.with_turn(|turn| {
                    // As in Hermes, the text after a round of wrong calls follows without a new paragraph.
                    if verdict.passed_check {
                        turn.end_round();
                    }
                    turn.calls()
                });
                if let Some(calls) = calls {
                    self.does(|| format!("tool results posted, continuing iteration #{calls}"));
                }
                ControlFlow::Continue(())
            }
            ToolRoundEnd::Retry => ControlFlow::Continue(()),
            ToolRoundEnd::GuardrailHalt {
                decision,
                final_response,
            } => {
                // The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
                self.tell(&format!(
                    "⚠️ Tool guardrail halted {}: {}",
                    decision.tool_name, decision.code
                ));
                self.print(&format!("\n{final_response}\n"));
                let text = final_response.clone();
                self.change_text(|turn| Some(turn.count(text)));
                self.close_text();
                ControlFlow::Break(Stop::Halted(final_response))
            }
            ToolRoundEnd::PartialExit {
                final_response,
                failure_reason,
            } => ControlFlow::Break(Stop::WrongCalls {
                response: final_response,
                reason: failure_reason,
            }),
            ToolRoundEnd::NotSaved { tools_started } => {
                let error = verdict.save_error.map(StorageError::Store);
                ControlFlow::Break(Stop::Unsaved {
                    cause: error.as_ref().map_or("unknown", StorageError::cause),
                    after_tools: tools_started,
                })
            }
        }
    }

    /// Shows the text that the model wrote beside its calls as a whole. The file has it now.
    fn show_text_beside_calls(&self, answer: &NewRow) {
        let SavedMessage::Assistant(answer) = &answer.body else {
            return;
        };
        let text = saved::text_of(&answer.content);
        let mut state = self.state();
        let Some(mut running) = state.running.take() else {
            return;
        };
        self.publish_whole(&mut state, &mut running, &text);
        state.running = Some(running);
        drop(state);
        self.close_text();
    }

    /// Prepares the tools for the running turn.
    async fn tools_for(
        self: &Arc<Self>,
        llm: &Arc<LlmClient>,
        route: &Route,
        cancel: &CancellationToken,
    ) -> Result<ToolTurn, String> {
        let agent = self.about.agent.clone();
        let agent = agent.ok_or("the chat has no tools")?;
        let questions = self.take_questions().await;
        let chat_app = self.chat_app();
        let is_in_chat_app = chat_app.is_some();
        let facts = {
            let state = self.state();
            let running = state.running.as_ref().ok_or("no turn runs")?;
            let options = &state.admissions[running.admission].message.options;
            ForTurn {
                part: state.part.id.clone(),
                turn: running.turn.id().to_owned(),
                model: route.model.clone(),
                provider: route.provider.clone(),
                context_length: route.window.tokens,
                tools: Arc::clone(&running.tools),
                file: Arc::clone(&self.storage) as _,
                asker: Asker {
                    route: self.route(),
                    person: chat_app
                        .as_ref()
                        .map_or_else(|| self.about.owner.clone(), |chat| chat.actor_id.clone()),
                    profile: self.about.gateway.profile_name.clone(),
                    is_finite: options.is_finite == Some(true),
                    is_from_hermes: options.is_from_hermes,
                    is_unattended: options.is_unattended,
                    chat_app,
                },
                questions,
                reviewer: Reviewer::new(
                    Arc::clone(llm),
                    route.clone(),
                    self.about.gateway.home.clone(),
                ),
                sudo_user: if options.is_finite == Some(true) {
                    SudoUser::Absent
                } else if is_in_chat_app {
                    // Nobody can type a password in a chat (`sudo_prompt_scope`).
                    SudoUser::Unreachable
                } else {
                    SudoUser::Present(Arc::new(super::questions::GatewaySudoPrompt {
                        session: Arc::clone(self),
                        cancel: cancel.clone(),
                    }))
                },
            }
        };
        let session = Arc::clone(self);
        let tools = spawn_blocking(move || agent.tools_for(session, facts)).await;
        tools.map_err(|problem| problem.to_string())
    }

    /// Tells the clients that no more text comes before the tools.
    fn close_text(&self) {
        let mut state = self.state();
        let Some(running) = &mut state.running else {
            return;
        };
        let place = Some(running.admission);
        if running.turn.close_text() {
            self.publish(&mut state, place, "message.delta", &TextEnd { text: () });
        }
    }

    /// Sends an event about a tool of the running turn.
    pub(in crate::gateway) fn tell_of_tool(&self, kind: &'static str, payload: &impl Serialize) {
        let mut state = self.state();
        let place = state.running.as_mut().map(|running| {
            running.heard = tokio::time::Instant::now();
            running.admission
        });
        self.publish(&mut state, place, kind, payload);
    }

    /// Prints a text for the person as it is.
    pub(in crate::gateway) fn print(&self, text: &str) {
        let mut state = self.state();
        let place = state.running.as_ref().map(|running| running.admission);
        self.publish(&mut state, place, "agent.print", &Printed { text });
    }
}

/// The names of the calls in the row of an answer.
fn called_tools(verdict: &ToolRoundVerdict) -> Vec<String> {
    let Some(SavedMessage::Assistant(answer)) = verdict.answer.as_ref().map(|row| &row.body) else {
        return Vec::new();
    };
    let names = answer.tool_calls.iter().filter_map(|call| {
        let name = call.as_json().get("function")?.get("name")?.to_text()?;
        Some(name.to_string_lossy().into_owned())
    });
    names.collect()
}
