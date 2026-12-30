"""Asks the toolsets, tool schemas and argument checks of Hermes v1.0.8 what is right for the Rust package `ferrmes-tools`.

    tools_schema_oracle.py HERMES answers FILE      prints FILE with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. FILE is one of these in `crates/tools/tests/hermes`: `arg_coercion.json`,
`arg_validation.json`, `schema_sanitizer.json`, `tool_schemas.json` or `toolsets_and_validation.json`.

A file has lists of cases. The name of a list says which function answers its cases, and this program writes the answer
of a case to its "expected". To add a case, write it without one. The lists under "tables" have no cases: they are what
Hermes itself has.

Hermes knows some things from the computer, for example which plugins there are. A case names the ones that count for it:

    "tools"               the tools in the registry. One with "plugin" comes from a plugin, any other from Hermes.
    "aliases"             other names of toolsets
    "platforms"           the platforms that a loaded plugin brought
    "platform_plugins"    the platforms with a plugin in the home folder that is not loaded
    "plugin_mcp_servers"  the MCP servers that plugins bring
    "xai"                 there is a login for xAI
    "kanban_worker"       the kanban dispatcher started this run

The cases are the ones of the tests of Hermes (MIT, see HERMES-LICENSE) and some more.
"""

import contextlib
import copy
import io
import json
import logging
import os
import sys
import types
from pathlib import Path
from unittest import mock

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)

from agent import oneshot_footprint
from agent.skill_utils import parse_config_string_list
from gateway import platform_registry, session_policy
from hermes_cli import config as hermes_config
from hermes_cli import cli_chat_error_copy, gateway_session_store, left_core_migration, platforms, plugins, toolset_validation
from hermes_cli.gateway_client import rpc_error
from persistence.core.errors import AuthorityRefusal
from tools import arg_coercion, arg_validation, code_execution_tool, schema_sanitizer, schemas, toolsets
from tools import registry as tool_registry

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}


class Lines(logging.Handler):
    """The log of the asked functions, as lists of level, logger and text."""

    def __init__(self):
        super().__init__()
        self.lines = []

    def emit(self, record):
        self.lines.append([record.levelname, record.name, record.getMessage()])


@contextlib.contextmanager
def logged(level=logging.INFO):
    lines, root = Lines(), logging.getLogger()
    before = root.level
    root.addHandler(lines)
    root.setLevel(level)
    try:
        yield lines.lines
    finally:
        root.removeHandler(lines)
        root.setLevel(before)


def handler(module):
    """Hermes takes a tool for one of its own when the module of its handler is in the package `tools`."""
    return types.FunctionType((lambda args, **_: "{}").__code__, {"__name__": module})


def register(registry, tool):
    name = tool["name"]
    parameters = tool.get("parameters", {"type": "object", "properties": {}})
    overrides = tool.get("overrides")
    registry.register(
        name=name,
        toolset=tool["toolset"],
        schema={"name": name, "description": tool.get("description", name), "parameters": parameters},
        handler=handler("hermes_plugins.probe" if tool.get("plugin") else "tools.probe"),
        default_platforms=tuple(tool.get("default_platforms", ())),
        compat_args=frozenset(tool.get("compat_args", ())),
        self_checked_args=frozenset(tool.get("self_checked_args", ())),
        dynamic_schema_overrides=None if overrides is None else lambda: copy.deepcopy(overrides),
    )
    return registry.get_entry(name)


