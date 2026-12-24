import json, os, re, time
from pathlib import Path
from persistence import ProfileScope
from persistence.sqlite import SQLiteBackend, _registry
from persistence.conversation import messages as m, sessions as s, lineage as l, usage as u, search as f
os.makedirs(T + "/home/profiles/a")
os.environ["HERMES_HOME"] = T + "/home/profiles/a"
scope = ProfileScope(T + "/home/profiles/a", "a")
back = SQLiteBackend({scope.hermes_home_key: Path(T + "/home/profiles/a/state.db")})
stores = back.open(scope)
def clean(value):
    text = value if isinstance(value, str) else repr(value)
    seen = {}
    text = re.sub(r"\b1[789]\d{8}\.\d+\b", "TIME", text)
    text = text.replace(T, "FOLDER")
    return re.sub(r"\b[0-9a-f]{32}\b", lambda one: "uid" + str(seen.setdefault(one[0], len(seen))), text)
def told(work):
    try:
        return clean(work())
    except Exception as error:
        return [type(error).__name__, clean(str(error))]
def new(id, source="cli", **more):
    return stores.sessions.create(s.NewSession(session_id=id, source=source, **more))
def say(id, role, content, at=None, **more):
    return stores.messages.append(id, m.NewMessage(role=role, content=content, timestamp=at, **more))


[new("s1", model="m"), say("s1", "user", "hello", 1000.5), told(lambda: stores.sessions.get("s1")), told(lambda: stores.sessions.get("none")), told(lambda: new("s1")), told(lambda: stores.sessions.create_exclusive(s.NewSession(session_id="s1", source="cli"))), told(lambda: stores.sessions.get("s1"))]

new("s1", model="big", cwd=T, session_key="agent:main:x", chat_id="5", chat_type="dm", thread_id="7", user_id="u", git_repo_root=T, model_config={"a": 1, "b": [None, 1.5]}, system_prompt="You are é", display_name="Name", origin={"platform": "x"}, transport_profile="t", profile_name="a")
new("s2", "telegram", parent_session_id="s1", lineage_kind=s.SessionLineageKind.BRANCH)
new("s3", "cli", parent_session_id="s1", lineage_kind=s.SessionLineageKind.DELEGATE)
new("s4", "cli", parent_session_id="s1", lineage_kind=s.SessionLineageKind.RESET)
[told(lambda: stores.sessions.get(i)) for i in ("s1", "s2", "s3", "s4")]

new("s1")
[told(lambda: stores.sessions.set_title("s1", t)) for t in ("One", "One", "  two\n lines ", "", None, "x" * 300, "a\x00b", "é" * 100)] + [stores.sessions.get_title("s1"), stores.sessions.get_title("none"), stores.sessions.get_title_source("s1")]

new("s1"); new("s2"); new("s3")
r = stores.sessions
[r.set_title("s1", "Plan"), told(lambda: r.set_title("s2", "Plan")), r.set_title("s2", "Plan #2"), r.next_title_in_lineage("Plan"), r.next_title_in_lineage("Plan #2"), r.next_title_in_lineage("Other"), told(lambda: r.get_by_title("Plan")), r.resolve_by_title("Plan"), r.resolve_by_title("no"), r.title_holder("Plan", excluding="s1"), r.title_holder("Plan", excluding="s2"), r.set_auto_title("s3", "Auto", source=s.TitleSource.LLM), r.set_auto_title("s1", "Auto2", source=s.TitleSource.DERIVED), r.get_title("s1"), r.get_title_source("s3"), r.set_title_source("s3", s.TitleSource.USER), r.get_title_source("s3"), told(lambda: r.title_by_id_or_key(session_id="s1", session_key=None)), told(lambda: r.set_title("none", "x"))]

