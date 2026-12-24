# What is Rust, and what is still Python

A gateway that works is not a finished port. ferrmes runs together with the Python program of an installed Hermes v1.0.8, and that program still does most of the work. This file says who does what. Update it with each push.

## In Rust

- The process of the gateway: its name, its number, the signals and the exit code.
- The functions of Hermes in the lists of `src/gateway/`. The next table counts them.

## In Python

- All other functions of the gateway. They run in the Python program behind ferrmes, with the original code.
- The agent with its tools and models. It is the next part of the port, and it is not in the table.

<!-- test-kit/pieces.py writes this table -->
| Piece | Hermes files | Lines | Functions | In Rust | A gateway can reach | In Rust |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Delivery and live text | 74 | 23,546 | 1,249 | 1,159 | 1,246 | 1,159 |
| Queue and turns | 94 | 44,066 | 1,969 | 1,226 | 1,905 | 1,226 |
| Who may write, and which chat | 50 | 18,531 | 1,050 | 900 | 1,038 | 900 |
| Commands and chat control | 177 | 60,150 | 2,406 | 1,104 | 2,204 | 1,104 |
| Chat apps | 183 | 62,909 | 3,318 | 0 | 3,318 | 0 |
| Profiles and HTTP | 58 | 26,041 | 1,330 | 808 | 1,308 | 808 |
| Relay | 20 | 6,970 | 320 | 0 | 310 | 0 |
| Life of the gateway | 62 | 18,298 | 880 | 39 | 880 | 39 |
| Rooms, workers and timed jobs | 75 | 25,195 | 1,376 | 1 | 1,327 | 1 |
| **All** | 793 | 285,706 | 13,898 | 5,237 | 13,536 | 5,237 |
<!-- end of the table -->

The first number counts all functions. The second one leaves out the functions that a running gateway cannot reach, and the ones without code (`...`). `python3 test-kit/pieces.py --write` counts again. `test-kit/lists/pieces.tsv` gives each Hermes module to one piece, and `python3 test-kit/pieces.py --files "Queue and turns"` prints the modules of a piece.

## What it costs today, and how Python goes away

Function by function, the gateway does not get smaller or faster. Python loads the module of a function also when Rust has the function, because other Python code uses the module. And each message between the two programs takes about 0.2 milliseconds, which is more than most of these functions need. `test-kit/measure.py` compares a ferrmes with the Python gateway: the memory, the start, and the time for one answer.

So a small function that Python calls many times for one answer stays in Python while the gateway runs, also when Rust has it and the tests of Hermes check it there. `src/gateway/rules/often.rs` has the list. The gain comes in these steps:

1. **A piece is complete.** All its functions are in Rust, and its Rust functions call each other without Python. Its Python code is still loaded.
2. **Rust runs the gateway.** This needs the pieces "Life of the gateway", "Who may write", "Queue and turns", "Delivery" and "Profiles and HTTP", because they are the way of a message through the gateway. Then ferrmes itself starts the gateway, listens on the control socket and on HTTP, keeps the queue and sends the answers. Python does not run `hermes gateway run` any more. It starts with the first message, and has only the agent and the chat apps that are not in Rust. This is the first step that makes the gateway start faster and use less memory while nobody writes. With a chat app in Python, or while an agent works, Python is still there.
3. **The chat apps are in Rust.** Each one leaves the Python program when its adapter is in Rust. A gateway with only such apps needs Python only while an agent works, and can end it after some quiet time.
4. **The agent is in Rust.** It is the next part of the port. Then no Python program is left.

## How a function moves to Rust

The gateway of Hermes stays whole, and Rust takes over one function after the other. `src/gateway/rules/rules.py` gives each function of the lists a new body that asks Rust. The same code does it in the running gateway and in the original tests of Hermes.

1. Take a whole module, or a whole class with its state. Begin with the modules that call no others.
2. Write normal Rust code with Rust types in the folder of the piece. It knows nothing of Python, so that other Rust code can call it later.
3. Add an entry to the `RULES` of the file, and the list of a new file to the `RULES` of the folder. An entry only changes the format of the values, see `src/gateway/rules/values.rs`:
   - `Rule::plain` is for a function that needs nothing from Python while it works. `src/gateway/access/mute.rs` is the example.
   - `Rule::flow` is for a function that waits, or that calls Python, for example the adapter of a chat app. `src/gateway/busy/reply.rs` is the example.
   - The second argument names what the function reads besides its parameters: a field of `self`, a name of a module, or the value of a call such as `time:time()`. Many tests of Hermes replace these.
   - `None` means that Rust cannot do it for these arguments. Then Python does it, and the check below counts that.
