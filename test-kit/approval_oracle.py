"""Asks Hermes v1.0.8 what is right for the Rust package `ferrmes-approval`.

    approval_oracle.py HERMES CASES    prints the cases of a JSON file again, each with the answers of Hermes

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md), with
HOME and HERMES_HOME set to the `home` and `hermes_home` of the cases, and in the folder `/`.

The cases are in groups. A group has the name of a function in GROUPS, which gets the inputs of a case and returns the
answers. A command can be a list of parts, each with the number of times that it comes. The commands are made up, and
Hermes only reads them. The texts of Hermes are MIT, see HERMES-LICENSE.
"""

import inspect
import json
import logging
import os
import sys
import tempfile
from contextlib import contextmanager
from pathlib import Path

HERMES, CASES = sys.argv[1:]
sys.path.insert(0, HERMES)
logging.disable(logging.CRITICAL)

from agent import file_safety, redact
from approval import context, floors, gate, smart, threat_patterns, write_approval
from approval.detection import patterns, remote_vcs, sudo_stdin
from gateway import approval_actor, slash_access
from hermes_constants import reset_hermes_home_override, set_hermes_home_override


def command(cmd):
    return cmd if isinstance(cmd, str) else "".join(part * times for part, times in cmd)


def hardline(cmd):
    cmd = command(cmd)
    return {"result": patterns.detect_hardline_command(cmd), "incomplete": patterns.hardline_scan_incomplete(cmd)}


def dangerous(cmd):
    return {"result": patterns.detect_dangerous_command(command(cmd))}


def content_rules(cmd):
    return {"keys": patterns.detect_content_rule_keys(command(cmd))}


def sudo_stdin_guard(cmd, has_sudo_password):
    if has_sudo_password:
        os.environ["SUDO_PASSWORD"] = "made-up"
    try:
        return {"error": sudo_stdin.check_sudo_stdin_guard(command(cmd))}
    finally:
        os.environ.pop("SUDO_PASSWORD", None)


def remote_writes(cmd):
    return {"writes": remote_vcs.detect_remote_writes(command(cmd))}


def user_deny(cmd, patterns):
    read = context._get_approval_config
    context._get_approval_config = lambda: {"deny": patterns}
    try:
        return {"matched": floors._match_user_deny_rule(command(cmd))}
    finally:
        context._get_approval_config = read


def allowlist_shell_op(cmd):
    return {"has_op": floors._has_allowlist_shell_operator(cmd)}


def allowlist(cmd, entry):
    read = gate._permanent_set
    gate._permanent_set = lambda: {entry}
    try:
        return {"matched": floors._matching_permanent_allowlist_entry(cmd)}
    finally:
        gate._permanent_set = read


def strip_comments(cmd):
    return {"stripped": smart._strip_shell_comments(cmd)}


def path(path):
    name = os.path.basename(path)
    return {
        "write_denied": file_safety.is_write_denied(path),
        "write_denied_error": file_safety.get_write_denied_error(path),
        "write_approval_required": file_safety.is_write_approval_required(path),
        "write_approval_key": file_safety.write_approval_key(path),
        "read_block_error": file_safety.get_read_block_error(path),
        "is_credential_name": file_safety.is_credential_name(name),
        "is_project_env_basename": file_safety.is_project_env_basename(name),
        "is_blocked_device": file_safety.is_blocked_device_path(path),
        "is_pseudo_fs": file_safety.is_pseudo_filesystem_write_path(path),
    }


def threats(text, scope="all"):
    # The order of the signs that nobody sees is the order of a set.
    return {"finding": sorted(threat_patterns.scan_for_threats(command(text), scope))}


def skill_description(content):
    return {"description": write_approval._frontmatter_description(content)}


def aliases(key):
    return {"aliases": sorted(patterns._approval_key_aliases(key))}


def answerer(authority, actor, choice, admitted=True, extra=None, admins=None, allowed=()):
    """The policy is `extra`, or the one of a chat with these `admins` and commands."""
    policy = ()
    if admins is not None:
        policy = slash_access.SlashAccessPolicy(bool(admins), frozenset(admins), frozenset(allowed))
    commands = approval_actor.approval_commands(choice)
    return {"may": approval_actor.may_answer(authority, actor, policy, extra, commands, admitted=admitted)}


@contextmanager
def home_with(text):
    """Each file is in a home of its own, since Hermes answers a broken file with the last good one of its home."""
    before = os.environ["HERMES_HOME"]
    with tempfile.TemporaryDirectory() as home:
        Path(home, "config.yaml").write_text(text)
        os.environ["HERMES_HOME"] = home
        try:
            yield home
        finally:
            os.environ["HERMES_HOME"] = before


def transport(text):
    """The way to ask about a command, and what Hermes does when it fails."""
    with home_with(text):
        name, fallback = context._get_approval_transport_config()
    return {"transport": name, "fallback": fallback}


def config(text):
    """An answer is null where Hermes stops with an error."""
    settings = context._get_approval_config
    readers = {
        "mode": context._get_approval_mode,
        "timeout": context._get_approval_timeout,
        "cron_mode": context._get_cron_approval_mode,
        "single_query_mode": context._get_single_query_approval_mode,
        "unattended_mode": context._get_unattended_approval_mode,
        "denies_ls": lambda: floors._match_user_deny_rule("ls") is not None,
        "approvers": lambda: sorted(slash_access._coerce_id_list(context.prompt_authority()["approvers"])),
        "approvers_only": lambda: settings().get("approvers_only") is True,
        "breaker": gate._get_denial_breaker_threshold,
        "command_allowlist": lambda: sorted(gate._read_permanent_allowlist()),
        "redact_secrets": lambda: redacts_secrets(home),
    }
    with home_with(text) as home:
        return {name: or_nothing(read) for name, read in readers.items()}


def redacts_secrets(home):
    token = set_hermes_home_override(home)
    try:
        redact.resolve_profile_policy(home)
        return redact._redact_enabled()
    finally:
        reset_hermes_home_override(token)


def or_nothing(read):
    try:
        return read()
    except Exception:
        return None


GROUPS = {
    "hardline": hardline,
    "dangerous": dangerous,
    "content_rules": content_rules,
    "sudo_stdin": sudo_stdin_guard,
    "remote_vcs": remote_writes,
    "user_deny": user_deny,
    "allowlist_shell_op": allowlist_shell_op,
    "allowlist": allowlist,
    "strip_comments": strip_comments,
    "file_safety": path,
    "threats": threats,
    "skill_description": skill_description,
    "aliases": aliases,
    "answerer": answerer,
    "config": config,
    "transport": transport,
}


def answered(group, case):
    function = GROUPS[group]
    inputs = {name: case[name] for name in inspect.signature(function).parameters if name in case}
    return inputs | function(**inputs)


fixture = json.loads(Path(CASES).read_text())
parts = [f'"meta": {json.dumps(fixture["meta"])}']
for group in GROUPS:
    lines = ",\n".join(json.dumps(answered(group, case)) for case in fixture[group])
    parts.append(f'"{group}": [\n{lines}\n]')
print("{", ",\n".join(parts), "}", sep="\n")