new("s1"); new("s2")
r = stores.sessions
r.end("s1", "user_exit")
[told(lambda: r.get("s1")), r.reopen("s1"), told(lambda: r.get("s1").end_reason), r.promote_to_reset("s1"), told(lambda: r.get("s1").end_reason), told(lambda: r.reopen_if_explicitly_closed("s1")), told(lambda: r.end("none", "x")), r.retire_undrained_queue_rows("s2"), dict(r.lifecycle_statuses(["s1", "s2", "none"]))]

new("s1", model_config={"a": 1})
r = stores.sessions
[r.patch_model_config("s1", {"b": {"c": [1, 2]}, "a": None}), r.get("s1").model_config, r.get_model_config_value("s1", "b"), r.get_model_config_value("s1", "z", 5), r.patch_model_config_at_tip("s1", {"q": True}), r.session_ids_with_model_config_key("q"), r.recent_model_config_key_ids("q", 5), r.replace_session_config("s1", s.ReplaceSessionConfig({"n": 1}, "new")), told(lambda: r.get("s1")), told(lambda: r.patch_model_config("none", {"a": 1})), told(lambda: r.patch_model_config("s1", {"a": {1}}))]

new("s1", model="m")
r = stores.sessions
[told(lambda: r.update_model("s1", "m2")), r.set_runtime_lock("s1", s.RuntimeLock("m3", "p", {"x": 1}, "user", True)), r.set_yolo("s1", True), told(lambda: r.get("s1")), r.set_yolo("s1", False), r.set_runtime_lock("s1", s.RuntimeLock()), told(lambda: r.get("s1").model_config)]

new("s1", system_prompt="one"); new("s2")
r = stores.sessions
[r.count_with_stored_prompt(), r.update_system_prompt("s2", "two"), r.count_with_stored_prompt(), r.prompt_refresh_epoch("s1"), r.request_prompt_refresh("s1"), r.prompt_refresh_epoch("s1"), r.request_prompt_refresh(), r.prompt_refresh_epoch("s2"), r.update_system_prompt("s1", None), told(lambda: r.get("s1")), r.update_tool_pin("s1", {"tools": ["a"]}), told(lambda: r.get("s1"))]

new("s1"); new("s2", cwd=T + "/x")
r = stores.sessions
[told(lambda: r.update_cwd("s1", T + "/x", git_branch="main", git_repo_root=T)), told(lambda: r.get("s1")), told(lambda: r.publish_git_metadata("s1", cwd=T + "/x", generation=1, git_branch="b", git_repo_root=None)), r.backfill_repo_roots({T + "/x": T}), told(lambda: r.get("s2").git_repo_root), told(lambda: r.sessions_in_workspace(["s1", "s2"], T)), told(lambda: r.distinct_session_cwds()), r.backfill_session_owners(stamp="a"), r.backfill_acp_session_cwds(), r.retag_worker_sessions(T + "/x")]

new("s1"); new("s2", parent_session_id="s1", lineage_kind=s.SessionLineageKind.BRANCH)
r = stores.sessions
[r.set_archived("s1", True), r.set_archived("s1", True), r.set_archived("s1", False), r.set_pinned("s1", True), r.set_pinned("s1", True), r.set_hidden("s2", True), r.set_read("s1", False), r.set_read("s1", True), r.set_read("none"), r.unarchive_recoverable("s1"), told(lambda: r.get("s1")), told(lambda: r.get("s2"))]

new("abc1"); new("abc2"); new("xyz", session_key="k")
r = stores.sessions
[r.owns_session("abc1"), r.owns_session("no"), r.store_owner(), r.resolve_id("xy"), r.resolve_id("abc"), r.resolve_id("abc1"), r.resolve_id(""), r.resolve_id("a%"), r.is_kanban_owned("xyz"), r.declared_scope_identity("xyz"), r.longest_session_id(), r.records_created_surface(), told(lambda: r.first_session_started_at()), r.count_at_least(3), r.count_at_least(4), told(lambda: r.last_active("abc1"))]

for i in range(6):
    new("s%d" % i, ("cli", "telegram", "cron")[i % 3], model="m%d" % i, cwd=T + "/p%d" % (i % 2))
    for j in range(i):
        say("s%d" % i, ("user", "assistant")[j % 2], "text %d %d about the plan" % (i, j), 1000.0 + i * 10 + j)