@contextlib.contextmanager
def world(case):
    """Hermes on a computer where only the things of the case are there."""
    registry = tool_registry.ToolRegistry()
    registry.core_tool_names = frozenset(toolsets._HERMES_CORE_TOOLS)
    for tool in case.get("tools", []):
        register(registry, tool)
    for alias, toolset in case.get("aliases", {}).items():
        registry.register_toolset_alias(alias, toolset)
    manager = plugins.get_plugin_manager()
    in_home = [(name, {}) for name in case.get("platform_plugins", [])]
    manifests = [*hermes_config._platform_plugin_manifests(), *in_home]
    of_plugins = {tool["name"] for tool in case.get("tools", []) if tool.get("plugin")}
    servers = {name: {} for name in case.get("plugin_mcp_servers", [])}
    platforms_of_plugins = case.get("platforms", [])
    worker = {"HERMES_KANBAN_TASK": "t_probe"} if case.get("kanban_worker") else {}
    toolsets._resolve_toolset_memo.clear()
    with (
        mock.patch.object(tool_registry, "registry", registry),
        mock.patch.object(schemas, "registry", registry),
        mock.patch.object(manager, "_discovered", True),
        mock.patch.object(manager, "_plugin_tool_names", of_plugins),
        mock.patch.object(manager, "get_portable_mcp_servers", lambda: servers),
        mock.patch.object(hermes_config, "_platform_plugin_manifests", lambda: manifests),
        mock.patch.object(platform_registry.platform_registry, "is_registered", platforms_of_plugins.__contains__),
        mock.patch.object(toolsets, "_xai_credentials_present", lambda: bool(case.get("xai"))),
        mock.patch.dict(os.environ, worker),
    ):
        yield registry


def coerce_tool_args(case):
    schema = {"name": "probe", "description": "probe", "parameters": case["parameters"]}
    with mock.patch.object(arg_coercion.registry, "get_schema", lambda _name: copy.deepcopy(schema)), logged() as lines:
        return {"args": arg_coercion.coerce_tool_args("probe", copy.deepcopy(case["args"])), "log": lines}


def check_tool_args(case):
    entry = register(tool_registry.ToolRegistry(), case["tool"])
    refusal, unknown, valid = arg_validation.check_tool_args(entry, case["args"])
    return {"builtin": tool_registry.registry.is_builtin(entry), "refusal": refusal, "unknown": unknown, "valid": valid}


def flag_unknown_args(case):
    return arg_validation.flag_unknown_args(case["result"], "probe", case["unknown"], "path, limit")


def sanitize_tool_schemas(case):
    with logged(logging.DEBUG) as lines:
        return {"tools": schema_sanitizer.sanitize_tool_schemas(copy.deepcopy(case["tools"])), "log": lines}


def reactive(strip):
    def answer(case):
        with logged() as lines:
            tools, count = strip(copy.deepcopy(case["tools"]))
        return {"tools": tools, "count": count, "log": lines}
    return answer


def strip_nullable_unions(case):
    return schema_sanitizer.strip_nullable_unions(copy.deepcopy(case["schema"]), keep_nullable_hint=case["keep_hint"])


def apply_dynamic_schemas(case):
    definitions = [{"type": "function", "function": function} for function in case["functions"]]
    settings = case.get("code_execution", {})
    settings = settings if isinstance(settings, dict) else {}
    with mock.patch.object(code_execution_tool, "_load_config", lambda: settings), logged() as lines:
        return {"functions": [tool["function"] for tool in schemas._apply_dynamic_schemas(definitions)], "log": lines}


def get_tool_definitions(case):
    """Without the tool search, which is no part of the Rust package."""
    printed = io.StringIO()
    with world(case), contextlib.redirect_stdout(printed):
        found = schemas.get_tool_definitions(case["enabled"], case.get("disabled"), skip_tool_search_assembly=True)
    return {"tools": found, "notes": printed.getvalue().splitlines()}


def toolset(case):
    with world(case):
        with_registry = not case.get("static")
        definition = toolsets.get_toolset(case["name"], include_registry=with_registry)
        tools = toolsets.resolve_toolset(case["name"], include_registry=with_registry)
        return {
            "definition": definition and {key: definition[key] for key in ("description", "tools", "includes")},
            "is_valid": with_registry and toolsets.validate_toolset(case["name"]),
            "tools": tools if definition else sorted(tools),  # the bundle of a plugin platform has the order of a set
        }