4. Run the tests of Hermes that name the module, with Rust and Python mixed as in the running gateway: `python3 test-kit/rules.py gateway.chat_mute`. Each test must end as on Hermes. The list at the end must show the new functions, with no call that Python had to answer.
5. If Python calls the function many times for one answer, put it into `src/gateway/rules/often.rs`. `python3 test-kit/measure.py --calls --telegram target/debug/ferrmes` counts the messages for one answer. With the variable `FERRMES_ALL_FUNCTIONS=1`, ferrmes uses these functions too, and `test-kit/oracle/oracle.py check` can check them in the running gateway.
6. When all functions that a test needs are in Rust, the test must also pass with `python3 test-kit/rules.py --strict FILE`. Only such a test counts as ported.
7. When no test of Hermes calls a function, compare it with Hermes in `test-kit/oracle/`.

A module outside the gateway stays in Python for now, for example `agent.i18n:t` for a text in the language of the person. Name it as something that the function needs, and call it. Shared helpers are in `files.rs` (files) and `python.rs` (JSON as Python writes it).

Rust code for some more parts was in the repository until 23 December 2026, for a gateway that had its own connections, queue and database: the control socket, the WebSocket, `session.*` and `prompt.*`, the queue in `state.db`, stop and restart, the health files and the lock of a home. It served only the chats of the `hermes` command, and not the chat apps. It comes back as functions of the lists, where the tests of Hermes check it. Look into the history of Git before you write one of these: `git show c8b3294:src/gateway/session.rs`.

## The pieces

Each piece has its own folders in `src/gateway/`, so that several people can work at the same time. What people use every day comes first.

| Piece | Folder | First |
| --- | --- | --- |
| Who may write, and which chat | `access/` | `session.py`, `pairing.py`, `authz_mixin.py`, `slash_access.py`, `config*.py`, `platforms/helpers.py`, `run_inbound*.py` |
| Commands and chat control | `commands/` | `slash_commands*.py`, `session_commands.py`, `session_listing.py`, `session_mutations.py`, `session_transcript*.py` |
| Delivery and live text | `delivery/` | `response_filters.py`, `stream_consumer*.py`, `delivery*.py`, `run_turn_progress.py`, `platforms/base*.py`, the cards for a permission and for a question, `run_voice.py` |
| Profiles and HTTP | `profiles/` | `platforms/webhook*.py`, `platforms/api_server*.py`, `session_authorities.py`, `run_profile_*.py` |
| Queue and turns | `busy/` | `run_busy.py`, `session_queue*.py`, `session_ingress*.py`, `session_authority.py` |
| Life of the gateway | `life/` | `run_shutdown.py`, `run_startup.py`, `run_bootstrap.py` |
| Chat apps | `apps/` | Telegram, Slack, Discord |
| Rooms, workers and timed jobs | `automation/` | `session_automation.py`, `cron*.py`, `kanban*.py` |
| Relay | none yet | |

## Functions that a gateway cannot reach

The older terminal server of Hermes (`tui_gateway`) can also run as a program of its own, without a gateway. A gateway answers most requests of a client itself, and gives only some of them to this server. So a part of its code runs only without a gateway, and does not need Rust code. `python3 test-kit/not_reached.py --write` finds these functions in the code of Hermes: a function stays in the count if any code that a gateway can reach has its name, also for an error or a rare command. `test-kit/lists/not_reached.tsv` has the exact reason of each one.

<!-- test-kit/pieces.py writes this list -->

**Only the older server alone answers the request.**