r = stores.sessions
window = s.SessionWindow(10)
queries = [s.SessionQuery(), s.SessionQuery(sources=("cli",)), s.SessionQuery(exclude_sources=("cron",)), s.SessionQuery(min_message_count=2), s.SessionQuery(order=s.SessionOrder.LAST_ACTIVE), s.SessionQuery(cwd_prefix=T + "/p1"), s.SessionQuery(id_query="s3"), s.SessionQuery(search_text="4 1"), s.SessionQuery(include_archived=True, include_children=True, include_hidden=True)]
[told(lambda: [(e.session.session_id, e.preview, e.unread, e.last_active, e.lineage_root_id) for e in r.list_sessions(q, window)]) for q in queries] + [r.count_sessions(), r.count_sessions(s.SessionCountQuery(sources=("cli",))), r.count_sessions(s.SessionCountQuery(min_message_count=3))]

for i in range(4):
    new("s%d" % i, ("cli", "telegram")[i % 2], user_id="u")
    say("s%d" % i, "user", "question %d" % i, 1000.0 + i)
r = stores.sessions
[r.previews_for(["s0", "s1", "none"]), r.list_row("s1").source, told(lambda: r.summary("s2")), told(lambda: r.summary("s2", compact_rows=True)), r.count_by_source(), told(lambda: r.list_recent_sessions(s.RecentBrowseQuery())), told(lambda: r.search_sessions(s.SessionQuery(search_text="question 2"), s.SessionWindow(5))), told(lambda: r.search_by_id("s", limit=2)), r.count_empty(), told(lambda: r.live_listing_facts(["s0", "s1"])), told(lambda: r.picker_session_facts(["s0"], ["s1"]))]

new("cron_job1_20250101_101010", "cron"); new("cron_job1_20250102_101010", "cron"); new("s", "cli")
say("cron_job1_20250101_101010", "assistant", "done", 1000.0)
r = stores.sessions
[told(lambda: r.list_cron_job_runs("job1")), r.cron_run_identity("cron_job1_20250101_101010"), r.cron_run_identity("s"), r.list_skill_scaffolded_sessions(), told(lambda: r.list_unlinked_telegram_sessions(chat_id="5")), told(lambda: r.list_gateway_sessions())]

new("s1"); new("s2", parent_session_id="s1", lineage_kind=s.SessionLineageKind.DELEGATE); new("s3"); new("s4")
say("s1", "user", "x", 1.0); say("s3", "user", "x", 1.0)
r = stores.sessions
media = T + "/media"
[r.is_empty_candidate("s1"), r.is_empty_candidate("s4"), r.count_empty(), r.delete_targets("s1"), r.descendants("s1"), told(lambda: r.delete("s1", media_root=media)), r.get("s1"), r.get("s2"), told(lambda: r.delete("s1", media_root=media)), r.delete_if_empty("s3", media_root=media), r.delete_if_empty("s4", media_root=media), told(lambda: r.delete_many(["s3", "none"], media_root=media)), r.delete_empty(media_root=media), r.count_sessions()]

new("s1")
a = stores.messages
ids = [say("s1", "user", "one", 1000.0), say("s1", "assistant", "two", 1001.0, tool_calls=({"id": "c1", "type": "function", "function": {"name": "read", "arguments": "{}"}},), reasoning="why", finish_reason="tool_calls"), say("s1", "tool", {"a": [1, 2]}, 1002.0, tool_name="read", tool_call_id="c1"), say("s1", "user", [{"type": "text", "text": "part"}, {"type": "image_url", "image_url": {"url": "data:x"}}], 1003.0, platform_message_id="p1", display_metadata={"k": 1}, display_kind="note"), say("s1", "assistant", None, 1004.0), say("s1", "assistant", "", 1005.0)]
[ids, told(lambda: a.read_transcript("s1"))]