def all_toolsets(case):
    with world(case):
        found = toolsets.get_all_toolsets()
        others = sorted(name for name, known in found.items() if known != toolsets.TOOLSETS.get(name))
        return {"names": toolsets.get_toolset_names(), "others": {name: found[name]["tools"] for name in others}}


def bundle_non_core_tools(case):
    with world(case):
        return sorted(toolsets.bundle_non_core_tools(case["name"]))


def select_tool_names(case):
    """Hermes logs a bundle that is off only once, so a second case with it has no line."""
    printed = io.StringIO()
    with world(case), contextlib.redirect_stdout(printed), logged() as lines:
        tools = toolsets._select_tool_names(case["enabled"], case.get("disabled"), quiet_mode=False)
    return {"tools": sorted(tools), "notes": printed.getvalue().splitlines(), "log": lines}


def platform_toolsets(case):
    with world(case):
        return sorted(toolsets._get_platform_tools(
            copy.deepcopy(case["config"]), case["platform"], include_default_mcp_servers=not case.get("without_mcp_servers")))


def platform_warnings(case):
    """Hermes warns once for each platform, so a second case of a platform has no line."""
    with logged() as lines:
        return {"toolsets": platform_toolsets(case), "log": lines}


def flag(case):
    values = case["values"]
    if case["source"] == "cli" and values == [""]:
        return None  # `if not toolsets` in `cli.py::_build_cli_from_args`
    return gateway_session_store._creation_policy({"toolsets": values} if values else {}).get("toolsets")


def cli_toolsets(case):
    picked = None if case.get("flag") is None else flag({"source": case["source"], "values": case["flag"]})
    config = copy.deepcopy(case["config"])
    # `_policy_tools` of `gateway/session_local_inventory.py`, without the checks of the tools.
    with world(case):
        disabled = parse_config_string_list((config.get("agent") or {}).get("disabled_toolsets")) or None
        try:
            params = {} if picked is None else {"toolsets": picked}
            enabled = sorted(session_policy._resolve_toolsets(params, config, case["source"], False))
        except AuthorityRefusal as refusal:
            sent = {"message": refusal.reason, "data": {"field": refusal.field, "detail": refusal.detail}}
            return {"refusal": cli_chat_error_copy.refusal_text(rpc_error(sent))}
        platform = session_policy.SURFACES[case["source"]]
        disabled = toolsets.session_disabled_toolsets(disabled, platform, oneshot=case["source"] == "oneshot") or []
        tools = toolsets._select_tool_names(enabled, disabled, quiet_mode=True)
        tools -= toolsets.session_platform_tool_drops(platform)
        return {"enabled": enabled, "disabled": disabled, "tools": sorted(tools)}


def session_disabled_toolsets(case):
    return toolsets.session_disabled_toolsets(case["disabled"], case["platform"], oneshot=case["oneshot"]) or []


def saved_toolset_resolver(case):
    with world(case):
        is_valid = toolset_validation.saved_toolset_resolver(case["config"])
        return {name: bool(is_valid(name)) for name in case["names"]}


def is_known_platform_bundle(case):
    with world(case):
        return toolset_validation.is_known_platform_bundle(case["platform"], case["name"])


def validate_platform_toolsets(case):
    with world(case):
        is_valid = toolset_validation.saved_toolset_resolver(case["config"])
        return toolset_validation.validate_platform_toolsets(case["config"].get("platform_toolsets"), is_valid)


def parse_platform_toolsets_value(case):
    names = toolset_validation.parse_platform_toolsets_value(case["value"])
    return names and [str(name) for name in names]