- `tui_gateway.agent_callbacks`: _background_agent_kwargs, _ephemeral_preview_agent_kwargs, _preview_restart_callbacks, _preview_tool_result_preview, _restart_status_factory, _side_agent_session_db
- `tui_gateway.agent_factory`: _row_follows_profile, _stored_session_runtime_overrides
- `tui_gateway.checkpoints`: undo_hint_fields
- `tui_gateway.compute_host_bridge`: _compress_via_compute_host, _lock_compute_host_clarify
- `tui_gateway.methods_bot_relay`: _.bot_delivery.list, _.bot_relay.deliver, _.bot_relay.outbox.drain, _.bot_relay.reply, _.bot_relay.roster.sync, _relay_root, _roster_root
- `tui_gateway.methods_complete`: _.complete.path, _.complete.slash, _.model.options
- `tui_gateway.methods_config`: _.config.get, _.setup.runtime_check, _.setup.status, _readiness_check, _readiness_cleared, _readiness_share
- `tui_gateway.methods_groups`: _.groups.approve, _.groups.attachment.download, _.groups.attachment.upload, _.groups.capabilities, _.groups.continue, _.groups.create, _.groups.disband, _.groups.discard, _.groups.list, _.groups.list_all, _.groups.members.update, _.groups.peer.invite, _.groups.peer.register, _.groups.peer.revoke, _.groups.retry, _.groups.send, _.groups.state, _.groups.stop, _grant_expiry, _local_catalog, _shared_room_page
- `tui_gateway.methods_onboarding`: _.onboarding.set_run, _.onboarding.skip, _.onboarding.start, _.onboarding.state, _has_conversational_runs, _retire_conversational_runs, _sessionless_state
- `tui_gateway.methods_profiles`: _.profiles.list, _canonical_session_row, _display_count_field, _latest_message_preview, _latest_profile_session_rows, _profile_session_fields, _profile_ui_meta_fields, _resurrect_recoverable_canonical
- `tui_gateway.methods_prompt`: _.approval.pending, _.approval.received, _.approval.respond, _.clarify.lock, _.file.attach, _.image.attach_bytes, _.media.attach_bytes, _.preview.restart, _.prompt.background, _.prompt.btw, _.prompt.submit, _approval_reply, _approval_respond_session_fallback, _archived_user_turns, _attached_image_result, _claim_submit_turn, _coerce_truncate_int, _find_user_turn_by_row_id, _history_user_indices, _hosted_submit_error, _legacy_group_fence_error, _lock_in_submit_turn, _mem_db_pair_agrees, _merge_carrier_holds_target_text, _owner_approvals, _parse_truncation_params, _persist_session_row_for_submit, _resolve_truncate_row_id, _resolve_truncation_ordinal, _row_ids_of, _run_after_agent_ready, _side_agent_args, _side_agent_files, _slot_refusal, _spawn_side_agent, _storage_error_data, _submit_to_ledger_owner, _truncate_history_for_submit, _typed_stop_phrase_response, _unstage_refused_images
- `tui_gateway.methods_session`: _.delegation.pause, _.handoff.fail, _.handoff.request, _.handoff.state, _.llm.oneshot, _.message.react, _.session.activate, _.session.active_list, _.session.archive, _.session.branch, _.session.branch_stored, _.session.branch_whole, _.session.close, _.session.compress, _.session.context_breakdown, _.session.create, _.session.cwd.set, _.session.delete, _.session.events.since, _.session.history, _.session.list, _.session.resume, _.session.save, _.session.set_hidden, _.session.title, _.session.undo, _.session.usage, _.session.workspace.move, _.subagent.steer, _Resume.__init__, _Resume.child_history, _Resume.claim, _Resume.info, _Resume.messages, _Resume.mint, _Resume.read_history, _Resume.record, _Resume.restore, _compress_live, _create_session, _cwd_info, _find_live_unpersisted, _make_agent_in_context, _new_runtime_ids, _resume_adopt_stranded, _resume_cold, _resume_deferred, _resume_eager, _resume_follow_tip, _resume_guard, _resume_lazy, _resume_live_unpersisted, _resume_locate, _resume_materialize_minted, _resume_response, _resume_reuse_live, _resume_reuse_live_locked, _save_via_compute_host, _session_list_by_title, _session_row_summary, _snapshot_sessions, _unarchive_recoverable
- `tui_gateway.methods_session_branch`: _branch_idempotent_hit, _branch_live, _branch_parent_history, _branch_source_history, _branch_title, _branch_title_for, _build_branch_agent, _completed_turn, _completed_turn_prefix, _parent_turn_live, _visible_branch_history
- `tui_gateway.methods_session_control`: _.session.control, _.session.control.read, _dispatch_command, _dispatch_envelope, _execute_heartbeat_action, _execute_manager_action, _execute_subgoal_action, _manager_error_message, _validate_action_args
- `tui_gateway.methods_session_interrupt`: _.session.interrupt, _apply_correction, _note_turn_pause, _note_user_input, _queue_correction, _recover_unreachable_compute_host_turn, _resume_wake_after_interrupt
- `tui_gateway.methods_session_model_guard`: create_overrides, model_override_conflict
- `tui_gateway.methods_session_seed`: _discard_unadmitted, _persist_branch, _seed_branch_row, _seed_row
- `tui_gateway.methods_slash`: _usage_nous_fields
- `tui_gateway.methods_subagents`: _.subagent.interrupt, _.subagent.list, _.subagent.tail, _child_session_id, _failed_delegations, _owned_subagent_record, _visible_subagent_records
- `tui_gateway.methods_tools`: _.commands.catalog, _.list, _.process.kill, _.rollback.diff, _.rollback.list, _.rollback.restore, _.shell.exec, _.skills.reload, _.slash.exec, _.tools.show, _cmd_exec_session, _notify_catalog_refreshed, _profile_skill_command, _skill_dispatch_or_refuse, _slash_worker_for, _worker_refused_skill
- `tui_gateway.methods_voice`: _.client.activity, _.client.capabilities, _.ping
- `tui_gateway.model_switch`: _lazy_info_route
- `tui_gateway.owner_forward`: _Relay.__init__, _Relay._pending, _Relay._relay, _Relay._run, _Relay._submit, _Relay.run, _payload_for, discover_owner, forward_prompt, forwardable
- `tui_gateway.profile_roster_cache`: cached_session_fields, cached_ui_meta_fields, profile_yaml_signature
- `tui_gateway.prompt_attachments`: _allowed_image_extensions, _decode_attach_payload, _queue_attached_image, _session_images_dir
- `tui_gateway.rpc_dispatch`: _undo_target_error
- `tui_gateway.server`: _default_session_cwd, _enable_gateway_prompts, _image_meta, _live_session_identity, _open_requests, _pending_connection_request_payload
- `tui_gateway.session_auto_continue`: _ac_try_correction, _auto_continue_config, _auto_continue_note, _handle_busy_submit, _interrupt_busy_session, _maybe_schedule_auto_continue, _persist_queued_user_row, _session_compression_in_flight
- `tui_gateway.session_history`: _coerce_seed_history, _expand_skill_invocation_for_replay, _history_text_only_part, _is_text_only_busy_payload, _record_inflight_correction
- `tui_gateway.session_lifecycle`: _close_session_rpc, _reattach_refusal
- `tui_gateway.session_reaper`: _schedule_session_cap_enforcement
- `tui_gateway.session_registry`: _agent_build_wait_cap, _any_live_session_claims_key, _carried_text_anchor, _carried_text_key, _claim_or_reuse_live, _claim_parked_runtimes, _deferred_session_record, _durable_ids, _fallback_session_info, _finalize_superseded_runtimes, _history_row_id, _is_server_minted_key, _lazy_resume_info, _legacy_display_anchor, _live_profile_matches, _live_session_payload, _live_visible_history, _load_resume_transcript, _maybe_notify_auto_prune, _new_session_key, _read_resume_transcript, _reconcile_display_with_live, _schedule_agent_build, _schedule_resume_hydration, _wait_agent_for_prompt
- `tui_gateway.session_workdir`: _resolve_create_cwd, _set_session_cwd, _terminal_task_cwd, _workspace_cwd
- `tui_gateway.side_attachments`: check_session_files, parse_side_attachments
- `tui_gateway.store_handles`: _profile_session_db, _release_db
- `tui_gateway.tool_progress`: _attach_todo_state

**Only tests of Hermes call it.**

- `tui_gateway.agent_callbacks`: _prompt_text
- `tui_gateway.change_notice_log`: read_session_fingerprints
- `tui_gateway.change_watcher`: _reset_change_notice_state
- `tui_gateway.command_discovery`: clear_command_catalog_cache
- `tui_gateway.contracts.registry`: assert_complete
- `tui_gateway.event_replay`: reset_replay_state
- `tui_gateway.hosted_room_peer_transport`: FailoverHostedRoomPeerClient.__init__, FailoverHostedRoomPeerClient._call, FailoverHostedRoomPeerClient.active_link, FailoverHostedRoomPeerClient.bind_room_scope
- `tui_gateway.methods_groups`: start_hosted_room_service
- `tui_gateway.methods_profiles`: _live_count_field
- `tui_gateway.project_tree_paging`: clear_snapshots
- `tui_gateway.session_lifecycle`: _ws_session_is_orphaned

**It needs an open chat of the older server, and a gateway has none there.**

- `tui_gateway.methods_prompt`: _pdf_attach_source, _pdf_page_range

<!-- end of the list -->