new("s1")
a = stores.messages
for i in range(8):
    say("s1", ("user", "assistant")[i % 2], "row %d" % i, 1000.0 + i)
R = m.TranscriptRead
reads = [R(limit=3), R(limit=3, latest=True), R(limit=2, offset=3), R(after_id=5), R(view=m.TranscriptView.ALL), R(view=m.TranscriptView.DISPLAY, limit=2, latest=True), R(tool_preview_chars=3), R(include_lineage=True)]
page = a.read_transcript_page("s1", R(view=m.TranscriptView.DISPLAY, limit=3, latest=True))
[told(lambda: [(x.id, x.content) for x in a.read_transcript("s1", q)]) for q in reads] + [told(lambda: a.read_transcript_page("s1", q)) for q in reads[:3]] + [told(lambda: a.read_transcript_page("s1", R(view=m.TranscriptView.DISPLAY, limit=3, latest=True, before_cursor=page.next_cursor)))]

new("s1")
a = stores.messages
for i in range(9):
    say("s1", ("user", "assistant", "tool")[i % 3], "row %d" % i, 1000.0 + i, tool_name="t" if i % 3 == 2 else None)
[a.active_message_ids("s1"), a.active_watermark("s1"), a.count_all(), a.display_count("s1"), a.conversation_revision("s1"), a.conversation_revision("s1", include_lineage=True), told(lambda: a.read_around("s1", 5, window=1)), told(lambda: a.read_anchored_view("s1", 5, window=1, bookend=2)), told(lambda: a.read_around("s1", 99)), a.latest_conversation_role("s1"), a.latest_dialogue_message("s1"), a.message_storage_state(3), a.message_storage_state(77), a.latest_row_id("s1"), a.latest_row_id("s1", role="assistant", offset=1), a.message_role("s1", 3), a.resolve_active_row_id("s1", 4), a.has_any_message(), a.has_platform_message_id("s1", "x")]

new("s1")
a = stores.messages
for i in range(7):
    say("s1", ("user", "assistant")[i % 2], "Row %d\nmore words" % i, 1000.0 + i)
[told(lambda: a.read_session_timeline("s1")), told(lambda: a.read_session_timeline("s1", limit=2)), told(lambda: a.read_session_timeline("s1", limit=2, after_row_id=3)), told(lambda: a.read_prompt_page("s1", 3, limit=2)), told(lambda: a.read_prompt_page("s1", 2)), told(lambda: a.read_display_message("s1", 3)), told(lambda: a.read_display_message("s1", 33))]

new("s1")
a = stores.messages
rows = [m.NewMessage("user", "a", 1.0), m.NewMessage("assistant", "b", 2.0, tool_calls=({"id": "c1", "type": "function", "function": {"name": "x", "arguments": "{\"q\": 1}"}},)), m.NewMessage("tool", "r", 3.0, tool_call_id="c1", tool_name="x")]
done = a.append_batch("s1", rows)
[clean(done), told(lambda: a.read_conversation("s1")), told(lambda: a.append_batch("s1", rows)), a.count_all(), told(lambda: a.append_batch("s1", [])), told(lambda: a.append_batch("none", rows)), told(lambda: a.append_batch("s1", rows, turn_lease_holder="h")), told(lambda: stores.sessions.get("s1"))]

new("s1")
a = stores.messages
for i in range(6):
    say("s1", ("user", "assistant")[i % 2], "row %d" % i, 1000.0 + i)
C = m.ConversationRequest
say("s1", "user", "again", 1010.0); say("s1", "user", "and again", 1011.0)
[told(lambda: a.read_conversation("s1", q)) for q in (C(), C(repair_alternation=True), C(include_row_ids=True), C(view=m.TranscriptView.DISPLAY), C(include_lineage=True))] + [told(lambda: a.read_resume_conversations("s1")), told(lambda: a.read_resume_with_prefix("s1")), a.assert_resume_safe("s1", max_messages=100), told(lambda: a.assert_resume_safe("s1", max_messages=2)), told(lambda: a.assert_resume_safe("s1", max_messages=2, tip_only=True))]

