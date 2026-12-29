# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""The command `plugins install`. The library has the installation of Hermes; this module is what stands around it.

`ferrmes_library` and `ferrmes_plugin_catalog` have to be imported before, and `install.rs` puts `redact` here.
"""

import io
import logging
import os
import re
import signal
import sys
import traceback
from dataclasses import replace
from pathlib import Path
from types import SimpleNamespace

from ferrmes_env_names import PASSWORDS
from ferrmes_plugin_dependencies import (
    ask_dependencies, enable as enable_plugin, lift_disable, prepare_memory_provider)
from hermes_cli.cli_output import line_input
from hermes_cli.config import (
    _env_line_defines_key, _env_write_blocked, _env_write_lock, _is_secret_config_key, _platform_manifest_env_entries,
    _quote_env_value, _read_env_lines, _write_env_lines, ensure_hermes_home, get_config_path, get_env_path, is_managed,
    managed_error, require_env_writable, validate_env_var_name_for_write,
)
from hermes_cli.config_backend import path_write_lock
from hermes_cli.config_credential_values import (
    _HEADER_CREDENTIAL_SUFFIXES, _UNWRITABLE_CHARS, _check_non_ascii_credential, _is_mask_write_back, _is_password_name,
    _may_be_mask,
)
from hermes_cli.config_strict_read import require_readable_strict_config
from hermes_cli.credential_lifecycle import _scrub_config_yaml_mirrors
from hermes_cli.curses_ui import curses_single_select
from hermes_cli.env_loader import load_env_file
from hermes_cli.left_core_migration import legacy_plugin_alias
from hermes_cli.main_ignored_config import run_command
from hermes_cli.plugin_capabilities import CAPABILITY_REGISTRY, GRANTED_KEY
from hermes_cli.plugin_oauth import _idp_hosts, parse_oauth_clients
from hermes_cli.plugin_provider_requests import declared_auth_providers
from hermes_cli.plugins_activation import activation_hint, find_activation, reload_running_gateway
from hermes_cli.plugins_admission import DependencyConflict
from hermes_cli.plugins_cmd import (
    PluginOperationError, PluginScanBlocked, _ask_yes, _config_value, _console, _default_on, _discover_all_plugins, _fail,
    _get_current_memory_provider, _get_disabled_set, _is_tty, _leaf_matches, _literal,
    _looks_like_plugin_dir, _plugin_aliases, _read_manifest, _refuse_recalled_entry, _resolve_git_url, masked_secret_prompt,
)
from hermes_cli.plugins_cmd_capabilities import _declared_capabilities_from_manifest
from hermes_cli.plugins_cmd_catalog import looks_like_catalog_name, raise_if_removed
from hermes_cli.plugins_cmd_install import _display_after_install, _install_plugin_core, interactive_scan_decision
from hermes_cli.plugins_settings.cli import _EDITORS, _UNCHANGED, _missing_required, _print_field_help, _row, humanize_key
from hermes_cli.plugins_settings.fields import _field_type, _manifest_config_schema, save_plugin_settings, secret_env_name
from hermes_cli.plugins_state import _plugin_relative_segments
from hermes_cli.setup import is_noninteractive
from hermes_constants import display_hermes_home, get_hermes_home
from hermes_yaml import roundtrip_yaml
from plugins.memory import _defines_memory_provider, _external_source_dirs, _is_memory_provider_dir
from pm.filesystem import durable_write_bytes
from pm.paths import repo_root
from pm.workspace import enabled_plugin_dirs
from providers import _manifest_field

logger = logging.getLogger("hermes_cli.plugins_cmd_install")


def run(*options):
    """Hermes does each command with `run_command`, and it refuses this one while a variable hides the settings."""
    if signal.getsignal(signal.SIGINT) == signal.SIG_DFL:
        signal.signal(signal.SIGINT, signal.default_int_handler)
    run_command(SimpleNamespace(command="plugins", func=lambda _: install(*options)))


def print_traceback(error):
    """It can repeat an error of Git before it, with the address of the plugin."""
    sys.stderr.write(redact("".join(traceback.format_exception(error))))


def install(identifier, force, enable, ref, allow_removed, no_deps, yes_deps):
    """Hermes: cmd_install in hermes_cli/plugins_cmd_install.py."""
    console = _console()
    if looks_like_catalog_name(identifier):
        _fail(console, "[red]Error:[/red] Installing by catalog name is not available in ferrmes yet. "
                       "Use a Git URL or owner/repo.")
    console.print("[yellow]Warning:[/yellow] custom (unreviewed) source — not from the Hermes catalog.")
    if allow_removed:
        console.print(
            "[bold red]WARNING:[/bold red] [red]--allow-removed set — skipping the catalog kill-list check. "
            "This plugin may have been removed for security reasons.[/red]")
    hide = _hidden(identifier)
    try:
        source, subdir = _resolve_git_url(identifier)
        if not allow_removed:
            raise_if_removed(identifier, source)
    except (ValueError, PluginOperationError) as e:
        _fail(console, f"[red]Error:[/red] {hide(str(e))}")
    if source.startswith(("http://", "file://")):
        console.print(
            "[yellow]Warning:[/yellow] Using insecure/local URL scheme. "
            "Consider using https:// or git@ for production installs.")
    console.print(f"[dim]Cloning {hide(source)}{f' (subdir: {subdir})' if subdir else ''}...[/dim]")

    was_active = {path.resolve() for path in enabled_plugin_dirs()}
    decide = interactive_scan_decision(console, "Install")
    try:
        target, manifest, name = _install_plugin_core(
            identifier, force=force, ref=ref,
            scan_decision_cb=lambda result: decide(replace(result, source=hide(result.source))),
            python_deps=not no_deps, allow_removed=allow_removed, assume_deps_consent=yes_deps)
    except PluginOperationError as e:
        shown = type(e)(hide(str(e))).as_markup()
        _fail(console, f"[red]{'Blocked' if isinstance(e, PluginScanBlocked) else 'Error'}:[/red] {shown}", emoji=False)
    if not _looks_like_plugin_dir(target):
        console.print(
            f"[yellow]Warning:[/yellow] {name} doesn't contain plugin.yaml, "
            f"plugin.json, or __init__.py. It may not be a valid Hermes plugin.")
    _prompt_env(manifest, console)

    active_after = target.resolve() in enabled_plugin_dirs()
    is_default_on_provider = _is_default_on_provider(target)
    already_active = active_after and (target.resolve() in was_active or not is_default_on_provider)
    should_enable = False if no_deps else enable
    if no_deps:
        console.print("[dim]--no-deps: skipping dependency consent; the plugin stays disabled.[/dim]")
    is_memory_provider = _defines_memory_provider(target)
    if should_enable is None and not already_active and not is_default_on_provider:
        should_enable = _is_tty() and _ask_yes(
            f"  Use '{name}' as the memory provider now? [y/N]: " if is_memory_provider
            else f"  Enable '{name}' now? [y/N]: ")
    accepted, refusal = True, None
    if should_enable and not active_after:
        accepted, refusal = ask_dependencies(repo_root(), target, manifest, console, assume_yes=yes_deps)

    _display_after_install(target, hide(identifier))

    if should_enable and not accepted:
        console.print(f"[red]✗[/red] Cannot enable [bold]{name}[/bold]: {refusal}")
        console.print("[dim]The plugin stays installed but disabled; re-enable after resolving the conflict.[/dim]")
        should_enable = False
    activate = False
    if already_active and not (is_memory_provider and enable):
        activate = bool(should_enable)
        console.print("[dim]Replacement installed; plugin selection was not changed.[/dim]")
    elif is_memory_provider:
        _select_memory_provider(target.name, console, select=should_enable)
    elif should_enable:
        activate = _enable(name, console)
    elif is_default_on_provider:
        console.print(f"[dim]Plugin installed. Provider plugins are active without an entry in plugins.enabled; "
                      f"`hermes plugins disable {name}` turns it off.[/dim]")
    else:
        console.print(f"[dim]Plugin installed but not enabled. Run `hermes plugins enable {name}` to activate.[/dim]")

    if notice := _sign_in_notice(manifest):
        console.print(f"[yellow]{notice}[/yellow]")
    _refuse_rights(name, _declared_capabilities_from_manifest(manifest, name), console)
    if activate:
        _load_in_gateway(name, console)
    _offer_settings(console, name, target)
    console.print()


def _hidden(identifier):
    """Takes the key out of each text that names the source. Hermes shows it as the user wrote it."""
    try:
        source, _ = _resolve_git_url(identifier)
    except ValueError:
        return redact
    # Some texts name only the source.
    return lambda text: text.replace(identifier, _without_key(identifier)).replace(source, _without_key(source))


def _without_key(address):
    """The user, the password and the query are the parts of an address that `_scrub_git_url` takes for a key."""
    return re.sub(r"^(https?://)(?:[^/?#]*@)?([^?#]*)(?:\?[^#]*)?", r"\1\2", address)


def _is_default_on_provider(target):
    """Hermes: _default_on there, and _plugin_disabled in providers/__init__.py."""
    names = {target.name, f"model-providers/{target.name}", _manifest_field(target, "name")}
    return _default_on(target, "user") and not names & _get_disabled_set()


def _enable(name, console):
    """Whether the plugin is on now. Hermes: _set_plugin_enabled in hermes_cli/plugins_cmd.py."""
    _refuse_recalled_entry(_find_entry(name))
    try:
        enable_plugin(repo_root(), get_hermes_home(), name)
    except Exception as exc:
        _explain_refusal(f"Enable '{name}'", exc, console)
        console.print("[dim]The plugin stays installed but disabled; re-enable after resolving the conflict.[/dim]")
        return False
    console.print(f"[green]✓[/green] Plugin [bold]{name}[/bold] enabled.")
    return True


def _explain_refusal(action, exc, console):
    """Hermes: _admit_and_save_plugin_sets in hermes_cli/plugins_cmd.py."""
    is_conflict = isinstance(exc, DependencyConflict)
    console.print("[red]✗[/red]", _literal(exc if is_conflict else f"{action} refused: {exc}"))
    retry = "" if is_conflict else " To try again, install the plugin with --force."
    console.print(f"[dim]config.yaml and the active environment are unchanged.{retry}[/dim]")


def _select_memory_provider(name, console, *, select):
    """Hermes: hermes_cli/plugins_cmd_install.py."""
    if not select:
        console.print(
            f"[dim]Memory provider installed but not active. Run `hermes memory setup` "
            f"(or set memory.provider: {name}) to use it.[/dim]")
        return
    folder = next((folder / name for folder in _external_source_dirs() if _is_memory_provider_dir(folder / name)), None)
    if folder is None:
        console.print(f"[red]✗[/red] {name} does not resolve as a memory provider; memory.provider is unchanged.")
        return
    try:
        prepare_memory_provider(repo_root(), name, folder)
    except Exception as exc:
        logger.debug("memory provider %s dependency preparation failed", name, exc_info=True)
        console.print(f"[red]✗[/red] Could not prepare {name}'s dependencies: {exc}")
        console.print("[dim]memory.provider is unchanged; run `hermes memory setup` after resolving it.[/dim]")
        return
    if _get_disabled_set() & (aliases := _plugin_aliases(name)):
        try:
            lift_disable(repo_root(), get_hermes_home(), aliases)
        except Exception as exc:
            _explain_refusal(f"Re-enable '{name}'", exc, console)
            console.print("[dim]memory.provider is unchanged.[/dim]")
            return
    previous = _get_current_memory_provider()
    _save_memory_provider(name)
    console.print(
        f"[green]✓[/green] [bold]{name}[/bold] set as memory.provider"
        f"{f' (replacing {previous})' if previous and previous != name else ''}. "
        f"Run `hermes memory setup {name}` to configure it; new sessions use it.")


def _save_memory_provider(name):
    """Hermes: _write_config_value in hermes_cli/plugins_cmd.py."""
    if is_managed():
        managed_error("save configuration")
        return
    path = get_config_path()
    with path_write_lock(path, "config"):
        require_readable_strict_config(path)
        yaml = roundtrip_yaml()
        config = (yaml.load(path.read_text(encoding="utf-8-sig")) if path.exists() else None) or {}
        memory = config.get("memory")
        if not isinstance(memory, dict):
            memory = config["memory"] = {}
        memory["provider"] = name
        output = io.StringIO()
        yaml.dump(config, output)
        durable_write_bytes(path, output.getvalue().encode())


def _env_value(name):
    """Hermes: get_env_value in hermes_cli/config.py."""
    if (value := os.environ.get(name)) is not None:
        return value
    return load_env_file(get_env_path()).get(name)


def _save_env_value(name, value):
    """Hermes: save_env_value in hermes_cli/config.py."""
    if _env_write_blocked(name, "set"):
        return
    validate_env_var_name_for_write(name)
    value = _storable(name, value)
    ensure_hermes_home()
    path = get_env_path()
    with _env_write_lock(path):
        lines = _read_env_lines(path) if path.exists() else []
        line = f"{name}={_quote_env_value(value)}\n"
        index = next((i for i, old in enumerate(lines) if _env_line_defines_key(old, name)), None)
        if index is not None:
            lines[index] = line
        else:
            if lines and not lines[-1].endswith("\n"):
                lines[-1] += "\n"
            lines.append(line)
        _write_env_lines(path, lines, preserve_mode=path.exists())
    os.environ[name] = value


def _storable(name, value):
    """Hermes: normalize_env_value_for_write in hermes_cli/config_credential_values.py."""
    is_password = name.upper() in PASSWORDS
    is_credential = is_password or name.upper().endswith(_HEADER_CREDENTIAL_SUFFIXES)
    value = "".join(ch for ch in value if (ch >= " " or (ch == "\t" and not is_credential)) and ch not in _UNWRITABLE_CHARS)
    if _may_be_mask(name, value) and (is_password or _is_secret_config_key(name)):
        stored = (load_env_file(get_env_path()).get(name), os.environ.get(name)) if _is_password_name(name) else ()
        if _is_mask_write_back(name, value, stored):
            raise ValueError(f"Refusing to save {name.upper()}: the value is a redacted display mask, not the credential. "
                             "Enter the real secret (or leave it unchanged).")
    return _check_non_ascii_credential(name, value) if is_credential else value


def _save_secret(name, value):
    """Hermes: save_provider_env_credential in hermes_cli/credential_lifecycle.py."""
    require_env_writable(name, "set")
    old = load_env_file(get_env_path()).get(name)
    _save_env_value(name, value)
    if value and old and old != value:
        _scrub_config_yaml_mirrors(old, value)


def _prompt_env(manifest, console):
    """Hermes: _prompt_plugin_env_vars, and _missing_env_specs in hermes_cli/plugins_cmd.py."""
    specs = [{"name": entry} if isinstance(entry, str) else entry for entry in manifest.get("requires_env") or []
             if isinstance(entry, str) or (isinstance(entry, dict) and entry.get("name"))]
    missing = [spec for spec in specs if not _env_value(spec["name"])]
    if not missing:
        return
    console.print(f"\n[bold]{manifest.get('name', 'this plugin')}[/bold] requires the following environment variables:\n")
    for spec in missing:
        name, desc, url = spec["name"], spec.get("description", ""), spec.get("url", "")
        console.print(f"  {name}" + (f" — {desc}" if desc else ""))
        if url:
            console.print(f"  [dim]Get yours at: {url}[/dim]")
        try:
            value = (masked_secret_prompt if spec.get("secret", False) else line_input)(f"  {name}: ").strip()
        except (EOFError, KeyboardInterrupt):
            console.print(f"\n[dim]  Skipped (you can set these later in {display_hermes_home()}/.env)[/dim]")
            return
        if value:
            _save_env_value(name, value)
            os.environ[name] = value
            console.print(f"  [green]✓[/green] Saved to {display_hermes_home()}/.env")
        else:
            console.print(f"  [dim]  Skipped (set {name} in {display_hermes_home()}/.env later)[/dim]")
    console.print()


def _sign_in_notice(manifest):
    """Hermes: requires_auth_notice in hermes_cli/plugin_provider_requests.py, oauth_notice in hermes_cli/plugin_oauth.py."""
    providers = declared_auth_providers(manifest)
    parts = [f"Uses your sign-in for: {', '.join(providers)} (Hermes sends the requests; "
             "the plugin is not handed the token)"] if providers else []
    name = str(manifest.get("name") or "<plugin>")
    parts += [f"Signs in to {c.id} at {_idp_hosts(c)} for {', '.join(c.hosts)} with `hermes auth add {name}:{c.id}` "
              "(Hermes stores and refreshes the token; the plugin never receives it)"
              for c in parse_oauth_clients(manifest)[0]]
    return "; ".join(parts)


def _refuse_rights(name, declared, console):
    """ferrmes cannot give rights yet, so it takes the way of a user who says no, and does not ask.

    Hermes: _run_capability_consent in hermes_cli/plugins_cmd_capabilities.py.
    """
    granted = _config_value("plugins", "entries", name, GRANTED_KEY, default=None)
    pending = [cap for cap in declared if not (isinstance(granted, list) and cap in granted)]
    if not pending:
        return
    console.print(f"\n  [yellow]Plugin [bold]{name}[/bold] requests the following capabilities:[/yellow]")
    for cap in pending:
        spec = CAPABILITY_REGISTRY.get(cap)
        console.print(f"    [bold]{cap}[/bold] — {spec.description if spec else ''}")
    console.print(
        "  [dim]Granting trusts the plugin author with these host surfaces. "
        "This is consent, not a sandbox — plugins run as regular Python in-process.[/dim]")
    if _is_tty():
        console.print(
            f"  [dim]Declined. {name} stays enabled with these capabilities off; it should degrade gracefully "
            f"(ctx.has_capability()). Re-run `hermes plugins enable {name}` to grant later.[/dim]")
    else:
        console.print(
            "  [yellow]Non-interactive session: capabilities NOT granted (fail closed).[/yellow] Run "
            f"`hermes plugins capabilities {name}` to review and `hermes plugins enable {name}` to grant interactively.")


def _load_in_gateway(name, console):
    """Hermes: activate_plugin_now in hermes_cli/plugins_activation.py. ferrmes has no backend of a desktop program."""
    answer = reload_running_gateway() or {}
    reloaded = bool(answer.get("reloaded"))
    activation = find_activation(answer.get("activations"), name) if reloaded else None
    if activation and activation.get("missing_dependencies"):
        activation = {**activation, "missing_in": ["gateway"]}
    result = {"gateway_reloaded": reloaded, "activation": activation}
    if reloaded and answer.get("platforms_restarted"):
        result["platforms_restarted"] = list(answer["platforms_restarted"])
    if hint := activation_hint(result):
        console.print(f"[dim]{hint}[/dim]")


def _find_entry(name):
    """Hermes: _find_plugin_entry in hermes_cli/plugins_cmd.py, without the names of the catalog."""
    entries = _discover_all_plugins()
    wanted = legacy_plugin_alias(name) or name
    by_key = next((entry for entry in entries if wanted == entry[5]), None)
    if by_key is not None:
        return by_key
    matches = [entry for entry in entries if wanted == entry[0]] or _leaf_matches(entries, name)
    return matches[0] if len(matches) == 1 else None


def _fields(plugin, folder, manifest, schema):
    """Hermes: plugin_settings_fields in hermes_cli/plugins_settings/fields.py, and collect_fields in cli.py."""
    current = _config_value("plugins", "entries", plugin, "settings", default=None)
    current = current if isinstance(current, dict) else {}
    fields = []
    for key, spec in schema.items():
        try:
            _plugin_relative_segments(key)
        except ValueError:
            continue
        kind = _field_type(spec)
        label = str(spec.get("label") or spec.get("title") or key)
        field = {"key": key, "type": kind, "label": humanize_key(key) if label == key else label,
                 "description": str(spec.get("description") or ""), "required": bool(spec.get("required"))}
        if kind == "secret":
            env = secret_env_name(plugin, key, spec)
            field.update(env=env, masked=True, has_value=bool(_env_value(env)))
        else:
            if kind == "enum":
                field["choices"] = [str(choice) for choice in spec.get("choices", spec.get("enum"))]
            field["value"] = current.get(key, spec.get("default"))
        fields.append(field)
    declared = {field["env"] for field in fields if field.get("env")}
    for env, masked, spec in _platform_manifest_env_entries(manifest, optional=False):
        if env not in declared:
            value = _env_value(env)
            fields.append({"key": env, "type": "env", "label": env, "env": env,
                           "description": str(spec.get("description") or ""), "url": str(spec.get("url") or ""),
                           "masked": masked, "has_value": bool(value), "value": None if masked else value})
    return fields


def _offer_settings(console, name, folder):
    """Hermes: offer_settings_after_install in hermes_cli/plugins_settings/cli.py."""
    schema = _manifest_config_schema(folder)
    if not schema or (match := _find_entry(name)) is None:
        return
    shown, plugin = match[0], match[5]
    if is_noninteractive() or not _is_tty():
        console.print(f"[dim]Change its settings any time: hermes plugins config {shown}[/dim]")
        return
    manifest = _read_manifest(folder)
    fields = _fields(plugin, folder, manifest, schema)
    console.print(f"\n[bold]{shown}[/bold] settings:")
    for field in fields:
        console.print(f"  {_row(field)}", markup=False, highlight=False)
    missing = _missing_required(fields)
    if missing:
        console.print(f"[yellow]Still needed: {', '.join(missing)}[/yellow]")
    try:
        answer = input("Edit these now? [Y/n]: " if missing else "Edit these now? [y/N]: ").strip().lower()
    except (EOFError, KeyboardInterrupt):
        console.print()
        answer = "n"
    if answer in ("y", "yes") or (missing and answer == ""):
        _edit_settings(shown, plugin, folder, manifest, schema)
    else:
        console.print(f"[dim]Change them any time: hermes plugins config {shown}[/dim]")


def _edit_settings(shown, plugin, folder, manifest, schema):
    """Hermes: run_editor in hermes_cli/plugins_settings/cli.py."""
    cursor, status = 0, "Enter edits a setting"
    while True:
        fields = _fields(plugin, folder, manifest, schema)
        cursor = curses_single_select(f"{shown} settings · {status}", [_row(field) for field in fields],
                                      default_index=cursor, cancel_label="Done")
        if cursor is None:
            return
        status = _edit_setting(plugin, folder, fields[cursor], schema.get(fields[cursor]["key"], {}))


def _edit_setting(plugin, folder, field, spec):
    """Hermes: _edit_one and save_field in hermes_cli/plugins_settings/cli.py."""
    if field["type"] not in ("enum", "boolean"):
        _print_field_help(field)
    try:
        value = _EDITORS[field["type"]](field, spec)
        if value is _UNCHANGED:
            return f"{field['label']}: unchanged"
        if field["type"] in ("secret", "env"):
            _save_secret(field["env"], str(value))
            where = ".env"
        else:
            save_plugin_settings(plugin, folder, {field["key"]: value})
            where = "config.yaml"
    except (ValueError, PermissionError) as exc:
        return f"✗ {field['label']} not saved: {exc}"
    return f"✓ Saved {field['label']} to {display_hermes_home()}/{where}"
