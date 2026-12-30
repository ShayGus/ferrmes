"""Asks Hermes v1.0.8 what is right for the tool `terminal` of the Rust package `ferrmes-terminal-tool`.

    terminal_oracle.py HERMES answers FILE      prints FILE with new answers
    terminal_oracle.py HERMES data FOLDER       writes the texts and the name lists that the package takes from Hermes

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. FILE is `texts.json`, `sessions.json` or `log.json` in
`crates/terminal-tool/tests/hermes`, and FOLDER is `crates/terminal-tool/src/data`.

`texts.json` has lists of cases. The name of a list is the function of Hermes that answers its cases, and this program
writes the answer of a case to its "expected". To add a case, write it without one. Most cases are the calls that the
tests of Hermes make (MIT, see HERMES-LICENSE).

`sessions.json` has chats. Each chat gets its own Python process and its own new folder `<root>`, with `home`,
`home/.hermes`, `work` and `bin`. The commands really run. A chat has:

    env, config        more variables of the process, and the text of `config.yaml`
    files, dirs        what is in `<root>` before the first call. A file that starts with `#!` is a program
    programs           names of the stand-ins under "programs", which go to `bin`. `a:b` puts the stand-in `a` there with
                       the name `b`. No chat uses the real `sudo`
    sudo_answers       what the user types when Hermes asks for the password of `sudo`. Without it, nobody can answer
    users              more people, each with such a list. A call with "user" comes from one of them
    plugin_secrets     names that a plugin keeps its secrets under
    calls              the calls of the chat, one after the other

A call has "args", the arguments of the tool, or one of these:

    kill               stops this program in the background, as `process_manage` does. They count from 0
    poll               gives the exit code and the output of each program in the background
    sql                runs a statement in `verification_evidence.db`, and gives its rows
    limit_for_files    the seconds that a tool for files gives one of its commands in the shell of the chat

More fields of a call are "pause", the seconds before it, "stop_after", the seconds until the user stops it,
"stop_at_question" for a stop while the check for a permission waits, "verdict", what that check says (else: allowed),
"session", the platform and the `session_key` of its turn, and "id", the id of the session.

`<long>` in a call stands for a word of 140,000 letters, which the system does not take as one argument. `<SYNTH_API_KEY>`
stands for a synthetic key-shaped string built from parts at run time so no file in the repository holds one.

A call can have half of a surrogate pair (`\\ud83d`). The error of Python for it has a place in the script around the command,
and the script has the path of `<root>` and the numbers of three open files. So `<root>` always has 18 characters, and the
numbers have two digits, as in a Hermes with a gateway.

The answer of a call is the text that the model gets. `<root>`, `<id>`, `<pid>`, `<file>` and `<time>` stand for what is new
in each run, `<line>` for a bash error line number that varies with the bash version, and a traceback has only its first and its last line. Give each command with a long output its own chat: Hermes
names the file for the whole output after the second, and a second file with the same name in one chat gets lost.

A program that gets the signal INT must wait with `read -t` and not with `sleep`: bash drops an INT that comes while it waits
for another program, so the answer of Hermes would change from run to run.

`log.json` has chats too. The program also writes the lines of the log of each one, up to the end of Hermes, to its "log".
"""

import contextlib
import json
import logging
import os
import pwd
import re
import signal
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest import mock

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)
# A shell starts a program with `&` so that it ignores INT. The commands of the chats would then ignore it too.
signal.signal(signal.SIGINT, signal.default_int_handler)

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}


# --- texts.json ---