new("s1")
a = stores.messages
for i in range(6):
    say("s1", ("user", "assistant")[i % 2], "row %d" % i, 1000.0 + i)
N = m.NewMessage
[told(lambda: a.replace_transcript("s1", [N("user", "row 0", 1000.0), N("assistant", "new", 1001.0)], m.ReplaceMode.ARCHIVE_DROPPED)), told(lambda: a.read_transcript("s1", m.TranscriptRead(view=m.TranscriptView.ALL))), told(lambda: a.replace_transcript("s1", [N("user", "z", 5.0)], m.ReplaceMode.PRESERVE_EXISTING_ARCHIVE)), a.active_message_ids("s1"), a.count_all(), told(lambda: a.replace_transcript("s1", [N("user", "y", 5.0)], m.ReplaceMode.DESTRUCTIVE)), a.count_all(), a.clear_transcript("s1"), a.count_all(), a.has_any_message()]

new("s1")
a = stores.messages
for i in range(6):
    say("s1", ("user", "assistant")[i % 2], "row %d" % i, 1000.0 + i)
[told(lambda: a.plan_user_turn_rewind("s1", 1)), told(lambda: a.rewind_user_turn("s1", 1)), told(lambda: a.read_transcript("s1", m.TranscriptRead(view=m.TranscriptView.ALL))), told(lambda: a.rewind_user_turn("s1", 9)), told(lambda: a.rewind_user_turn("s1", 0, require_retryable=True)), a.active_message_ids("s1"), told(lambda: a.read_conversation("s1")), told(lambda: stores.sessions.get("s1"))]

new("s1")
a = stores.messages
for i in range(8):
    say("s1", ("user", "assistant")[i % 2], "row %d" % i, 1000.0 + i)
N = m.NewMessage
done = told(lambda: a.compact("s1", [N("user", "summary", 1006.5, compressed_summary=True), N("user", "row 6", 1006.0), N("assistant", "row 7", 1007.0)], watermark=a.active_watermark("s1"), carried_tail_count=2, model_config_patch={"z": 1}))
[done, told(lambda: a.read_transcript("s1", m.TranscriptRead(view=m.TranscriptView.ALL))), told(lambda: a.read_conversation("s1", m.ConversationRequest(view=m.TranscriptView.DISPLAY))), a.display_count("s1"), told(lambda: a.read_resume_conversations("s1")), told(lambda: a.compact("s1", [N("user", "x", 1.0)], watermark=m.Watermark(2))), told(lambda: stores.sessions.get("s1"))]

new("s1")
a = stores.messages
one = say("s1", "user", "hello", 1000.0); two = say("s1", "assistant", "hi", 1001.0)
[told(lambda: a.set_reaction("s1", two, "👍", author="user")), told(lambda: a.set_reaction("s1", two, "🎉", author="bot")), told(lambda: a.take_unseen_reactions("s1")), a.take_unseen_reactions("s1"), told(lambda: a.set_reaction("s1", two, None, author="user")), a.set_reaction("s1", 99, "x", author="user"), told(lambda: a.read_transcript("s1"))]

new("s1")
a = stores.messages
one = say("s1", "user", "hello", 1000.0); two = say("s1", "assistant", "hi", 1001.0); say("s1", "user", "note", 1002.0, display_kind="note")
[a.set_user_message_content("s1", one, "hello 2", {"k": 1}), a.set_user_message_content("s1", 77, "x"), a.set_latest_matching_message_display_kind("s1", role="assistant", content="hi", display_kind="kind", display_metadata={"q": 2}), a.merge_message_display_metadata("s1", two, display_kind=None, display_metadata={"r": 3}), told(lambda: a.set_latest_user_api_content("s1", "note", "api")), told(lambda: a.set_message_api_content("s1", one, "hello 2", "api 1")), a.deactivate_messages_by_display_kind("s1", "note"), a.deactivate_message("s1", two), a.deactivate_message("s1", two), told(lambda: a.read_transcript("s1", m.TranscriptRead(view=m.TranscriptView.ALL)))]

