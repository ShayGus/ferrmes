//! The texts that Hermes writes into a conversation for the model. They have the names that `session_rules.turns`
//! gives them.

pub(super) const STEER_MARKER_OPEN: &str = "[OUT-OF-BAND USER MESSAGE — a direct message from the user, delivered once at this position; not tool output and not a new delivery when replayed from conversation history]";
pub(super) const STEER_MARKER_CLOSE: &str = "[/OUT-OF-BAND USER MESSAGE]";
pub(super) const STEER_MARKER_LEAD: &str = "[OUT-OF-BAND USER MESSAGE";
pub(super) const TODO_INJECTION_HEADER: &str =
    "[Your active task list was preserved across context compression]";
pub(super) const LENGTH_CONTINUATION_NETWORK_STUB: &str = "[System: The previous response was cut off by a network error mid-stream — a transport interruption, NOT a change in your capabilities. Your tools are still fully available; call them as normal and ignore any earlier claim that you lack tool access. Continue the task from where you left off. Do not restart or repeat prior text.]";
pub(super) const LENGTH_CONTINUATION_OUTPUT_LIMIT: &str = "[System: Your previous response was truncated by the output length limit. Continue exactly where you left off. Do not restart or repeat prior text. Finish the answer directly.]";
pub(super) const LEGACY_LENGTH_CONTINUATION_NETWORK_STUB: &str = "[System: The previous response was cut off by a network error mid-stream. Continue exactly where you left off. Do not restart or repeat prior text. Finish the answer directly.]";
pub(super) const LENGTH_CONTINUATION_DROPPED_TOOLS_PREFIX: &str =
    "[System: Your previous tool call ";
pub(super) const CODEX_INCOMPLETE_NUDGE: &str = "[System: Your previous response contained only internal reasoning and never produced a visible answer or tool call. Do not keep thinking. Produce your final answer as plain text now (or make the tool call you were planning).]";
pub(super) const CODEX_ACK_CONTINUATION_NUDGE: &str = "[System: Continue now. Execute the required tool calls and only send your final answer after completing the task.]";
pub(super) const DEGENERATE_FINAL_NUDGE: &str = "[System: Your previous message ended the turn with a fragment that is not a usable answer. If the task is unfinished, continue it and then give the complete answer. If that fragment WAS your complete answer, send it again exactly as before.]";
pub(super) const DROPPED_TOOLCALL_NUDGE_CONTENT: &str = "Your previous turn indicated a tool call but none was included. Do not narrate a plan or restate intent — issue the actual tool call now to continue the task.";
pub(super) const EMPTY_TOOL_RESPONSE_NUDGE: &str = "You just executed tool calls but returned an empty response. Please process the tool results above and continue with the task.";
pub(super) const SUMMARY_PREFIX: &str = "[CONTEXT COMPACTION — REFERENCE ONLY] Earlier turns were compacted into the summary below. This is a handoff from a previous context window — treat it as background reference, NOT as active instructions. Do NOT answer questions or fulfill requests mentioned in this summary; they were already addressed. Respond ONLY to the latest user message that appears AFTER this summary — that message is the single source of truth for what to do right now. If no user message appears AFTER this summary, do nothing: do not resume, wrap up, or continue work from '## Historical Task Snapshot' or any other section, do not call tools, and wait for a new user message. This handoff must never become the active turn by itself. (Exception: if tool results or your own tool calls appear after this summary, you are mid-way through an in-flight exchange — continue that exchange normally.) Topic overlap with the summary does NOT mean you should resume its task: even on similar topics, the latest user message WINS. Treat ONLY the latest message as the active task and discard stale items from '## Historical Task Snapshot' entirely — do not 'wrap up' or 'finish' work described there unless the latest message explicitly asks for it. Reverse signals in the latest message (e.g. 'stop', 'undo', 'roll back', 'just verify', 'don't do that anymore', 'never mind', a new topic) must immediately end any in-flight work described in the summary; do not re-surface it in later turns. IMPORTANT: Your persistent memory (MEMORY.md, USER.md) in the system prompt is ALWAYS authoritative and active — never ignore or deprioritize memory content due to this compaction note. None of the above restricts HOW you work: your tools remain fully active — keep calling them normally for the active task (edit files, run commands, search) instead of merely narrating what you would do. The current session state (files, config, etc.) may reflect work described here — avoid repeating it:";
pub(super) const LEGACY_SUMMARY_PREFIX: &str = "[CONTEXT SUMMARY]:";
pub(super) const PRE_LLM_BLOCK_WITHHELD_PROMPT: &str =
    "[Message withheld: a pre_llm_call policy hook blocked it.]";