def text_answers():
    import hermes_constants
    from approval.detection import shell_heredoc
    from agent import coding_context, redact_vault_values, verification_evidence, verification_stop
    from agent.redaction.exact_stream import ExactValueStreamScrubber
    from gateway import session_context
    from utils import fast_safe_load
    from terminal_backends import environment, environment_output, local_env_policy, pty_query_responder, sudo, sudo_askpass
    from terminal_backends import environment_session_env as scripts
    from tools import terminal_hints, terminal_tool, terminal_tool_guards, terminal_tool_result
    from tools.registry import registry
    from utils.text import strip_ansi

    def trailing_amp(case):
        # The rules for permissions are not a part of this package. Here both forms of a command need the same.
        with mock.patch.object(terminal_tool_guards, "_approval_identity", lambda command: ()):
            return terminal_tool_guards.trailing_amp_background_command(case["command"])

    def pty_queries(case):
        terminal = pty_query_responder.PtyQueryResponder(rows=case["rows"], cols=case["columns"])
        parts = [terminal.process(chunk.encode("latin-1")) for chunk in case["chunks"]]
        return {
            "output": [part[0].decode("latin-1") for part in parts],
            "reply": [part[1].decode("latin-1") for part in parts],
            "rest": terminal.flush().decode("latin-1"),
        }

    def fds(script):
        """Numbers in place of the tokens for three pipes. Hermes takes the next free ones of its process, and the package
        always takes these."""
        for number, token in ((39, scripts._secret_fd_token), (38, scripts._secret_src_token), (37, scripts._secret_restore_token)):
            script = script.replace(token("chat"), str(number))
        return script

    def script_facts(case):
        quote = environment.BaseEnvironment._quote_cwd_for_cd
        snapshot = case["snapshot"]
        return {
            "quoted_cwd": quote(case["cwd"]),
            "quoted_snap": quote(snapshot),
            "snap_tmp_template": quote(snapshot + environment._SNAP_TMP_SUFFIX),
            "cwd_marker": scripts._cwd_marker("chat"),
            "secret_fd": scripts._secret_fd_token("chat"),
            "secret_names": sorted(case["secret_names"]),
            "secret_gen": "generation",
            "secret_src": scripts._secret_src_token("chat"),
            "secret_restore": scripts._secret_restore_token("chat"),
        }

    def command_script(case):
        return fds(scripts._wrap_command_script(
            case["command"], passthrough_names=sorted(case["excluded"]), snapshot_ready=case["has_snapshot"],
            persist_env=case["keeps_exports"], pipe_marker=scripts._pipe_marker("chat"),
            cwd_fallback_marker=scripts._cwd_fallback_marker("chat") if case["falls_back"] else "", **script_facts(case)))

    def key_names(case):
        """For each name: is it a secret of Hermes itself, is it always hidden, is it a key of a provider."""
        (Path(os.environ["HERMES_HOME"]) / "config.yaml").write_text(case["config"])
        with mock.patch.dict(os.environ, case["env"]):
            return {
                name: [
                    local_env_policy._is_hermes_internal_secret(name),
                    local_env_policy._is_always_strip(name),
                    local_env_policy._is_provider_env_blocklisted(name),
                ]
                for name in case["names"]
            }

    def in_new_folder(answer):
        """`<root>` is a new folder with the "dirs" and the "files" of the case, `<account>` the home of this account, and "env"
        is the whole environment of Hermes."""
        def answer_in_folder(case):
            account = pwd.getpwuid(os.getuid()).pw_dir
            with tempfile.TemporaryDirectory(prefix="home-") as folder:
                root = str(Path(folder).resolve())
                case = json.loads(as_json(case).replace("<root>", root).replace("<account>", account))
                for name in case.get("dirs", []):
                    Path(root, name).mkdir(parents=True)
                for name, text in case.get("files", {}).items():
                    # A large file is a short text and how many times it stands there.
                    text = text if isinstance(text, str) else text[0] * text[1]
                    Path(root, name).write_text(text, newline="")
                # Python looks for its temporary folder only once.
                with mock.patch.dict(os.environ, case["env"], clear=True), mock.patch.object(tempfile, "tempdir", None):
                    answered = as_json(answer(case))
            return json.loads(answered.replace(root, "<root>").replace(account, "<account>"))
        return answer_in_folder

    def subprocess_home(case):
        """"child" is what the environment of the command has more than the one of Hermes."""
        child = {**case["env"], **case.get("child", {})}
        # Hermes cleans its temporary folder in another process, which would make a part of `<root>` again after the case.
        with (mock.patch.object(hermes_constants, "is_container", lambda: case.get("container", False)),
              mock.patch.object(hermes_constants, "_prune_scratch_dir_once", lambda scratch: None)):
            hermes_constants.apply_subprocess_home_env(child)
        names = ("HOME", "HERMES_REAL_HOME", "TMPDIR", "TMP", "TEMP", "HERMES_SCRATCH_DIR")
        return {name: child.get(name) for name in names}

    def path_home(case):
        try:
            return str(Path.home())
        except RuntimeError as error:
            return f"RuntimeError: {error}"

    def evidence(case):
        """The project around "cwd", and what each run proves: a command, its exit code, and the codes of its pipeline."""
        facts = coding_context.project_facts_for(case["cwd"]) if hides_no_error(case) else None
        proofs = [
            verification_evidence.classify_verification_command(
                command, cwd=case["cwd"], exit_code=code, pipeline_status=pipeline)
            for command, code, pipeline in case["runs"]]
        return {
            "project": facts and [facts["root"], facts["verifyCommands"]],
            "proofs": [proof and [proof.status, proof.kind, proof.scope, proof.canonical_command] for proof in proofs]}

    def hides_no_error(case):
        """The ledger takes an error of Python for "no project"."""
        return verification_evidence._project_facts(case["cwd"]) is not None

    def verify_on_stop(case):
        session_context.reset_session_vars()
        if "session" in case:
            session_context.set_session_vars(**case["session"])
        with mock.patch.dict(os.environ, case["env"]):
            return verification_stop.verify_on_stop_enabled(fast_safe_load(case["config"]))

    def bounded_output(case):
        """The text comes in pieces of the same length, so a key or a mark can be in two of them."""
        for value in case["secrets"]:
            redact_vault_values.register_vault_redaction_value(value)
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder, "output", "out-1.log")
            output = environment_output._BoundedOutputCollector(
                case["max_chars"], spill_path=file, control_marker=case["leading"], scrubber=ExactValueStreamScrubber(),
                trailing_markers=tuple(case["trailing"]), watch=environment._SUDO_WATCH)
            text = "".join(part * times for part, times in case["text"])
            for start in range(0, len(text), case["piece"]):
                output.append(text[start:start + case["piece"]])
            shown = output.render(suffix=case["suffix"])
            whole = file.open(encoding="utf-8", newline="").read() if output.close_spill() else None
        redact_vault_values.clear_vault_redaction_values()
        return {
            "output": shown, "total": output.total_chars, "leading": output.control_value,
            "marked": dict(sorted(output.control_lines.items())), "seen": sorted(output.seen),
            "file": whole if whole is None or len(whole) < 400 else [len(whole), whole[-80:]],
        }

    def registration(case):
        entry = registry.get_entry("terminal")
        return {
            "schema": entry.schema, "toolset": entry.toolset, "emoji": entry.emoji,
            "max_result_size_chars": float(entry.max_result_size_chars), "compat_args": sorted(entry.compat_args),
            "deadline_floors": [entry.deadline_floor(args) for args in case["args"]],
        }

    def of(function, *names):
        return lambda case: function(*(case[name] for name in names))

    guards, result = terminal_tool_guards, terminal_tool_result
    return {
        "validate_workdir": of(guards._validate_workdir, "workdir"),
        "command_requires_pipe_stdin": of(terminal_tool._command_requires_pipe_stdin, "command"),
        "foreground_background_guidance": of(guards._foreground_background_guidance, "command"),
        "trailing_amp_background_command": trailing_amp,
        "strip_inert_heredoc_bodies": of(shell_heredoc.strip_inert_heredoc_bodies, "command"),
        "interpret_exit_code": of(result._interpret_exit_code, "command", "exit_code"),
        "annotate_masked_success": of(terminal_hints.annotate_masked_success, "command", "output"),
        "annotate_failure": of(terminal_hints.annotate_failure, "command", "exit_code", "output"),
        "strip_ansi": of(strip_ansi, "text"),
        "rewrite_real_sudo_invocations": of(sudo._rewrite_real_sudo_invocations, "command", "askpass"),
        "rewrite_compound_background": of(sudo._rewrite_compound_background, "command"),
        "sudo_wrong_password_failure": of(sudo._sudo_wrong_password_failure, "output"),
        "has_own_stdin_or_askpass": of(sudo_askpass.has_own_stdin_or_askpass, "command"),
        "sudo_command_words": of(sudo_askpass.sudo_command_words, "command"),
        "has_background_sudo": of(sudo_askpass.has_background_sudo, "command"),
        "build_prologue": lambda case: sudo_askpass.fill_timeout_token(
            sudo_askpass.build_prologue(
                case["count"], sudo_askpass.SUDO_ASKPASS_TIMEOUT_TOKEN, case["background"], sudo_words=tuple(case["words"])),
            case["timeout"]),
        "quote_cwd_for_cd": of(environment.BaseEnvironment._quote_cwd_for_cd, "cwd"),
        "split_cwd_marker": of(scripts._split_cwd_marker, "output", "marker"),
        "wrap_command_script": command_script,
        "snapshot_bootstrap_script": lambda case: fds(scripts._snapshot_bootstrap_script(
            excluded_names=sorted(case["excluded"]), **script_facts(case))),
        "pty_queries": pty_queries,
        "bounded_output": bounded_output,
        "registration": registration,
        "key_names": key_names,
        "apply_subprocess_home_env": in_new_folder(subprocess_home),
        "path_home": in_new_folder(path_home),
        "classify_verification_command": in_new_folder(evidence),
        "verify_on_stop_enabled": verify_on_stop,
    }