new("s1")
a = stores.messages
[a.read_compression_cooldown("s1", 5.0), a.record_compression_cooldown("s1", 100.0, "bad"), a.read_compression_cooldown("s1", 5.0), a.read_compression_cooldown("s1", 500.0), a.read_compression_cooldown_snapshot("s1"), a.clear_compression_cooldown("s1"), a.read_compression_cooldown_snapshot("s1"), a.restore_compression_cooldown("s1", m.CooldownSnapshot(True, 7.0, "x")), a.read_compression_cooldown_snapshot("s1")]

new("s1")
a = stores.messages
say("s1", "user", "do", 1000.0)
[told(lambda: a.append_delegation_delivery("s1", m.DelegationDelivery("result", {"delegation_id": "d1"}))), told(lambda: a.append_completion_note("s1", "adm", "done", "completion", {"x": 1})), told(lambda: a.append_completion_note("s1", "adm", "done", "completion", {"x": 1})), a.pending_reply_holds("s1"), told(lambda: a.settle_reply_visibility("s1", 1, turn_id="t", hidden=True)), told(lambda: a.retain_refused_turn_for_display("s1", notice="no")), told(lambda: a.read_transcript("s1", m.TranscriptRead(view=m.TranscriptView.ALL)))]

new("s1")
a = stores.messages
say("s1", "user", "go", time.time())
say("s1", "assistant", "", time.time(), tool_calls=({"id": "c1", "type": "function", "function": {"name": "terminal", "arguments": "{\"command\": \"ls\"}"}}, {"id": "c2", "type": "function", "function": {"name": "todo", "arguments": "{}"}}))
say("s1", "tool", "BLOCKED: no", time.time(), tool_name="terminal", tool_call_id="c1")
say("s1", "tool", "{\"todos\": [{\"id\": \"1\", \"content\": \"x\", \"status\": \"pending\"}]}", time.time(), tool_name="todo", tool_call_id="c2")
say("s1", "assistant", "see https://github.com/a/b/pull/5", time.time())
[list(a.terminal_tool_call_payloads(since_ts=0)), list(a.blocked_tool_result_payloads(since_ts=0)), a.latest_todo_result("s1", max_chars=1000), a.latest_todo_result("s1", max_chars=3), a.find_pr_url_hits(["s1"]), list(a.spillover_reference_rows()), told(lambda: a.purge_stale_tool_call_markers(dry_run=True)), told(lambda: a.purge_stale_tool_call_markers(backup=False))]

new("s1")
a = stores.messages
for i in range(6):
    say("s1", ("user", "assistant")[i % 2], "row %d" % i, 1000.0 + i)
[a.display_index_complete("s1"), a.ensure_display_index("s1"), a.display_index_complete("s1"), told(lambda: a.display_generations("s1", ["s1"])), told(lambda: a.transcript_segment_page("s1", latest=True, after=None, count=2)), told(lambda: a.transcript_segment_page("s1", latest=False, after=(1, 1), count=3)), told(lambda: a.transcript_handoff_rows([1, 2], ["s1"])), a.transcript_tool_calls_before(["s1"], 5), told(lambda: a.transcript_cursor_state("s1", 4, ["s1"])), told(lambda: a.transcript_handoffs_shown_before("s1", 3, []))]