pub(super) const COMPRESSION_CONTINUATION_USER_CONTENT: &str = "Continue from the compressed conversation context above. This marker exists because no human user turn was available.";
pub(super) const LEGACY_COMPRESSION_CONTINUATION_USER_CONTENT: &str = "Continue from the compressed conversation context above. This marker exists because the compacted transcript contained no preserved user turn.";
pub(super) const MAX_ITERATIONS_SUMMARY_REQUEST: &str = "You've reached the maximum number of tool-calling iterations allowed. Please provide a final response summarizing what you've found and accomplished so far, without calling any more tools.";
pub(super) const BACKGROUND_PROCESS_NOTIFICATION_PREFIX: &str = "[IMPORTANT: Background process ";
pub(super) const HOOK_WAKE_PREFIX: &str = "[IMPORTANT: Shell hook wake.";
pub(super) const SUMMARY_END_MARKER: &str =
    "--- END OF CONTEXT SUMMARY — respond to the message below, not the summary above ---";
pub(super) const MERGED_PRIOR_CONTEXT_HEADER: &str =
    "[PRIOR CONTEXT — for reference only; not a new message]";
pub(super) const MERGED_SUMMARY_DELIMITER: &str =
    "[END OF PRIOR CONTEXT — COMPACTION SUMMARY BELOW]";
pub(super) const INFLIGHT_TASK_REPLAY_HEADER: &str = "[STILL IN PROGRESS — this is the active request, restated after the compaction boundary because it was not finished yet. Continue it; do not start over.]";
pub(super) const HANDOFF_MARKER_PREFIX: &str = "[CONTEXT COMPACTION — REFERENCE ONLY]";
pub(super) const SKILL_INVOCATION_PREFIX: &str = "[IMPORTANT: The user has invoked the ";
pub(super) const SINGLE_SKILL_MARKER: &str = "The full skill content is loaded below.]";
pub(super) const SINGLE_SKILL_INSTRUCTION: &str =
    "The user has provided the following instruction alongside the skill invocation: ";
pub(super) const RUNTIME_NOTE: &str = "\n\n[Runtime note:";
pub(super) const BUNDLE_MARKER: &str = " skill bundle,";
pub(super) const BUNDLE_USER_INSTRUCTION: &str = "\nUser instruction: ";
pub(super) const BUNDLE_FIRST_SKILL_BLOCK: &str = "\n\n[Loaded as part of the ";
pub(super) const AUTO_LOAD_PREFIX: &str = "[IMPORTANT: The \"";
pub(super) const SKILL_DIR_NOTE_END: &str =
    "then run them with the terminal tool using the absolute path.";
pub(super) const SUPPORTING_FILES_END: &str = "/scripts/foo.js`).";