# --- sessions.json ---


def session_env(root, env):
    return {
        "HOME": f"{root}/home",
        "HERMES_HOME": f"{root}/home/.hermes",
        # The stand-ins come first here and in `.profile`, because the files of the system can change `PATH`.
        "PATH": f"{root}/bin:/usr/bin:/bin",
        "LANG": "C.UTF-8",
        "TERMINAL_CWD": f"{root}/work",
        **env,
    }


def prepare(root, session, programs):
    for name in ("home/.hermes", "work", "bin", "program", *session.get("dirs", [])):
        (root / name).mkdir(parents=True, exist_ok=True)
    files = {
        "home/.profile": f"export PATH={root}/bin:/usr/bin:/bin\n",
        "home/.hermes/config.yaml": session.get("config", ""),
        **{f"bin/{name.split(':')[-1]}": programs[name.split(":")[0]] for name in session.get("programs", [])},
        **session.get("files", {}),
    }
    for name, text in files.items():
        (root / name).write_text(text)
        (root / name).chmod(0o755 if text.startswith("#!") else 0o644)


def session_answers(session, programs):
    """The answers of one chat, from a Python process of its own."""
    with tempfile.TemporaryDirectory(prefix="chat-", dir="/tmp") as folder:
        root = Path(folder).resolve()
        synth_key = "-".join(("sk", "proj", "Ab3dEf6hIj9kLm2nOp5q" * 2))
        session = json.loads(
            json.dumps(session)
            .replace("<root>", str(root))
            .replace("<long>", "x" * 140_000)
            .replace("<SYNTH_API_KEY>", synth_key)
        )
        prepare(root, session, programs)
        run = subprocess.run(
            [sys.executable, __file__, str(Path(HERMES).resolve()), "session"], input=json.dumps(session), text=True,
            capture_output=True, cwd=root, env=session_env(root, session.get("env", {})), check=False)
        if run.returncode:
            raise SystemExit(f"{session['name']}: {run.stderr}")
        answers, log = json.loads(run.stdout.splitlines()[-1])
        return [shown(answer, root) for answer in answers], [shown(line, root) for line in log]