ANSWERS = {
    "coerce_tool_args": coerce_tool_args,
    "check_tool_args": check_tool_args,
    "flag_unknown_args": flag_unknown_args,
    "sanitize_tool_schemas": sanitize_tool_schemas,
    "sanitize_property_key": lambda case: schema_sanitizer.sanitize_property_key(case["key"]),
    "resolve_local_schema_ref": lambda case: schema_sanitizer.resolve_local_schema_ref(case["schema"], case["root"]),
    "unrename_tool_args": lambda case: schema_sanitizer.unrename_tool_args(case["parameters"], case["args"]),
    "strip_nullable_unions": strip_nullable_unions,
    "collapse_const_unions": lambda case: schema_sanitizer.collapse_const_unions(copy.deepcopy(case["schema"])),
    "strip_pattern_and_format": reactive(schema_sanitizer.strip_pattern_and_format),
    "strip_slash_enum": reactive(schema_sanitizer.strip_slash_enum),
    "apply_dynamic_schemas": apply_dynamic_schemas,
    "get_tool_definitions": get_tool_definitions,
    "toolset": toolset,
    "all_toolsets": all_toolsets,
    "bundle_non_core_tools": bundle_non_core_tools,
    "select_tool_names": select_tool_names,
    "platform_toolsets": platform_toolsets,
    "platform_warnings": platform_warnings,
    "flag": flag,
    "cli_toolsets": cli_toolsets,
    "session_disabled_toolsets": session_disabled_toolsets,
    "saved_toolset_resolver": saved_toolset_resolver,
    "is_known_platform_bundle": is_known_platform_bundle,
    "validate_platform_toolsets": validate_platform_toolsets,
    "parse_platform_toolsets_value": parse_platform_toolsets_value,
    "parse_config_string_list": lambda case: parse_config_string_list(case["value"]),
}


def tables():
    return {
        "toolsets": toolsets.TOOLSETS,
        "core_tools": toolsets._HERMES_CORE_TOOLS,
        "legacy_toolsets": toolsets._LEGACY_TOOLSET_MAP,
        "retired_bundles": sorted(toolsets.RETIRED_CORE_BUNDLES),
        "configurable_toolsets": [key for key, _, _ in toolsets.CONFIGURABLE_TOOLSETS],
        "off_by_default": sorted(toolsets._DEFAULT_OFF_TOOLSETS),
        "only_on_platforms": {name: sorted(on) for name, on in toolsets.TOOLSET_SESSION_PLATFORMS.items()},
        "disabled_in_one_shots": list(oneshot_footprint.ONESHOT_DISABLED_TOOLSETS),
        "platforms": [[key, info.label, info.default_toolset] for key, info in platforms.PLATFORMS.items()],
        "platforms_as_plugins": sorted(toolset_validation._bundled_platform_names()),
        "platforms_that_left": sorted(filter(None, (feature.platform for feature in left_core_migration.LEFT_CORE))),
        "desktop_tools": sorted(toolsets.session_platform_tool_drops("cli")),
    }


def as_json(value):
    def plain(value):
        if isinstance(value, (set, frozenset)):
            return sorted(value)
        raise TypeError(value)
    return json.dumps(value, ensure_ascii=False, default=plain)


def written(answered):
    """One line for each case."""
    parts = []
    for name, part in answered.items():
        lines = part if isinstance(part, list) else [part]
        if name == "tables":
            parts.append(f'"{name}": {{\n' + ",\n".join(f'"{key}": {as_json(table)}' for key, table in part.items()) + "\n}")
        elif isinstance(part, list):
            parts.append(f'"{name}": [\n' + ",\n".join(map(as_json, lines)) + "\n]")
        else:
            parts.append(f'"{name}": {as_json(part)}')
    return "{\n" + ",\n".join(parts) + "\n}\n"


if __name__ == "__main__" and WORK == "answers":
    asked = json.loads(Path(ARGUMENTS[0]).read_text("utf-8"))
    answered = {"_meta": SOURCE}
    for name, cases in asked.items():
        if name == "tables":
            answered[name] = tables()
        elif name != "_meta":
            answered[name] = [{**case, "expected": ANSWERS[name](case)} for case in cases]
    sys.stdout.write(written(answered))
