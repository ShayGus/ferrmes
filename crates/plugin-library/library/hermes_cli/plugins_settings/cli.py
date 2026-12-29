# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_settings/cli.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""``hermes plugins config <name>``: edit a plugin's declared settings in the terminal.

The fields are the ones the Desktop Plugins page renders (:func:`plugin_settings_fields`), plus the
plugin's ``requires_env`` variables, so a plugin gets a settings screen from its manifest alone.
Settings save through :func:`save_plugin_settings` (validated against the schema, same writer as
``ctx.set_config``); secrets and env variables save through the credential route the Desktop's
``PUT /api/env`` uses, so they land in the profile's ``.env`` and never in ``config.yaml``.
"""

from __future__ import annotations

import json
import re
from typing import Any, Callable, Mapping, Optional

_UNCHANGED = object()
# Same words and spellings as the Desktop form's ``humanizeSettingKey`` (plugin-settings-form.tsx), so a
# key reads the same on both surfaces.
_KEY_ACRONYMS = frozenset({"ai", "api", "cpu", "css", "dns", "gpu", "html", "http", "https", "id", "ip", "json",
                           "llm", "mcp", "oauth", "sql", "ssh", "ssl", "tls", "tts", "ui", "uri", "url", "xml"})
_ACRONYM_SPELLING = {"ids": "IDs", "oauth": "OAuth", "urls": "URLs"}


def humanize_key(key: str) -> str:
    """``maps_api_key`` → "Maps API key", ``webhookURL`` → "Webhook URL"."""
    spaced = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1 \2", re.sub(r"([a-z0-9])([A-Z])", r"\1 \2", key))
    words = [w for w in re.split(r"[\s_.\-/]+", spaced) if w]

    def _word(index: int, word: str) -> str:
        lower = word.lower()
        if lower in _ACRONYM_SPELLING:
            return _ACRONYM_SPELLING[lower]
        if lower in _KEY_ACRONYMS:
            return lower.upper()
        return lower.capitalize() if index == 0 else lower
    return " ".join(_word(i, w) for i, w in enumerate(words))


def display_value(field: Mapping[str, Any]) -> str:
    """One-line current value: stored secrets are never shown, only whether they are set."""
    if field.get("masked"):
        return "set" if field.get("has_value") else "not set"
    value = field.get("value")
    if value is None or value == "":
        return "not set"
    if isinstance(value, bool):
        return "on" if value else "off"
    if isinstance(value, (list, dict)):
        return json.dumps(value, ensure_ascii=False)
    return str(value)


def _row(field: Mapping[str, Any]) -> str:
    flag = "  (required)" if field.get("required") else ""
    return f"{field['label']}: {display_value(field)}{flag}"


def _print_field_help(field: Mapping[str, Any]) -> None:
    print()
    print(f"  {field['label']}")
    if field.get("description"):
        print(f"  {field['description']}")
    if field.get("url"):
        print(f"  Get one at: {field['url']}")


def _ask_text(question: str, current: str) -> Any:
    from hermes_cli.cli_output import line_input
    hint = f" [{current}]" if current else ""
    try:
        raw = line_input(f"  {question}{hint} (Enter keeps it): ").strip()
    except (EOFError, KeyboardInterrupt):
        print()
        return _UNCHANGED
    return raw if raw else _UNCHANGED


def _edit_string(field, spec) -> Any:
    current = field.get("value")
    return _ask_text("New value", "" if current is None else str(current))


def _edit_number(field, spec) -> Any:
    raw = _ask_text("New number", display_value(field) if field.get("value") is not None else "")
    if raw is _UNCHANGED:
        return raw
    integer = str(spec.get("type") or "").lower() in ("int", "integer")
    try:
        return int(raw) if integer or not any(c in raw for c in ".eE") else float(raw)
    except ValueError:
        raise ValueError(f"'{raw}' is not {'a whole number' if integer else 'a number'}") from None


def _pick(field, labels: list[Any], selected: int) -> Optional[int]:
    from hermes_cli.curses_ui import curses_radiolist
    idx = curses_radiolist(field["label"], labels, selected=selected, cancel_returns=-1,
                           description=field.get("description") or None)
    return None if idx < 0 else idx


def _edit_enum(field, spec) -> Any:
    choices = list(field.get("choices") or [])
    current = field.get("value")
    idx = _pick(field, choices, choices.index(current) if current in choices else 0)
    return _UNCHANGED if idx is None else choices[idx]


def _edit_boolean(field, spec) -> Any:
    idx = _pick(field, ["On", "Off"], 0 if field.get("value") else 1)
    return _UNCHANGED if idx is None else idx == 0


def parse_json_value(raw: str) -> Any:
    """A list/mapping typed as JSON or YAML, restricted to JSON values (an unquoted YAML date or
    timestamp would save, then break every later listing)."""
    import hermes_yaml
    try:
        value = hermes_yaml.safe_load(raw)
    except hermes_yaml.YAMLError:
        raise ValueError("that is not valid JSON or YAML (check the brackets and quotes)") from None
    if not isinstance(value, (list, dict)):
        raise ValueError("expected a list like [a, b] or a mapping like {key: value}")
    try:
        return json.loads(json.dumps(value))
    except (TypeError, ValueError):
        raise ValueError("use only text, numbers, true/false and nested lists or mappings "
                         "(quote dates and times)") from None


def _edit_json(field, spec) -> Any:
    raw = _ask_text("New value as JSON or YAML (for example [a, b] or {key: value})", display_value(field))
    return raw if raw is _UNCHANGED else parse_json_value(raw)


def _edit_env(field, spec) -> Any:
    from hermes_cli.secret_prompt import masked_secret_prompt
    if not field.get("masked"):
        return _ask_text("New value", display_value(field) if field.get("has_value") else "")
    try:
        raw = masked_secret_prompt("  New value (Enter keeps the current one): ").strip()
    except (EOFError, KeyboardInterrupt):
        print()
        return _UNCHANGED
    return raw if raw else _UNCHANGED


_EDITORS: dict[str, Callable[[Mapping[str, Any], Mapping[str, Any]], Any]] = {
    "string": _edit_string, "number": _edit_number, "enum": _edit_enum, "boolean": _edit_boolean,
    "json": _edit_json, "secret": _edit_env, "env": _edit_env,
}


def _missing_required(fields: list[dict[str, Any]]) -> list[str]:
    """Labels of required settings with no value (a stored secret counts as a value)."""
    return [f["label"] for f in fields if f.get("required") and not (
        f.get("has_value") if f.get("masked") or f["type"] == "env" else f.get("value") not in (None, ""))]

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