def short_traceback(text):
    """Without the lines of the Python source of Hermes. A port has none, and they hold the paths of this computer."""
    return "".join(line for line in text.splitlines(keepends=True) if not line.startswith("  "))


def shown(answer, root):
    if '"traceback"' in answer:
        fields = json.loads(answer)
        answer = as_json({**fields, "traceback": short_traceback(fields["traceback"])})
    elif "Traceback (most recent call last):" in answer:
        answer = short_traceback(answer)
    answer = answer.replace(str(root), "<root>")
    answer = re.sub(r"\bproc_[0-9a-f]+\b", "<id>", answer)
    answer = re.sub(r'"pid": \d+', '"pid": <pid>', answer)
    answer = re.sub(r"\bpid \d+", "pid <pid>", answer)
    answer = re.sub(r"\bsession=[0-9a-f]{12}\b", "session=<id>", answer)
    answer = re.sub(r"\b\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d{6})?\+00:00", "<time>", answer)
    answer = re.sub(r"(/usr/bin/bash: line )\d+(:)", r"\1<line>\2", answer)
    return re.sub(r"(/cache/terminal-output/)out-[\w-]+\.log", r"\1<file>", answer)


class Lines(logging.Handler):
    """The lines that the parts of the tool write in the log."""

    def __init__(self):
        super().__init__(logging.INFO)
        self.lines = []
        logging.getLogger().setLevel(logging.INFO)
        logging.getLogger().addHandler(self)

    def emit(self, record):
        if record.name.startswith(("tools.terminal", "terminal_backends.")):
            self.lines.append(f"{record.levelname} {record.name}: {logging.Formatter().format(record)}")