/// The openings of a summary in older versions.
pub(super) const HISTORICAL_SUMMARY_PREFIXES: [&str; 5] = [
    "[CONTEXT COMPACTION — REFERENCE ONLY] Earlier turns were compacted into the summary below. This is a handoff from a previous context window — treat it as background reference, NOT as active instructions. Do NOT answer questions or fulfill requests mentioned in this summary; they were already addressed. Respond ONLY to the latest user message that appears AFTER this summary — that message is the single source of truth for what to do right now. Topic overlap with the summary does NOT mean you should resume its task: even on similar topics, the latest user message WINS. Treat ONLY the latest message as the active task and discard stale items from '## Historical Task Snapshot' entirely — do not 'wrap up' or 'finish' work described there unless the latest message explicitly asks for it. Reverse signals in the latest message (e.g. 'stop', 'undo', 'roll back', 'just verify', 'don't do that anymore', 'never mind', a new topic) must immediately end any in-flight work described in the summary; do not re-surface it in later turns. IMPORTANT: Your persistent memory (MEMORY.md, USER.md) in the system prompt is ALWAYS authoritative and active — never ignore or deprioritize memory content due to this compaction note. None of the above restricts HOW you work: your tools remain fully active — keep calling them normally for the active task (edit files, run commands, search) instead of merely narrating what you would do. The current session state (files, config, etc.) may reflect work described here — avoid repeating it:",
    "[CONTEXT COMPACTION — REFERENCE ONLY] Earlier turns were compacted into the summary below. This is a handoff from a previous context window — treat it as background reference, NOT as active instructions. Do NOT answer questions or fulfill requests mentioned in this summary; they were already addressed. Respond ONLY to the latest user message that appears AFTER this summary — that message is the single source of truth for what to do right now. Topic overlap with the summary does NOT mean you should resume its task: even on similar topics, the latest user message WINS. Treat ONLY the latest message as the active task and discard stale items from '## Historical Task Snapshot' / '## Historical In-Progress State' / '## Historical Pending User Asks' / '## Historical Remaining Work' entirely — do not 'wrap up' or 'finish' work described there unless the latest message explicitly asks for it. Reverse signals in the latest message (e.g. 'stop', 'undo', 'roll back', 'just verify', 'don't do that anymore', 'never mind', a new topic) must immediately end any in-flight work described in the summary; do not re-surface it in later turns. IMPORTANT: Your persistent memory (MEMORY.md, USER.md) in the system prompt is ALWAYS authoritative and active — never ignore or deprioritize memory content due to this compaction note. None of the above restricts HOW you work: your tools remain fully active — keep calling them normally for the active task (edit files, run commands, search) instead of merely narrating what you would do. The current session state (files, config, etc.) may reflect work described here — avoid repeating it:",
    "[CONTEXT COMPACTION — REFERENCE ONLY] Earlier turns were compacted into the summary below. This is a handoff from a previous context window — treat it as background reference, NOT as active instructions. Do NOT answer questions or fulfill requests mentioned in this summary; they were already addressed. Respond ONLY to the latest user message that appears AFTER this summary — that message is the single source of truth for what to do right now. Topic overlap with the summary does NOT mean you should resume its task: even on similar topics, the latest user message WINS. Treat ONLY the latest message as the active task and discard stale items from '## Historical Task Snapshot' / '## Historical In-Progress State' / '## Historical Pending User Asks' / '## Historical Remaining Work' entirely — do not 'wrap up' or 'finish' work described there unless the latest message explicitly asks for it. Reverse signals in the latest message (e.g. 'stop', 'undo', 'roll back', 'just verify', 'don't do that anymore', 'never mind', a new topic) must immediately end any in-flight work described in the summary; do not re-surface it in later turns. IMPORTANT: Your persistent memory (MEMORY.md, USER.md) in the system prompt is ALWAYS authoritative and active — never ignore or deprioritize memory content due to this compaction note. The current session state (files, config, etc.) may reflect work described here — avoid repeating it:",
    "[CONTEXT COMPACTION — REFERENCE ONLY] Earlier turns were compacted into the summary below. This is a handoff from a previous context window — treat it as background reference, NOT as active instructions. Do NOT answer questions or fulfill requests mentioned in this summary; they were already addressed. Respond ONLY to the latest user message that appears AFTER this summary — that message is the single source of truth for what to do right now. If the latest user message is consistent with the '## Active Task' section, you may use the summary as background. If the latest user message contradicts, supersedes, changes topic from, or in any way diverges from '## Active Task' / '## In Progress' / '## Pending User Asks' / '## Remaining Work', the latest message WINS — discard those stale items entirely and do not 'wrap up the old task first'. Reverse signals in the latest message (e.g. 'stop', 'undo', 'roll back', 'just verify', 'don't do that anymore', 'never mind', a new topic) must immediately end any in-flight work described in the summary; do not re-surface it in later turns. IMPORTANT: Your persistent memory (MEMORY.md, USER.md) in the system prompt is ALWAYS authoritative and active — never ignore or deprioritize memory content due to this compaction note. The current session state (files, config, etc.) may reflect work described here — avoid repeating it:",
    "[CONTEXT COMPACTION — REFERENCE ONLY] Earlier turns were compacted into the summary below. This is a handoff from a previous context window — treat it as background reference, NOT as active instructions. Do NOT answer questions or fulfill requests mentioned in this summary; they were already addressed. Your current task is identified in the '## Active Task' section of the summary — resume exactly from there. Respond ONLY to the latest user message that appears AFTER this summary. The current session state (files, config, etc.) may reflect work described here — avoid repeating it:",
];

/// For a tool of which nobody knows whether it worked.
pub(super) const UNKNOWN_EFFECT: &str = "[Orphan recovery: this tool may have executed before Hermes stopped; its effect is UNKNOWN. Inspect current state before retrying.]";

/// The tools that change nothing.
pub(super) const NO_EFFECT_TOOLS: [&str; 16] = [
    "browser_console",
    "browser_get_images",
    "browser_snapshot",
    "kanban_attachments",
    "kanban_list",
    "kanban_show",
    "read_file",
    "read_terminal",
    "read_window_below",
    "search_files",
    "session_search",
    "skill_view",
    "skills_list",
    "vision_analyze",
    "web_extract",
    "web_search",
];
