import json, os
from pathlib import Path
from cron import blueprint_catalog, incidents, jobs, jobs_normalize, jobs_tristate, lifecycle_guard, notepad, scheduler, scheduler_delivery, scheduler_delivery_room, scheduler_preflight, scheduler_provider, script_reader, store_health, suggestions
def told(work):
    try:
        return work()
    except Exception as error:
        return [type(error).__name__, str(error)]
def of(job, *more):
    keys = ("name", "prompt", "schedule_display", "enabled", "state", "deliver", "skills", "skill", "script", "no_agent", "repeat", "model", "provider", "workdir", "enabled_toolsets", "context_from", "catch_up", "paused_reason", "last_status")
    return {key: job.get(key) for key in (*keys, *more)}

[told(lambda: jobs_normalize._normalize_job_optional_text(v)) for v in (None, "", "  x ", 5, ["a"])]

[told(lambda: jobs_normalize._normalize_base_url(v)) for v in (None, "", " https://x.y/ ", 5, "ftp://x")]

[told(lambda: jobs_normalize._normalize_str_list(v)) for v in (None, "", "a", [" a ", "", "a", 5], [], {"x": 1}, 7)]

[told(lambda: jobs_normalize._normalize_context_from(v)) for v in (None, "", "a", [" a ", "", "a"], [])]

[told(lambda: jobs_normalize._normalize_failure_deliver(v)) for v in (None, "", "local", " Telegram:5 ", "origin", "none", 5, ["a"])]

[told(lambda: jobs_tristate.normalize_catch_up(v)) for v in (None, "", True, False, "yes", "no", "x", 1, 0)]

[told(lambda: jobs_tristate.normalize_wrap_response(v)) for v in (None, "", True, False, "yes", "no", "x", 1, 0)]

os.makedirs(T + "/w")
[told(lambda: jobs._normalize_workdir(v)) for v in (None, "", T + "/w", "w", T + "/none", 5)]

[told(lambda: jobs._normalize_enabled_toolsets(v)) for v in (None, "", ["web", " terminal ", "", 5], "web", [], {"a": 1})]

[told(lambda: jobs._normalize_reasoning_effort(v)) for v in (None, "", "high", "HIGH", " low ", "none", "x", 5, False)]

with jobs.use_cron_store(Path(T)):
    made = jobs.create_job("Say hello", "every 2h", name="hello", deliver="local")
    found = jobs.get_job(made["id"])
    listed = jobs.list_jobs()
[of(made), found == made, len(listed), [n for n in sorted(os.listdir(T + "/cron")) if not n.startswith(".")], made["schedule"], made["next_run_at"] > made["created_at"]]

with jobs.use_cron_store(Path(T)):
    one = jobs.create_job("One", "0 9 * * *", name="one", repeat=3)
    two = jobs.create_job("Two", "30m", name="two", deliver="telegram:5")
    results = [of(jobs.pause_job("one", reason="later")), of(jobs.resume_job("one")), of(jobs.trigger_job(two["id"])), jobs.remove_job("two"), jobs.remove_job("nothing"), [job["name"] for job in jobs.list_jobs(include_disabled=True)]]
results

with jobs.use_cron_store(Path(T)):
    one = jobs.create_job("One", "every 1h", name="one")
    changed = jobs.update_job(one["id"], {"prompt": "Other", "schedule": "every 3h", "deliver": "origin"})
    wrong = [told(lambda: jobs.update_job(one["id"], change)) for change in ({"schedule": "nonsense"}, {"id": "x"}, {"repeat": "x"})]
[of(changed, "schedule"), wrong]

with jobs.use_cron_store(Path(T)):
    made = [jobs.create_job("A", "every 1h", name="same"), jobs.create_job("B", "every 1h", name="same")]
    results = [told(lambda: jobs.resolve_job_ref("same"))[0], told(lambda: jobs.resolve_job_ref("SAME"))[0], told(lambda: jobs.resolve_job_ref(made[0]["id"]))["prompt"], told(lambda: jobs.resolve_job_ref("x"))]
results

[told(lambda: jobs.create_job("A", s)) for s in ("nonsense", "", "every", "every 0m", "61 * * * *", "2020-01-01T00:00")]

with jobs.use_cron_store(Path(T)):
    made = jobs.create_job("A", "every 1h", name="a", repeat=2)
    jobs.mark_job_run(made["id"], True)
    first = jobs.get_job(made["id"])
    jobs.mark_job_run(made["id"], False, "it broke")
    second = jobs.get_job(made["id"])
[of(first), first["last_error"], second and of(second), second and second["last_error"]]

[told(lambda: lifecycle_guard.check_gateway_lifecycle("p", s)) for s in ("hello", "hermes gateway stop", "say hermes gateway restart now", "x; hermes gateway stop")]

[lifecycle_guard.contains_gateway_lifecycle_command(s) for s in ("ls -la", "hermes gateway stop", "echo hermes gateway stop", "sudo systemctl restart hermes-gateway", "systemctl --user stop hermes-gateway.service", "pkill -f 'hermes gateway'", "pkill python", "killall python3", "kill 5", "bash -c 'hermes gateway restart'", "cat <<EOF\nhermes gateway stop\nEOF", "launchctl unload ~/Library/LaunchAgents/ai.hermes.gateway.plist", "env X=1 hermes  gateway   stop", "hermes gateway status", "timeout 5 hermes gateway restart", "nohup hermes gateway stop &", "hermes \\\n gateway stop", "grep 'hermes gateway stop' file", "python -c 'import os; os.system(\"hermes gateway stop\")'")]