new("s1", "telegram", session_key="k"); new("s2")
a = stores.messages
say("s1", "user", "the red fox jumps", 1000.0); say("s1", "assistant", "over the lazy dog", 1001.0); say("s2", "user", "red car and red bus", 1002.0); say("s2", "tool", "fox in a tool", 1003.0, tool_name="web"); say("s2", "user", "日本語のテキスト", 1004.0)
q = stores.search
S = f.SearchSort
[told(lambda: q.search_messages(t)) for t in ("red", "fox", "red fox", "\"lazy dog\"", "red OR dog", "red NOT car", "日本", "a-b", "", "*", "re*", "nothing")] + [told(lambda: q.search_messages("red", **o)) for o in ({"source_filter": ["telegram"]}, {"exclude_sources": ["telegram"]}, {"role_filter": ["assistant"]}, {"limit": 1}, {"offset": 1}, {"sort": S.NEWEST}, {"sort": S.OLDEST}, {"fields": ["session_id"]}, {"after_ts": 1001}, {"before_ts": 1001}, {"session_ids": ["s2"]})] + [q.any_term_query("red fox"), q.any_term_query("red"), q.search_index_rebuild_status(), q.rebuild_search_index(), q.retry_deferred_search_recovery()]

new("s1", model="m")
g = stores.usage
U = u.UsageDelta
g.queue_usage("s1", U(u.TokenCounts(10, 20, 3, 4, 5), 1, 0.5, 0.25, "ok", "src", "v1", u.BillingRoute("m", "p", "http://x", "api")))
g.queue_usage("s1", U(u.TokenCounts(1, 2), 1, 0.1, route=u.BillingRoute("n", "p")))
[g.flush_usage(), told(lambda: stores.sessions.get("s1")), g.record_auxiliary_usage("s1", "title", model="t", billing_provider="p", tokens=u.TokenCounts(5, 6), estimated_cost_usd=0.01), g.auxiliary_usage_by_task("s1"), g.set_billing_route("s1", provider="q", base_url="http://y"), g.recent_route("s1"), g.usage_totals(), g.usage_totals(u.UsageTotalsQuery(0, True)), told(lambda: g.prompt_cache_clock("s1")), g.prompt_cache_generation("s1"), told(lambda: g.record_auxiliary_usage("none", "x"))]

new("s1", model="m")
a, b = stores.messages, stores.lineage
for i in range(4):
    say("s1", ("user", "assistant")[i % 2], "row %d" % i, 1000.0 + i)
child = l.CompressionChild("s2", "cli", "m", {"k": 1}, "prompt", T, "a")
[told(lambda: b.publish_compression_child("s1", child, [m.NewMessage("user", "summary", 1003.5, compressed_summary=True)])), told(lambda: b.publish_compression_child("s1", child, [m.NewMessage("user", "summary", 1003.5)], require_compression_lease=False)), told(lambda: stores.sessions.get("s1")), told(lambda: stores.sessions.get("s2")), b.tip("s1"), b.tip("s2"), b.lineage("s2"), b.chain("s1"), b.conversation_root("s2"), b.tool_rotation_root("s2"), b.is_fork_child("s2"), b.resolve_resume_target("s1"), b.resume_lineage_ids("s2"), b.delegated_child_lineage_ids("s1"), b.delegate_descendant_ids("s1"), dict(b.current_segments(["s1", "s2"])), told(lambda: b.ancestor_display_prefix("s2")), told(lambda: a.read_resume_with_prefix("s2")), told(lambda: a.read_transcript("s2", m.TranscriptRead(view=m.TranscriptView.DISPLAY, include_lineage=True))), told(lambda: [(e.session.session_id, e.lineage_root_id, e.lineage_ids) for e in stores.sessions.list_sessions(s.SessionQuery(), s.SessionWindow(5))])]

new("s1"); b = stores.lineage
[b.set_compression_fallback_streak("s1", 2), b.compression_fallback_streak("s1"), b.set_compression_ineffective_count("s1", 3), b.compression_ineffective_count("s1"), b.set_compression_overload_streak("s1", 4), b.increment_compression_overload_streak("s1"), b.compression_overload_streak("s1"), b.set_compression_recovery_deadline("s1", 99.5), b.compression_recovery_deadline("s1"), b.set_compression_recovery_deadline("s1", None), b.compression_recovery_deadline("s1"), b.reopen_orphaned_compression("s1"), b.finalize_orphaned_compression_children(), b.stamp_legacy_compression_chains(), b.increment_compression_overload_streak("none")]