def run_session(session):
    """Runs in the process of the chat."""
    import hermes_constants
    from gateway import session_context
    from terminal_backends import local
    from terminal_backends.process_registry import process_registry
    from tools import context, terminal_tool

    log = Lines()
    # The folder with the program comes first in `PATH`.
    local._HERMES_BIN_DIR = f"{os.getcwd()}/program"
    for _ in range(10):
        os.open(os.devnull, os.O_RDONLY)
    # Each program of Hermes does this at its start. The prune of old files is a process of its own, and not a part of this.
    with mock.patch.object(hermes_constants, "_prune_scratch_dir_once"):
        hermes_constants.export_scratch_tmp_env()
    if session.get("plugin_secrets"):
        local.plugin_secret_env = lambda *_, **__: frozenset(session["plugin_secrets"])

    def person(typed):
        return lambda *_, **__: typed.pop(0)

    people = {name: person(typed) for name, typed in session.get("users", {}).items()}
    typed = session.get("sudo_answers")
    if typed is not None:
        people[None] = person(typed)
    if people:
        os.environ["HERMES_INTERACTIVE"] = "1"
    started = []

    def answer(call):
        if "kill" in call:
            return as_json(process_registry.kill_process(started[call["kill"]], source="process.kill").get("status"))
        if "poll" in call:
            programs = map(process_registry.get, started)
            # A shell says there which process it could not end.
            return as_json([
                program and [program.exit_code, re.sub(r"(?m)^(\[\d+\]) \d+", r"\1 <pid>", program.output_buffer)]
                for program in programs])
        if "sql" in call:
            with contextlib.closing(sqlite3.connect(Path(os.environ["HERMES_HOME"]) / "verification_evidence.db")) as ledger, ledger:
                return as_json(ledger.execute(call["sql"]).fetchall())
        if "limit_for_files" in call:
            from tools.builtin.files import tool as files  # not possible in a chat without a home folder
            return as_json(float(files._get_file_ops("chat").env.timeout))
        terminal_tool.set_sudo_password_callback(people.get(call.get("user")))
        session_context.reset_session_vars()
        session_context.declare_stateless_channel()
        if "session" in call:
            session_context.set_session_vars(**call["session"], async_delivery=False)
        verdict = call.get("verdict", {"approved": True})
        stopper = None
        if "stop_after" in call:
            stopper = threading.Timer(call["stop_after"], context.set_interrupt, (True, threading.current_thread().ident))
            stopper.start()

        def guards(*_, **__):
            if call.get("stop_at_question"):
                context.set_interrupt(True)
            return verdict

        with mock.patch.object(terminal_tool, "_check_all_guards", guards):
            chat = call.get("id", "chat")
            text = terminal_tool._handle_terminal(call["args"], task_id=chat, session_id=chat)
        if stopper:
            stopper.join()
        context.set_interrupt(False)
        started.extend(re.findall(r'"session_id": "(proc_[0-9a-f]+)"', text))
        return text

    answers = []
    for call in session["calls"]:
        time.sleep(call.get("pause", 0))
        answers.append(answer(call))
    # The programs in the background go with the folder of the chat.
    process_registry.kill_all()
    terminal_tool._atexit_cleanup()
    print()
    print(json.dumps([answers, log.lines]), flush=True)
    time.sleep(0.1)
    os._exit(0)