[lifecycle_guard.contains_host_interpreter_kill(s) for s in ("pkill python", "killall -9 python3", "pkill -f myscript.py", "kill 5", "taskkill /IM python.exe /F", "pkill -9 -x python3.11", "ls", "pkill -u me python")]

[lifecycle_guard.contains_launchctl_submit_command(s) for s in ("launchctl submit -l x -- y", "launchctl list", "ls", "sudo launchctl submit -l x")]

with open(T + "/a.sh", "w") as file:
    file.write("#!/bin/sh\nhermes gateway stop\n")
with open(T + "/b.sh", "w") as file:
    file.write("#!/bin/sh\necho hello\n")
[told(lambda: lifecycle_guard.scan_gateway_lifecycle(s)) for s in ("bash " + T + "/a.sh", "bash " + T + "/b.sh", ". " + T + "/a.sh", T + "/a.sh", "bash " + T + "/none.sh")]

with open(T + "/a.sh", "w") as file:
    file.write("#!/bin/sh\nbash " + T + "/b.sh\n")
with open(T + "/b.sh", "w") as file:
    file.write("#!/bin/sh\nhermes gateway restart\n")
[told(lambda: lifecycle_guard.scan_gateway_lifecycle("bash " + T + "/a.sh")), told(lambda: lifecycle_guard.check_gateway_lifecycle("p", "bash " + T + "/a.sh"))]

[told(lambda: scheduler._is_cron_silence_response(s)) for s in ("", "[SILENT]", " [silent] ", "Hello", "SILENT", "[SILENT] x", None)]

[scheduler_delivery.parse_bot_chat_deliver_token(s) for s in ("bot:a", "bot", "telegram:5", "bot-chat:x", "bot_chat:x:y", "")]

[told(lambda: scheduler_delivery_room.parse_room_deliver_token(s)) for s in ("room:a", "room", "room:", "telegram:5", "room:a:b", "")]

[scheduler_delivery._normalize_deliver_value(v) for v in (None, "", "local", ["a", "b"], ("a", " b "), "a, b", 5)]

[told(lambda: scheduler_delivery._is_known_delivery_platform(v)) for v in ("telegram", "slack", "nothing", "", "TELEGRAM")]

[told(lambda: scheduler_delivery._resolve_delivery_targets({"id": "a", "deliver": d})) for d in ("local", "telegram:5", "telegram:5:6", "slack:C1,telegram:7", "nothing:5", "telegram:-100:7")]

[told(lambda: scheduler_delivery._resolve_delivery_targets({"id": "a", "deliver": d, "origin": {"platform": "telegram", "chat_id": "9", "thread_id": "3"}})) for d in ("origin", "telegram", "telegram:9", "local", "origin,telegram:5")]

[scheduler_delivery._cron_display_name({"id": "abc", "name": n}) for n in ("x", "", None, "a\nb")]

[scheduler_delivery._should_wrap_cron_response({"id": "a", "wrap_response": v}, c) for c in ({}, {"cron": {"wrap_response": False}}) for v in (None, True, False)]

[scheduler_delivery._origin_thread_is(*t) for t in (({"thread_id": "3"}, "3"), ({}, "3"))]

[told(lambda: scheduler_preflight._preflight_check_delivery({"id": "a", "deliver": d})) for d in ("local", "telegram:5", "nothing:5", "origin")]

one = scheduler_provider.CronScheduler
[told(lambda: scheduler_provider.provider_supports_force_fire(5)), told(lambda: scheduler_provider.provider_supports_split_fire(5)), told(lambda: scheduler_provider.provider_claim_fire_kwargs(5, True))]

[script_reader.has_binary_magic(b) for b in (b"", b"#!/bin/sh", b"\x7fELF123", b"MZ12", b"\xcf\xfa\xed\xfe")]

with open(T + "/a.sh", "w") as file:
    file.write("hello\n")
[told(lambda: script_reader.read_script(T + p, 100)) for p in ("/a.sh", "/none", "")]

with jobs.use_cron_store(Path(T)):
    before = suggestions.list_pending()
    one = suggestions.add_suggestion(title="A", description="b", source="catalog", job_spec={"prompt": "x", "schedule": "every 1h"}, dedup_key="k")
    two = suggestions.add_suggestion(title="A", description="b", source="catalog", job_spec={"prompt": "x", "schedule": "every 1h"}, dedup_key="k")
    pending = suggestions.list_pending()
[before, one["title"], one["status"], two, len(pending)]

[told(lambda: blueprint_catalog.BlueprintSlot(*a)) for a in (("a", "text", "A"), ("a", "nothing", "A"), ("a", "enum", "A"))]

[(b.key, b.title, b.schedule_template if hasattr(b, "schedule_template") else None) for b in blueprint_catalog.CATALOG]

store_health.degraded_records()

[store_health.free_bytes(Path(T + "/none/x")), store_health.free_bytes(Path(T)) > 0]