def as_json(value):
    return json.dumps(value, ensure_ascii=False)


def with_halves(text):
    """A file can have half of a surrogate pair only as `\\ud83d`."""
    return re.sub("[\ud800-\udfff]", lambda half: f"\\u{ord(half[0]):04x}", text)


def written(answered):
    """One line for each case."""
    parts = []
    for name, part in answered.items():
        if isinstance(part, list):
            parts.append(f'"{name}": [\n' + ",\n".join(map(as_json, part)) + "\n]")
        else:
            parts.append(f'"{name}": {as_json(part)}')
    return with_halves("{\n" + ",\n".join(parts) + "\n}\n")


def answered(file):
    given = json.loads(file.open(encoding="utf-8", newline="").read())
    given.pop("_meta", None)
    if file.name in ("sessions.json", "log.json"):
        with ThreadPoolExecutor(16) as threads:
            chats = threads.map(lambda session: session_answers(session, given["programs"]), given["sessions"])
            more = [{"expected": answers, "log": log} if file.name == "log.json" else {"expected": answers} for answers, log in chats]
            return {**given, "sessions": [{**session, **new} for session, new in zip(given["sessions"], more)]}
    answers = text_answers()
    return {name: [{**case, "expected": answers[name](case)} for case in cases] for name, cases in given.items()}


def write_data(folder):
    from hermes_cli import terminal_env
    from hermes_cli.config_defaults import DEFAULT_CONFIG
    from terminal_backends import local_env_policy, sudo_askpass
    names = local_env_policy._HERMES_PROVIDER_ENV_BLOCKLIST
    (folder / "provider_keys.txt").write_text("".join(f"{name}\n" for name in sorted(names)))
    # Hermes finds these in the folder of its plugins. A variable can name another folder.
    with mock.patch.dict(os.environ, {"HERMES_BUNDLED_PLUGINS": str(folder / "none")}):
        without = subprocess.run(
            [sys.executable, "-c", "from terminal_backends.local_env_policy import _HERMES_PROVIDER_ENV_BLOCKLIST as names; print(*names)"],
            cwd=HERMES, capture_output=True, text=True, check=True).stdout.split()
    (folder / "plugin_keys.txt").write_text("".join(f"{name}\n" for name in sorted(names - set(without))))
    (folder / "always_hidden_keys.txt").write_text("".join(f"{name}\n" for name in sorted(local_env_policy._ALWAYS_STRIP_KEYS)))
    (folder / "askpass_prologue.sh").write_text(sudo_askpass._PROLOGUE_TEMPLATE)
    (folder / "askpass_probe.sh").write_text(sudo_askpass.CAPABILITY_PROBE)
    usual = {
        name: terminal_env.terminal_env_value(value) for name, value in DEFAULT_CONFIG["terminal"].items()
        if terminal_env.terminal_config_value_is_bridgeable(name, value)}
    (folder / "settings.txt").write_text("".join(
        f"{name}={usual[name]}\n" if name in usual else f"{name}\n" for name in terminal_env.TERMINAL_CONFIG_ENV_MAP))


if __name__ == "__main__":
    if WORK == "answers":
        sys.stdout.write(written({"_meta": SOURCE, **answered(Path(ARGUMENTS[0]))}))
    elif WORK == "data":
        write_data(Path(ARGUMENTS[0]))
    elif WORK == "session":
        run_session(json.load(sys.stdin))
