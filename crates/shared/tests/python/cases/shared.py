import agent.deadline
import agent.file_safety
import agent.interrupt_compat
import agent.monitoring.gateway_health
import agent.monitoring.gateway_health_export
import agent.proxy_bypass
import agent.redact
import agent.retry_utils
import agent.runtime_cwd
import agent.runtime_scope
import datetime
import gateway.config
import gateway.platform_env
import gateway.restart
import gateway.systemd_scope
import hermes_cli._startup_fast
import hermes_cli._subprocess_compat
import hermes_cli.active_sessions
import hermes_cli.approval_mode
import hermes_cli.cli_config_load
import hermes_cli.config
import hermes_cli.config_backend
import hermes_cli.config_effective
import hermes_cli.config_providers
import hermes_cli.config_schema
import hermes_cli.config_secret_display
import hermes_cli.config_store
import hermes_cli.env_loader
import hermes_cli.gateway
import hermes_cli.gateway_client
import hermes_cli.gateway_lock_repair
import hermes_cli.gateway_migrate
import hermes_cli.gateway_migrate_guards
import hermes_cli.gateway_multiplex_mode
import hermes_cli.gateway_multiplex_served
import hermes_cli.gateway_platform_live
import hermes_cli.gateway_runtime
import hermes_cli.gateway_runtime_attach
import hermes_cli.gateway_runtime_discovery
import hermes_cli.install_identity
import hermes_cli.isolated_scope
import hermes_cli.lifecycle
import hermes_cli.local_runtime.endpoint
import hermes_cli.managed_scope
import hermes_cli.process_identity
import hermes_cli.profile_channels
import hermes_cli.profiles
import hermes_cli.profiles_run_elsewhere
import hermes_cli.reasoning_persistent
import hermes_cli.resource_limits
import hermes_cli.runtime_readiness
import hermes_cli.secret_snapshot
import hermes_cli.security_advisories
import hermes_cli.security_audit_startup
import hermes_cli.status_report
import hermes_cli.update_lock
import hermes_cli.update_proxy_env
import hermes_cli.version_info
import hermes_constants
import hermes_dir_acl
import hermes_logging
import hermes_platform.declaration
import hermes_platform.host.facts
import hermes_platform.resolver.app
import hermes_platform.resolver.core
import hermes_platform.resolver.git
import hermes_plugins.platforms__matrix.gateway_env
import hermes_plugins.platforms__sms.gateway_env
import hermes_scope
import hermes_startup_watchdog
import hermes_state_loop_guard
import hermes_yaml
import ipaddress
import json
import pathlib
import persistence.authority.admissions
import pm.environments_adopt
import pm.extras
import pm.filesystem
import pm.paths
import process_identity
import session_keys
import storage_errors
import storage_limits
import storage_space
import storage_user_copy
import terminal_backends.config
import terminal_backends.credential_files
import terminal_backends.env_passthrough
import terminal_backends.hosted_scope
import terminal_backends.local
import terminal_backends.local_env_policy
import terminal_backends.path_utils
import terminal_backends.terminal_scope
import tools.mcp.models
import types
import urllib.parse
import utils.env
import utils.files
import utils.text
import utils.urls

agent.deadline._lookup_dotted({}, 'a.b')

agent.deadline._lookup_dotted({'a': {'b': 0}}, 'a.b')

agent.deadline._lookup_dotted({'a': {'b': 99}}, 'a.b')

agent.deadline._lookup_dotted({'a': {'b': True}}, 'a.b')

agent.deadline._lookup_dotted({'a': {'b': 'soon'}}, 'a.b')

agent.deadline._lookup_dotted({'a': {'b': float('nan')}}, 'a.b')

agent.deadline._lookup_dotted({'tools': {'concurrent_batch': 300}}, 'tools.concurrent_batch')

agent.deadline._lookup_dotted({'tools': {'concurrent_batch': 300, 'sequential_call': 90}}, 'tools.sequential_call')

agent.deadline._mark_backend_suspect(None, 't', 0.1)

agent.deadline._mark_backend_suspect(None, 'slow', 0.2)

agent.deadline._mark_backend_suspect(None, 'wedged', 0.2)

agent.deadline._mark_backend_suspect(None, 'telegram', 0.2)

list(agent.deadline._process_tree_snapshot(977, hard_kill=True))

list(agent.deadline._process_tree_snapshot(980, hard_kill=True))

list(agent.deadline._process_tree_snapshot(983, hard_kill=True))

list(agent.deadline._process_tree_snapshot(9358, hard_kill=True))

agent.deadline._result(1265.843171488, None, 't', value=7, timed_out=False)

agent.deadline._result(1266.519226257, None, 't', value=7, timed_out=False)

agent.deadline._result(1266.068230863, 0.1, 't', value=None, timed_out=True)

agent.deadline._result(1266.179035088, 0.1, 't', value=None, timed_out=True)

agent.deadline._result(1266.958712095, 0.1, 't', value=None, timed_out=True)

agent.deadline._result(1265.835071664, 5.0, 't', value='ok', timed_out=False)

agent.deadline._result(1266.510332133, 5.0, 't', value='ok', timed_out=False)

agent.deadline._result(1266.534930009, 0.2, 'slow', value=None, timed_out=True)

agent.deadline._timeouts_section()

agent.deadline.clamp_timeout(2)

agent.deadline.clamp_timeout(0)

agent.deadline.clamp_timeout(30)

agent.deadline.clamp_timeout(7.0)

agent.deadline.clamp_timeout(180)

agent.deadline.clamp_timeout(3.0)

agent.deadline.clamp_timeout(5.0)

agent.deadline.clamp_timeout(0.3)

agent.deadline.poll_until(hermes_cli.gateway._user_systemd_socket_ready, 0.1, 0.2)

agent.deadline.poll_until(hermes_cli.local_runtime.endpoint._state_endpoint, 5.0, 0.25)

agent.deadline.resolve_timeout('a.b', default=5.0, env_var=None)

agent.deadline.resolve_timeout('a.b', default=42.0, env_var=None)

agent.deadline.resolve_timeout('mcp.tool_call', default=300, env_var=None)

agent.deadline.resolve_timeout('tools.sequential_call', default=60.0, env_var=None)

agent.deadline.resolve_timeout('tools.sequential_call', default=420.0, env_var=None)

agent.deadline.resolve_timeout('tools.sequential_call', default=300.0, env_var=None)

agent.deadline.resolve_timeout('a.b', default=42.0, env_var='HERMES_TEST_DEADLINE_X')

agent.deadline.run_bounded_sync(gateway.systemd_scope._is_supervised_gateway_process, 30, label='execute_code.lifecycle-guard', on_timeout=None, backend=None)

agent.deadline.run_bounded_sync(gateway.systemd_scope._is_supervised_gateway_process, 300, label='execute_code.lifecycle-guard', on_timeout=None, backend=None)

agent.file_safety._approval_paths_by_key('/root')

agent.file_safety._classify_write_denial('/root/.netrc', entry=False)

agent.file_safety._classify_write_denial('/root/note.txt', entry=False)

agent.file_safety._classify_write_denial('~/.aws/credentials', entry=False)

agent.file_safety._classify_write_denial('/root/.ssh/id_ed25519', entry=False)

agent.file_safety._classify_write_denial('/root/.aws/credentials', entry=False)

agent.file_safety._constants_path('get_hermes_home')

agent.file_safety._constants_path('get_default_hermes_root')

agent.file_safety._credential_store_dirs()

agent.file_safety._guard_homes('')

agent.file_safety._guard_homes('/root/.netrc')

agent.file_safety._guard_homes('/root/note.txt')

agent.file_safety._guard_homes('/outside/secret.txt')

agent.file_safety._guard_homes('/root/projects/notes.md')

agent.file_safety._guard_homes('/root/.ssh/config')

agent.file_safety._hermes_home_path()

agent.file_safety._hermes_root_path()

agent.file_safety._homes_and_resolved('/root/.netrc')

agent.file_safety._homes_and_resolved('/root/note.txt')

agent.file_safety._homes_and_resolved('/root/.ssh/config')

agent.file_safety._homes_and_resolved('~/.aws/credentials')

agent.file_safety._homes_and_resolved('/outside/secret.txt')

agent.file_safety._homes_and_resolved('/root/.ssh/id_ed25519')

agent.file_safety._homes_and_resolved('/workspace/escape.txt')

agent.file_safety._homes_and_resolved('/root/.aws/credentials')

agent.file_safety._is_under(pathlib.Path('/root/.hermes/SOUL.md'), pathlib.Path('/root/.hermes'))

agent.file_safety._is_under(pathlib.Path('/root/.hermes/memories/MEMORY.md'), pathlib.Path('/root/.hermes'))

agent.file_safety._is_under(pathlib.Path('/root/.hermes/profiles/group1/SOUL.md'), pathlib.Path('/root/.hermes'))

agent.file_safety._mirror_info(pathlib.Path('/root/.hermes/SOUL.md'), pathlib.Path('/root/.hermes'), 'SOUL.md')

agent.file_safety._mirror_info(pathlib.Path('/root/.hermes/memories/MEMORY.md'), pathlib.Path('/root/.hermes'), 'memories/MEMORY.md')

agent.file_safety._mirror_info(pathlib.Path('/root/.hermes/profiles/group1/SOUL.md'), pathlib.Path('/root/.hermes'), 'profiles/group1/SOUL.md')

agent.file_safety._mirror_warning(None, "the container's bind-mounted home — a per-task mirror that the host Hermes process never reads. The authoritative file is {inner_path!r} under the real HERMES_HOME.", 'after explicit user direction, retry')

agent.file_safety._mirror_warning({'target_path': '/root/.hermes/profiles/group1/SOUL.md', 'mirror_root': '/root/.hermes', 'inner_path': 'profiles/group1/SOUL.md'}, "the container's bind-mounted home — a per-task mirror that the host Hermes process never reads. The authoritative file is {inner_path!r} under the real HERMES_HOME.", 'after explicit user direction, retry')

agent.file_safety._mirror_warning(None, 'a per-task mirror created by a non-local terminal backend (docker/daytona/etc.). Writes here land on a copy that the host Hermes process never reads — the authoritative file is likely {inner_path!r} under the real HERMES_HOME.', 'this guard after explicit user direction, retry the call')

agent.file_safety._profile_homes()

agent.file_safety._resolve_active_profile_name()

agent.file_safety._resolve_target('/root/.hermes')

agent.file_safety._resolve_target('/root/note.txt')

agent.file_safety._resolve_target('/root/.hermes/SOUL.md')

agent.file_safety._resolve_target('/root/.hermes/memories/MEMORY.md')

agent.file_safety._resolve_target('/root/.hermes/profiles/group1/SOUL.md')

agent.file_safety.build_write_denied_paths('/root')

agent.file_safety.build_write_denied_prefixes('/root')

agent.file_safety.classify_container_mirror_target('/root/note.txt', None)

agent.file_safety.classify_container_mirror_target('/root/.hermes/SOUL.md', '/root/.hermes')

agent.file_safety.classify_container_mirror_target('/root/.hermes/memories/MEMORY.md', '/root/.hermes')

agent.file_safety.classify_container_mirror_target('/root/.hermes/profiles/group1/SOUL.md', '/root/.hermes')

agent.file_safety.classify_container_mirror_target('/root/.hermes/profiles/group1/SOUL.md', None)

agent.file_safety.classify_sandbox_mirror_target('/root/note.txt')

agent.file_safety.classify_sandbox_mirror_target('/root/.hermes/profiles/group1/SOUL.md')

agent.file_safety.credential_locations()

agent.file_safety.deny_key('/dev')

agent.file_safety.deny_key('/sys')

agent.file_safety.deny_key('.ssh')

agent.file_safety.deny_key('host')

agent.file_safety.deny_key('root')

agent.file_safety.deny_key('/proc')

agent.file_safety.deny_key('note.txt')

agent.file_safety.deny_key('link2.txt')

agent.file_safety.get_container_mirror_warning('/root/note.txt', None)

agent.file_safety.get_container_mirror_warning('/root/.hermes/profiles/group1/SOUL.md', '/root/.hermes')

agent.file_safety.get_nt_namespace_error('.', verb='Search')

agent.file_safety.get_nt_namespace_error('/root', verb='Read')

agent.file_safety.get_nt_namespace_error('note.txt', verb='Read')

agent.file_safety.get_nt_namespace_error('/dev/zero', verb='Read')

agent.file_safety.get_read_block_error('/root')

agent.file_safety.get_read_block_error('/dev/zero')

agent.file_safety.get_read_block_error('/dev/stdin')

agent.file_safety.get_read_block_error('/dev/urandom')

agent.file_safety.get_read_block_error('/proc/self/mem')

agent.file_safety.get_read_block_error('/proc/1/environ')

agent.file_safety.get_read_block_error('/workspace/.env')

agent.file_safety.get_read_block_error('/dev/../dev/zero')

agent.file_safety.get_safe_write_roots()

agent.file_safety.get_sandbox_mirror_warning('/root/note.txt')

agent.file_safety.get_sandbox_mirror_warning('/root/.hermes/profiles/group1/SOUL.md')

agent.file_safety.get_write_denied_error('/root/note.txt', verb='Write', entry=False)

agent.file_safety.get_write_denied_error('/outside/secret.txt', verb='Write', entry=False)

agent.file_safety.get_write_denied_error('/workspace/escape.txt', verb='Write', entry=False)

agent.file_safety.hermes_credential_homes()

agent.file_safety.is_blocked_device_path('/root')

agent.file_safety.is_blocked_device_path('/dev/zero')

agent.file_safety.is_blocked_device_path('/dev/null')

agent.file_safety.is_blocked_device_path('/workspace')

agent.file_safety.is_blocked_device_path('/proc/cpuinfo')

agent.file_safety.is_nt_namespace_path('.')

agent.file_safety.is_nt_namespace_path('/root')

agent.file_safety.is_nt_namespace_path('notes.md')

agent.file_safety.is_nt_namespace_path('note.txt')

agent.file_safety.is_project_env_basename('null')

agent.file_safety.is_project_env_basename('.env')

agent.file_safety.is_project_env_basename('root')

agent.file_safety.is_project_env_basename('a.mdc')

agent.file_safety.is_project_env_basename('s.json')

agent.file_safety.is_pseudo_filesystem_write_path('note.txt')

agent.file_safety.is_pseudo_filesystem_write_path('link2.txt')

agent.file_safety.is_pseudo_filesystem_write_path('moved.txt')

agent.file_safety.is_pseudo_filesystem_write_path('/root/.netrc')

agent.file_safety.is_write_approval_required('/root/.ssh/config')

agent.file_safety.is_write_approval_required('/outside/secret.txt')

agent.file_safety.is_write_approval_required('/workspace/escape.txt')

agent.file_safety.is_write_approval_required('/root/projects/notes.md')

agent.file_safety.is_write_denied('/root/.netrc')

agent.file_safety.is_write_denied('/root/.ssh/config')

agent.file_safety.is_write_denied('~/.aws/credentials')

agent.file_safety.is_write_denied('/root/.ssh/id_ed25519')

agent.file_safety.is_write_denied('/root/.aws/credentials')

agent.file_safety.local_drive_spelling('/root')

agent.file_safety.local_drive_spelling('/dev/zero')

agent.file_safety.local_drive_spelling('/dev/null')

agent.file_safety.local_drive_spelling('/dev/stdin')

agent.file_safety.local_drive_spelling('/workspace')

agent.file_safety.local_drive_spelling('/root/.netrc')

agent.file_safety.local_drive_spelling('/dev/urandom')

agent.file_safety.local_drive_spelling('/proc/cpuinfo')

agent.file_safety.resolved_home_credential_stores()

agent.file_safety.write_approval_key('/root/note.txt')

agent.file_safety.write_approval_key('/root/.ssh/config')

agent.file_safety.write_approval_key('/outside/secret.txt')

agent.file_safety.write_approval_key('/workspace/escape.txt')

agent.file_safety.write_approval_key('/root/projects/notes.md')

agent.interrupt_compat.request_hard_interrupt(types.SimpleNamespace(), None, tool_reason=None)

agent.monitoring.gateway_health._bounded_state('fatal', allowed={'connected', 'connecting', 'degraded', 'disabled', 'disconnected', 'error', 'failed', 'fatal', 'ok', 'paused', 'ready', 'retrying', 'running', 'unknown'})

agent.monitoring.gateway_health._bounded_state('disabled', allowed={'connected', 'connecting', 'degraded', 'disabled', 'disconnected', 'error', 'failed', 'fatal', 'ok', 'paused', 'ready', 'retrying', 'running', 'unknown'})

agent.monitoring.gateway_health._bounded_state('running', allowed={'connected', 'degraded', 'draining', 'error', 'failed', 'fatal', 'ok', 'ready', 'running', 'starting', 'startup_failed', 'stopped', 'stopping', 'unknown'})

agent.monitoring.gateway_health._bounded_state('retrying', allowed={'connected', 'connecting', 'degraded', 'disabled', 'disconnected', 'error', 'failed', 'fatal', 'ok', 'paused', 'ready', 'retrying', 'running', 'unknown'})

agent.monitoring.gateway_health._bounded_state('stopped', allowed={'connected', 'degraded', 'draining', 'error', 'failed', 'fatal', 'ok', 'ready', 'running', 'starting', 'startup_failed', 'stopped', 'stopping', 'unknown'})

agent.monitoring.gateway_health._bounded_state('starting', allowed={'connected', 'degraded', 'draining', 'error', 'failed', 'fatal', 'ok', 'ready', 'running', 'starting', 'startup_failed', 'stopped', 'stopping', 'unknown'})

agent.monitoring.gateway_health._bounded_state('degraded', allowed={'connected', 'degraded', 'draining', 'error', 'failed', 'fatal', 'ok', 'ready', 'running', 'starting', 'startup_failed', 'stopped', 'stopping', 'unknown'})

agent.monitoring.gateway_health._bounded_state('draining', allowed={'connected', 'degraded', 'draining', 'error', 'failed', 'fatal', 'ok', 'ready', 'running', 'starting', 'startup_failed', 'stopped', 'stopping', 'unknown'})

agent.monitoring.gateway_health._coerce_pid(826)

agent.monitoring.gateway_health._coerce_pid(2822)

agent.monitoring.gateway_health._coerce_pid(14198)

agent.monitoring.gateway_health._coerce_pid(28268)

agent.monitoring.gateway_health._coerce_pid(29170)

agent.monitoring.gateway_health._contains_any('fatal')

agent.monitoring.gateway_health._contains_any('startup')

agent.monitoring.gateway_health._contains_any('empty response')

agent.monitoring.gateway_health._contains_any('timeout', 'timed out')

agent.monitoring.gateway_health._dict_or_empty({})

agent.monitoring.gateway_health._dict_or_empty({'state': 'connecting', 'error_code': None, 'error_message': None, 'updated_at': '2026-12-24T13:14:29.291202+00:00', 'writer_pid': 29170, 'writer_start_time': 95298})

agent.monitoring.gateway_health._dict_or_empty({'state': 'connecting', 'error_code': None, 'error_message': None, 'updated_at': '2026-12-24T13:14:31.440029+00:00', 'writer_pid': 29170, 'writer_start_time': 95298})

agent.monitoring.gateway_health._dict_or_empty({'state': 'connecting', 'error_code': None, 'error_message': None, 'updated_at': '2026-12-24T13:14:32.353848+00:00', 'writer_pid': 29170, 'writer_start_time': 95298})

agent.monitoring.gateway_health._dict_or_empty({'state': 'connecting', 'error_code': None, 'error_message': None, 'updated_at': '2026-12-24T13:14:32.355203+00:00', 'writer_pid': 29170, 'writer_start_time': 95298})

agent.monitoring.gateway_health._dict_or_empty({'state': 'connecting', 'error_code': None, 'error_message': None, 'updated_at': '2026-12-24T13:14:33.394603+00:00', 'writer_pid': 29170, 'writer_start_time': 95298})

agent.monitoring.gateway_health._dict_or_empty({'state': 'disconnected', 'error_code': None, 'error_message': None, 'updated_at': '2026-12-24T13:11:12.529669+00:00', 'writer_pid': 13730, 'writer_start_time': 81422})

agent.monitoring.gateway_health._dict_or_empty({'discord': {'state': 'connecting', 'error_code': None, 'error_message': None, 'updated_at': '2026-12-24T13:14:29.291202+00:00', 'writer_pid': 29170, 'writer_start_time': 95298}})

agent.monitoring.gateway_health._optional_state(None, allowed={'connected', 'connecting', 'degraded', 'disabled', 'disconnected', 'error', 'failed', 'fatal', 'ok', 'paused', 'ready', 'retrying', 'running', 'unknown'})

agent.monitoring.gateway_health._optional_state('fatal', allowed={'connected', 'connecting', 'degraded', 'disabled', 'disconnected', 'error', 'failed', 'fatal', 'ok', 'paused', 'ready', 'retrying', 'running', 'unknown'})

agent.monitoring.gateway_health._optional_state('disabled', allowed={'connected', 'connecting', 'degraded', 'disabled', 'disconnected', 'error', 'failed', 'fatal', 'ok', 'paused', 'ready', 'retrying', 'running', 'unknown'})

agent.monitoring.gateway_health._optional_state('running', allowed={'connected', 'degraded', 'draining', 'error', 'failed', 'fatal', 'ok', 'ready', 'running', 'starting', 'startup_failed', 'stopped', 'stopping', 'unknown'})

agent.monitoring.gateway_health._optional_state('retrying', allowed={'connected', 'connecting', 'degraded', 'disabled', 'disconnected', 'error', 'failed', 'fatal', 'ok', 'paused', 'ready', 'retrying', 'running', 'unknown'})

agent.monitoring.gateway_health._optional_state('stopped', allowed={'connected', 'degraded', 'draining', 'error', 'failed', 'fatal', 'ok', 'ready', 'running', 'starting', 'startup_failed', 'stopped', 'stopping', 'unknown'})

agent.monitoring.gateway_health._optional_state('starting', allowed={'connected', 'degraded', 'draining', 'error', 'failed', 'fatal', 'ok', 'ready', 'running', 'starting', 'startup_failed', 'stopped', 'stopping', 'unknown'})

agent.monitoring.gateway_health._optional_state('degraded', allowed={'connected', 'degraded', 'draining', 'error', 'failed', 'fatal', 'ok', 'ready', 'running', 'starting', 'startup_failed', 'stopped', 'stopping', 'unknown'})

agent.monitoring.gateway_health._parse_active_agents(0)

agent.monitoring.gateway_health._safe_instance_id('s1')

agent.monitoring.gateway_health._safe_instance_id('s2')

agent.monitoring.gateway_health._safe_instance_id('job-1')

agent.monitoring.gateway_health._safe_instance_id('job-a')

agent.monitoring.gateway_health._safe_instance_id('job-b')

agent.monitoring.gateway_health._safe_instance_id('private')

agent.monitoring.gateway_health._safe_instance_id('job-post')

agent.monitoring.gateway_health._safe_instance_id('job-crash')

agent.monitoring.gateway_health._safe_profile()

agent.monitoring.gateway_health._safe_version()

agent.monitoring.gateway_health.classify_exit_reason(None, state='running', restart_requested=False)

agent.monitoring.gateway_health.classify_exit_reason('loop_liveness_watchdog', state='degraded', restart_requested=True)

agent.monitoring.gateway_health.classify_exit_reason('discord: Discord bot token already in use (PID 999). Stop the other gateway first.', state='startup_failed', restart_requested=False)

agent.monitoring.gateway_health.classify_exit_reason(None, state='stopped', restart_requested=False)

agent.monitoring.gateway_health.classify_exit_reason(None, state='degraded', restart_requested=False)

agent.monitoring.gateway_health.classify_gateway_error(None)

agent.monitoring.gateway_health.classify_gateway_error('MISSING_SDK')

agent.monitoring.gateway_health.classify_gateway_error('discord-token_lock')

agent.monitoring.gateway_health.classify_gateway_error('telegram_network_error')

agent.monitoring.gateway_health.classify_gateway_error('boom')

agent.monitoring.gateway_health.classify_gateway_error('whatsapp_unpaired')

agent.monitoring.gateway_health.platform_for_subsystem('gateway')

agent.monitoring.gateway_health.platform_for_subsystem('platform.base')

agent.monitoring.gateway_health.platform_for_subsystem('platform.slack')

agent.monitoring.gateway_health.platform_for_subsystem('platform.relay')

agent.monitoring.gateway_health.source_logger_for_export('gateway.run')

agent.monitoring.gateway_health.source_logger_for_export('gateway.relay.egress')

agent.monitoring.gateway_health.source_logger_for_export('gateway.platforms.base')

agent.monitoring.gateway_health.source_logger_for_export('gateway.platforms.slack')

agent.monitoring.gateway_health.subsystem_for_logger('gateway.run')

agent.monitoring.gateway_health.subsystem_for_logger('gateway.relay.egress')

agent.monitoring.gateway_health.subsystem_for_logger('gateway.platforms.base')

agent.monitoring.gateway_health.subsystem_for_logger('gateway.platforms.slack')

agent.monitoring.gateway_health_export.GatewayHealthExportRuntime(enabled=False, reason='disabled', streamer=None, metric_provider=None, log_handler=None, log_streamer=None, thread=None, stop_event=None).shutdown()

agent.monitoring.gateway_health_export._diagnostic_log_attributes({'event': 'gateway_diagnostic', 'name': 'platform.fatal', 'subsystem': 'platform.slack', 'profile': 'user@example.com', 'error_code': 'Bearer top-secret-token-0123456789', 'custom': 'must-not-egress'})

agent.monitoring.gateway_health_export._emit_snapshot_events({})

agent.monitoring.gateway_health_export._enabled({'monitoring': {'export': {'otlp': {'enabled': True, 'endpoint': 'http://127.0.0.1:4318'}}, 'gateway_health_export': {'enabled': True, 'metrics_enabled': True, 'diagnostic_events_enabled': False}}})

agent.monitoring.gateway_health_export._gateway_health_config({})

agent.monitoring.gateway_health_export._gateway_health_config({'monitoring': {'export': {'otlp': {'enabled': True, 'endpoint': 'http://127.0.0.1:4318'}}, 'gateway_health_export': {'enabled': True, 'metrics_enabled': True, 'diagnostic_events_enabled': False}}})

agent.monitoring.gateway_health_export._read_background_delegations_count()

agent.monitoring.gateway_health_export._read_background_work_count()

agent.monitoring.gateway_health_export._read_runtime_snapshot({}, events_only=True)

agent.monitoring.gateway_health_export._read_runtime_snapshot({}, events_only=False)

agent.monitoring.gateway_health_export.start_gateway_health_export({'monitoring': {'export': {'otlp': {'enabled': True, 'endpoint': 'http://127.0.0.1:4318'}}, 'gateway_health_export': {'enabled': True, 'metrics_enabled': True, 'diagnostic_events_enabled': False}}})

agent.proxy_bypass._ip_or_none('::1', ipaddress.ip_address)

agent.proxy_bypass._ip_or_none('host', ipaddress.ip_address)

agent.proxy_bypass._ip_or_none('10.1.2.3', ipaddress.ip_address)

agent.proxy_bypass._ip_or_none('127.0.0.1', ipaddress.ip_address)

agent.proxy_bypass._ip_or_none('127.8.0.1', ipaddress.ip_address)

agent.proxy_bypass._ip_or_none('127.0.0.2', ipaddress.ip_address)

agent.proxy_bypass._ip_or_none('192.168.1.20', ipaddress.ip_address)

agent.proxy_bypass._ip_or_none('::ffff:127.0.0.1', ipaddress.ip_address)

agent.proxy_bypass.add_loopback_no_proxy({'NO_PROXY': '*'})

agent.proxy_bypass.add_loopback_no_proxy({'NO_PROXY': 'git.internal, 10.0.0.0/8'})

agent.proxy_bypass.first_proxy_env_value()

agent.proxy_bypass.is_loopback_host('::1')

agent.proxy_bypass.is_loopback_host('chatgpt.com')

agent.proxy_bypass.is_loopback_host('127.0.0.1')

agent.proxy_bypass.is_loopback_host('127.8.0.1')

agent.proxy_bypass.is_loopback_host('localhost')

agent.proxy_bypass.loopback_connect_kwargs('http://127.0.0.2:9222')

agent.proxy_bypass.loopback_connect_kwargs('wss://connect.browserbase.com/cdp?apiKey=x')

agent.proxy_bypass.loopback_connect_kwargs('http://127.0.0.1:47001')

agent.proxy_bypass.loopback_connect_kwargs('http://[::ffff:127.0.0.1]:9222')

agent.proxy_bypass.loopback_connect_kwargs('ws://[::1]:9222/devtools/browser/abc')

agent.proxy_bypass.loopback_request_kwargs('http://127.0.0.2:9222')

agent.proxy_bypass.loopback_request_kwargs('http://example-host:9223/json/version')

agent.proxy_bypass.loopback_request_kwargs('http://[::ffff:127.0.0.1]:9222')

agent.proxy_bypass.loopback_request_kwargs('http://127.0.0.1:9222/json/version')

agent.proxy_bypass.loopback_request_kwargs('http://127.0.0.1:43111/json/version')

agent.proxy_bypass.no_proxy_entries('')

agent.proxy_bypass.no_proxy_entries('*')

agent.proxy_bypass.no_proxy_entries(None)

agent.proxy_bypass.no_proxy_entries('old.lan')

agent.proxy_bypass.no_proxy_entries('slack.com')

agent.proxy_bypass.no_proxy_entries('mirror.corp')

agent.proxy_bypass.no_proxy_entries('*.slack.com')

agent.proxy_bypass.no_proxy_entries('git.internal, 10.0.0.0/8')

agent.proxy_bypass.no_proxy_entry_matches('::1', '::1', 8080)

agent.proxy_bypass.no_proxy_entry_matches('127.0.0.1', '::1', 8080)

agent.proxy_bypass.no_proxy_entry_matches('::1', '::1', None)

agent.proxy_bypass.no_proxy_entry_matches('host', 'host', None)

agent.proxy_bypass.no_proxy_entry_matches('10.0.0.0/8', '10.1.2.3', None)

agent.proxy_bypass.should_bypass_proxy(None, no_proxy_value=None)

agent.proxy_bypass.should_bypass_proxy('10.1.2.3', no_proxy_value=None)

agent.proxy_bypass.should_bypass_proxy('files.slack.com', no_proxy_value=None)

agent.proxy_bypass.should_bypass_proxy('api.example.com', no_proxy_value=None)

agent.proxy_bypass.should_bypass_proxy('api.telegram.org', no_proxy_value=None)

agent.proxy_bypass.split_host_port('::1')

agent.proxy_bypass.split_host_port('host')

agent.proxy_bypass.split_host_port('10.1.2.3')

agent.proxy_bypass.split_host_port('127.0.0.1')

agent.proxy_bypass.split_host_port('localhost')

agent.proxy_bypass.split_host_port('slack.com')

agent.proxy_bypass.split_host_port('10.0.0.0/8')

agent.proxy_bypass.split_host_port('*.internal')

agent.redact._redact_credential_store_lines('OPENAI_API_KEY', mask_nonreusable=False)

agent.redact._redact_credential_store_lines('PYTHONSTARTUP=/tmp/x.py', mask_nonreusable=False)

agent.redact._redact_credential_store_lines('api_key: zprofileSecret789', mask_nonreusable=False)

agent.redact._redact_credential_store_lines('SERVICE_TOKEN=zshRcSecret123', mask_nonreusable=False)

agent.redact._redact_credential_store_lines('OPENAI_API_KEY=sk-pro...o5P6', mask_nonreusable=False)

agent.redact._redact_credential_store_lines('GITHUB_TOKEN: «redacted:ghp_…»', mask_nonreusable=True)

agent.redact._redact_credential_store_lines('api_key: hermesConfigSecret123', mask_nonreusable=False)

agent.redact._redact_credential_store_lines('SERVICE_TOKEN=profileSecret456', mask_nonreusable=False)

agent.retry_utils._error_text(types.SimpleNamespace(status_code=429, body={'error': {'code': '1305', 'message': 'The service may be temporarily overloaded, please try again later'}}))

agent.retry_utils._status_of(types.SimpleNamespace(body={'error': {'type': 'usage_limit_reached', 'message': 'The usage limit has been reached'}}, response=types.SimpleNamespace(headers={})))

agent.retry_utils._status_of(types.SimpleNamespace(body={'error': {'code': 'device_code_exhausted', 'message': 'Weekly credits exhausted.', 'resets_at': '2026-04-12T10:30:00Z'}}, response=types.SimpleNamespace(headers={})))

agent.retry_utils.adaptive_rate_limit_backoff(1, base_url='https://api.z.ai/api/coding/paas/v4', model='glm-5.2', error=types.SimpleNamespace(status_code=429, body={'error': {'code': '1305', 'message': 'The service may be temporarily overloaded, please try again later'}}), default_wait=1.0, short_attempts=3)

agent.retry_utils.adaptive_rate_limit_backoff(4, base_url='https://api.z.ai/api/coding/paas/v4', model='glm-5.2', error=types.SimpleNamespace(status_code=429, body={'error': {'code': '1305', 'message': 'The service may be temporarily overloaded, please try again later'}}), default_wait=1.0, short_attempts=3)

agent.retry_utils.adaptive_rate_limit_backoff(5, base_url='https://api.z.ai/api/coding/paas/v4', model='glm-5.2', error=types.SimpleNamespace(status_code=429, body={'error': {'code': '1305', 'message': 'The service may be temporarily overloaded, please try again later'}}), default_wait=1.0, short_attempts=3)

agent.retry_utils.adaptive_rate_limit_backoff(6, base_url='https://api.z.ai/api/coding/paas/v4', model='glm-5.2', error=types.SimpleNamespace(status_code=429, body={'error': {'code': '1305', 'message': 'The service may be temporarily overloaded, please try again later'}}), default_wait=1.0, short_attempts=3)

agent.retry_utils.adaptive_rate_limit_backoff(7, base_url='https://api.z.ai/api/coding/paas/v4', model='glm-5.2', error=types.SimpleNamespace(status_code=429, body={'error': {'code': '1305', 'message': 'The service may be temporarily overloaded, please try again later'}}), default_wait=1.0, short_attempts=3)

agent.retry_utils.adaptive_rate_limit_backoff(2, base_url='https://api.z.ai/api/coding/paas/v4', model='glm-5.2', error=types.SimpleNamespace(status_code=429, body={'error': {'code': '1305', 'message': 'The service may be temporarily overloaded, please try again later'}}), default_wait=1.0, short_attempts=3)

agent.retry_utils.http_date_timestamp('n/a')

agent.retry_utils.http_date_timestamp('Thu, 24 Dec 2026 13:23:12 GMT')

agent.retry_utils.http_date_timestamp('Thu, 24 Dec 2026 13:23:13 GMT')

agent.retry_utils.http_date_timestamp('Sun, 06 Nov 1994 08:49:37 GMT')

agent.retry_utils.http_date_timestamp('Thu, 24 Dec 2026 13:16:51 GMT')

agent.retry_utils.http_date_timestamp('Thu, 24 Dec 2026 13:13:51 GMT')

agent.retry_utils.http_date_timestamp('bad')

agent.retry_utils.is_zai_coding_overload_error(base_url='https://api.z.ai/api/coding/paas/v4', model='glm-5.2', error=types.SimpleNamespace(status_code=429, body={'error': {'code': '1305', 'message': 'The service may be temporarily overloaded, please try again later'}}))

agent.retry_utils.jittered_backoff(1, base_delay=4.0, max_delay=12.0, jitter_ratio=0.5)

agent.retry_utils.jittered_backoff(1, base_delay=5.0, max_delay=120.0, jitter_ratio=0.0)

agent.retry_utils.jittered_backoff(2, base_delay=5.0, max_delay=120.0, jitter_ratio=0.0)

agent.retry_utils.jittered_backoff(3, base_delay=5.0, max_delay=120.0, jitter_ratio=0.0)

agent.retry_utils.jittered_backoff(4, base_delay=5.0, max_delay=120.0, jitter_ratio=0.0)

agent.retry_utils.jittered_backoff(10, base_delay=5.0, max_delay=60.0, jitter_ratio=0.0)

agent.retry_utils.jittered_backoff(1, base_delay=10.0, max_delay=120.0, jitter_ratio=0.5)

agent.retry_utils.parse_retry_after_seconds(0)

agent.retry_utils.parse_retry_after_seconds({})

agent.retry_utils.parse_retry_after_seconds(19)

agent.retry_utils.parse_retry_after_seconds(45)

agent.retry_utils.parse_retry_after_seconds(750)

agent.retry_utils.parse_retry_after_seconds(120)

agent.retry_utils.parse_retry_after_seconds(3.25)

agent.retry_utils.parse_retry_after_seconds(' 4.5 ')

agent.retry_utils.provider_error_source(types.SimpleNamespace(body={'error': {'type': 'usage_limit_reached', 'message': 'The usage limit has been reached'}}, response=types.SimpleNamespace(headers={})), explicit_only=True)

agent.retry_utils.provider_error_source(types.SimpleNamespace(body={'error': {'code': 'device_code_exhausted', 'message': 'Weekly credits exhausted.', 'resets_at': '2026-04-12T10:30:00Z'}}, response=types.SimpleNamespace(headers={})), explicit_only=True)

agent.retry_utils.reset_delay_from_message('cycle')

agent.retry_utils.reset_delay_from_message('resets at 12:15 UTC')

agent.retry_utils.reset_delay_from_message('Please try again in 20ms.')

agent.retry_utils.reset_delay_from_message('Please try again in 6m0s.')

agent.retry_utils.reset_delay_from_message("{'resets_in_seconds': 30995}")

agent.retry_utils.reset_delay_from_message('Your usage limit resets at 16:15 UTC')

agent.retry_utils.reset_delay_from_message('usage limit reached, resets in 8 hours')

agent.retry_utils.reset_delay_from_message('rate limit exceeded, try again in 60 seconds')

agent.retry_utils.reset_envelope(types.SimpleNamespace(body={'error': {'type': 'usage_limit_reached', 'message': 'The usage limit has been reached'}}, response=types.SimpleNamespace(headers={})), {'error': {'type': 'usage_limit_reached', 'message': 'The usage limit has been reached'}})

agent.retry_utils.reset_envelope(types.SimpleNamespace(body={'error': {'code': 'device_code_exhausted', 'message': 'Weekly credits exhausted.', 'resets_at': '2026-04-12T10:30:00Z'}}, response=types.SimpleNamespace(headers={})), {'error': {'code': 'device_code_exhausted', 'message': 'Weekly credits exhausted.', 'resets_at': '2026-04-12T10:30:00Z'}})

agent.retry_utils.retry_error_source(types.SimpleNamespace(body={'error': {'type': 'usage_limit_reached', 'message': 'The usage limit has been reached'}}, response=types.SimpleNamespace(headers={})))

agent.retry_utils.retry_error_source(types.SimpleNamespace(body={'error': {'code': 'device_code_exhausted', 'message': 'Weekly credits exhausted.', 'resets_at': '2026-04-12T10:30:00Z'}}, response=types.SimpleNamespace(headers={})))

agent.retry_utils.zai_coding_overload_retry_ceiling(3)

agent.runtime_cwd._existing_dir('~', 'TERMINAL_CWD')

agent.runtime_cwd._existing_dir('/tmp', 'configured working directory')

agent.runtime_cwd._is_install_tree(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

agent.runtime_cwd._resolve_configured_cwd(override_is_final=True, include_session_override=True)

agent.runtime_cwd._resolve_configured_cwd(override_is_final=True, include_session_override=False)

agent.runtime_cwd._resolve_configured_cwd(override_is_final=False, include_session_override=True)

agent.runtime_cwd.clear_session_cwd()

agent.runtime_cwd.process_cwd()

agent.runtime_cwd.resolve_agent_cwd()

agent.runtime_cwd.resolve_context_cwd(include_session_override=True)

agent.runtime_cwd.resolve_context_cwd(include_session_override=False)

agent.runtime_cwd.scope_terminal_cwd()

agent.runtime_cwd.scoped_session_cwd()

agent.runtime_cwd.set_session_cwd('')

agent.runtime_cwd.set_session_cwd('.')

agent.runtime_cwd.set_session_cwd(None)

agent.runtime_cwd.set_session_cwd('/tmp')

agent.runtime_scope.Profile.current()

agent.runtime_scope._identity(hermes_scope.Scope(tenant='acme', agent='two', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

agent.runtime_scope._identity(hermes_scope.Scope(tenant='acme', agent='one', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

agent.runtime_scope._identity(hermes_scope.Scope(tenant='acme', agent='bot', actor=hermes_scope.Principal(id='u'), owner=hermes_scope.Group(id='support'), can_administer=True))

agent.runtime_scope._identity(hermes_scope.Scope(tenant='other', agent='one', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

agent.runtime_scope._identity(hermes_scope.Scope(tenant='acme', agent='bot', actor=hermes_scope.Principal(id='u'), owner=hermes_scope.Group(id='support'), can_administer=False))

agent.runtime_scope._identity(hermes_scope.Scope(tenant='acme', agent='agent-7', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

agent.runtime_scope._identity(hermes_scope.Scope(tenant='acme', agent='bot', actor=hermes_scope.Principal(id='u'), owner=hermes_scope.Group(id='other-team'), can_administer=False))

agent.runtime_scope._identity(hermes_scope.Scope(tenant='acme', agent='bot', actor=hermes_scope.Principal(id='other'), owner=hermes_scope.Group(id='support'), can_administer=False))

agent.runtime_scope._refuse_inside_hosted('Profile.current()', unless=None)

agent.runtime_scope._refuse_inside_hosted('a bind of another scope', unless=hermes_scope.Scope(tenant='other', agent='one', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

agent.runtime_scope._refuse_inside_hosted('a bind of another scope', unless=hermes_scope.Scope(tenant='acme', agent='bot', actor=hermes_scope.Principal(id='other'), owner=hermes_scope.Group(id='support'), can_administer=False))

agent.runtime_scope._refuse_inside_hosted('a local profile bind', unless=None)

agent.runtime_scope._refuse_inside_hosted('a legacy profile setter tried to switch profiles', unless=None)

agent.runtime_scope.bind_state(hermes_scope.Scope(tenant='acme', agent='one', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True), secrets=None, hydrate_secrets=True, stamp_home=True, env_overlay=None, home_override=True, terminal=True, terminal_policy=None, defer_terminal=False)

agent.runtime_scope.bind_state(hermes_scope.Scope(tenant='acme', agent='bot', actor=hermes_scope.Principal(id='u'), owner=hermes_scope.Group(id='support'), can_administer=False), secrets=None, hydrate_secrets=True, stamp_home=True, env_overlay=None, home_override=True, terminal=True, terminal_policy=None, defer_terminal=False)

agent.runtime_scope.bind_state(hermes_scope.Scope(tenant='acme', agent='agent-7', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True), secrets=None, hydrate_secrets=True, stamp_home=True, env_overlay=None, home_override=True, terminal=True, terminal_policy=None, defer_terminal=False)

agent.runtime_scope.bind_state(hermes_scope.Scope(tenant='acme', agent='agent-a', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True), secrets=None, hydrate_secrets=True, stamp_home=True, env_overlay=None, home_override=True, terminal=True, terminal_policy=None, defer_terminal=False)

list(agent.runtime_scope.bind_turn('s1', 't1', hermes_scope.Fence(epoch=1, generation=1)))

list(agent.runtime_scope.bind_turn('s1', 't1', hermes_scope.Fence(epoch=4, generation=9)))

list(agent.runtime_scope.bind_turn('s1', 't2', hermes_scope.Fence(epoch=2, generation=4)))

list(agent.runtime_scope.bind_turn('s1', 't1', hermes_scope.Fence(epoch=2, generation=3)))

agent.runtime_scope.claim_fence({'admission_id': 'cron-owner-admission', 'request_id': 'cron-owner-request', 'principal_id': 'cron-owner', 'owner_epoch': 1, 'generation': 1, 'payload': {'text': ''}})

agent.runtime_scope.claim_fence({'seq': 3, 'admission_id': '1d82530b07c144b98349f3b70e0ae320', 'request_id': 'r2', 'principal_id': 'human', 'target_session_id': 'local-c76b5f9abf8a8883f5077e09b3b4c60a5364c1048a1925bab374ea565eeadf70', 'payload': {'text': 'hi'}, 'intent': persistence.authority.admissions.AdmissionIntent.QUEUE, 'status': persistence.authority.admissions.AdmissionStatus.STARTED, 'outcome': None, 'owner_epoch': 2, 'generation': 3, 'transcript_mark': 0})

agent.runtime_scope.claim_fence({'seq': 2, 'admission_id': '36ef57365c7f4ed499f38ede41c97777', 'request_id': 'follower', 'principal_id': 'auth:v1:["","","human"]', 'target_session_id': 's', 'payload': {'local_operator_v1': {'principal_id': 'auth:v1:["","","human"]', 'profile_id': 'p', 'session_id': 's'}, 'text': 'FOLLOWER'}, 'intent': persistence.authority.admissions.AdmissionIntent.QUEUE, 'status': persistence.authority.admissions.AdmissionStatus.STARTED, 'outcome': None, 'owner_epoch': 2, 'generation': 2, 'transcript_mark': 1})

agent.runtime_scope.legacy_switch(None, secrets=None, env_overlay=None)

agent.runtime_scope.owns_bound_scope(None)

agent.runtime_scope.owns_bound_scope('agent-7')

hermes_cli._startup_fast._parse_openai_version_text('__version__ = "1.99.0"\n')

hermes_cli._startup_fast._parse_openai_version_text('__version__ = "2.60.1"\n')

hermes_cli._startup_fast._parse_openai_version_text('__version__ = "2.54.0"  # x-release-please-version\n')

hermes_cli._startup_fast._read_text('/proc/1/cgroup')

hermes_cli._startup_fast._realpath_or_self('/home/user/ferrmes/test-kit')

hermes_cli._startup_fast._realpath_or_self('/home/user/ferrmes/test-kit/hermes')

hermes_cli._startup_fast._realpath_or_self('/home/user/ferrmes/test-kit/hermes/scripts/ci')

hermes_cli._startup_fast._realpath_or_self('/home/user/ferrmes/test-kit/hermes/tests/scripts')

hermes_cli._startup_fast._realpath_or_self('__editable__.hermes_agent-1.0.6.finder.__path_hook__')

hermes_cli._startup_fast._realpath_or_self('/home/user/ferrmes/test-kit/venv/lib/python3.14/site-packages')

hermes_cli._startup_fast._realpath_or_self('/root/.local/share/uv/python/cpython-3.14.6-linux-x86_64-gnu/lib/python3.14')

hermes_cli._startup_fast._realpath_or_self('/root/.local/share/uv/python/cpython-3.14.6-linux-x86_64-gnu/lib/python314.zip')

hermes_cli._startup_fast.container_mode_may_be_active()

hermes_cli._startup_fast.ensure_project_root_on_path()

hermes_cli._startup_fast.is_container_startup_environment()

hermes_cli._startup_fast.is_desktop_ssh_backend_argv(['hermes', 'serve'])

hermes_cli._startup_fast.is_desktop_ssh_backend_argv(['/opt/venv/bin/python', '-m', 'hermes_cli.main', 'serve', '--isolated', '--ssh-session-token-file', '/tmp/t', '--port', '0'])

hermes_cli._startup_fast.is_desktop_ssh_backend_argv(['hermes', 'dashboard'])

hermes_cli._startup_fast.is_desktop_ssh_backend_argv(['hermes', 'gateway', 'run'])

hermes_cli._startup_fast.is_desktop_ssh_backend_argv(['hermes', '-p', 'work', 'serve'])

hermes_cli._startup_fast.is_global_fast_version_argv(['chat'])

hermes_cli._startup_fast.is_global_fast_version_argv(['update'])

hermes_cli._startup_fast.is_global_fast_version_argv(['pm', 'doctor'])

hermes_cli._startup_fast.is_global_fast_version_argv(['gateway', 'status'])

hermes_cli._startup_fast.normalize_hermes_home_env()

hermes_cli._startup_fast.read_openai_version()

hermes_cli._startup_fast.try_fast_version(None)

hermes_cli._subprocess_compat._close_job(None)

hermes_cli._subprocess_compat._git_argv0_unusable(['git'], None, cwd=None)

hermes_cli._subprocess_compat._git_argv0_unusable(['git', '-C', '/repo', 'status'], None, cwd=None)

hermes_cli._subprocess_compat._git_argv0_unusable(['git', '-C', '/tmp', 'branch', '--show-current'], None, cwd=None)

hermes_cli._subprocess_compat._git_argv0_unusable(['git'], None, cwd=pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

hermes_cli._subprocess_compat._git_argv0_unusable(['git', '-C', '/tmp', 'rev-parse', '--short', 'HEAD'], None, cwd=None)

hermes_cli._subprocess_compat._git_resolver()

hermes_cli._subprocess_compat._git_usable({})

hermes_cli._subprocess_compat._guarded_workspace(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), None)

hermes_cli._subprocess_compat._honours_no_lazy_fetch((2, 43, 0))

hermes_cli._subprocess_compat._honours_no_lazy_fetch((2, 44, 1))

hermes_cli._subprocess_compat._honours_no_lazy_fetch((2, 45, 0))

hermes_cli._subprocess_compat._honours_no_lazy_fetch((2, 39, 3))

hermes_cli._subprocess_compat._honours_no_lazy_fetch((2, 45, 1))

hermes_cli._subprocess_compat._round_trips('inc0')

hermes_cli._subprocess_compat._round_trips('inc1')

hermes_cli._subprocess_compat._round_trips('inc2')

hermes_cli._subprocess_compat._round_trips('inc3')

hermes_cli._subprocess_compat._safe_directory_cache_key({})

hermes_cli._subprocess_compat._text_names_hermes('c:\\users\\shermesa\\app.exe')

hermes_cli._subprocess_compat._text_names_hermes('/opt/hermes-agent/venv/bin/python')

hermes_cli._subprocess_compat._text_names_hermes('C:\\Users\\x\\.hermes-runtime\\python.exe -m hermes_cli.main')

hermes_cli._subprocess_compat._user_safe_directories({})

hermes_cli._subprocess_compat._workspace_base(None)

hermes_cli._subprocess_compat.bounded_git_probe(['git', '-C', '/repo', 'status'], timeout=1.5, env=None)

hermes_cli._subprocess_compat.bounded_git_probe(['git', '-C', '/home/user/ferrmes/test-kit/hermes', 'rev-parse', '--git-dir'], timeout=2.5, env=None)

hermes_cli._subprocess_compat.bounded_git_probe(['git', '-C', '/home/user/ferrmes/test-kit/hermes', 'rev-parse', '--short', 'HEAD'], timeout=1.5, env=None)

hermes_cli._subprocess_compat.bounded_git_probe(['git', '-C', '/tmp', 'branch', '--show-current'], timeout=1.5, env=None)

hermes_cli._subprocess_compat.bounded_git_probe(['git', '-C', '/tmp', 'rev-parse', '--short', 'HEAD'], timeout=1.5, env=None)

hermes_cli._subprocess_compat.harden_git_argv(['diff'])

hermes_cli._subprocess_compat.harden_git_argv(['status'])

hermes_cli._subprocess_compat.harden_git_argv(['log', 'x'])

hermes_cli._subprocess_compat.harden_git_argv(['show', 'x'])

hermes_cli._subprocess_compat.harden_git_argv(['blame', 'x'])

hermes_cli._subprocess_compat.harden_git_argv(['diff', 'HEAD'])

hermes_cli._subprocess_compat.harden_git_argv(['log', '-1', '-p'])

hermes_cli._subprocess_compat.harden_git_argv(['rev-parse', 'HEAD'])

hermes_cli._subprocess_compat.no_prompt_git_kwargs()

hermes_cli._subprocess_compat.noninteractive_git_env({})

hermes_cli._subprocess_compat.noninteractive_git_env(None)

hermes_cli._subprocess_compat.pid_is_hermes(0, expected_start_time=None)

hermes_cli._subprocess_compat.pid_is_hermes(1234, expected_start_time=None)

hermes_cli._subprocess_compat.pid_is_hermes(-1, expected_start_time=None)

hermes_cli._subprocess_compat.pid_is_hermes(1234, expected_start_time=123)

hermes_cli._subprocess_compat.pid_is_hermes(True, expected_start_time=None)

hermes_cli._subprocess_compat.posix_is_zombie(12345)

hermes_cli._subprocess_compat.process_start_time_stdlib(405)

hermes_cli._subprocess_compat.process_start_time_stdlib(426)

hermes_cli._subprocess_compat.process_start_time_stdlib(436)

hermes_cli._subprocess_compat.process_start_time_stdlib(459)

hermes_cli._subprocess_compat.process_start_time_stdlib(538)

hermes_cli._subprocess_compat.process_start_time_stdlib(546)

hermes_cli._subprocess_compat.process_start_time_stdlib(654)

hermes_cli._subprocess_compat.process_start_time_stdlib(824)

hermes_cli._subprocess_compat.resolve_node_command('sh', ['-c', 'echo hi'])

hermes_cli._subprocess_compat.selected_git_env(None)

hermes_cli._subprocess_compat.split_command_line('/bin/true')

hermes_cli._subprocess_compat.suppress_platform_ver_console()

hermes_cli._subprocess_compat.windows_detach_flags()

hermes_cli._subprocess_compat.windows_detach_flags_without_breakaway()

hermes_cli._subprocess_compat.windows_detach_popen_kwargs()

hermes_cli._subprocess_compat.windows_hide_flags()

hermes_cli._subprocess_compat.workspace_git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), None, worktree_add=False)

hermes_cli.active_sessions.ActiveSessionRefusal.__new__(hermes_cli.active_sessions.ActiveSessionRefusal, 'Hermes is at the active session limit (1/1). Held by: desktop. Try again when another session finishes.', 'MAX_CONCURRENT_SESSIONS')

hermes_cli.active_sessions.ActiveSessionRefusal.__new__(hermes_cli.active_sessions.ActiveSessionRefusal, 'Hermes is at the active session limit (1/1). Held by: tui, oldest 0m ago. Try again when another session finishes.', 'MAX_CONCURRENT_SESSIONS')

hermes_cli.active_sessions.ActiveSessionRefusal.__new__(hermes_cli.active_sessions.ActiveSessionRefusal, 'Hermes is at the active session limit (2/2). Held by: tui x2, oldest 0m ago. Try again when another session finishes.', 'MAX_CONCURRENT_SESSIONS')

hermes_cli.active_sessions.ActiveSessionRefusal.__new__(hermes_cli.active_sessions.ActiveSessionRefusal, 'Hermes is at the active session limit (1/1). Held by: desktop, oldest 0m ago. Try again when another session finishes.', 'MAX_CONCURRENT_SESSIONS')

hermes_cli.active_sessions.ActiveSessionRefusal.__new__(hermes_cli.active_sessions.ActiveSessionRefusal, 'This chat is open in another Hermes window/terminal. Use it there, or start a new chat here.\nDetails: session S opened by tui 0m ago.', 'SESSION_NOT_OWNED')

hermes_cli.active_sessions.ActiveSessionRefusal.__new__(hermes_cli.active_sessions.ActiveSessionRefusal, 'This chat is open in another Hermes window/terminal. Use it there, or start a new chat here.\nDetails: session A opened by desktop 0m ago.', 'SESSION_NOT_OWNED')

hermes_cli.active_sessions.ActiveSessionRefusal.__new__(hermes_cli.active_sessions.ActiveSessionRefusal, 'This chat is open in another Hermes window/terminal. Use it there, or start a new chat here.\nDetails: session s1-key opened by desktop 0m ago.', 'SESSION_NOT_OWNED')

hermes_cli.active_sessions.ActiveSessionRefusal.__new__(hermes_cli.active_sessions.ActiveSessionRefusal, 'This chat is open in another Hermes window/terminal. Use it there, or start a new chat here.\nDetails: session two-windows opened by desktop 0m ago.', 'SESSION_NOT_OWNED')

hermes_cli.active_sessions._clean_metadata({'live_session_id': 'ui-1'})

hermes_cli.active_sessions._clean_metadata({'live_session_id': 'tab-1'})

hermes_cli.active_sessions._clean_metadata({'live_session_id': 'tab-2'})

hermes_cli.active_sessions._clean_metadata({'live_session_id': 'live-0'})

hermes_cli.active_sessions._clean_metadata({'live_session_id': 'live-1'})

hermes_cli.active_sessions._clean_metadata({'live_session_id': 'live-2'})

hermes_cli.active_sessions._clean_metadata({'live_session_id': 'live-3'})

hermes_cli.active_sessions._clean_metadata({'live_session_id': 'live-4'})

hermes_cli.active_sessions._drop_self_orphans([], None)

hermes_cli.active_sessions._drop_self_orphans([{'lease_id': 'orphan', 'pid': 12607}, {'lease_id': 'live', 'pid': 12607}, {'lease_id': 'foreign', 'pid': 12608}], None)

hermes_cli.active_sessions._drop_self_orphans([{'lease_id': 'orphan', 'pid': 12607}, {'lease_id': 'live', 'pid': 12607}, {'lease_id': 'foreign', 'pid': 12608}], {'live'})

hermes_cli.active_sessions._drop_self_orphans([{'lease_id': 'stale-sibling', 'pid': 1, 'process_start_time': 1234.5, 'session_id': 'old-chat', 'surface': 'desktop', 'track_liveness': True}], None)

hermes_cli.active_sessions._drop_self_orphans([{'lease_id': '2328805b17a24317b2c9887054a61dba', 'pid': 12607, 'process_start_time': 1798118097.04, 'session_id': 'fresh', 'started_at': 1798118214.04731, 'surface': 'desktop', 'updated_at': 1798118214.04731}], set([]))

hermes_cli.active_sessions._drop_self_orphans([{'lease_id': '4523b9dce4824719ac49250f26635f34', 'pid': 20965, 'process_start_time': 1798117909.39, 'session_id': 'old-live', 'started_at': 1798117927.6680067, 'surface': 'cli', 'updated_at': 1798117927.6680067}], None)

hermes_cli.active_sessions._drop_self_orphans([{'lease_id': '65e96e8c7ebf47218584efc4beb5a20a', 'pid': 12607, 'process_start_time': 1798118097.04, 'session_id': 'root-orphan', 'started_at': 1798118213.817891, 'surface': 'desktop', 'updated_at': 1798118213.817891}], set([]))

hermes_cli.active_sessions._drop_self_orphans([{'lease_id': '670d9cdddf8341a7a0c4dff1db9cc5c9', 'pid': 12607, 'process_start_time': 1798118097.04, 'session_id': 'profile-orphan', 'started_at': 1798118213.8196282, 'surface': 'desktop', 'updated_at': 1798118213.8196282}], set([]))

hermes_cli.active_sessions._holds_session([], 'shared-profile-session')

hermes_cli.active_sessions._holds_session([{'lease_id': 'stale-sibling', 'pid': 1, 'process_start_time': 1234.5, 'session_id': 'old-chat', 'surface': 'desktop', 'track_liveness': True}], 'new-chat')

hermes_cli.active_sessions._is_same_writer({'lease_id': '89feb647737f487c848508503f3a680b', 'metadata': {'live_session_id': 'live-7'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S', 'started_at': 1798118077.70646, 'surface': 'tui', 'updated_at': 1798118077.70646}, {'live_session_id': 'live-8'})

hermes_cli.active_sessions._is_same_writer({'lease_id': '248769bb9dc14fd4a4327b38b67160ba', 'metadata': {'live_session_id': 'tab-1'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S', 'started_at': 1798118077.8080533, 'surface': 'tui', 'updated_at': 1798118077.8080533}, {'live_session_id': 'tab-1'})

hermes_cli.active_sessions._is_same_writer({'lease_id': '349d3a9a9189401796619c2e3cb7b765', 'metadata': {'live_session_id': 'tab-1'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S', 'started_at': 1798118077.8100471, 'surface': 'tui', 'updated_at': 1798118077.8100471}, {'live_session_id': 'tab-2'})

hermes_cli.active_sessions._is_same_writer({'lease_id': 'b28a79c686c34135a7f4372c98b9d03c', 'metadata': {'live_session_id': 'live-0'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S', 'started_at': 1798118077.6665542, 'surface': 'tui', 'updated_at': 1798118077.6665542}, {'live_session_id': 'live-1'})

hermes_cli.active_sessions._is_same_writer({'lease_id': '8389e85cb8114a8fb775efd3ad1d7a1a', 'metadata': {'live_session_id': 'live-13'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S', 'started_at': 1798118077.754979, 'surface': 'tui', 'updated_at': 1798118077.754979}, {'live_session_id': 'live-14'})

hermes_cli.active_sessions._lease_entry(lease_id='ef86ca67f5184423850c03464fb2e65b', session_id='team', surface='cli', metadata=None, track_liveness=False)

hermes_cli.active_sessions._lease_entry(lease_id='07a0433dd04645be975f6e4455af80af', session_id='cli-1', surface='cli', metadata=None, track_liveness=False)

hermes_cli.active_sessions._lease_entry(lease_id='bc8147da0a0b4287ad1144ae9c4cca26', session_id='cli-old', surface='cli', metadata=None, track_liveness=False)

hermes_cli.active_sessions._lease_entry(lease_id='1f9d583160f449eb82d58718619aed19', session_id='old', surface='desktop', metadata=None, track_liveness=False)

hermes_cli.active_sessions._lease_entry(lease_id='de49a8e7616f470e8bab559a805020b1', session_id='kept', surface='desktop', metadata=None, track_liveness=False)

hermes_cli.active_sessions._lease_entry(lease_id='4523b9dce4824719ac49250f26635f34', session_id='old-live', surface='cli', metadata=None, track_liveness=False)

hermes_cli.active_sessions._lease_entry(lease_id='2328805b17a24317b2c9887054a61dba', session_id='fresh', surface='desktop', metadata=None, track_liveness=False)

hermes_cli.active_sessions._lease_entry(lease_id='713c19bcf6c048f8b51141fc9f2a0e71', session_id='locked', surface='desktop', metadata=None, track_liveness=False)

hermes_cli.active_sessions._lease_paths(None, None)

hermes_cli.active_sessions._nonblank_str('')

hermes_cli.active_sessions._nonblank_str('A')

hermes_cli.active_sessions._nonblank_str(None)

hermes_cli.active_sessions._nonblank_str('  ')

hermes_cli.active_sessions._nonblank_str('B')

hermes_cli.active_sessions._optional_float(1.0)

hermes_cli.active_sessions._optional_float(None)

hermes_cli.active_sessions._optional_float('nan')

hermes_cli.active_sessions._optional_float(1234.5)

hermes_cli.active_sessions._optional_float(1798118048.9)

hermes_cli.active_sessions._optional_float(1798118097.04)

hermes_cli.active_sessions._optional_float(1798118139.04)

hermes_cli.active_sessions._optional_float(1798117909.39)

hermes_cli.active_sessions._optional_isinstance(1, str)

hermes_cli.active_sessions._optional_isinstance(None, str)

hermes_cli.active_sessions._optional_isinstance([], dict)

hermes_cli.active_sessions._optional_isinstance('yes', bool)

hermes_cli.active_sessions._optional_isinstance(None, bool)

hermes_cli.active_sessions._own_start_time()

hermes_cli.active_sessions._pid_liveness(6329, 1.0, lenient=True)

hermes_cli.active_sessions._pid_liveness(1, 1234.5, lenient=False)

hermes_cli.active_sessions._pid_liveness(12607, None, lenient=True)

hermes_cli.active_sessions._pid_liveness(12607, 1.0, lenient=False)

hermes_cli.active_sessions._pid_liveness(2147483646, 1.0, lenient=True)

hermes_cli.active_sessions._process_start_time(425)

hermes_cli.active_sessions._process_start_time(533)

hermes_cli.active_sessions._process_start_time(826)

hermes_cli.active_sessions._process_start_time(5647)

hermes_cli.active_sessions._process_start_time(6329)

hermes_cli.active_sessions._process_start_time(6592)

hermes_cli.active_sessions._process_start_time(12607)

hermes_cli.active_sessions._process_start_time(17435)

hermes_cli.active_sessions._prune_dead([], strict=True, target_session_id='A', target_pid=None)

hermes_cli.active_sessions._prune_dead([{'lease_id': 'unknown-owner', 'pid': 12345, 'session_id': 'session-1', 'surface': 'desktop', 'track_liveness': True}], strict=True, target_session_id='session-1', target_pid=None)

hermes_cli.active_sessions._prune_dead([{'lease_id': 'live-1', 'pid': 12607, 'session_id': 's-live'}, {'lease_id': 'dead-1', 'pid': 1073741824, 'session_id': 's-dead'}], strict=False, target_session_id=None, target_pid=None)

hermes_cli.active_sessions._prune_dead([{'lease_id': 'unknown-owner', 'pid': 12345, 'session_id': 'session-1', 'surface': 'desktop', 'track_liveness': True}], strict=False, target_session_id='cli-cap-session', target_pid=None)

hermes_cli.active_sessions._prune_dead([{'lease_id': 'stale-sibling', 'pid': 1, 'process_start_time': 1234.5, 'session_id': 'old-chat', 'surface': 'desktop', 'track_liveness': True}], strict=True, target_session_id='new-chat', target_pid=None)

hermes_cli.active_sessions._prune_dead([{'lease_id': 'stale-sibling', 'pid': 1, 'process_start_time': 1234.5, 'session_id': 'old-chat', 'surface': 'desktop', 'track_liveness': True}], strict=True, target_session_id='old-chat', target_pid=None)

hermes_cli.active_sessions._prune_dead([{'lease_id': 'ef86ca67f5184423850c03464fb2e65b', 'pid': 21054, 'process_start_time': 1798117912.44, 'session_id': 'team', 'started_at': 1798117960.772201, 'surface': 'cli', 'updated_at': 1798117960.772201}], strict=False, target_session_id='team', target_pid=None)

hermes_cli.active_sessions._prune_dead([{'lease_id': '2328805b17a24317b2c9887054a61dba', 'pid': 12607, 'process_start_time': 1798118097.04, 'session_id': 'fresh', 'started_at': 1798118214.04731, 'surface': 'desktop', 'updated_at': 1798118214.04731}], strict=False, target_session_id=None, target_pid=None)

hermes_cli.active_sessions._registry_home(None)

hermes_cli.active_sessions._registry_pid(0)

hermes_cli.active_sessions._registry_pid(1)

hermes_cli.active_sessions._registry_pid(425)

hermes_cli.active_sessions._registry_pid(533)

hermes_cli.active_sessions._registry_pid(826)

hermes_cli.active_sessions._registry_pid(5647)

hermes_cli.active_sessions._registry_pid(6329)

hermes_cli.active_sessions._registry_pid(6592)

hermes_cli.active_sessions._session_holders([], 'chat')

hermes_cli.active_sessions._session_holders([{'lease_id': '2328805b17a24317b2c9887054a61dba', 'pid': 12607, 'process_start_time': 1798118097.04, 'session_id': 'fresh', 'started_at': 1798118214.04731, 'surface': 'desktop', 'updated_at': 1798118214.04731}], 'fresh')

hermes_cli.active_sessions._session_holders([{'lease_id': '4523b9dce4824719ac49250f26635f34', 'pid': 20965, 'process_start_time': 1798117909.39, 'session_id': 'old-live', 'started_at': 1798117927.6680067, 'surface': 'cli', 'updated_at': 1798117927.6680067}], 'old-live')

hermes_cli.active_sessions._session_holders([{'lease_id': '9924e7166fe8494f98bf7ed44d220ed8', 'pid': 425, 'process_start_time': 1798118270.28, 'session_id': 'shared-profile-session', 'started_at': 1798118270.6158483, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118270.6158483}], 'shared-profile-session')

hermes_cli.active_sessions._session_holders([{'lease_id': '944e4a08552642149721a0ae4baed393', 'metadata': {'live_session_id': 'old-bot-chat'}, 'pid': 26043, 'process_start_time': 1798117961.22, 'session_id': 'old-bot-chat', 'started_at': 1798117997.224164, 'surface': 'cli', 'updated_at': 1798117997.224164}], 'old-bot-chat')

hermes_cli.active_sessions._session_holders([{'lease_id': '716f167cf6c94b03893278268e3417db', 'metadata': {'authority': 1, 'live_session_id': 'pane-1'}, 'pid': 26043, 'process_start_time': 1798117961.22, 'session_id': 'old-bot-chat', 'started_at': 1798117996.3032885, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798117996.3032885}], 'old-bot-chat')

hermes_cli.active_sessions._session_holders([{'lease_id': '36ca77304c3e42f6ab1103ff9a6826b0', 'metadata': {'authority': 1, 'live_session_id': 'pane-1'}, 'pid': 26043, 'process_start_time': 1798117961.22, 'session_id': 'old-bot-chat', 'started_at': 1798117996.7585595, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798117996.7585595}], 'old-bot-chat')

hermes_cli.active_sessions._state_path(None)

hermes_cli.active_sessions._valid_process_start(1.0)

hermes_cli.active_sessions._valid_process_start('nan')

hermes_cli.active_sessions._valid_process_start(None)

hermes_cli.active_sessions._valid_process_start(1234.5)

hermes_cli.active_sessions._valid_process_start(1798118048.9)

list(hermes_cli.active_sessions.active_session_holders_guard('new-chat', registry_home=None, own_live_lease_ids=None))

list(hermes_cli.active_sessions.active_session_holders_guard('session-1', registry_home=None, own_live_lease_ids=None))

hermes_cli.active_sessions.active_session_limit_message(1, 1, [{'lease_id': 'unknown-owner', 'pid': 12345, 'session_id': 'session-1', 'surface': 'desktop', 'track_liveness': True}])

hermes_cli.active_sessions.active_session_limit_message(1, 1, [{'lease_id': 'fa150755e9dc4f57abe4889fca50b6e9', 'pid': 12607, 'process_start_time': 1798118097.04, 'session_id': 'session-new', 'started_at': 1798118214.000608, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118214.000608}])

hermes_cli.active_sessions.active_session_limit_message(1, 1, [{'lease_id': '2309d2ee242e42ffbbe1834f04372701', 'metadata': {'authority': 1, 'live_session_id': 'fb1fd39d'}, 'pid': 5647, 'process_start_time': 1798117519.48, 'session_id': '20261224_130731_2afc42', 'started_at': 1798117651.4443712, 'surface': 'tui', 'updated_at': 1798117651.4443712}])

hermes_cli.active_sessions.active_session_limit_message(2, 2, [{'lease_id': 'cd75bfef8bb44050a5e79a0d41021b03', 'metadata': {'live_session_id': 'live-4'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S1', 'started_at': 1798118077.6922543, 'surface': 'tui', 'updated_at': 1798118077.6922543}, {'lease_id': '4ce3141cacb54a338a4d020881b84a1c', 'metadata': {'live_session_id': 'live-5'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S2', 'started_at': 1798118077.6941457, 'surface': 'tui', 'updated_at': 1798118077.6941457}])

list(hermes_cli.active_sessions.active_session_liveness_guard('new-chat', registry_home=None, own_live_lease_ids=None))

list(hermes_cli.active_sessions.active_session_liveness_guard('session-1', registry_home=None, own_live_lease_ids=None))

hermes_cli.active_sessions.active_session_registry_snapshot(None, strict=False)

hermes_cli.active_sessions.coerce_max_concurrent_sessions(2, 'max_live_sessions')

hermes_cli.active_sessions.coerce_max_concurrent_sessions(None, 'max_live_sessions')

hermes_cli.active_sessions.coerce_max_concurrent_sessions(5, 'max_concurrent_sessions')

hermes_cli.active_sessions.coerce_max_concurrent_sessions(1, 'max_concurrent_sessions')

hermes_cli.active_sessions.coerce_max_concurrent_sessions(4, 'max_concurrent_sessions')

hermes_cli.active_sessions.coerce_max_concurrent_sessions('3', 'max_concurrent_sessions')

hermes_cli.active_sessions.coerce_max_concurrent_sessions(2, 'max_concurrent_sessions')

hermes_cli.active_sessions.format_age(0.4272122383117676)

hermes_cli.active_sessions.format_age(0.6243932247161865)

hermes_cli.active_sessions.format_age(0.5496699810028076)

hermes_cli.active_sessions.format_age(0.08906722068786621)

hermes_cli.active_sessions.is_authority_lease({'lease_id': '4523b9dce4824719ac49250f26635f34', 'pid': 20965, 'process_start_time': 1798117909.39, 'session_id': 'old-live', 'started_at': 1798117927.6680067, 'surface': 'cli', 'updated_at': 1798117927.6680067})

hermes_cli.active_sessions.is_authority_lease({'lease_id': '716f167cf6c94b03893278268e3417db', 'metadata': {'authority': 1, 'live_session_id': 'pane-1'}, 'pid': 26043, 'process_start_time': 1798117961.22, 'session_id': 'old-bot-chat', 'started_at': 1798117996.3032885, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798117996.3032885})

hermes_cli.active_sessions.is_authority_lease({'lease_id': '944e4a08552642149721a0ae4baed393', 'metadata': {'live_session_id': 'old-bot-chat'}, 'pid': 26043, 'process_start_time': 1798117961.22, 'session_id': 'old-bot-chat', 'started_at': 1798117997.224164, 'surface': 'cli', 'updated_at': 1798117997.224164})

hermes_cli.active_sessions.is_authority_lease({'lease_id': '36ca77304c3e42f6ab1103ff9a6826b0', 'metadata': {'authority': 1, 'live_session_id': 'pane-1'}, 'pid': 26043, 'process_start_time': 1798117961.22, 'session_id': 'old-bot-chat', 'started_at': 1798117996.7585595, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798117996.7585595})

hermes_cli.active_sessions.lease_holder_facts({'lease_id': '4523b9dce4824719ac49250f26635f34', 'pid': 20965, 'process_start_time': 1798117909.39, 'session_id': 'old-live', 'started_at': 1798117927.6680067, 'surface': 'cli', 'updated_at': 1798117927.6680067})

hermes_cli.active_sessions.lease_holder_facts({'lease_id': '944e4a08552642149721a0ae4baed393', 'metadata': {'live_session_id': 'old-bot-chat'}, 'pid': 26043, 'process_start_time': 1798117961.22, 'session_id': 'old-bot-chat', 'started_at': 1798117997.224164, 'surface': 'cli', 'updated_at': 1798117997.224164})

hermes_cli.active_sessions.release_orphaned_leases(set([]))

hermes_cli.active_sessions.release_orphaned_leases({'de49a8e7616f470e8bab559a805020b1', 'elsewhere'})

hermes_cli.active_sessions.release_orphaned_leases({'55e7b26344e14a75a1e18fe45ed106de', 'db4ac5fa40ec4f37bb4284a24a208ca5'})

hermes_cli.active_sessions.release_orphaned_leases({'dfb17f3ff8a147909a8436117405481f', 'e3c66d85837b4ae7956144a38628bd28'})

hermes_cli.active_sessions.resolve_max_concurrent_sessions({})

hermes_cli.active_sessions.resolve_max_concurrent_sessions({'max_concurrent_sessions': 5})

hermes_cli.active_sessions.resolve_max_concurrent_sessions({'max_concurrent_sessions': 2})

hermes_cli.active_sessions.resolve_max_concurrent_sessions({'max_concurrent_sessions': 1})

hermes_cli.active_sessions.resolve_max_concurrent_sessions({'max_concurrent_sessions': 4})

hermes_cli.active_sessions.resolve_max_concurrent_sessions({'max_concurrent_sessions': '3'})

hermes_cli.active_sessions.resolve_max_concurrent_sessions({'dashboard': {}})

hermes_cli.active_sessions.session_already_owned_message('S', {'lease_id': '89feb647737f487c848508503f3a680b', 'metadata': {'live_session_id': 'live-7'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S', 'started_at': 1798118077.70646, 'surface': 'tui', 'updated_at': 1798118077.70646})

hermes_cli.active_sessions.session_already_owned_message('foreign-chat', {'lease_id': 'a93a6a88728541bc8c3d8d5b4c465946', 'pid': 533, 'process_start_time': 1798118271.28, 'session_id': 'foreign-chat', 'started_at': 1798118271.670848, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118271.670848})

hermes_cli.active_sessions.session_already_owned_message('shared-profile-session', {'lease_id': '9924e7166fe8494f98bf7ed44d220ed8', 'pid': 425, 'process_start_time': 1798118270.28, 'session_id': 'shared-profile-session', 'started_at': 1798118270.6158483, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118270.6158483})

hermes_cli.active_sessions.session_already_owned_message('A', {'lease_id': '44178388a93e4d4797427f1528e683c6', 'metadata': {'live_session_id': 'parent-sid'}, 'pid': 17435, 'process_start_time': 1798118139.04, 'session_id': 'A', 'started_at': 1798118216.9341018, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118216.9341018})

hermes_cli.active_sessions.session_already_owned_message('s1-key', {'lease_id': '52cc8bfab0bb4cd7ae6bdab7586339cd', 'metadata': {'live_session_id': 'parent-sid'}, 'pid': 17435, 'process_start_time': 1798118139.04, 'session_id': 's1-key', 'started_at': 1798118216.4334915, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118216.4334915})

hermes_cli.active_sessions.session_already_owned_message('restored-tui-chat', {'lease_id': '58c37a2e298f40df947239421b63daee', 'metadata': {'authority': 1, 'live_session_id': 'old'}, 'pid': 21693, 'process_start_time': 1798118171.13, 'session_id': 'restored-tui-chat', 'started_at': 1798118273.4101324, 'surface': 'tui', 'updated_at': 1798118273.4101324})

hermes_cli.active_sessions.session_already_owned_message('two-windows', {'lease_id': 'edefe8756b3a467e9f92261c23a03b9d', 'metadata': {'authority': 1, 'live_session_id': 'w1'}, 'pid': 21693, 'process_start_time': 1798118171.13, 'session_id': 'two-windows', 'started_at': 1798118271.75704, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118271.75704})

hermes_cli.active_sessions.session_already_owned_message('restored-chat', {'lease_id': '269cf249322b43bfa37bc92fd52ede2e', 'metadata': {'authority': 1, 'live_session_id': 'new'}, 'pid': 21693, 'process_start_time': 1798118171.13, 'session_id': 'restored-chat', 'started_at': 1798118270.8948898, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118270.900353})

hermes_cli.active_sessions.session_owner_details('old', {'lease_id': '1f9d583160f449eb82d58718619aed19', 'pid': 21054, 'process_start_time': 1798117912.44, 'session_id': 'old', 'started_at': 1798117960.3894956, 'surface': 'desktop', 'updated_at': 1798117960.3894956})

hermes_cli.active_sessions.session_owner_details('S', {'lease_id': '89feb647737f487c848508503f3a680b', 'metadata': {'live_session_id': 'live-7'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S', 'started_at': 1798118077.70646, 'surface': 'tui', 'updated_at': 1798118077.70646})

hermes_cli.active_sessions.session_owner_details('foreign-chat', {'lease_id': 'a93a6a88728541bc8c3d8d5b4c465946', 'pid': 533, 'process_start_time': 1798118271.28, 'session_id': 'foreign-chat', 'started_at': 1798118271.670848, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118271.670848})

hermes_cli.active_sessions.session_owner_details('shared-profile-session', {'lease_id': '9924e7166fe8494f98bf7ed44d220ed8', 'pid': 425, 'process_start_time': 1798118270.28, 'session_id': 'shared-profile-session', 'started_at': 1798118270.6158483, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118270.6158483})

hermes_cli.active_sessions.session_owner_details('A', {'lease_id': '44178388a93e4d4797427f1528e683c6', 'metadata': {'live_session_id': 'parent-sid'}, 'pid': 17435, 'process_start_time': 1798118139.04, 'session_id': 'A', 'started_at': 1798118216.9341018, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118216.9341018})

hermes_cli.active_sessions.session_owner_details('s1-key', {'lease_id': '52cc8bfab0bb4cd7ae6bdab7586339cd', 'metadata': {'live_session_id': 'parent-sid'}, 'pid': 17435, 'process_start_time': 1798118139.04, 'session_id': 's1-key', 'started_at': 1798118216.4334915, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118216.4334915})

hermes_cli.active_sessions.session_owner_details('restored-tui-chat', {'lease_id': '58c37a2e298f40df947239421b63daee', 'metadata': {'authority': 1, 'live_session_id': 'old'}, 'pid': 21693, 'process_start_time': 1798118171.13, 'session_id': 'restored-tui-chat', 'started_at': 1798118273.4101324, 'surface': 'tui', 'updated_at': 1798118273.4101324})

hermes_cli.active_sessions.session_owner_details('held', {'lease_id': 'f87f802d6ef44f1c868c534e78584df8', 'metadata': {'live_session_id': 'live', 'shared_runtime_url': 'http://127.0.0.1:44311'}, 'pid': 21054, 'process_start_time': 1798117912.44, 'session_id': 'held', 'started_at': 1798117960.4016316, 'surface': 'desktop', 'updated_at': 1798117960.4016316})

hermes_cli.active_sessions.summarize_holders([{'lease_id': 'unknown-owner', 'pid': 12345, 'session_id': 'session-1', 'surface': 'desktop', 'track_liveness': True}])

hermes_cli.active_sessions.summarize_holders([{'lease_id': 'fa150755e9dc4f57abe4889fca50b6e9', 'pid': 12607, 'process_start_time': 1798118097.04, 'session_id': 'session-new', 'started_at': 1798118214.000608, 'surface': 'desktop', 'track_liveness': True, 'updated_at': 1798118214.000608}])

hermes_cli.active_sessions.summarize_holders([{'lease_id': '2309d2ee242e42ffbbe1834f04372701', 'metadata': {'authority': 1, 'live_session_id': 'fb1fd39d'}, 'pid': 5647, 'process_start_time': 1798117519.48, 'session_id': '20261224_130731_2afc42', 'started_at': 1798117651.4443712, 'surface': 'tui', 'updated_at': 1798117651.4443712}])

hermes_cli.active_sessions.summarize_holders([{'lease_id': 'cd75bfef8bb44050a5e79a0d41021b03', 'metadata': {'live_session_id': 'live-4'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S1', 'started_at': 1798118077.6922543, 'surface': 'tui', 'updated_at': 1798118077.6922543}, {'lease_id': '4ce3141cacb54a338a4d020881b84a1c', 'metadata': {'live_session_id': 'live-5'}, 'pid': 6329, 'process_start_time': 1798118048.9, 'session_id': 'S2', 'started_at': 1798118077.6941457, 'surface': 'tui', 'updated_at': 1798118077.6941457}])

hermes_cli.active_sessions.transfer_active_session(hermes_cli.active_sessions.ActiveSessionLease(lease_id='borrowed:e4dc8f8c8ba545ad880416f0e7cee937', session_id='A', surface='desktop', enabled=False, released=False, state_path=None, lock_path=None, track_liveness=False), session_id='B', metadata={'live_session_id': 'sid', 'authority': 1})

hermes_cli.active_sessions.try_acquire_active_session(session_id='new-chat', surface='desktop', config={}, metadata=None, registry_home=None, track_liveness=True)

hermes_cli.active_sessions.try_acquire_active_session(session_id='orphaned', surface='desktop', config={}, metadata=None, registry_home=None, track_liveness=True)

hermes_cli.active_sessions.try_acquire_active_session(session_id='session-1', surface='desktop', config={}, metadata=None, registry_home=None, track_liveness=True)

hermes_cli.active_sessions.try_acquire_active_session(session_id='session-old', surface='desktop', config={}, metadata=None, registry_home=None, track_liveness=True)

hermes_cli.active_sessions.try_acquire_active_session(session_id='cli-cap-session', surface='cli', config={}, metadata=None, registry_home=None, track_liveness=False)

hermes_cli.active_sessions.try_acquire_active_session(session_id='S', surface='tui', config={}, metadata={'live_session_id': 'tab-1'}, registry_home=None, track_liveness=False)

hermes_cli.active_sessions.try_acquire_active_session(session_id='S', surface='tui', config={}, metadata={'live_session_id': 'tab-2'}, registry_home=None, track_liveness=False)

hermes_cli.active_sessions.try_acquire_active_session(session_id='S', surface='tui', config={}, metadata={'live_session_id': 'live-0'}, registry_home=None, track_liveness=False)

hermes_cli.approval_mode._effective_mode()

hermes_cli.approval_mode.run_approval_mode_command('off')

hermes_cli.cli_config_load._cli()

hermes_cli.cli_config_load._init_logging_and_display_from_config()

hermes_cli.cli_config_load._load_prefill_messages('', None)

hermes_cli.cli_config_load._mirror_config_to_env({'terminal': {'backend': 'docker'}}, {'terminal': {'backend': 'docker', 'sudo_password': ''}}, True)

hermes_cli.cli_config_load._mirror_config_to_env({'terminal': {'backend': 'local', 'timeout': 240, 'cwd': '.'}}, {'terminal': {'timeout': 240}}, True)

hermes_cli.cli_config_load._mirror_config_to_env({'terminal': {'backend': '/hermes-bridge-probe'}}, {'terminal': {'backend': '/hermes-bridge-probe'}}, True)

hermes_cli.cli_config_load._mirror_config_to_env({'terminal': {'backend': 'docker'}}, {'terminal': {'backend': 'docker', 'sudo_password': 'legacy-pw'}}, True)

hermes_cli.cli_config_load._parse_reasoning_config('low')

hermes_cli.cli_config_load._parse_reasoning_config('high')

hermes_cli.cli_config_load._parse_reasoning_config('bogus')

hermes_cli.cli_config_load._parse_service_tier_config('')

hermes_cli.cli_config_load._parse_service_tier_config('on')

hermes_cli.cli_config_load._parse_service_tier_config('auto')

hermes_cli.cli_config_load._parse_service_tier_config('cold')

hermes_cli.cli_config_load._parse_service_tier_config('ultra')

hermes_cli.cli_config_load._parse_service_tier_config('off')

hermes_cli.cli_config_load._resolve_prefill_messages_file({})

hermes_cli.cli_config_load._resolve_prefill_messages_file({'prefill_messages_file': 'prefill.json', 'model': {'provider': 'custom', 'base_url': 'http://127.0.0.1:9/v1'}})

hermes_cli.cli_config_load._resolve_prefill_messages_file({'platform_toolsets': {'cli': []}})

hermes_cli.cli_config_load._resolve_prefill_messages_file({'agent': {'system_prompt': ['one', 'two']}})

hermes_cli.cli_config_load._resolve_prefill_messages_file({'model': {'default': 'm'}, 'platform_toolsets': {'cli': []}})

hermes_cli.cli_config_load.load_cli_config()

hermes_cli.config.__getattr__('__path__')

hermes_cli.config.__getattr__('CORE_DECLARED_ENV_NAMES')

hermes_cli.config._coerce_config_set_value('model', '')

hermes_cli.config._coerce_config_set_value('model', 'gpt-4o')

hermes_cli.config._coerce_config_set_value('model', '[a, b]')

hermes_cli.config._coerce_config_set_value('terminal', 'zsh')

hermes_cli.config._coerce_config_set_value('model.default', 'm')

hermes_cli.config._coerce_config_set_value('nous.guest', 'false')

hermes_cli.config._coerce_config_set_value('tts.provider', 'edge')

hermes_cli.config._coerce_config_set_value('approvals.mode', '-5')

hermes_cli.config._commented_sections_for_save({'_config_version': 60})

hermes_cli.config._commented_sections_for_save({'providers': {'acme.v1': {'base_url': 'http://127.0.0.1:9/v1072', 'api_mode': 'chat_completions'}}, 'memory': {'prefetch_spill_enabled': True, 'write_approval': True}, 'auth': {'adopt_external_logins': False, 'codex_login_flow': '0o17'}, 'security': {'redact_secrets': True, 'website_blocklist': {'enabled': 'golf'}}, 'sessions': {'min_vacuum_interval_days': 63801, 'min_interval_hours': 64080}, '_config_version': 60, 'c18_custom_root': '中文配置值'})

hermes_cli.config._commented_sections_for_save({'display': {'compact': True}})

hermes_cli.config._commented_sections_for_save({'terminal': {'font_family': 'MesloLGS NF'}})

hermes_cli.config._commented_sections_for_save({'_config_version': 60, 'custom_providers': []})

hermes_cli.config._default_value_for_key('model')

hermes_cli.config._default_value_for_key('terminal')

hermes_cli.config._default_value_for_key('toolsets')

hermes_cli.config._default_value_for_key('nous.guest')

hermes_cli.config._default_value_for_key('display.skin')

hermes_cli.config._default_value_for_key('tts.provider')

hermes_cli.config._default_value_for_key('tts.xai.speed')

hermes_cli.config._default_value_for_key('lsp.wait_mode')

hermes_cli.config._dropped_shadow_notes({'model': ''}, 'model', None, tools.mcp.models.drop_legacy_disabled_for_key)

hermes_cli.config._dropped_shadow_notes({'gateway': {'platforms': {'telegram': {'enabled': True}}}, 'platforms': {'telegram': {'enabled': False}}}, 'platforms.telegram.enabled', 'gateway.platforms.telegram.enabled', tools.mcp.models.drop_legacy_disabled_for_key)

hermes_cli.config._dropped_shadow_notes({'model': 'gpt-4o'}, 'model', None, tools.mcp.models.drop_legacy_disabled_for_key)

hermes_cli.config._dropped_shadow_notes({'terminal': 'zsh'}, 'terminal', None, tools.mcp.models.drop_legacy_disabled_for_key)

hermes_cli.config._dropped_shadow_notes({'model': 'gpt-5.6-sol'}, 'model', None, tools.mcp.models.drop_legacy_disabled_for_key)

hermes_cli.config._env_line_defines_key('\n', 'C18_801_A', is_windows=None)

hermes_cli.config._env_line_defines_key('DROP=gone\n', 'DROP', is_windows=None)

hermes_cli.config._env_line_defines_key('\n', 'C18_802_A', is_windows=None)

hermes_cli.config._env_line_defines_key('\n', 'C18_803_A', is_windows=None)

hermes_cli.config._env_line_defines_key('\n', 'C18_804_A', is_windows=None)

hermes_cli.config._env_var_policy_name('ENV', is_windows=None)

hermes_cli.config._env_var_policy_name('KEEP', is_windows=None)

hermes_cli.config._env_var_policy_name('DROP', is_windows=None)

hermes_cli.config._env_var_policy_name('Path', is_windows=True)

hermes_cli.config._env_var_policy_name('KEY_A', is_windows=None)

hermes_cli.config._env_var_policy_name('KEY_B', is_windows=None)

hermes_cli.config._env_var_policy_name('KEY_C', is_windows=None)

hermes_cli.config._env_var_policy_name('OTHER', is_windows=None)

hermes_cli.config._env_write_blocked('ENV', 'set')

hermes_cli.config._env_write_blocked('OPENAI_API_BASE', 'set')

hermes_cli.config._env_write_blocked('EXINIT', 'set')

hermes_cli.config._env_write_blocked('DROP', 'remove')

hermes_cli.config._env_write_blocked('GIT_SSH', 'set')

hermes_cli.config._exit_if_key_managed('model', 'set')

hermes_cli.config._exit_if_key_managed('model', 'unset')

hermes_cli.config._exit_if_key_managed('FAL_KEY', 'set')

hermes_cli.config._exit_if_key_managed('terminal', 'set')

hermes_cli.config._exit_invalid('✗ refusing to overwrite HERMES_PROVIDER_LAB_A51146D3_API_KEY: another endpoint in config.yaml reads it and it holds a different key')

hermes_cli.config._exit_invalid('✗ Refusing to save HERMES_MODEL_API_KEY: the value is a redacted display mask, not the credential. Enter the real secret (or leave it unchanged).')

hermes_cli.config._exit_invalid("✗ Cannot set 'model' to a mapping — the bare 'model' shorthand takes a model id, and a container value has no slot there.\n  Set the section's keys individually instead:\n    hermes config set model.provider <provider>\n    hermes config set model.default <model-id>\n  Or replace the whole section deliberately:\n    hermes config set --force model '{provider: <provider>, default: <model-id>}'")

hermes_cli.config._exit_invalid('✗ Refusing to save AUXILIARY_VISION_API_KEY: the value is a redacted display mask, not the credential. Enter the real secret (or leave it unchanged).')

hermes_cli.config._exit_invalid('✗ delegation.api_key is a secret-shaped key: Remote Config stores only a ${VAR} reference there, never the secret itself. Put the value in .env and set a ${VAR} reference.')

hermes_cli.config._expected_container_type('model', {})

hermes_cli.config._expected_container_type('plugins.enabled', {})

hermes_cli.config._expected_container_type('providers', {'model': {'default': 'm'}})

hermes_cli.config._expected_container_type('some.note', {})

hermes_cli.config._expected_container_type('weird.flag', {})

hermes_cli.config._explicit_config_paths({})

hermes_cli.config._explicit_config_paths({'model': 'test'})

hermes_cli.config._explicit_config_paths({'_config_version': 60})

hermes_cli.config._explicit_config_paths({'model': {'default': 'm'}})

hermes_cli.config._explicit_config_paths({'tts': {'provider': 'edge'}})

hermes_cli.config._explicit_config_paths({'agent': {'max_turns': 400}})

hermes_cli.config._explicit_config_paths({'display': {'skin': 'ares'}})

hermes_cli.config._explicit_config_paths({'display': {'compact': True}})

hermes_cli.config._format_config_get_value(120, as_json=False)

hermes_cli.config._format_config_get_value(True, as_json=True)

hermes_cli.config._format_config_get_value('***', as_json=False)

hermes_cli.config._format_config_get_value('hello', as_json=False)

hermes_cli.config._format_config_get_value('oauth', as_json=False)

hermes_cli.config._format_config_get_value('OPAQ...5678', as_json=False)

hermes_cli.config._format_config_get_value('http://127.0.0.1:1', as_json=False)

hermes_cli.config._format_config_get_value('OPAQUEKEYVALUE12345678', as_json=False)

hermes_cli.config._get_nested({}, 'model')

hermes_cli.config._get_nested({'display': {'skin': 'synthwave'}}, 'display.skin')

hermes_cli.config._get_nested({'terminal': {'backend': 'docker', 'shell': 'bash'}}, 'terminal')

hermes_cli.config._get_nested({'model': {'default': 'gpt-4o', 'provider': 'openai-api'}}, 'model.default')

hermes_cli.config._get_nested({'platforms': {'telegram': {'enabled': False}}}, 'platforms.telegram.enabled')

hermes_cli.config._get_nested({'model': {'context_length': 128000, 'default': 'gpt-4o', 'provider': 'openai-api'}}, 'model')

hermes_cli.config._get_nested({'plugins': {'enabled': ['qqbot'], 'disabled': []}, 'model': {'default': 'm'}}, 'model.default')

hermes_cli.config._get_nested({'display': {'personality': 'concise', 'compact': False}, '_config_version': 60}, 'display.personality')

hermes_cli.config._greedy_literal_match({}, ['cwd'])

hermes_cli.config._greedy_literal_match({'mode': '-5'}, ['mode'])

hermes_cli.config._greedy_literal_match({'model': ''}, ['model'])

hermes_cli.config._greedy_literal_match({'skin': 'noir'}, ['skin'])

hermes_cli.config._greedy_literal_match({'port': 934873}, ['port'])

hermes_cli.config._greedy_literal_match({'check': False}, ['check'])

hermes_cli.config._greedy_literal_match({'theme': 'dark'}, ['theme'])

hermes_cli.config._greedy_literal_match({'timeout': 30}, ['timeout'])

hermes_cli.config._inject_platform_plugin_env_vars()

hermes_cli.config._install_method_stamp(pathlib.Path('/home/user/ferrmes/test-kit/hermes/.install_method'))

hermes_cli.config._is_plugin_dir_name('irc')

hermes_cli.config._is_plugin_dir_name('__cache__')

hermes_cli.config._is_plugin_dir_name('sms')

hermes_cli.config._is_plugin_dir_name('a2a')

hermes_cli.config._is_plugin_dir_name('one')

hermes_cli.config._is_wrong_prefix_suggestion('some.note', None)

hermes_cli.config._is_wrong_prefix_suggestion('agent.gateway.strict', 'gateway.strict')

hermes_cli.config._is_wrong_prefix_suggestion('weird.flag', None)

hermes_cli.config._is_wrong_prefix_suggestion('gateway.proxy_url', None)

hermes_cli.config._is_wrong_prefix_suggestion('brand_new_future_key', None)

hermes_cli.config._items_by_unique_name([])

hermes_cli.config._items_by_unique_name(None)

hermes_cli.config._items_by_unique_name([{'api_key': '***', 'name': 'b'}])

hermes_cli.config._items_by_unique_name([{'name': 'Lab', 'base_url': 'http://stale.invalid/v1'}])

hermes_cli.config._items_by_unique_name([{'name': 'Local', 'base_url': 'http://localhost:8080/v1'}])

hermes_cli.config._items_by_unique_name([{'name': '${COLLISION}', 'base_url': 'http://stale.invalid/v1'}])

hermes_cli.config._items_by_unique_name([{'api_key': '***', 'name': 'a'}, {'api_key': '***', 'name': 'b'}])

hermes_cli.config._items_by_unique_name([{'api_key': '***', 'name': 'b'}, {'name': 'c', 'api_key': 'sk-pro...aaaa'}])

hermes_cli.config._known_top_level_keys()

hermes_cli.config._legacy_gateway_platforms_key('model')

hermes_cli.config._legacy_gateway_platforms_key('gateway.platforms.telegram.enabled')

hermes_cli.config._legacy_gateway_platforms_key('terminal')

hermes_cli.config._legacy_gateway_platforms_key('toolsets')

hermes_cli.config._legacy_gateway_platforms_key('some.note')

hermes_cli.config._locate_nested({}, ['model'])

hermes_cli.config._locate_nested({'model': ''}, ['model'])

hermes_cli.config._locate_nested({'model': 'gpt-4o'}, ['model'])

hermes_cli.config._locate_nested({'terminal': 'zsh'}, ['terminal'])

hermes_cli.config._locate_nested({'model': 'gpt-5.6-sol'}, ['model'])

hermes_cli.config._locate_nested({'model': 'claude-opus-4'}, ['model'])

hermes_cli.config._locate_nested({'model': 'claude-sonnet'}, ['model'])

hermes_cli.config._locate_nested({'display': {'skin': 'mono'}}, ['display', 'skin'])

hermes_cli.config._looks_structured_value('')

hermes_cli.config._looks_structured_value('[a, b]')

hermes_cli.config._looks_structured_value('m')

hermes_cli.config._looks_structured_value('a,b')

hermes_cli.config._looks_structured_value('zsh')

hermes_cli.config._managed_source('.env')

hermes_cli.config._managed_source('config.yaml')

hermes_cli.config._persist_migration({'_config_version': 60, 'voice': {'voice_chat_mode': 'chained'}})

hermes_cli.config._persist_migration({'model': 'test', 'voice': {'voice_chat_mode': 'chained'}, '_config_version': 60})

hermes_cli.config._persist_migration({'model': 'cloned', 'voice': {'voice_chat_mode': 'chained'}, '_config_version': 60})

hermes_cli.config._persist_migration({'model': {'default': 'm'}, 'voice': {'voice_chat_mode': 'chained'}, '_config_version': 60})

hermes_cli.config._phantom_sibling({}, 'x')

hermes_cli.config._phantom_sibling({}, 'db')

hermes_cli.config._phantom_sibling({}, 'env')

hermes_cli.config._phantom_sibling({}, 'mcp')

hermes_cli.config._preserve_env_ref_templates(0, 0, 0)

hermes_cli.config._preserve_env_ref_templates(2, 2, 2)

hermes_cli.config._preserve_env_ref_templates(3, 3, 3)

hermes_cli.config._preserve_env_ref_templates(5, None, 5)

hermes_cli.config._preserve_env_ref_templates(60, 60, 60)

hermes_cli.config._preserve_env_ref_templates(4, None, 4)

hermes_cli.config._preserve_env_ref_templates(1, None, 1)

hermes_cli.config._preserve_env_ref_templates('', '', '')

hermes_cli.config._print_unknown_key_notice('some.note', None)

hermes_cli.config._print_unknown_key_notice('weird.flag', None)

hermes_cli.config._print_unknown_key_notice('gateway.proxy_url', None)

hermes_cli.config._print_unknown_key_notice('brand_new_future_key', None)

hermes_cli.config._prompt_and_save_env('TEST_API_KEY', {'name': 'TEST_API_KEY', 'description': 'Test key', 'prompt': 'Test API key', 'password': True}, '  Test API key: ', {'env_added': [], 'config_added': [], 'warnings': []})

hermes_cli.config._publish_env_value('DROP', None)

hermes_cli.config._publish_env_value('KEY_B', None)

hermes_cli.config._publish_env_value('FAL_KEY', '')

hermes_cli.config._publish_env_value('LLM_MODEL', '')

hermes_cli.config._quote_env_value('')

hermes_cli.config._quote_env_value('u')

hermes_cli.config._quote_env_value('321')

hermes_cli.config._quote_env_value('***')

hermes_cli.config._quote_env_value('off')

hermes_cli.config._quote_env_value('120')

hermes_cli.config._quote_env_value('****')

hermes_cli.config._quote_env_value('True')

hermes_cli.config._redirect_platform_display_key('model')

hermes_cli.config._redirect_platform_display_key('terminal')

hermes_cli.config._redirect_platform_display_key('toolsets')

hermes_cli.config._redirect_platform_display_key('some.note')

hermes_cli.config._redirect_platform_display_key('providers')

hermes_cli.config._redirect_platform_display_key('weird.flag')

hermes_cli.config._redirect_platform_display_key('nous.guest')

hermes_cli.config._redirect_platform_display_key('web.backend')

hermes_cli.config._refuse_container_type_mismatch('model', '', {}, False)

hermes_cli.config._refuse_container_type_mismatch('model', 'gpt-4o', {}, False)

hermes_cli.config._refuse_container_type_mismatch('agent.max_turnz', 50, {}, False)

hermes_cli.config._refuse_container_type_mismatch('agent.max_turns', 300, {}, False)

hermes_cli.config._refuse_container_type_mismatch('approvals.mode', '-5', {}, False)

hermes_cli.config._refuse_container_type_mismatch('approvals.mode', '01', {}, False)

hermes_cli.config._refuse_container_type_mismatch('custom.enabled', False, {}, True)

hermes_cli.config._refuse_container_type_mismatch('display.skin', 'mono', {}, False)

hermes_cli.config._require_fields([], {'name': 'Fixture', 'base_url': 'https://a.fixture.example/v1'}, 'custom_providers[0]', (('name', 'Add a name, e.g.: name: my-provider'), ('base_url', 'Add the API endpoint URL, e.g.: base_url: https://api.example.com/v1')), '')

hermes_cli.config._require_fields([], {'name': 'Fixture', 'base_url': 'https://b.fixture.example/v1'}, 'custom_providers[0]', (('name', 'Add a name, e.g.: name: my-provider'), ('base_url', 'Add the API endpoint URL, e.g.: base_url: https://api.example.com/v1')), '')

hermes_cli.config._require_fields([], {'name': 'Lab', 'base_url': 'http://127.0.0.1:18081/v1', 'api_key': 'synthetic-Other'}, 'custom_providers[0]', (('name', 'Add a name, e.g.: name: my-provider'), ('base_url', 'Add the API endpoint URL, e.g.: base_url: https://api.example.com/v1')), '')

hermes_cli.config._require_fields([], {'name': 'Old Box', 'base_url': 'http://127.0.0.1:1/v1', 'model': 'qwen', 'api_key': 'sk-old'}, 'custom_providers[0]', (('name', 'Add a name, e.g.: name: my-provider'), ('base_url', 'Add the API endpoint URL, e.g.: base_url: https://api.example.com/v1')), '')

hermes_cli.config._run_write_command(hermes_cli.config.unset_config_value, 'model.default')

hermes_cli.config._run_write_command(hermes_cli.config.unset_config_value, 'terminal.backend')

hermes_cli.config._run_write_command(hermes_cli.gateway_platform_live.set_config_value_live, 'model.default', 'gpt-4o', False)

hermes_cli.config._run_write_command(hermes_cli.gateway_platform_live.set_config_value_live, 'delegation.api_key', 'sk-live-abc', False)

hermes_cli.config._run_write_command(hermes_cli.gateway_platform_live.set_config_value_live, 'model', '', False)

hermes_cli.config._run_write_command(hermes_cli.config.unset_config_value, 'platforms.teams.extra.access_token')

hermes_cli.config._set_nested({}, 'model', '')

hermes_cli.config._set_nested({}, 'model', 'gpt-4o')

hermes_cli.config._set_nested({}, 'agent.max_turnz', 50)

hermes_cli.config._set_nested({}, 'agent.max_turns', 300)

hermes_cli.config._split_key_path('model')

hermes_cli.config._split_key_path('disco')

hermes_cli.config._split_key_path('FAL_KEY')

hermes_cli.config._split_key_path('sessions')

hermes_cli.config._split_key_path('.display')

hermes_cli.config._split_key_path('display.')

hermes_cli.config._split_key_path('max_turn')

hermes_cli.config._split_key_path('terminal')

hermes_cli.config._strip_managed_keys_for_save({'model': 'test/replacement'})

hermes_cli.config._strip_managed_keys_for_save({'display': {'skin': 'mono'}})

hermes_cli.config._strip_managed_keys_for_save({'display': {'compact': True}})

hermes_cli.config._strip_managed_keys_for_save({'model': {'api_key': 'sk-...', 'default': 'b'}})

hermes_cli.config._strip_managed_keys_for_save({'custom_providers': [{'api_key': '***', 'name': 'b'}]})

hermes_cli.config._strip_managed_keys_for_save({'display': {'personality': 'new'}, '_config_version': 60})

hermes_cli.config._strip_managed_keys_for_save({'_config_version': 60, 'display': {'personality': 'new'}})

hermes_cli.config._strip_managed_keys_for_save({'model': {'default': 'llama3.2', 'provider': 'ollama-local'}})

hermes_cli.config._touch_skin_file('model', '')

hermes_cli.config._touch_skin_file('model', 'gpt-4o')

hermes_cli.config._touch_skin_file('terminal', 'zsh')

hermes_cli.config._touch_skin_file('nous.guest', False)

hermes_cli.config._unset_nested({'terminal': {'backend': 'docker'}}, 'terminal.backend')

hermes_cli.config._unset_nested({'platforms': {'telegram': {'enabled': True}}}, 'gateway.platforms.telegram.enabled')

hermes_cli.config._unset_nested({'plugins': {'enabled': ['qqbot'], 'disabled': []}, 'model': 'm'}, 'model')

hermes_cli.config._unset_nested({'gateway': {'platforms': {'telegram': {'enabled': True}}}}, 'gateway.platforms.telegram.enabled')

hermes_cli.config._unset_nested({'platforms': {'teams': {'extra': {'access_token': 'yaml-token', 'tenant_id': 'tenant'}}}}, 'platforms.teams.extra.access_token')

hermes_cli.config._validate_config_key('model')

hermes_cli.config._validate_config_key('disco')

hermes_cli.config._validate_config_key('some.note')

hermes_cli.config._validate_config_key('custom.enabled')

hermes_cli.config._validate_config_key('agent.max_turn')

hermes_cli.config._validate_config_key('gateway.auto_migrate')

hermes_cli.config._validate_config_key('agent.gateway.strict')

hermes_cli.config._validate_config_key('platform_toolset.cli')

hermes_cli.config._validate_custom_providers([], [])

hermes_cli.config._validate_custom_providers([{'name': 'Fixture', 'base_url': 'https://a.fixture.example/v1'}], [])

hermes_cli.config._validate_custom_providers([{'name': 'Fixture', 'base_url': 'https://b.fixture.example/v1'}], [])

hermes_cli.config._validate_custom_providers([{'name': 'Lab', 'base_url': 'http://127.0.0.1:18081/v1', 'api_key': 'synthetic-Other'}], [])

hermes_cli.config._validate_entry_list([], 'custom_providers', [], (('name', 'Add a name, e.g.: name: my-provider'), ('base_url', 'Add the API endpoint URL, e.g.: base_url: https://api.example.com/v1')), non_dict=('warning', 'custom_providers[{i}] is not a dict (got {type})', 'Each entry should have at minimum: name, base_url'))

hermes_cli.config._validate_entry_list([{'name': 'Fixture', 'base_url': 'https://a.fixture.example/v1'}], 'custom_providers', [], (('name', 'Add a name, e.g.: name: my-provider'), ('base_url', 'Add the API endpoint URL, e.g.: base_url: https://api.example.com/v1')), non_dict=('warning', 'custom_providers[{i}] is not a dict (got {type})', 'Each entry should have at minimum: name, base_url'))

hermes_cli.config._validate_entry_list([{'name': 'Fixture', 'base_url': 'https://b.fixture.example/v1'}], 'custom_providers', [], (('name', 'Add a name, e.g.: name: my-provider'), ('base_url', 'Add the API endpoint URL, e.g.: base_url: https://api.example.com/v1')), non_dict=('warning', 'custom_providers[{i}] is not a dict (got {type})', 'Each entry should have at minimum: name, base_url'))

hermes_cli.config._validate_entry_list([{'name': 'Lab', 'base_url': 'http://127.0.0.1:18081/v1', 'api_key': 'synthetic-Other'}], 'custom_providers', [], (('name', 'Add a name, e.g.: name: my-provider'), ('base_url', 'Add the API endpoint URL, e.g.: base_url: https://api.example.com/v1')), non_dict=('warning', 'custom_providers[{i}] is not a dict (got {type})', 'Each entry should have at minimum: name, base_url'))

hermes_cli.config._validate_schema_key('model')

hermes_cli.config._validate_schema_key('disco')

hermes_cli.config._validate_schema_key('some.note')

hermes_cli.config._validate_schema_key('custom.enabled')

hermes_cli.config._validate_schema_key('agent.max_turn')

hermes_cli.config._validate_schema_key('dashboard.sessions')

hermes_cli.config._validate_schema_key('gateway.auto_migrate')

hermes_cli.config._validate_schema_key('agent.gateway.strict')

hermes_cli.config._warn_invalid_platform_toolsets({'_config_version': 60, 'model': {'default': 'test-model', 'provider': 'openrouter'}, 'matrix': {'require_mention': False}}, {'env_added': [], 'config_added': [], 'warnings': []}, True)

hermes_cli.config._warn_invalid_platform_toolsets({'model': 'test', 'voice': {'voice_chat_mode': 'chained'}, '_config_version': 60}, {'env_added': [], 'config_added': ['voice.voice_chat_mode=chained (kept; new configs default to auto)'], 'warnings': []}, True)

hermes_cli.config._warn_invalid_platform_toolsets({'model': 'cloned', 'voice': {'voice_chat_mode': 'chained'}, '_config_version': 60}, {'env_added': [], 'config_added': ['voice.voice_chat_mode=chained (kept; new configs default to auto)'], 'warnings': []}, True)

hermes_cli.config._warn_invalid_platform_toolsets({'model': {'default': 'm'}, 'voice': {'voice_chat_mode': 'chained'}, '_config_version': 60}, {'env_added': [], 'config_added': ['voice.voice_chat_mode=chained (kept; new configs default to auto)'], 'warnings': []}, True)

hermes_cli.config.clear_model_endpoint_credentials({}, clear_api_key=True, clear_api_mode=True, clear_base_url=False)

hermes_cli.config.clear_model_endpoint_credentials({'provider': 'nous', 'default': 'deepseek/deepseek-v4-flash', 'base_url': 'https://inference-api.nousresearch.com/v1'}, clear_api_key=True, clear_api_mode=True, clear_base_url=False)

hermes_cli.config.clear_model_endpoint_credentials({'provider': 'auto', 'model': '', 'base_url': '', 'api_key': '', 'timeout': 120, 'extra_body': {}, 'reasoning_effort': '', 'download_timeout': 30}, clear_api_key=True, clear_api_mode=True, clear_base_url=False)

hermes_cli.config.clear_model_endpoint_credentials({'provider': 'auto', 'model': '', 'base_url': '', 'api_key': '', 'timeout': 120, 'extra_body': {}, 'reasoning_effort': '', 'no_progress_timeout': None}, clear_api_key=True, clear_api_mode=True, clear_base_url=False)

hermes_cli.config.clear_model_endpoint_credentials({'provider': 'nous', 'default': 'deepseek/deepseek-v4-flash', 'base_url': 'https://inference-api.nousresearch.com/v1', 'api_key': '${NEURALWATT_API_KEY}', 'api_mode': 'chat_completions'}, clear_api_key=True, clear_api_mode=True, clear_base_url=False)

hermes_cli.config.custom_endpoint_key_env('')

hermes_cli.config.custom_endpoint_key_env('0.0.0.0')

hermes_cli.config.custom_endpoint_key_env('old-box')

hermes_cli.config.custom_endpoint_key_env('127.0.0.1_8080')

hermes_cli.config.custom_endpoint_key_env('10.0.0.7:11434')

hermes_cli.config.custom_endpoint_key_env('h_9_old/v1_6F45E284')

hermes_cli.config.custom_endpoint_key_env('h_9_new/v1_7D3348E9')

hermes_cli.config.custom_endpoint_key_env('a.com_8443_C2BF0DCE')

hermes_cli.config.detect_install_method(None)

hermes_cli.config.detect_install_method(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

hermes_cli.config.env_write_refusal('ENV', 'set')

hermes_cli.config.env_write_refusal('OPENAI_API_BASE', 'set')

hermes_cli.config.env_write_refusal('DEEPSEEK_API_KEY', 'set')

hermes_cli.config.env_write_refusal('ANTHROPIC_TOKEN', 'remove')

hermes_cli.config.env_write_refusal('DEEPSEEK_API_KEY', 'remove')

hermes_cli.config.env_write_refusal('ANTHROPIC_API_KEY', 'remove')

hermes_cli.config.env_write_refusal('CLAUDE_CODE_OAUTH_TOKEN', 'remove')

hermes_cli.config.format_docker_update_message()

hermes_cli.config.format_managed_message('set POOL_USER_KEY')

hermes_cli.config.format_managed_message('set DEEPSEEK_API_KEY')

hermes_cli.config.format_managed_message('remove ANTHROPIC_TOKEN')

hermes_cli.config.format_managed_message('remove DEEPSEEK_API_KEY')

hermes_cli.config.format_managed_message('remove ANTHROPIC_API_KEY')

hermes_cli.config.format_managed_message('remove CLAUDE_CODE_OAUTH_TOKEN')

hermes_cli.config.get_config_value('FAL_KEY', as_json=False, raw=False)

hermes_cli.config.get_config_value('providers', as_json=False, raw=False)

hermes_cli.config.get_config_value('mcp_servers.db', as_json=False, raw=False)

hermes_cli.config.get_config_value('GEMINI_API_KEY', as_json=False, raw=False)

hermes_cli.config.get_container_exec_info()

hermes_cli.config.get_env_value_prefer_dotenv('TPL')

hermes_cli.config.get_env_value_prefer_dotenv('OWN')

hermes_cli.config.get_env_value_prefer_dotenv('ANY_KEY')

hermes_cli.config.get_env_value_prefer_dotenv('OVERRIDDEN')

hermes_cli.config.get_env_value_prefer_dotenv('SHELL_ONLY')

hermes_cli.config.get_env_value_prefer_dotenv('HERMES_HOME')

hermes_cli.config.get_env_value_prefer_dotenv('TEST_OLLAMA_API_KEY')

hermes_cli.config.get_env_value_prefer_dotenv('TERMINAL_VERCEL_RUNTIME')

hermes_cli.config.get_managed_update_command()

hermes_cli.config.get_missing_config_fields()

hermes_cli.config.get_missing_env_vars(True)

hermes_cli.config.get_missing_skill_config_vars()

hermes_cli.config.invalidate_env_cache()

hermes_cli.config.is_nix_install_method('git')

hermes_cli.config.is_nix_install_method('nix')

hermes_cli.config.is_nix_install_method('apt')

hermes_cli.config.is_nix_install_method('docker')

hermes_cli.config.is_nix_install_method('unknown')

hermes_cli.config.migrate_config(True, True)

hermes_cli.config.migrate_config(False, True)

hermes_cli.config.migrate_config(False, False)

hermes_cli.config.platform_manifest_secret_envs(None, 'bundled', strict=True)

hermes_cli.config.platform_manifest_secret_scan(pathlib.Path('default'))

hermes_cli.config.platform_manifest_secret_scan(pathlib.Path('/root/.hermes'))

hermes_cli.config.platform_manifest_secret_scan(pathlib.Path('/home/user/.hermes'))

hermes_cli.config.print_config_warnings(None)

hermes_cli.config.recommended_update_command()

hermes_cli.config.recommended_update_command_for_method('git')

hermes_cli.config.recommended_update_command_for_method('apt')

hermes_cli.config.recommended_update_command_for_method('nix')

hermes_cli.config.recommended_update_command_for_method('docker')

hermes_cli.config.recommended_update_command_for_method('unknown')

hermes_cli.config.redact_key('')

hermes_cli.config.redact_key('true')

hermes_cli.config.redact_key('worker-token')

hermes_cli.config.redact_key('sk-user-managed')

hermes_cli.config.redact_key('sk-1234567890abcdef')

hermes_cli.config.redact_key('legacy-secret-A-1234567890')

hermes_cli.config.redact_key('sk-live-secret-abcdef1234567890')

hermes_cli.config.redact_key('kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk')

hermes_cli.config.reload_env()

hermes_cli.config.remove_env_value('DROP')

hermes_cli.config.remove_env_value('ORPHAN_KEY')

hermes_cli.config.remove_env_value('KEY_B')

hermes_cli.config.remove_env_value('TERMINAL_ENV')

hermes_cli.config.remove_env_value('HERMES_MAX_ITERATIONS')

hermes_cli.config.require_env_writable('FAL_KEY', 'set')

hermes_cli.config.require_env_writable('LD_PRELOAD', 'set')

hermes_cli.config.require_env_writable('SHARED_KEY', 'set')

hermes_cli.config.require_env_writable('GITHUB_TOKEN', 'set')

hermes_cli.config.require_parseable_user_config(ignore_user_config=False)

hermes_cli.config.sanitize_env_file()

hermes_cli.config.save_config({'display': {'skin': 'mono'}}, strip_defaults=True, preserve_keys=None, merge_existing=True)

hermes_cli.config.save_config({'_config_version': 60, 'model': {'api_key': 'sk-live-not-a-ref-1234567890'}}, strip_defaults=True, preserve_keys=None, merge_existing=False)

hermes_cli.config.save_config({'display': {'compact': True}}, strip_defaults=True, preserve_keys=None, merge_existing=True)

hermes_cli.config.save_config({'model': {'api_key': 'sk-...', 'default': 'b'}}, strip_defaults=True, preserve_keys=None, merge_existing=False)

hermes_cli.config.save_config({'custom_providers': [{'api_key': '***', 'name': 'b'}]}, strip_defaults=True, preserve_keys=None, merge_existing=False)

hermes_cli.config.save_env_value('ENV', '1', None)

hermes_cli.config.save_env_value('OPENAI_API_KEY', 'sk-****WXYZ', None)

hermes_cli.config.save_env_value('SUDO_PASSWORD', '[REDACTED PRIVATE KEY]', None)

hermes_cli.config.save_env_value('EXINIT', '1', None)

hermes_cli.config.save_env_value('FAL_KEY', '', None)

hermes_cli.config.save_env_value_secure('GITHUB_TOKEN', 'ghp_test_secret')

hermes_cli.config.set_config_value('model', '', False)

hermes_cli.config.set_config_value('providers.lab.api_key', 'KEY-B', False)

hermes_cli.config.set_config_value('model.default', 'user/override', False)

hermes_cli.config.set_config_value('terminal', 'zsh', True)

hermes_cli.config.set_config_value('model', 'gpt-4o', False)

hermes_cli.config.split_model_config_default('')

hermes_cli.config.split_model_config_default('cfg-model')

hermes_cli.config.split_model_config_default('gpt-5.2-codex')

hermes_cli.config.split_model_config_default('primary-model')

hermes_cli.config.split_model_config_default('fallback-model')

hermes_cli.config.split_model_config_default('tencent/hy3:free')

hermes_cli.config.split_model_config_default('flat-default-model')

hermes_cli.config.split_model_config_default('anthropic/claude-opus-4.6')

hermes_cli.config.unset_config_value('model')

hermes_cli.config.unset_config_value('model.default')

hermes_cli.config.unset_config_value('terminal.timeout')

hermes_cli.config.unset_config_value('terminal.backend')

hermes_cli.config.unset_config_value('gateway.platforms.telegram.enabled')

hermes_cli.config.unset_config_value('platforms.teams.extra.access_token')

hermes_cli.config.validate_config_structure(None)

hermes_cli.config.validate_config_structure({'database': {'journal_mode': 'bogus'}, 'attachments': {'storage': 's3'}, 'fallback': {'min_switch_reset_seconds': -10}})

hermes_cli.config.validate_env_var_name_for_write('ENV')

hermes_cli.config.validate_env_var_name_for_write('EXINIT')

hermes_cli.config.validate_env_var_name_for_write('GIT_SSH')

hermes_cli.config.validate_env_var_name_for_write('GIT_DIR')

hermes_cli.config.validate_env_var_name_for_write('ZDOTDIR')

hermes_cli.config.validate_env_var_name_for_write('VIMINIT')

hermes_cli.config.validate_env_var_name_for_write('PERLLIB')

hermes_cli.config.validate_env_var_name_for_write('RUBYOPT')

hermes_cli.config.warn_deprecated_cwd_env_vars()

hermes_cli.config.write_platform_config_field('sms', 'enabled', True, raw=False)

hermes_cli.config.write_platform_config_field('line', 'enabled', True, raw=False)

hermes_cli.config.write_platform_config_field('teams', 'enabled', True, raw=False)

hermes_cli.config.write_platform_config_field('telegram', 'enabled', True, raw=False)

hermes_cli.config_backend.config_write_generation()

hermes_cli.config_backend.deployment_env_names()

hermes_cli.config_backend.local_file_layer(pathlib.Path('/home/alice/.hermes/config.yaml'))

hermes_cli.config_backend.pinned_keys()

list(hermes_cli.config_backend.pinning_keys('model'))

list(hermes_cli.config_backend.pinning_keys('compression.threshold_tokens'))

list(hermes_cli.config_backend.pinning_keys('terminal'))

list(hermes_cli.config_backend.pinning_keys('some.note'))

list(hermes_cli.config_backend.pinning_keys('weird.flag'))

hermes_cli.config_backend.refused_locked_omission_prefixes()

list(hermes_cli.config_backend.refusing_locked_omissions('model'))

list(hermes_cli.config_backend.refusing_locked_omissions('personalities.poet'))

list(hermes_cli.config_backend.refusing_locked_omissions('personalities.a\\.b\\\\c'))

list(hermes_cli.config_backend.refusing_locked_omissions('webapp'))

list(hermes_cli.config_backend.refusing_locked_omissions('model', 'providers', 'custom_providers'))

hermes_cli.config_backend.require_file_tooling('x')

hermes_cli.config_backend.require_file_tooling('Restore')

hermes_cli.config_backend.require_file_tooling('Profile clone')

hermes_cli.config_backend.require_file_tooling('`hermes backup`')

hermes_cli.config_backend.version_token(None)

hermes_cli.config_backend.version_token(('etag-1',))

hermes_cli.config_backend.version_token(('etag-2',))

hermes_cli.config_backend.version_token((1798117942020848300, 5, 994460, 1798117942020848300))

hermes_cli.config_effective._store_effective_cache('default/config.yaml', None, {}, {}, True, False, True)

hermes_cli.config_effective._store_effective_cache('/root/.hermes/config.yaml', None, {}, {}, True, False, True)

hermes_cli.config_effective._store_effective_cache('/home/user/.hermes/config.yaml', None, {}, {}, True, False, True)

hermes_cli.config_effective._unlocked_effective_hit(pathlib.Path('default/config.yaml'), 'default/config.yaml', False)

hermes_cli.config_effective._unlocked_effective_hit(pathlib.Path('/root/.hermes/config.yaml'), '/root/.hermes/config.yaml', False)

hermes_cli.config_effective._unlocked_effective_hit(pathlib.Path('/home/user/.hermes/config.yaml'), '/home/user/.hermes/config.yaml', False)

hermes_cli.config_effective.load_root_config()

hermes_cli.config_providers._canonical_api_mode('')

hermes_cli.config_providers._canonical_api_mode('codex_responses')

hermes_cli.config_providers._canonical_api_mode('chat_completions')

hermes_cli.config_providers._canonical_api_mode('anthropic_messages')

hermes_cli.config_providers._coerce_ssl_verify(None)

hermes_cli.config_providers._custom_provider_entry_to_provider_config({'name': 'C18 Local', 'base_url': 'http://127.0.0.1:9/v1'}, provider_key='c18-local')

hermes_cli.config_providers._custom_provider_entry_to_provider_config({'base_url': 'http://localhost:8080/v1', 'models': {'test': {}}, 'name': 'local-llm'}, provider_key='local-llm')

hermes_cli.config_providers._custom_provider_entry_to_provider_config({'name': 'Old Box', 'base_url': 'http://127.0.0.1:1/v1', 'model': 'qwen', 'api_key': 'sk-old'}, provider_key='old-box')

hermes_cli.config_providers._custom_provider_entry_to_provider_config({'base_url': 'https://list.example.com/v1', 'models': ['alpha', 'beta'], 'name': 'List Models'}, provider_key='list-models')

hermes_cli.config_providers._custom_provider_entry_to_provider_config({'api_key': 'test-key', 'api_mode': 'codex_responses', 'base_url': 'https://api.openai.com/v1', 'model': 'gpt-5-mini', 'name': 'OpenAI Direct'}, provider_key='openai-direct')

hermes_cli.config_providers._custom_provider_entry_to_provider_config({'name': 'Qwen Local', 'base_url': 'http://127.0.0.1:8001/v1', 'key_env': 'HERMES_CUSTOM_127_0_0_1_8001_API_KEY', 'model': 'qwen', 'api_mode': 'chat_completions'}, provider_key='qwen-local')

hermes_cli.config_providers._custom_provider_entry_to_provider_config({'api_key_env': 'KIMI_CODING_API_KEY', 'api_mode': 'anthropic_messages', 'base_url': 'https://api.kimi.example.com/coding', 'context_length': 262144, 'discover_models': False, 'extra_body': {'chat_template_kwargs': {'enable_thinking': False}}, 'model': 'kimi-k2.6', 'models': {'kimi-k2.6': {'context_length': 262144}, 'moonshotai/Kimi-K2.6-ACED': {'context_length': 131072}}, 'name': 'Kimi Coding Plan', 'rate_limit_delay': 0.25}, provider_key='kimi-coding-plan')

list(hermes_cli.config_providers._entries_for_route('https://b.example', None, None))

list(hermes_cli.config_providers._entries_for_route('http://127.0.0.1:1/v1', None, None))

list(hermes_cli.config_providers._entries_for_route('http://127.0.0.1:8283/v1', None, None))

list(hermes_cli.config_providers._entries_for_route('http://127.0.0.1:9', None, None))

list(hermes_cli.config_providers._entries_for_route('http://127.0.0.1:1', None, None))

hermes_cli.config_providers._named_route_entry([], None)

hermes_cli.config_providers._named_route_entry([{'name': 'a', 'base_url': 'https://gw.example:8443/a/v1', 'key_env': 'HERMES_CUSTOM_GW_EXAMPLE_8443_API_KEY'}], None)

hermes_cli.config_providers._named_route_entry([{'name': 'lab', 'base_url': 'https://lab.example/v1', 'provider_key': 'lab', 'key_env': 'HERMES_PROVIDER_LAB_0000ABCD_API_KEY'}], None)

hermes_cli.config_providers._named_route_entry([{'name': 'a', 'base_url': 'https://gw.example:8443/a/v1', 'provider_key': 'a', 'key_env': 'HERMES_CUSTOM_GW_EXAMPLE_8443_API_KEY'}], None)

hermes_cli.config_providers._normalize_custom_provider_entry({'request_timeout_seconds': 150}, provider_key='openrouter')

hermes_cli.config_providers._normalize_custom_provider_entry({'base_url': 'http://127.0.0.1:38759'}, provider_key='ollama')

hermes_cli.config_providers._normalize_custom_provider_entry({'name': 'legacy', 'base_url': 'http://h/v1'}, provider_key='')

hermes_cli.config_providers._normalize_custom_provider_entry({'base_url': 'http://127.0.0.1:37587/v1'}, provider_key='ollama')

hermes_cli.config_providers._normalize_custom_provider_entry({'base_url': 'http://127.0.0.1:40067/v1'}, provider_key='ollama')

hermes_cli.config_providers._normalize_custom_provider_entry({'base_url': 'http://127.0.0.1:40897/v1'}, provider_key='ollama')

hermes_cli.config_providers._normalize_custom_provider_entry({'base_url': 'http://127.0.0.1:36615/v1'}, provider_key='ollama')

hermes_cli.config_providers._normalize_custom_provider_entry({'base_url': 'http://127.0.0.1:32913/v1'}, provider_key='ollama')

hermes_cli.config_providers._normalize_provider_models(None)

hermes_cli.config_providers._normalize_provider_models({'m': {}})

hermes_cli.config_providers._normalize_provider_models({'test': {}})

hermes_cli.config_providers._normalize_provider_models({'qwen': {}})

hermes_cli.config_providers._normalize_provider_models(['alpha', 'beta'])

hermes_cli.config_providers._normalize_provider_models({'Qwen2.gguf': {}})

hermes_cli.config_providers._normalize_provider_models({'acme/model-1': {}})

hermes_cli.config_providers._normalize_provider_models({'worker/model-1': {}})

hermes_cli.config_providers._pick_provider_base_url({'request_timeout_seconds': 150}, 'openrouter')

hermes_cli.config_providers._pick_provider_base_url({'base_url': 'http://127.0.0.1:38759'}, 'ollama')

hermes_cli.config_providers._pick_provider_base_url({'name': 'legacy', 'base_url': 'http://h/v1'}, '')

hermes_cli.config_providers._pick_provider_base_url({'base_url': 'http://127.0.0.1:37587/v1'}, 'ollama')

hermes_cli.config_providers._pick_provider_base_url({'base_url': 'http://127.0.0.1:40067/v1'}, 'ollama')

hermes_cli.config_providers._pick_provider_base_url({'base_url': 'http://127.0.0.1:40897/v1'}, 'ollama')

hermes_cli.config_providers._pick_provider_base_url({'base_url': 'http://127.0.0.1:36615/v1'}, 'ollama')

hermes_cli.config_providers._pick_provider_base_url({'base_url': 'http://127.0.0.1:32913/v1'}, 'ollama')

hermes_cli.config_providers._route_model_cfg({'name': 'Old Box', 'base_url': 'http://10.0.0.5:8080/v1', 'model': 'qwen'}, 'qwen')

hermes_cli.config_providers._route_model_cfg({'name': 'lab', 'base_url': 'https://lab.example/v1', 'provider_key': 'lab', 'model': 'm', 'models': {'m': {}}, 'discover_models': True}, 'm')

hermes_cli.config_providers._route_model_cfg({'name': 'relay', 'base_url': 'https://relay.example/v1', 'context_length': 1000000, 'models': {'pinned': {'context_length': 65536}}}, 'pinned')

hermes_cli.config_providers._route_model_cfg({'name': 'Modern', 'base_url': 'https://llm.modern.com/v1', 'provider_key': 'modern', 'model': 'm'}, 'm')

hermes_cli.config_providers._route_model_cfg({'name': '2070', 'base_url': 'http://127.0.0.1:1/v1', 'provider_key': '2070', 'model': 'Qwen.gguf'}, 'Qwen.gguf')

list(hermes_cli.config_providers._route_model_cfgs('model-b', 'https://b.example/v1', [], None))

list(hermes_cli.config_providers._route_model_cfgs('llm', 'http://localhost:8000/v1', [], None))

list(hermes_cli.config_providers._route_model_cfgs('qwen', 'http://localhost:8000/v1', [], None))

list(hermes_cli.config_providers._route_model_cfgs('test/model', 'http://127.0.0.1:9/v1', [], None))

hermes_cli.config_providers.apply_custom_provider_extra_headers_to_client_kwargs({'api_key': 'test', 'base_url': 'http://127.0.0.1:1/v1'}, 'http://127.0.0.1:1/v1', [], None, None)

hermes_cli.config_providers.apply_custom_provider_extra_headers_to_client_kwargs({'api_key': 'x', 'base_url': 'http://127.0.0.1:9/v1'}, 'http://127.0.0.1:9/v1', [], None, 'custom')

hermes_cli.config_providers.apply_custom_provider_extra_headers_to_client_kwargs({'api_key': 'test-key', 'base_url': 'http://127.0.0.1:9/v1'}, 'http://127.0.0.1:9/v1', [], None, None)

hermes_cli.config_providers.apply_custom_provider_extra_headers_to_client_kwargs({'api_key': 'probe', 'base_url': 'http://127.0.0.1:9/v1'}, 'http://127.0.0.1:9/v1', [], None, 'custom')

hermes_cli.config_providers.apply_custom_provider_tls_to_client_kwargs({'api_key': 'x', 'base_url': 'http://127.0.0.1:9/v1'}, 'http://127.0.0.1:9/v1', [], None)

hermes_cli.config_providers.apply_custom_provider_tls_to_client_kwargs({'api_key': 'test', 'base_url': 'http://127.0.0.1:1/v1'}, 'http://127.0.0.1:1/v1', [], None)

hermes_cli.config_providers.apply_custom_provider_tls_to_client_kwargs({'api_key': 'probe', 'base_url': 'http://127.0.0.1:9/v1'}, 'http://127.0.0.1:9/v1', [], None)

hermes_cli.config_providers.apply_custom_provider_tls_to_client_kwargs({'api_key': 'test-key', 'base_url': 'http://127.0.0.1:9/v1'}, 'http://127.0.0.1:9/v1', [], None)

hermes_cli.config_providers.find_provider_entry({}, 'lab')

hermes_cli.config_providers.find_provider_entry({'custom': {'base_url': 'https://new.example/v1', 'key_env': 'NEW_KEY'}}, 'custom')

hermes_cli.config_providers.find_provider_entry({2070: {'name': 2070, 'base_url': 'http://127.0.0.1:1/v1', 'model': 'Qwen.gguf'}}, '2070')

hermes_cli.config_providers.find_provider_entry({'local-8000': {'name': 'Local 8000', 'base_url': 'http://127.0.0.1:8000/v1', 'model': 'm'}}, 'local-8000')

hermes_cli.config_providers.find_provider_entry({'EXllamav3': {'name': 'EXllamav3', 'base_url': 'http://127.0.0.1:8290/v1', 'model': 'Qwen3-27B'}}, 'EXllamav3')

hermes_cli.config_providers.find_provider_entry({'proxy': {'api_key': 'sk-user-managed', 'base_url': 'https://llm.example.com/v1', 'model': 'm', 'name': 'Proxy'}}, 'proxy')

hermes_cli.config_providers.find_provider_entry({'proxy': {'api_key': '${MY_PROXY_KEY}', 'base_url': 'https://llm.example.com/v1', 'model': 'm', 'name': 'Proxy'}}, 'proxy')

hermes_cli.config_providers.find_provider_entry({'lab': {'name': 'lab', 'base_url': 'https://lab.example/v1', 'model': 'm', 'discover_models': True, 'models': {'m': {}}, 'key_env': 'HERMES_PROVIDER_LAB_A51146D3_API_KEY'}}, 'lab')

hermes_cli.config_providers.get_compatible_custom_providers({})

hermes_cli.config_providers.get_compatible_custom_providers({'providers': {'ollama': {'base_url': 'http://127.0.0.1:38759'}}})

hermes_cli.config_providers.get_compatible_custom_providers({'providers': {'ollama': {'base_url': 'http://127.0.0.1:37587/v1'}}})

hermes_cli.config_providers.get_compatible_custom_providers({'providers': {'ollama': {'base_url': 'http://127.0.0.1:40067/v1'}}})

hermes_cli.config_providers.get_compatible_custom_providers({'providers': {'ollama': {'base_url': 'http://127.0.0.1:40897/v1'}}})

hermes_cli.config_providers.get_compatible_custom_providers({'providers': {'ollama': {'base_url': 'http://127.0.0.1:36615/v1'}}})

hermes_cli.config_providers.get_compatible_custom_providers({'providers': {'ollama': {'base_url': 'http://127.0.0.1:32913/v1'}}})

hermes_cli.config_providers.get_compatible_custom_providers({'custom_providers': [{'name': 'legacy', 'base_url': 'http://h/v1'}], 'providers': {}})

hermes_cli.config_providers.get_custom_provider_api_mode('https://b.example/v1', None, None)

hermes_cli.config_providers.get_custom_provider_api_mode('http://127.0.0.1:9/v1', None, None)

hermes_cli.config_providers.get_custom_provider_api_mode('http://127.0.0.1:1/v1', None, None)

hermes_cli.config_providers.get_custom_provider_api_mode('https://lab.example/v1', None, None)

hermes_cli.config_providers.get_custom_provider_context_length('m', 'https://lab.example/v1', None, None)

hermes_cli.config_providers.get_custom_provider_context_length('pinned', 'https://relay.example/v1', [{'name': 'relay', 'base_url': 'https://relay.example/v1', 'context_length': 1000000, 'models': {'pinned': {'context_length': 65536}}}], None)

hermes_cli.config_providers.get_custom_provider_context_length('z-ai-glm-5-3', 'https://relay.example/v1', [{'name': 'relay', 'base_url': 'https://relay.example/v1', 'context_length': 1000000, 'models': {'pinned': {'context_length': 65536}}}], None)

hermes_cli.config_providers.get_custom_provider_context_length('m', 'https://gw.example/a/v1', None, None)

hermes_cli.config_providers.get_custom_provider_context_length('model-b', 'https://b.example/v1', None, None)

hermes_cli.config_providers.get_custom_provider_extra_headers('http://127.0.0.1:9/v1', [], None, None)

hermes_cli.config_providers.get_custom_provider_extra_headers('http://127.0.0.1:1/v1', [], None, None)

hermes_cli.config_providers.get_custom_provider_extra_headers('http://127.0.0.1:9/v1', [], None, 'custom')

hermes_cli.config_providers.get_custom_provider_extra_headers('https://example.invalid/v1', [], None, None)

hermes_cli.config_providers.get_custom_provider_model_capability('', 'http://127.0.0.1:1234/v1', 'answer_in_reasoning', [], None)

hermes_cli.config_providers.get_custom_provider_model_capability('', 'https://openrouter.ai/api/v1', 'prompt_caching', None, None)

hermes_cli.config_providers.get_custom_provider_model_capability('', 'https://api.anthropic.com/v1/', 'prompt_caching', None, None)

hermes_cli.config_providers.get_custom_provider_model_capability('test/model', 'http://127.0.0.1:9/v1', 'prompt_caching', None, None)

hermes_cli.config_providers.get_custom_provider_session_affinity_header('', None, None)

hermes_cli.config_providers.get_custom_provider_session_affinity_header('https://api.x.ai/v1', None, None)

hermes_cli.config_providers.get_custom_provider_session_affinity_header('https://example.test/v1', None, None)

hermes_cli.config_providers.get_custom_provider_session_affinity_header('http://127.0.0.1:1234/v1', None, None)

hermes_cli.config_providers.get_custom_provider_tls_settings('https://b.example', None, None)

hermes_cli.config_providers.get_custom_provider_tls_settings('http://127.0.0.1:9', None, None)

hermes_cli.config_providers.get_custom_provider_tls_settings('http://127.0.0.1:1', None, None)

hermes_cli.config_providers.get_custom_provider_tls_settings('https://lab.example', None, None)

hermes_cli.config_providers.is_provider_enabled([])

hermes_cli.config_providers.is_provider_enabled({'api_key': 'not-needed', 'base_url': 'http://127.0.0.1:9999', 'enabled': False, 'name': 'my-fork'})

hermes_cli.config_providers.is_provider_enabled(None)

hermes_cli.config_providers.is_provider_enabled('oops')

hermes_cli.config_providers.is_provider_enabled({'enabled': '1'})

hermes_cli.config_providers.normalize_extra_headers({})

hermes_cli.config_providers.normalize_extra_headers(None)

hermes_cli.config_providers.providers_dict_to_custom_providers({})

hermes_cli.config_providers.providers_dict_to_custom_providers({'ollama': {'base_url': 'http://127.0.0.1:38759'}})

hermes_cli.config_providers.providers_dict_to_custom_providers({'ollama': {'base_url': 'http://127.0.0.1:37587/v1'}})

hermes_cli.config_providers.providers_dict_to_custom_providers({'ollama': {'base_url': 'http://127.0.0.1:40067/v1'}})

hermes_cli.config_providers.providers_dict_to_custom_providers({'ollama': {'base_url': 'http://127.0.0.1:40897/v1'}})

hermes_cli.config_providers.providers_dict_to_custom_providers({'ollama': {'base_url': 'http://127.0.0.1:36615/v1'}})

hermes_cli.config_providers.providers_dict_to_custom_providers({'ollama': {'base_url': 'http://127.0.0.1:32913/v1'}})

hermes_cli.config_providers.providers_dict_to_custom_providers({'lab': {'name': 'Lab', 'base_url': 'https://new.invalid/v1'}})

hermes_cli.config_providers.stringify_provider_map({})

hermes_cli.config_providers.stringify_provider_map({'ollama': {'base_url': 'http://127.0.0.1:44129'}})

hermes_cli.config_providers.stringify_provider_map({'local-llm': {'base_url': 'http://127.0.0.1:37587/v1'}})

hermes_cli.config_providers.stringify_provider_map({'local-llm': {'base_url': 'http://127.0.0.1:40897/v1', 'api_key': 'no-key-required', 'models': ['curated-only']}})

hermes_cli.config_schema.SchemaProblem(path='database.journal_mode', expected='one of (delete, wal)', found='bogus', message="database.journal_mode must be one of (delete, wal), got 'bogus'; using default 'wal'", hint="Set database.journal_mode to 'wal' or 'delete'.", severity='warning').to_config_issue()

hermes_cli.config_schema.SchemaProblem(path='fallback.min_switch_reset_seconds', expected='>= 0', found=-10, message='fallback.min_switch_reset_seconds must be >= 0, got -10; using default 0', hint='Set fallback.min_switch_reset_seconds to a non-negative number (0 disables).', severity='warning').to_config_issue()

hermes_cli.config_schema.SchemaProblem(path='attachments.storage', expected='one of (hermes-home, workspace)', found='s3', message="attachments.storage must be one of (hermes-home, workspace), got 's3'; using default 'hermes-home'", hint="Set attachments.storage to 'hermes-home' or 'workspace'.", severity='warning').to_config_issue()

hermes_cli.config_schema.SectionSchema.__init_subclass__()

hermes_cli.config_schema.SectionSchema.defaults()

hermes_cli.config_schema.SectionSchema.from_config({'providers': {}})

hermes_cli.config_schema.SectionSchema.from_config({'session': {'terminal_continue': 'false'}})

hermes_cli.config_schema.SectionSchema.from_config({'providers': {'ollama': {'base_url': 'http://127.0.0.1:37587/v1'}}})

hermes_cli.config_schema.SectionSchema.from_config({'providers': {'ollama': {'base_url': 'http://127.0.0.1:40067/v1'}}})

hermes_cli.config_schema.SectionSchema.from_config({'providers': {'ollama': {'base_url': 'http://127.0.0.1:40897/v1'}}})

hermes_cli.config_schema.SectionSchema.parse(None)

hermes_cli.config_schema.SectionSchema.parse([{'a': 1}])

hermes_cli.config_schema.SectionSchema.parse('not-a-mapping')

hermes_cli.config_schema.SectionSchema.parse({'storage': 's3'})

hermes_cli.config_schema.SectionSchema.parse({'disk_reserve_mb': 1})

hermes_cli.config_schema.SectionSchema.parse({'disk_reserve_mb': 0})

hermes_cli.config_schema.SectionSchema.parse({'storage': 'WORKSPACE'})

hermes_cli.config_schema.SectionSchema.parse({'nofile_soft_limit': 0})

hermes_cli.config_schema._fallback_for(hermes_cli.config_schema.FieldSpec(name='nofile_soft_limit', default=4096, kind=hermes_cli.config_schema.FieldKind.INT, nullable=True, false_as_none=True, strict_type=True, invalid_value=None, choices=None, min_value=0, max_value=None, hint='Set runtime.nofile_soft_limit to a non-negative integer, false, or null.'))

hermes_cli.config_schema._freeze(0)

hermes_cli.config_schema._freeze(4)

hermes_cli.config_schema._freeze(1)

hermes_cli.config_schema._freeze(2)

hermes_cli.config_schema._freeze(3)

hermes_cli.config_schema._freeze(16)

hermes_cli.config_schema._freeze(-5)

hermes_cli.config_schema._freeze(-1)

hermes_cli.config_schema._parse_bool(True)

hermes_cli.config_schema._parse_bool('no')

hermes_cli.config_schema._parse_bool('false')

hermes_cli.config_schema._parse_field_value(('runtime',), hermes_cli.config_schema.FieldSpec(name='disk_reserve_mb', default=16, kind=hermes_cli.config_schema.FieldKind.INT, nullable=True, false_as_none=True, strict_type=True, invalid_value=None, choices=None, min_value=0, max_value=None, hint='Set runtime.disk_reserve_mb to a non-negative integer, false, or null.'), 1, [])

hermes_cli.config_schema._parse_field_value(('runtime',), hermes_cli.config_schema.FieldSpec(name='disk_reserve_mb', default=16, kind=hermes_cli.config_schema.FieldKind.INT, nullable=True, false_as_none=True, strict_type=True, invalid_value=None, choices=None, min_value=0, max_value=None, hint='Set runtime.disk_reserve_mb to a non-negative integer, false, or null.'), 0, [])

hermes_cli.config_schema._parse_field_value(('runtime',), hermes_cli.config_schema.FieldSpec(name='malloc_arena_max', default=4, kind=hermes_cli.config_schema.FieldKind.INT, nullable=True, false_as_none=True, strict_type=True, invalid_value=None, choices=None, min_value=0, max_value=None, hint='Set runtime.malloc_arena_max to a non-negative integer, false, or null.'), 4, [])

hermes_cli.config_schema._parse_field_value(('runtime',), hermes_cli.config_schema.FieldSpec(name='disk_reserve_mb', default=16, kind=hermes_cli.config_schema.FieldKind.INT, nullable=True, false_as_none=True, strict_type=True, invalid_value=None, choices=None, min_value=0, max_value=None, hint='Set runtime.disk_reserve_mb to a non-negative integer, false, or null.'), 16, [])

hermes_cli.config_schema._parse_field_value(('runtime',), hermes_cli.config_schema.FieldSpec(name='malloc_arena_max', default=4, kind=hermes_cli.config_schema.FieldKind.INT, nullable=True, false_as_none=True, strict_type=True, invalid_value=None, choices=None, min_value=0, max_value=None, hint='Set runtime.malloc_arena_max to a non-negative integer, false, or null.'), None, [])

hermes_cli.config_schema._parse_field_value(('runtime',), hermes_cli.config_schema.FieldSpec(name='nofile_soft_limit', default=4096, kind=hermes_cli.config_schema.FieldKind.INT, nullable=True, false_as_none=True, strict_type=True, invalid_value=None, choices=None, min_value=0, max_value=None, hint='Set runtime.nofile_soft_limit to a non-negative integer, false, or null.'), 4096, [])

hermes_cli.config_schema._parse_field_value(('runtime',), hermes_cli.config_schema.FieldSpec(name='nofile_soft_limit', default=4096, kind=hermes_cli.config_schema.FieldKind.INT, nullable=True, false_as_none=True, strict_type=True, invalid_value=None, choices=None, min_value=0, max_value=None, hint='Set runtime.nofile_soft_limit to a non-negative integer, false, or null.'), 2048, [])

hermes_cli.config_schema._parse_float(0)

hermes_cli.config_schema._parse_float(-5)

hermes_cli.config_schema._parse_float(1.5)

hermes_cli.config_schema._parse_float(-10)

hermes_cli.config_schema._parse_float(True)

hermes_cli.config_schema._parse_float(10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000)

hermes_cli.config_schema._parse_int(4, strict_type=True)

hermes_cli.config_schema._parse_int(1, strict_type=True)

hermes_cli.config_schema._parse_int(0, strict_type=True)

hermes_cli.config_schema._parse_int(16, strict_type=True)

hermes_cli.config_schema._parse_int(-1, strict_type=True)

hermes_cli.config_schema._parse_int(-5, strict_type=False)

hermes_cli.config_schema._parse_int(4096, strict_type=True)

hermes_cli.config_schema._parse_int(True, strict_type=True)

hermes_cli.config_schema._parse_kind(hermes_cli.config_schema.FieldKind.INT, 4, strict_type=True)

hermes_cli.config_schema._parse_kind(hermes_cli.config_schema.FieldKind.INT, 1, strict_type=True)

hermes_cli.config_schema._parse_kind(hermes_cli.config_schema.FieldKind.INT, 0, strict_type=True)

hermes_cli.config_schema._parse_kind(hermes_cli.config_schema.FieldKind.INT, 16, strict_type=True)

hermes_cli.config_schema._parse_kind(hermes_cli.config_schema.FieldKind.INT, -1, strict_type=True)

hermes_cli.config_schema._parse_kind(hermes_cli.config_schema.FieldKind.INT, -5, strict_type=False)

hermes_cli.config_schema._parse_kind(hermes_cli.config_schema.FieldKind.FLOAT, 0, strict_type=False)

hermes_cli.config_schema._parse_kind(hermes_cli.config_schema.FieldKind.INT, 4096, strict_type=True)

hermes_cli.config_schema.validate_registered_sections({'providers': {}})

hermes_cli.config_schema.validate_registered_sections({'database': {'journal_mode': 'bogus'}, 'attachments': {'storage': 's3'}, 'fallback': {'min_switch_reset_seconds': -10}})

hermes_cli.config_schema.validate_registered_sections({'session': {'terminal_continue': 'false'}})

hermes_cli.config_schema.validate_registered_sections({'providers': {'ollama': {'base_url': 'http://127.0.0.1:37587/v1'}}})

hermes_cli.config_schema.validate_registered_sections({'providers': {'ollama': {'base_url': 'http://127.0.0.1:40067/v1'}}})

hermes_cli.config_secret_display._maskable_secret_text('')

hermes_cli.config_secret_display._maskable_secret_text(30)

hermes_cli.config_secret_display._maskable_secret_text(50)

hermes_cli.config_secret_display._maskable_secret_text('m')

hermes_cli.config_secret_display._maskable_secret_text(300)

hermes_cli.config_secret_display._maskable_secret_text(321)

hermes_cli.config_secret_display._maskable_secret_text(120)

hermes_cli.config_secret_display._maskable_secret_text('-5')

hermes_cli.config_secret_display.redact_config_value('', 0)

hermes_cli.config_secret_display.redact_config_value(90, 1)

hermes_cli.config_secret_display.redact_config_value('p', 3)

hermes_cli.config_secret_display.redact_config_value(True, 0)

hermes_cli.config_secret_display.redact_config_value(1234, 1)

hermes_cli.config_secret_display.redact_config_value(5432, 2)

hermes_cli.config_secret_display.redact_config_value('ok', 2)

hermes_cli.config_secret_display.redact_config_value('web', 1)

hermes_cli.config_store._validate_patch_keys({}, ('display.skin',))

hermes_cli.config_store._validate_patch_keys({}, ('custom_prompt',))

hermes_cli.config_store._validate_patch_keys({'display.skin': None}, ())

hermes_cli.config_store._validate_patch_keys({'display.enabled': 1}, ())

hermes_cli.config_store.invalid_config_key_reason('')

hermes_cli.config_store.invalid_config_key_reason('   ')

hermes_cli.config_store.invalid_config_key_reason('model')

hermes_cli.config_store.invalid_config_key_reason('.display')

hermes_cli.config_store.invalid_config_key_reason('display.')

hermes_cli.config_store.invalid_config_key_reason(' display.skin')

hermes_cli.config_store.invalid_config_key_reason('display..skin')

hermes_cli.config_store.managed_key_refusal('model', 'set')

hermes_cli.config_store.managed_key_refusal('model', 'unset')

hermes_cli.config_store.managed_key_refusal('FAL_KEY', 'set')

hermes_cli.config_store.managed_key_refusal('terminal', 'set')

hermes_cli.env_loader._load_secrets_config(pathlib.Path('default'))

hermes_cli.env_loader._recorded_environ_writes()

hermes_cli.env_loader.format_secret_source_suffix('ANTHROPIC_API_KEY')

hermes_cli.env_loader.get_secret_source('ANYTHING')

hermes_cli.env_loader.get_secret_source('ANTHROPIC_TOKEN')

hermes_cli.env_loader.get_secret_source('DEEPSEEK_API_KEY')

hermes_cli.env_loader.get_secret_source('ANTHROPIC_API_KEY')

hermes_cli.env_loader.get_secret_source_record(pathlib.Path('default'))

hermes_cli.env_loader.get_secret_source_values(pathlib.Path('default'))

hermes_cli.env_loader.hydrate_profile_secret_sources(pathlib.Path('default'))

hermes_cli.env_loader.reset_secret_source_cache(None)

hermes_cli.env_loader.secret_source_names()

hermes_cli.env_loader.source_supplied_names()

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='launchd', service_installed=True, service_running=True, gateway_pids=(), service_scope='launchd').has_process_service_mismatch

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='launchd', service_installed=True, service_running=False, gateway_pids=(24680,), service_scope=None).has_process_service_mismatch

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='launchd', service_installed=True, service_running=False, gateway_pids=(), service_scope='launchd').has_process_service_mismatch

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='launchd', service_installed=False, service_running=False, gateway_pids=(), service_scope='launchd').has_process_service_mismatch

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='manual process', service_installed=False, service_running=False, gateway_pids=(), service_scope=None).has_process_service_mismatch

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='launchd', service_installed=True, service_running=True, gateway_pids=(), service_scope='launchd').running

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='launchd', service_installed=True, service_running=False, gateway_pids=(), service_scope='launchd').running

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='manual', service_installed=False, service_running=False, gateway_pids=(4242,), service_scope=None).running

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='launchd', service_installed=True, service_running=False, gateway_pids=(24680,), service_scope=None).running

hermes_cli.gateway.GatewayRuntimeSnapshot(manager='launchd', service_installed=True, service_running=True, gateway_pids=(24680,), service_scope='launchd').running

hermes_cli.gateway._agent_timeout_setting('HERMES_CRON_DRAIN_TIMEOUT', 'cron_drain_timeout', gateway.restart.parse_cron_drain_timeout)

hermes_cli.gateway._agent_timeout_setting('HERMES_RESTART_AFTER_TURN_TIMEOUT', 'restart_after_turn_timeout', gateway.restart.parse_restart_after_turn_timeout)

hermes_cli.gateway._append_node_dir_for_service([], None)

hermes_cli.gateway._append_node_dir_for_service([], pathlib.Path('/home/alice/.hermes'))

hermes_cli.gateway._append_unique_pid([], 111, set([]))

hermes_cli.gateway._append_unique_pid([], None, set([]))

hermes_cli.gateway._append_unique_pid([], 4343, set([]))

hermes_cli.gateway._append_unique_pid([], 4242, set([]))

hermes_cli.gateway._bare_unit_pinned_home()

hermes_cli.gateway._build_service_path_dirs(None)

hermes_cli.gateway._build_user_local_paths(pathlib.Path('/root'), [])

hermes_cli.gateway._build_user_local_paths(pathlib.Path('/home/alice'), [])

hermes_cli.gateway._build_wsl_interop_paths([])

hermes_cli.gateway._build_wsl_interop_paths(['/mnt/d/heavy-app/bin'])

hermes_cli.gateway._build_wsl_interop_paths(['/root/.local/bin', '/root/.cargo/bin'])

hermes_cli.gateway._cmd_install(types.SimpleNamespace(gateway_command='install', force=False, system=True, run_as_user=None))

hermes_cli.gateway._cmd_install(types.SimpleNamespace(gateway_command='install', system=True, force=True, run_as_user='hermes-test-svc', start_now=True))

hermes_cli.gateway._cmd_install(types.SimpleNamespace(gateway_command='install', system=True, force=True, run_as_user='hermes-test-svc', start_now=False))

hermes_cli.gateway._cmd_migrate_legacy(types.SimpleNamespace(gateway_command='migrate-legacy', dry_run=False, yes=True))

hermes_cli.gateway._cmd_restart(types.SimpleNamespace())

hermes_cli.gateway._cmd_run(types.SimpleNamespace(idle_exit=True, sessions_only=True, quiet=True))

hermes_cli.gateway._cmd_start(types.SimpleNamespace())

hermes_cli.gateway._cmd_start(types.SimpleNamespace(all=True, force=False, system=False))

hermes_cli.gateway._cmd_status(types.SimpleNamespace())

hermes_cli.gateway._cmd_stop(types.SimpleNamespace())

hermes_cli.gateway._cmd_stop(types.SimpleNamespace(gateway_command='stop'))

hermes_cli.gateway._current_profile_name()

hermes_cli.gateway._dispatch_all_via_service_manager_if_s6('stop')

hermes_cli.gateway._dispatch_all_via_service_manager_if_s6('restart')

hermes_cli.gateway._dispatch_via_service_manager_if_s6('stop', None)

hermes_cli.gateway._dispatch_via_service_manager_if_s6('start', None)

hermes_cli.gateway._dispatch_via_service_manager_if_s6('restart', None)

hermes_cli.gateway._dispatch_via_service_manager_if_s6('start', 'coder')

hermes_cli.gateway._ensure_user_systemd_env()

hermes_cli.gateway._find_legacy_hermes_units()

hermes_cli.gateway._format_gateway_pids((24680,), limit=3)

hermes_cli.gateway._gateway_command_inner(types.SimpleNamespace(gateway_command='stop'))

hermes_cli.gateway._gateway_command_inner(types.SimpleNamespace(gateway_command='install', force=False, system=False, run_as_user=None))

hermes_cli.gateway._gateway_command_inner(types.SimpleNamespace(gateway_command='migrate-legacy', dry_run=False, yes=True))

hermes_cli.gateway._gateway_command_inner(types.SimpleNamespace(gateway_command='install', force=False, system=True, run_as_user=None))

hermes_cli.gateway._gateway_command_inner(types.SimpleNamespace(gateway_command='install', system=True, force=True, run_as_user='hermes-test-svc', start_now=True))

hermes_cli.gateway._gateway_run_args_for_profile('default', idle_exit=True, sessions_only=True, listen=None)

hermes_cli.gateway._gateway_run_args_for_profile('default', idle_exit=True, sessions_only=False, listen=None)

hermes_cli.gateway._gateway_run_args_for_profile('default', idle_exit=False, sessions_only=True, listen=None)

hermes_cli.gateway._get_ancestor_pids()

hermes_cli.gateway._get_cron_drain_timeout()

hermes_cli.gateway._get_parent_pid(1)

hermes_cli.gateway._get_parent_pid(20965)

hermes_cli.gateway._get_parent_pid(27481)

hermes_cli.gateway._get_parent_pid(27479)

hermes_cli.gateway._get_parent_pid(21693)

hermes_cli.gateway._get_parent_pid(27636)

hermes_cli.gateway._get_restart_drain_timeout()

hermes_cli.gateway._get_restart_exit_wait_budget()

hermes_cli.gateway._get_service_pids(True)

hermes_cli.gateway._get_service_pids(False)

hermes_cli.gateway._guard_named_profile_under_multiplexer(True)

hermes_cli.gateway._guard_named_profile_under_multiplexer(False)

hermes_cli.gateway._hermes_home_for_target_user('/root')

hermes_cli.gateway._hermes_home_for_target_user('/home/alice')

hermes_cli.gateway._hermes_home_from_systemd_unit_file(True)

hermes_cli.gateway._hermes_home_pinned_by_unit(pathlib.Path('/etc/systemd/system/hermes-gateway.service'))

hermes_cli.gateway._hermes_home_pinned_by_unit(pathlib.Path('/etc/systemd/system/hermes-gateway-ops.service'))

hermes_cli.gateway._hermes_home_pinned_by_unit(pathlib.Path('/etc/systemd/system/hermes-gateway-coder.service'))

hermes_cli.gateway._home_owns_bare_service_name(pathlib.Path('/root/.hermes'))

hermes_cli.gateway._host_multiplexer_for_all_verb()

hermes_cli.gateway._install_systemd_from_cli(types.SimpleNamespace(gateway_command='install', system=True, force=True, run_as_user='hermes-test-svc', start_now=True), force=True, system=True, run_as_user='hermes-test-svc')

hermes_cli.gateway._install_systemd_from_cli(types.SimpleNamespace(gateway_command='install', system=True, force=True, run_as_user='hermes-test-svc', start_now=False), force=True, system=True, run_as_user='hermes-test-svc')

hermes_cli.gateway._installed_service_kind()

hermes_cli.gateway._installed_service_kind_for(hermes_cli.gateway.is_windows)

hermes_cli.gateway._installed_unit_ld_library_path(True)

hermes_cli.gateway._installed_unit_ld_library_path(False)

hermes_cli.gateway._is_apt_termux_install()

hermes_cli.gateway._is_service_installed()

hermes_cli.gateway._is_service_running()

list(hermes_cli.gateway._iter_proc_cmdlines(set([])))

list(hermes_cli.gateway._iter_proc_cmdlines({1, 20965, 27479, 27481}))

list(hermes_cli.gateway._iter_proc_cmdlines({1, 21693, 27479, 27481}))

list(hermes_cli.gateway._iter_proc_cmdlines({1, 27479, 27481, 27636}))

hermes_cli.gateway._ld_library_path_line(False, None)

hermes_cli.gateway._ld_library_path_line(True, '/home/alice')

hermes_cli.gateway._ld_library_path_line(True, '/root')

hermes_cli.gateway._legacy_unit_search_paths()

hermes_cli.gateway._loginctl_enable_linger('root')

hermes_cli.gateway._make_exit_diag()

hermes_cli.gateway._named_profile_refused_under_multiplexer(True)

hermes_cli.gateway._named_profile_refused_under_multiplexer(False)

hermes_cli.gateway._native_service_homes()

hermes_cli.gateway._normalize_service_definition('old unit')

hermes_cli.gateway._normalize_service_definition('[Service]\nUser=nobody\nExecStart=/usr/bin/true')

hermes_cli.gateway._normalize_service_definition('[Service]\n  User = nobody\nExecStart=/usr/bin/true')

hermes_cli.gateway._normalize_service_definition('[Service]\nEnvironment="HERMES_HOME=/tmp/pytest-of-alice/pytest-42/popen-gw0/test_x/hermes_test"')

hermes_cli.gateway._parse_kv_pairs([])

hermes_cli.gateway._parse_launchd_pid_from_list_output('{\n\t"Label" = "ai.hermes.gateway";\n};')

hermes_cli.gateway._parse_launchd_pid_from_list_output('{\n\t"PID" = 5150;\n\t"Label" = "ai.hermes.gateway";\n};')

hermes_cli.gateway._parse_launchd_pid_from_list_output('{\n\t"PID" = 4242;\n\t"Label" = "ai.hermes.gateway";\n};')

hermes_cli.gateway._parse_launchd_pid_from_list_output('{\n    "Label" = "ai.hermes.gateway";\n    "OnDemand" = true;\n}')

hermes_cli.gateway._parse_launchd_pid_from_print_output('\tpid = -1\n')

hermes_cli.gateway._parse_launchd_pid_from_print_output('ai.hermes.gateway = {\n\tactive count = 1\n\tpath = /Users/u/Library/LaunchAgents/ai.hermes.gateway.plist\n\tstate = running\n\tpid = 59038\n\tprogram = /Users/u/.hermes/bin/hermes\n}\n')

hermes_cli.gateway._parse_launchd_pid_from_print_output('state = not running\n')

hermes_cli.gateway._parse_ps_line('')

hermes_cli.gateway._parse_ps_line('111 python -m hermes_cli.main gateway run')

hermes_cli.gateway._parse_ps_line('222 python -m hermes_cli.main gateway run')

hermes_cli.gateway._path_exists_safe(pathlib.Path('/run/user/0/bus'))

hermes_cli.gateway._path_exists_safe(pathlib.Path('/tmp/private-socket'))

hermes_cli.gateway._path_exists_safe(pathlib.Path('/tmp/missing-bus'))

hermes_cli.gateway._pm_managed_node_dirs(pathlib.Path('/home/alice/.hermes'))

hermes_cli.gateway._positive_pid(0)

hermes_cli.gateway._positive_pid(777)

hermes_cli.gateway._positive_pid('5150')

hermes_cli.gateway._positive_pid('4242')

hermes_cli.gateway._positive_pid('59038')

hermes_cli.gateway._positive_pid('0')

hermes_cli.gateway._preflight_user_systemd(auto_enable_linger=True)

hermes_cli.gateway._preflight_user_systemd(auto_enable_linger=False)

hermes_cli.gateway._prepare_service_launcher(system=False, run_as_user=None)

hermes_cli.gateway._prepare_service_launcher(system=True, run_as_user='hermes-test-svc')

hermes_cli.gateway._print_duplicate_credential_warnings()

hermes_cli.gateway._print_gateway_process_mismatch(hermes_cli.gateway.GatewayRuntimeSnapshot(manager='systemd (user)', service_installed=True, service_running=False, gateway_pids=(), service_scope='user'))

hermes_cli.gateway._print_gateway_process_mismatch(hermes_cli.gateway.GatewayRuntimeSnapshot(manager='systemd (system)', service_installed=True, service_running=False, gateway_pids=(), service_scope='system'))

hermes_cli.gateway._print_lines('To install as a service:', '  hermes gateway install', '  sudo hermes gateway install --system')

hermes_cli.gateway._print_lines('Service installation is not needed inside a Docker container.', 'The container runtime is your service manager — use Docker restart policies instead:', '', '  docker run --restart unless-stopped ...   # auto-restart on crash/reboot', '  docker restart <container>                # manual restart', '', 'To run the gateway: hermes gateway run')

hermes_cli.gateway._print_multiplex_standalone_reason()

hermes_cli.gateway._print_other_profiles_gateway_status()

hermes_cli.gateway._print_runtime_health()

hermes_cli.gateway._print_served_ingress_urls(None)

hermes_cli.gateway._print_service_not_installed(False)

hermes_cli.gateway._probe_systemd_service_running(True)

hermes_cli.gateway._probe_systemd_service_running(False)

hermes_cli.gateway._profile_arg(None, None)

hermes_cli.gateway._profile_arg('/home/alice/.hermes', pathlib.Path('/home/alice/.hermes'))

hermes_cli.gateway._profile_suffix()

hermes_cli.gateway._raise_user_systemd_unavailable('root', reason='loginctl enable-linger was denied: Interactive authentication required.', fix_hint='  sudo loginctl enable-linger root')

hermes_cli.gateway._read_gateway_runtime_status()

hermes_cli.gateway._read_systemd_unit_properties(True, ('ActiveState', 'SubState', 'Result', 'ExecMainStatus', 'MainPID'))

hermes_cli.gateway._read_systemd_unit_properties(False, ('ActiveState', 'SubState', 'Result', 'ExecMainStatus', 'MainPID'))

hermes_cli.gateway._recover_pending_systemd_restart(True, None)

hermes_cli.gateway._refuse_from_inside_gateway('stop', 'restart loops')

hermes_cli.gateway._refuse_from_inside_gateway('restart', 'restart loops')

hermes_cli.gateway._refuse_from_inside_gateway('uninstall', 'the gateway from terminating itself')

hermes_cli.gateway._refuse_from_inside_gateway('uninstall', 'the gateway from modifying its own service')

hermes_cli.gateway._remap_path_for_user('/root/cuda/lib', '/home/alice')

hermes_cli.gateway._remap_path_for_user('/opt/cuda/lib64', '/home/alice')

hermes_cli.gateway._remap_path_for_user('/home/user/ferrmes/test-kit/hermes', '/root')

hermes_cli.gateway._remap_path_for_user('/home/user/ferrmes/test-kit/venv/bin/python', '/root')

hermes_cli.gateway._remap_path_for_user('/home/user/ferrmes/test-kit/hermes', '/home/alice')

hermes_cli.gateway._remap_path_for_user('/home/user/ferrmes/test-kit/venv/bin/python', '/home/alice')

hermes_cli.gateway._require_root_for_system_service('start')

hermes_cli.gateway._require_service_installed('stop', True)

hermes_cli.gateway._require_service_installed('start', True)

hermes_cli.gateway._require_service_installed('start', False)

hermes_cli.gateway._require_service_installed('restart', True)

hermes_cli.gateway._restart_all(True, False)

hermes_cli.gateway._run_systemctl(['daemon-reload'], system=False, check=True, timeout=30)

hermes_cli.gateway._run_systemctl(['show-environment'], system=True, check=False, timeout=30, capture_output=True, text=True, encoding='utf-8', errors='replace')

hermes_cli.gateway._run_systemctl(['is-active', 'hermes-gateway-d22eef8a'], system=True, timeout=10, capture_output=True, text=True, encoding='utf-8', errors='replace')

hermes_cli.gateway._run_systemctl(['is-active', 'hermes-gateway-d22eef8a'], system=False, timeout=10, capture_output=True, text=True, encoding='utf-8', errors='replace')

hermes_cli.gateway._run_systemctl(['show', 'hermes-gateway-ae8aacca', '--no-pager', '--property', 'Environment'], system=True, timeout=10, capture_output=True, text=True, encoding='utf-8', errors='replace')

hermes_cli.gateway._run_systemctl(['show', 'hermes-dashboard.service', '--no-pager', '--property=Environment', '--property=EnvironmentFiles', '--property=UnsetEnvironment'], system=True, check=False, timeout=30, capture_output=True, text=True, encoding='utf-8', errors='replace')

hermes_cli.gateway._run_systemctl(['show', 'hermes-dashboard.service', '--no-pager', '--property=MainPID', '--property=ActiveState', '--property=UnitFileState', '--property=FragmentPath', '--property=ExecStart', '--property=ControlGroup', '--property=Environment', '--property=EnvironmentFiles', '--property=User'], system=True, check=False, timeout=30, capture_output=True, text=True, encoding='utf-8', errors='replace')

hermes_cli.gateway._running_under_s6()

hermes_cli.gateway._runtime_dir_is_ours('/run/user/0')

hermes_cli.gateway._runtime_dir_is_ours('/run/user/99')

hermes_cli.gateway._runtime_health_lines()

hermes_cli.gateway._runtime_state_pid(None)

hermes_cli.gateway._runtime_state_pid({'pid': 777, 'gateway_state': 'degraded'})

hermes_cli.gateway._runtime_state_pid({'pid': 777, 'gateway_state': 'startup_failed'})

hermes_cli.gateway._scan_gateway_pids(set([]), True, False)

hermes_cli.gateway._scan_gateway_pids(set([]), False, True)

hermes_cli.gateway._scan_gateway_pids(set([]), False, False)

hermes_cli.gateway._select_systemd_scope(True)

hermes_cli.gateway._select_systemd_scope(False)

hermes_cli.gateway._served_by_another_host_gateway(None)

hermes_cli.gateway._served_profile_needs_no_service()

hermes_cli.gateway._service_backend(windows=True)

hermes_cli.gateway._service_backend(windows=False)

hermes_cli.gateway._service_mgmt_blocked()

hermes_cli.gateway._service_scope_label(True)

hermes_cli.gateway._service_scope_label(False)

hermes_cli.gateway._stable_service_working_dir()

hermes_cli.gateway._status_host_kind()

hermes_cli.gateway._stop_installed_service(True)

hermes_cli.gateway._stop_installed_service(False)

hermes_cli.gateway._strip_optional_systemd_directives('old unit\n')

hermes_cli.gateway._strip_optional_systemd_directives('[Service]\nUser=nobody\nExecStart=/usr/bin/true\n')

hermes_cli.gateway._strip_optional_systemd_directives('[Service]\n  User = nobody\nExecStart=/usr/bin/true\n')

hermes_cli.gateway._strip_optional_systemd_directives('[Service]\nEnvironment="HERMES_HOME=/tmp/pytest-of-alice/pytest-42/popen-gw0/test_x/hermes_test"\n')

hermes_cli.gateway._sync_hermes_home_from_systemd_unit(True)

hermes_cli.gateway._sync_hermes_home_from_systemd_unit(False)

hermes_cli.gateway._system_scope_wizard_would_need_root(True)

hermes_cli.gateway._system_scope_wizard_would_need_root(False)

hermes_cli.gateway._system_service_identity(None)

hermes_cli.gateway._system_service_identity('root')

hermes_cli.gateway._system_service_identity('31415')

hermes_cli.gateway._system_service_identity('nobody')

hermes_cli.gateway._system_service_identity('hermes-test-invoker')

hermes_cli.gateway._systemctl_cmd(True)

hermes_cli.gateway._systemctl_cmd(False)

hermes_cli.gateway._systemctl_show(('Environment',), system=True)

hermes_cli.gateway._systemctl_show(('User', 'DynamicUser'), system=True)

hermes_cli.gateway._systemd_cli_bits(True)

hermes_cli.gateway._systemd_cli_bits(False)

hermes_cli.gateway._systemd_command(['/home/user/ferrmes/test-kit/venv/bin/python', '-I', '-c', "import os, sys, runpy; os.environ.pop('PYTHONHOME', None); os.environ.pop('PYTHONPATH', None); os.environ.pop('VIRTUAL_ENV', None); sys.path.insert(0, '/home/user/ferrmes/test-kit/hermes'); os.environ['HERMES_HOME'] = os.environ.get('HERMES_HOME') or '/home/alice/.hermes'; import hermes_bootstrap; runpy.run_module('gateway.cgroup_cleanup', run_name='__main__', alter_sys=True)"])

hermes_cli.gateway._systemd_command(['/home/alice/.hermes/hermes-agent/venv/bin/python', '-I', '-c', "import os, sys, runpy; os.environ.pop('PYTHONHOME', None); os.environ.pop('PYTHONPATH', None); os.environ.pop('VIRTUAL_ENV', None); sys.path.insert(0, '/home/alice/.hermes/hermes-agent'); os.environ['HERMES_HOME'] = os.environ.get('HERMES_HOME') or '/home/alice/.hermes'; import hermes_bootstrap; runpy.run_module('gateway.cgroup_cleanup', run_name='__main__', alter_sys=True)"])

hermes_cli.gateway._systemd_command(['/home/user/ferrmes/test-kit/venv/bin/python', '-I', '-c', "import os, sys, runpy; os.environ.pop('PYTHONHOME', None); os.environ.pop('PYTHONPATH', None); os.environ.pop('VIRTUAL_ENV', None); sys.path.insert(0, '/home/user/ferrmes/test-kit/hermes'); os.environ['HERMES_HOME'] = os.environ.get('HERMES_HOME') or '/home/alice/.hermes'; import hermes_bootstrap; runpy.run_module('gateway.systemd_stop_mark', run_name='__main__', alter_sys=True)"])

hermes_cli.gateway._systemd_command(['/home/user/ferrmes/test-kit/venv/bin/python', '-I', '-c', "import os, sys, runpy; os.environ.pop('PYTHONHOME', None); os.environ.pop('PYTHONPATH', None); os.environ.pop('VIRTUAL_ENV', None); sys.path.insert(0, '/home/user/ferrmes/test-kit/hermes'); os.environ['HERMES_HOME'] = os.environ.get('HERMES_HOME') or '/home/alice/.hermes'; import hermes_bootstrap; runpy.run_module('hermes_cli.main', run_name='__main__', alter_sys=True)", 'gateway', 'run'])

hermes_cli.gateway._systemd_command(['/home/alice/.hermes/hermes-agent/venv/bin/python', '-I', '-c', "import os, sys, runpy; os.environ.pop('PYTHONHOME', None); os.environ.pop('PYTHONPATH', None); os.environ.pop('VIRTUAL_ENV', None); sys.path.insert(0, '/home/alice/.hermes/hermes-agent'); os.environ['HERMES_HOME'] = os.environ.get('HERMES_HOME') or '/home/alice/.hermes'; import hermes_bootstrap; runpy.run_module('gateway.systemd_stop_mark', run_name='__main__', alter_sys=True)"])

hermes_cli.gateway._systemd_graceful_restart_action(False, 654)

hermes_cli.gateway._systemd_graceful_restart_action(True, 4242)

hermes_cli.gateway._systemd_main_pid(True)

hermes_cli.gateway._systemd_main_pid_from_props({})

hermes_cli.gateway._systemd_main_pid_from_props({'ActiveState': 'active', 'MainPID': '777'})

hermes_cli.gateway._systemd_main_pid_from_props({'ActiveState': 'failed', 'MainPID': '0'})

hermes_cli.gateway._systemd_main_pid_from_props({'ActiveState': 'inactive', 'MainPID': '0'})

hermes_cli.gateway._systemd_main_pid_from_props({'MainPID': '0', 'ActiveState': 'active', 'SubState': 'running'})

hermes_cli.gateway._systemd_reset_and_run('start', system=False, previous_pid=654)

hermes_cli.gateway._systemd_reset_and_run('restart', system=True, previous_pid=None)

hermes_cli.gateway._systemd_reset_and_run('restart', system=False, previous_pid=None)

hermes_cli.gateway._systemd_restart_wait_timeout(False)

hermes_cli.gateway._systemd_scope_preamble('start', True, require_installed=True, preflight_user=True)

hermes_cli.gateway._systemd_scope_preamble('stop', True, require_installed=True, preflight_user=False)

hermes_cli.gateway._systemd_scope_preamble('start', False, require_installed=True, preflight_user=True)

hermes_cli.gateway._systemd_scope_preamble('restart', True, require_installed=True, preflight_user=True)

hermes_cli.gateway._systemd_unit_belongs_to_current_home(True)

hermes_cli.gateway._systemd_unit_belongs_to_current_home(False)

hermes_cli.gateway._systemd_unit_installed()

hermes_cli.gateway._systemd_unit_is_active(True)

hermes_cli.gateway._systemd_unit_is_active(False)

hermes_cli.gateway._systemd_unit_is_start_limited({})

hermes_cli.gateway._systemd_unit_is_start_limited({'ActiveState': 'failed', 'MainPID': '0'})

hermes_cli.gateway._systemd_unit_is_start_limited({'MainPID': '0', 'ActiveState': 'active', 'SubState': 'running'})

hermes_cli.gateway._systemd_watchdog_seconds('/home/alice/.hermes', 1001)

hermes_cli.gateway._unit_environment_value(pathlib.Path('/etc/systemd/system/hermes-gateway.service'), 'HERMES_HOME')

hermes_cli.gateway._unit_environment_value(pathlib.Path('/etc/systemd/system/hermes-gateway.service'), 'HERMES_TUI_DIR')

hermes_cli.gateway._unit_environment_value(pathlib.Path('/etc/systemd/system/hermes-gateway-ops.service'), 'HERMES_HOME')

hermes_cli.gateway._unit_environment_value(pathlib.Path('/etc/systemd/system/hermes-gateway-coder.service'), 'HERMES_HOME')

hermes_cli.gateway._user_dbus_socket_path()

hermes_cli.gateway._user_runtime_dir()

hermes_cli.gateway._user_systemd_private_socket_path()

hermes_cli.gateway._user_systemd_socket_ready()

hermes_cli.gateway._wait_for_api_server_port_free(timeout=10.0)

hermes_cli.gateway._wait_for_gateway_exit(10.0, 5.0)

hermes_cli.gateway._wait_for_pid_exit(0, 30, on_progress=None)

hermes_cli.gateway._wait_for_pid_exit(4242, 0, on_progress=None)

hermes_cli.gateway._wait_for_pid_exit(4242, 30, on_progress=None)

hermes_cli.gateway._wait_for_systemd_service_restart(system=False, previous_pid=654, timeout=1.0, replacement_observed=[])

hermes_cli.gateway._wait_for_systemd_service_restart(system=False, previous_pid=654, timeout=1.0, replacement_observed=None)

hermes_cli.gateway._wait_for_systemd_service_restart(system=True, previous_pid=None, timeout=None, replacement_observed=None)

hermes_cli.gateway._wait_for_user_dbus_socket(0.1)

hermes_cli.gateway._wait_for_user_dbus_socket(1.0)

hermes_cli.gateway._windows_scheduled_task_state('hermes-gateway')

hermes_cli.gateway.find_gateway_pids(None, True)

hermes_cli.gateway.find_gateway_pids(None, False)

hermes_cli.gateway.find_profile_gateway_processes(None, strict=False)

hermes_cli.gateway.find_windows_gateway_services(psutil_module=None, profile_processes=None)

hermes_cli.gateway.gateway_command(types.SimpleNamespace(gateway_command='stop'))

hermes_cli.gateway.gateway_command(types.SimpleNamespace(gateway_command='install', force=False, system=False, run_as_user=None))

hermes_cli.gateway.gateway_command(types.SimpleNamespace(gateway_command='migrate-legacy', dry_run=False, yes=True))

hermes_cli.gateway.gateway_command(types.SimpleNamespace(gateway_command='install', force=False, system=True, run_as_user=None))

hermes_cli.gateway.gateway_command(types.SimpleNamespace(gateway_command='install', system=True, force=True, run_as_user='hermes-test-svc', start_now=True))

hermes_cli.gateway.generate_systemd_unit(True, '0')

hermes_cli.gateway.generate_systemd_unit(True, None)

hermes_cli.gateway.generate_systemd_unit(False, None)

hermes_cli.gateway.generate_systemd_unit(True, 'svc')

hermes_cli.gateway.generate_systemd_unit(True, '31415')

hermes_cli.gateway.generate_systemd_unit(True, ' root ')

hermes_cli.gateway.generate_systemd_unit(True, 'hermes-test-invoker')

hermes_cli.gateway.get_gateway_runtime_snapshot(True)

hermes_cli.gateway.get_gateway_runtime_snapshot(False)

hermes_cli.gateway.get_installed_systemd_scopes()

hermes_cli.gateway.get_launchd_plist_path()

hermes_cli.gateway.get_python_path()

hermes_cli.gateway.get_service_name()

hermes_cli.gateway.get_systemd_linger_status(None)

hermes_cli.gateway.get_systemd_unit_path(True)

hermes_cli.gateway.get_systemd_unit_path(False)

hermes_cli.gateway.has_conflicting_systemd_units()

hermes_cli.gateway.has_legacy_hermes_units()

hermes_cli.gateway.host_multiplexer_serving('w')

hermes_cli.gateway.host_multiplexer_serving('x')

hermes_cli.gateway.host_multiplexer_serving(None)

hermes_cli.gateway.host_multiplexer_serving('ops')

hermes_cli.gateway.install_linux_gateway_from_setup(False, True)

hermes_cli.gateway.is_linux()

hermes_cli.gateway.is_macos()

hermes_cli.gateway.is_windows()

hermes_cli.gateway.launch_detached_gateway_restart_by_cmdline(4242, ['/home/user/ferrmes/test-kit/venv/bin/python', '-m', 'hermes_cli.main', 'gateway', 'run', '--replace'], None, None)

hermes_cli.gateway.launch_detached_gateway_restart_by_cmdline(4242, ['/home/user/ferrmes/test-kit/venv/bin/python', '-m', 'hermes_cli.main', 'gateway', 'run', '--replace'], None, True)

hermes_cli.gateway.named_profile_served_by_running_multiplexer('w')

hermes_cli.gateway.named_profile_served_by_running_multiplexer('x')

hermes_cli.gateway.named_profile_served_by_running_multiplexer(None)

hermes_cli.gateway.named_profile_served_by_running_multiplexer('ops')

hermes_cli.gateway.print_legacy_unit_warning()

hermes_cli.gateway.print_systemd_scope_conflict_warning()

hermes_cli.gateway.probe_gateway_loop_liveness(654, stale_after=90.0, home=None, tick_timeout=1.0, tick_strikes=3, tick_gap_s=0.2)

hermes_cli.gateway.refresh_systemd_unit_if_needed(True)

hermes_cli.gateway.refresh_systemd_unit_if_needed(False)

hermes_cli.gateway.refuses_container_user_scope_install(True)

hermes_cli.gateway.refuses_container_user_scope_install(False)

hermes_cli.gateway.remove_legacy_hermes_units(False, False)

hermes_cli.gateway.supports_systemd_services()

hermes_cli.gateway.systemd_install(False, True, None, True, True, False)

hermes_cli.gateway.systemd_install(True, False, None, True, True, False)

hermes_cli.gateway.systemd_install(False, False, None, True, False, False)

hermes_cli.gateway.systemd_install(False, True, 'root', True, True, False)

hermes_cli.gateway.systemd_restart(True)

hermes_cli.gateway.systemd_restart(False)

hermes_cli.gateway.systemd_start(True)

hermes_cli.gateway.systemd_start(False)

hermes_cli.gateway.systemd_status(False, True, False)

hermes_cli.gateway.systemd_status(False, False, False)

hermes_cli.gateway.systemd_stop(True)

hermes_cli.gateway.systemd_unit_is_current(True)

hermes_cli.gateway.systemd_unit_is_current(False)

hermes_cli.gateway.user_systemd_unit_dir()

hermes_cli.gateway_client._bounded_error_data(None)

hermes_cli.gateway_client._bounded_error_data({'reason': 'unknown_method'})

hermes_cli.gateway_client._bounded_error_data({'reason': 'profile_mismatch'})

hermes_cli.gateway_client._bounded_error_data({'reason': 'runtime_draining'})

hermes_cli.gateway_client._bounded_error_data({'reason': 'profile_unavailable'})

hermes_cli.gateway_client._bounded_error_data({'type': 'ConfigBackendUnavailable', 'message_parts': ['backend down']})

hermes_cli.gateway_client._bounded_error_data({'type': 'ValueError', 'message_parts': ['profile name cannot be empty']})

hermes_cli.gateway_client._bounded_error_data({'type': 'ConfigBackendUnavailable', 'message_parts': ['unknown_method']})

hermes_cli.gateway_client._bounded_reason(None)

hermes_cli.gateway_client._bounded_reason('unknown_method')

hermes_cli.gateway_client._bounded_reason('invalid_params')

hermes_cli.gateway_client._bounded_reason('profile_mismatch')

hermes_cli.gateway_client._bounded_reason('runtime_draining')

hermes_cli.gateway_client._bounded_reason('profile_unavailable')

hermes_cli.gateway_client._bounded_reason('provider_reauth_required')

hermes_cli.gateway_client._bounded_reason('runtime_coordination_required')

hermes_cli.gateway_client.gateway_owner_keepalive('ws://[::1]:9119/api/ws')

hermes_cli.gateway_client.gateway_owner_keepalive('ws://192.168.1.20:9119/api/ws')

hermes_cli.gateway_client.gateway_owner_keepalive('ws://127.0.0.1:9119/api/ws')

hermes_cli.gateway_client.gateway_owner_keepalive('ws://127.8.0.1:9119/api/ws')

hermes_cli.gateway_client.gateway_owner_keepalive('ws://localhost:9119/api/ws')

hermes_cli.gateway_client.gateway_ws_target(types.SimpleNamespace(api_origin='http://127.0.0.1:9'), 't1')

hermes_cli.gateway_client.gateway_ws_target(types.SimpleNamespace(api_origin='https://owner.local'), 't2')

hermes_cli.gateway_client.gateway_ws_target(types.SimpleNamespace(api_origin='http://127.0.0.1:1234'), 'ticket')

hermes_cli.gateway_client.gateway_ws_target(types.SimpleNamespace(api_origin='http://127.0.0.1:46095', control_home=None), 'ticket')

hermes_cli.gateway_client.gateway_ws_target(types.SimpleNamespace(api_origin='http://127.0.0.1:42567', control_home=None), 'ticket')

hermes_cli.gateway_client.gateway_ws_target(types.SimpleNamespace(api_origin='http://127.0.0.1:45853', control_home=None), 'ticket-1')

hermes_cli.gateway_client.gateway_ws_target(types.SimpleNamespace(api_origin='http://127.0.0.1:39191', control_home=None), 'ticket-1')

hermes_cli.gateway_client.gateway_ws_target(types.SimpleNamespace(api_origin='http://127.0.0.1:39191', control_home=None), 'ticket-2')

list(hermes_cli.gateway_client.outside_restart_wait())

hermes_cli.gateway_client.rpc_error({'code': 4064, 'message': 'profile unavailable'})

hermes_cli.gateway_client.rpc_error({'code': 4001, 'message': 'provider_reauth_required'})

hermes_cli.gateway_client.rpc_error({'code': 5062, 'message': 'unknown_method', 'data': {'reason': 'unknown_method'}})

hermes_cli.gateway_client.rpc_error({'code': 5062, 'message': 'profile_mismatch', 'data': {'reason': 'profile_mismatch'}})

hermes_cli.gateway_client.rpc_error({'code': 5062, 'message': 'runtime_draining', 'data': {'reason': 'runtime_draining'}})

hermes_cli.gateway_client.rpc_error({'code': 4064, 'message': 'profile unavailable', 'data': {'reason': 'profile_unavailable'}})

hermes_cli.gateway_client.rpc_error({'code': 4001, 'message': 'runtime_coordination_required', 'data': {'reason': 'runtime_coordination_required', 'field': 'session_writer', 'detail': 'another session writer holds the Bot Chat; nothing was admitted yet', 'admitted': False}})

list(hermes_cli.gateway_lock_repair.holding(True))

list(hermes_cli.gateway_lock_repair.holding(False))

hermes_cli.gateway_migrate._credential_key_names('discord')

hermes_cli.gateway_migrate._credential_key_names('telegram')

hermes_cli.gateway_migrate._credential_key_names('pushlane')

hermes_cli.gateway_migrate._credential_probe(gateway.config.PlatformConfig(enabled=True, token='same-install-key', api_key=None, home_channel=None, reply_to_mode='first', gateway_restart_notification=True, typing_indicator=True, typing_status_text=None, channel_overrides={}, extra={}, disabled_by_relay=False, loaded_version=None))

hermes_cli.gateway_migrate._default_home()

hermes_cli.gateway_migrate._host_gateway_owner()

hermes_cli.gateway_migrate._host_supports_migration()

hermes_cli.gateway_migrate._manifest_not_yet_served(None, None)

hermes_cli.gateway_migrate._manifest_not_yet_served(None, ['default', 'coder', 'ops'])

hermes_cli.gateway_migrate._manifest_secondaries({'version': 1, 'flag_was': False, 'default': [], 'secondaries': [{'home': 'x'}]})

list(hermes_cli.gateway_migrate._multiplex_read_mode())

hermes_cli.gateway_migrate._print([])

hermes_cli.gateway_migrate._print(['  ✗ migration failed (ops stop failed)', '  ↩ Restoring one host gateway so this host is not left without one...'])

hermes_cli.gateway_migrate._print(['  ✗ migration failed (read-only config)', '  ↩ Restoring one host gateway so this host is not left without one...'])

hermes_cli.gateway_migrate._print(['  ✗ migration failed (coder uninstall failed)', '  ↩ Restoring one host gateway so this host is not left without one...'])

hermes_cli.gateway_migrate._profile_homes()

hermes_cli.gateway_migrate._recorded_run_as_user({'service': None})

hermes_cli.gateway_migrate._recorded_services({'service': None})

hermes_cli.gateway_migrate._remove_verb(('systemd', True))

hermes_cli.gateway_migrate._remove_verb(('systemd', False))

hermes_cli.gateway_migrate._remove_verb(('launchd', False))

hermes_cli.gateway_migrate._serves_profile_prefix('sms', discover=True)

hermes_cli.gateway_migrate._serves_profile_prefix('telegram', discover=True)

hermes_cli.gateway_migrate._serves_profile_prefix('line', discover=True)

hermes_cli.gateway_migrate._serves_profile_prefix('teams', discover=True)

hermes_cli.gateway_migrate._serves_profile_prefix('seamcb', discover=True)

hermes_cli.gateway_migrate._service_dict(('s6', False))

hermes_cli.gateway_migrate._service_dict(('systemd', True))

hermes_cli.gateway_migrate._service_dict(('systemd', False))

hermes_cli.gateway_migrate._service_dict(('launchd', False))

hermes_cli.gateway_migrate._service_from_dict(None)

hermes_cli.gateway_migrate._service_from_dict({'kind': 'systemd', 'system': True})

hermes_cli.gateway_migrate._service_from_dict({'kind': 'systemd', 'system': False})

hermes_cli.gateway_migrate._service_label(('s6', False))

hermes_cli.gateway_migrate._service_label(('systemd', True))

hermes_cli.gateway_migrate._service_label(('systemd', False))

hermes_cli.gateway_migrate._service_label(('launchd', False))

hermes_cli.gateway_migrate._windows_task_installed()

hermes_cli.gateway_migrate.build_migration_plan()

hermes_cli.gateway_migrate.cmd_migrate(types.SimpleNamespace(backends=True))

hermes_cli.gateway_migrate.cmd_migrate(types.SimpleNamespace(multiplex=True, dry_run=False, yes=True))

hermes_cli.gateway_migrate.cmd_migrate(types.SimpleNamespace(multiplex=True, dry_run=True, yes=True))

hermes_cli.gateway_migrate.cmd_migrate(types.SimpleNamespace(backends=True, json=True, dry_run=True, yes=False, multiplex=False))

hermes_cli.gateway_migrate.cmd_migrate(types.SimpleNamespace(backends=True, json=False, dry_run=True, yes=False, multiplex=False))

hermes_cli.gateway_migrate.duplicate_credential_findings()

hermes_cli.gateway_migrate.maybe_auto_migrate_after_update(restart_pending=True)

hermes_cli.gateway_migrate.maybe_auto_migrate_after_update(restart_pending=False)

hermes_cli.gateway_migrate.platform_serves_profile_prefix('sms', None)

hermes_cli.gateway_migrate.platform_serves_profile_prefix('telegram', None)

hermes_cli.gateway_migrate.platform_serves_profile_prefix('line', None)

hermes_cli.gateway_migrate.platform_serves_profile_prefix('teams', None)

hermes_cli.gateway_migrate.platform_serves_profile_prefix('webhook', None)

hermes_cli.gateway_migrate_guards._guard_unix_user(types.SimpleNamespace(default=types.SimpleNamespace(uid=27182, has_system_unit=True)), types.SimpleNamespace(name='secondary', uid=31415, has_system_unit=True))

hermes_cli.gateway_migrate_guards._guard_unix_user(types.SimpleNamespace(default=types.SimpleNamespace(uid=31415, has_system_unit=True)), types.SimpleNamespace(name='secondary', uid=31415, has_system_unit=True))

hermes_cli.gateway_migrate_guards._pid_uid(4101)

hermes_cli.gateway_migrate_guards._pid_uid(18515)

hermes_cli.gateway_migrate_guards._pid_uid(4102)

hermes_cli.gateway_migrate_guards._pid_uid(28268)

hermes_cli.gateway_migrate_guards.pid_is_other_users(111)

hermes_cli.gateway_migrate_guards.pid_is_other_users(222)

hermes_cli.gateway_migrate_guards.pid_is_other_users(16819)

hermes_cli.gateway_migrate_guards.pid_is_other_users(19404)

hermes_cli.gateway_migrate_guards.pid_is_other_users(424242)

hermes_cli.gateway_multiplex_mode._box(['⚠ This gateway is STANDALONE: it serves only its own profile.', 'Profiles NOT served (their bots stay silent): other_profile', 'Why: wedged reason', 'Fix: hermes gateway migrate --multiplex'])

hermes_cli.gateway_multiplex_mode._box(['⚠ This gateway is STANDALONE: it serves only its own profile.', 'Profiles NOT served (their bots stay silent): other_profile', 'Why: real standalone reason', 'Fix: hermes gateway migrate --multiplex'])

hermes_cli.gateway_multiplex_mode._box(['⚠ This gateway is STANDALONE: it serves only its own profile.', 'Profiles NOT served (their bots stay silent): alpha, beta', "Why: profile(s) 'alpha' still run their own gateway", 'Fix: hermes gateway migrate --multiplex'])

hermes_cli.gateway_multiplex_mode._box(['⚠ gateway.multiplex_profiles: false is retired and was rewritten to true;', 'one gateway per host serves every profile.', "A per-profile gateway is `gateway.standalone: true` in that profile's config", '(temporary shim) or `--force`.'])

hermes_cli.gateway_multiplex_mode._default_profile_home()

hermes_cli.gateway_multiplex_mode._standalone_launcher()

hermes_cli.gateway_multiplex_mode.default_gateway_multiplexes(None)

hermes_cli.gateway_multiplex_mode.implicit_multiplex_blocker()

hermes_cli.gateway_multiplex_mode.log_multiplex_decision(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='default', reason='a second profile was created'))

hermes_cli.gateway_multiplex_mode.log_multiplex_decision(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='default', reason='gateway.multiplex_profiles unset; default applies'))

hermes_cli.gateway_multiplex_mode.log_multiplex_decision(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='retired-opt-out', reason="gateway.multiplex_profiles: false is retired and was rewritten to true; one gateway per host serves every profile. A per-profile gateway is `gateway.standalone: true` in that profile's config (temporary shim) or `--force`."))

hermes_cli.gateway_multiplex_mode.persist_resolved_default(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='default', reason='a second profile was created'), None)

hermes_cli.gateway_multiplex_mode.persist_resolved_default(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='default', reason='gateway.multiplex_profiles unset; default applies'), None)

hermes_cli.gateway_multiplex_mode.persist_resolved_default(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='retired-opt-out', reason="gateway.multiplex_profiles: false is retired and was rewritten to true; one gateway per host serves every profile. A per-profile gateway is `gateway.standalone: true` in that profile's config (temporary shim) or `--force`."), None)

hermes_cli.gateway_multiplex_mode.publish_pending_multiplex_decision()

hermes_cli.gateway_multiplex_mode.record_multiplex_decision(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='default', reason='unset; default applies'))

hermes_cli.gateway_multiplex_mode.record_multiplex_decision(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='default', reason='a second profile was created'))

hermes_cli.gateway_multiplex_mode.record_multiplex_decision(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=False, source='guard', reason="profile(s) 'coder' still run their own gateway"))

hermes_cli.gateway_multiplex_mode.record_multiplex_decision(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='default', reason='gateway.multiplex_profiles unset; default applies'))

hermes_cli.gateway_multiplex_mode.recorded_standalone_reason(None)

hermes_cli.gateway_multiplex_mode.recorded_standalone_warning_lines()

hermes_cli.gateway_multiplex_mode.retired_opt_out_notice_lines()

hermes_cli.gateway_multiplex_mode.settled_explicit_flag(None)

hermes_cli.gateway_multiplex_mode.settled_explicit_flag(True)

hermes_cli.gateway_multiplex_mode.settled_explicit_flag(False)

hermes_cli.gateway_multiplex_mode.standalone_warning_lines(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=True, source='default', reason='unset'), None)

hermes_cli.gateway_multiplex_mode.standalone_warning_lines(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=False, source='guard', reason='wedged reason'), None)

hermes_cli.gateway_multiplex_mode.standalone_warning_lines(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=False, source='guard', reason='real standalone reason'), None)

hermes_cli.gateway_multiplex_mode.standalone_warning_lines(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=False, source='guard', reason="profile(s) 'alpha' still run their own gateway"), None)

hermes_cli.gateway_multiplex_mode.standalone_warning_lines(hermes_cli.gateway_multiplex_mode.MultiplexDecision(enabled=False, source='guard', reason='only one profile exists (nothing to multiplex)'), None)

hermes_cli.gateway_multiplex_mode.unserved_profiles()

hermes_cli.gateway_multiplex_served.live_default_gateway_pid()

hermes_cli.gateway_multiplex_served.notify_multiplexer_profiles_changed('kid', timeout=8.0)

hermes_cli.gateway_multiplex_served.notify_multiplexer_profiles_changed('work', timeout=8.0)

hermes_cli.gateway_multiplex_served.notify_multiplexer_profiles_changed('bot2', timeout=8.0)

hermes_cli.gateway_multiplex_served.notify_multiplexer_profiles_changed('twin', timeout=8.0)

hermes_cli.gateway_multiplex_served.recorded_served_profiles(None)

hermes_cli.gateway_multiplex_served.served_profile_ingress_urls(None)

hermes_cli.gateway_multiplex_served.served_profile_unserved_platforms('work')

hermes_cli.gateway_multiplex_served.served_profile_unserved_platforms('other')

hermes_cli.gateway_runtime._spawn_mode(True)

hermes_cli.gateway_runtime._spawn_mode(False)

hermes_cli.gateway_runtime.attachable(hermes_cli.gateway_runtime.GatewayDiscovery(state='ready', endpoint=None, reason_code=None, detail=None))

hermes_cli.gateway_runtime.attachable(types.SimpleNamespace(state='ready', endpoint=types.SimpleNamespace(api_origin='http://127.0.0.1:44139', profile_id='owned', instance_id='owner')))

hermes_cli.gateway_runtime.attachable(hermes_cli.gateway_runtime.GatewayDiscovery(state='absent', endpoint=None, reason_code=None, detail=None))

hermes_cli.gateway_runtime.attachable(hermes_cli.gateway_runtime.GatewayDiscovery(state='starting', endpoint=None, reason_code=None, detail=None))

hermes_cli.gateway_runtime.attachable(hermes_cli.gateway_runtime.GatewayDiscovery(state='inaccessible', endpoint=None, reason_code=None, detail=None))

hermes_cli.gateway_runtime.endpoint_payload(hermes_cli.gateway_runtime.GatewayEndpoint(profile_id='p', instance_id='owner', authority_epoch=1, runtime_protocol=1, api_origin='http://127.0.0.1:8765', supervisor='none', capabilities=frozenset(['session-authority-v1']), control_home=None, code_sha=None, sessions_only=False))

hermes_cli.gateway_runtime_attach.failure_message(hermes_cli.gateway_runtime.GatewayDiscovery(state='absent', endpoint=None, reason_code=None, detail=None))

hermes_cli.gateway_runtime_attach.failure_message(hermes_cli.gateway_runtime.GatewayDiscovery(state='starting', endpoint=None, reason_code=None, detail=None))

hermes_cli.gateway_runtime_attach.failure_message(hermes_cli.gateway_runtime.GatewayDiscovery(state='inaccessible', endpoint=None, reason_code=None, detail=None))

hermes_cli.gateway_runtime_attach.failure_message(hermes_cli.gateway_runtime.GatewayDiscovery(state='starting', endpoint=None, reason_code='deadline', detail=None))

hermes_cli.gateway_runtime_attach.failure_message(hermes_cli.gateway_runtime.GatewayDiscovery(state='draining', endpoint=None, reason_code='idle_exit', detail=None))

hermes_cli.gateway_runtime_attach.failure_message(hermes_cli.gateway_runtime.GatewayDiscovery(state='inaccessible', endpoint=None, reason_code='profile_mismatch', detail=None))

hermes_cli.gateway_runtime_attach.failure_message(hermes_cli.gateway_runtime.GatewayDiscovery(state='inaccessible', endpoint=None, reason_code='profile_parked', detail='duplicate Telegram token'))

hermes_cli.gateway_runtime_attach.failure_message(hermes_cli.gateway_runtime.GatewayDiscovery(state='inaccessible', endpoint=None, reason_code='ticket_unavailable', detail='ConnectionResetError'))

hermes_cli.gateway_runtime_attach.scrub_client_launch_env()

hermes_cli.gateway_runtime_attach.windows_service_session()

hermes_cli.gateway_runtime_discovery._identify_response(b'{"ok":true,"protocol":1,"id":1,"result":{"state":"ready"}}\n')

hermes_cli.gateway_runtime_discovery._identify_response(b'{"ok": true, "protocol": 1, "result": {"pid": 11}, "id": 1}\n')

hermes_cli.gateway_runtime_discovery._identify_response(b'{"protocol": 1, "id": 1, "ok": false, "error": "stale runtime instance"}\n')

hermes_cli.gateway_runtime_discovery._identify_response(b'{"ok": true, "protocol": 1, "result": {"runtime_protocol": 1, "state": "draining", "instance_id": "peer", "served_profiles": []}, "id": 1}\n')

hermes_cli.gateway_runtime_discovery._identify_response(b'{"ok": true, "protocol": 1, "result": {"ticket": "W-MIwcBETVbb7fDC4k1X7Shk0KZc9TDaCmDGVLu7oNY", "expires_in_seconds": 30, "instance_id": "i-main", "profile_id": "p-main", "runtime_protocol": 1}, "id": 1}\n')

hermes_cli.gateway_runtime_discovery._pointer_socket_path(pathlib.Path('/tmp/hgw-5m72leai/.hermes'))

hermes_cli.gateway_runtime_discovery._private_node(pathlib.Path('/tmp/hgw-5m72leai/.hermes'), kind='directory', home=True)

hermes_cli.gateway_runtime_discovery.connect_private(pathlib.Path('/tmp/hgw-5m72leai/.hermes'), 3)

hermes_cli.gateway_runtime_discovery.query_identify(pathlib.Path('/tmp/hgw-5m72leai/.hermes'), timeout=3)

hermes_cli.gateway_runtime_discovery.resolve_private_socket_path(pathlib.Path('/tmp/hgw-5m72leai/.hermes'))

hermes_cli.install_identity.get_install_id(cache=None)

hermes_cli.install_identity.get_install_id(cache={'value': None})

hermes_cli.install_identity.get_install_id(cache={'root': None, 'value': None})

hermes_cli.isolated_scope.isolated_launch_profile()

hermes_cli.isolated_scope.record_launch_scope(isolated=True, desktop_owned=True)

hermes_cli.isolated_scope.record_launch_scope(isolated=True, desktop_owned=False)

hermes_cli.isolated_scope.record_launch_scope(isolated=False, desktop_owned=False)

hermes_cli.lifecycle._observe('on_session_finalize', session_id='desk')

hermes_cli.lifecycle._observe('on_session_finalize', session_id='child')

hermes_cli.lifecycle._observe('on_session_finalize', session_id='shared')

hermes_cli.lifecycle._observe('on_session_start', session_id='session-1')

hermes_cli.lifecycle._plugin_hooks('on_session_finalize', session_id='desk')

hermes_cli.lifecycle._plugin_hooks('on_session_start', session_id='session-1')

hermes_cli.lifecycle._plugin_hooks('transform_terminal_output', command='true', output='', returncode=0, task_id='sandbox:acme/agent-a', env_type='recording_sandbox', tool_call_id='')

hermes_cli.lifecycle._plugin_hooks('transform_terminal_output', command='true', output='', returncode=0, task_id='sandbox:acme/agent-b', env_type='recording_sandbox', tool_call_id='')

hermes_cli.lifecycle._plugin_hooks('pre_tool_call', tool_name='todo', args={}, task_id='t1', session_id='', tool_call_id='', turn_id='', api_request_id='', middleware_trace=[], conversation_id='')

hermes_cli.lifecycle._plugin_hooks('pre_tool_call', tool_name='terminal', args={}, task_id='', session_id='', tool_call_id='', turn_id='', api_request_id='', middleware_trace=[], conversation_id='')

hermes_cli.lifecycle._plugin_hooks('pre_tool_call', tool_name='write_file', args={}, task_id='', session_id='', tool_call_id='', turn_id='', api_request_id='', middleware_trace=[], conversation_id='')

hermes_cli.lifecycle._plugin_hooks('transform_terminal_output', command='echo terminal-markc2d27bd77c4b', output='', returncode=0, task_id='sandbox:acme/agent-b', env_type='recording_sandbox', tool_call_id='')

hermes_cli.lifecycle.finalize_session(session_id='desk')

hermes_cli.lifecycle.finalize_session(session_id='child')

hermes_cli.lifecycle.finalize_session(session_id='shared')

hermes_cli.lifecycle.finalize_session(session_id='overlap')

hermes_cli.lifecycle.has_hook('post_llm_call')

hermes_cli.lifecycle.has_hook('on_tool_start')

hermes_cli.lifecycle.has_hook('post_tool_call')

hermes_cli.lifecycle.has_hook('on_session_open')

hermes_cli.lifecycle.hook_known_unused('on_session_open')

hermes_cli.lifecycle.invoke_hook('on_session_start', session_id='session-1')

hermes_cli.lifecycle.invoke_hook('on_session_start', session_id='overlap', platform='api_server')

hermes_cli.lifecycle.invoke_hook('transform_terminal_output', command='true', output='', returncode=0, task_id='sandbox:acme/agent-a', env_type='recording_sandbox', tool_call_id='')

hermes_cli.lifecycle.invoke_hook('pre_tool_call', tool_name='todo', args={}, task_id='t1', session_id='', tool_call_id='', turn_id='', api_request_id='', middleware_trace=[], conversation_id='')

hermes_cli.lifecycle.invoke_hook('pre_tool_call', tool_name='terminal', args={}, task_id='', session_id='', tool_call_id='', turn_id='', api_request_id='', middleware_trace=[], conversation_id='')

hermes_cli.lifecycle.invoke_hook('pre_tool_call', tool_name='write_file', args={}, task_id='', session_id='', tool_call_id='', turn_id='', api_request_id='', middleware_trace=[], conversation_id='')

hermes_cli.lifecycle.invoke_hook('transform_terminal_output', command='echo terminal-markd863ff251103', output='', returncode=0, task_id='sandbox:acme/agent-a', env_type='recording_sandbox', tool_call_id='')

hermes_cli.lifecycle.invoke_hook('pre_tool_call', tool_name='web_search', args={'query': 'x'}, task_id='', session_id='', tool_call_id='', turn_id='', api_request_id='', middleware_trace=[], conversation_id='')

hermes_cli.lifecycle.session_end_messages([])

hermes_cli.managed_scope._load_managed_file('.env', {}, hermes_cli.managed_scope._parse_managed_env, strict=False)

hermes_cli.managed_scope._load_managed_file('config.yaml', {}, hermes_cli.managed_scope._parse_managed_config, strict=True)

hermes_cli.managed_scope._load_managed_file('config.yaml', {}, hermes_cli.managed_scope._parse_managed_config, strict=False)

hermes_cli.managed_scope.default_managed_dir('linux')

hermes_cli.managed_scope.default_managed_dir('win32')

hermes_cli.managed_scope.default_managed_dir('darwin')

hermes_cli.process_identity._append_entry(hermes_cli.process_identity.LedgerEntry(pid=1883, create_time=1798118015.84, purpose='long-lived environment process', install='334e2b9a5221', spawner_pid=29832, spawner_create=1798117698.63, registered_at=1798118016.0676873, argv='cat', host='', port=None, profile='', hermes_home='', isolated=False, boot_start=994.84, spawner_boot=677.63, boot_id='870e46df-bbf5-4314-b1f7-e4d110e04d0e'))

hermes_cli.process_identity._append_entry(hermes_cli.process_identity.LedgerEntry(pid=1906, create_time=1798118016.07, purpose='long-lived environment process', install='334e2b9a5221', spawner_pid=29832, spawner_create=1798117698.63, registered_at=1798118016.2928395, argv='cat', host='', port=None, profile='', hermes_home='', isolated=False, boot_start=995.07, spawner_boot=677.63, boot_id='870e46df-bbf5-4314-b1f7-e4d110e04d0e'))

hermes_cli.process_identity._append_entry(hermes_cli.process_identity.LedgerEntry(pid=1943, create_time=1798118016.33, purpose='long-lived environment process', install='334e2b9a5221', spawner_pid=29832, spawner_create=1798117698.63, registered_at=1798118016.5516763, argv='cat', host='', port=None, profile='', hermes_home='', isolated=False, boot_start=995.33, spawner_boot=677.63, boot_id='870e46df-bbf5-4314-b1f7-e4d110e04d0e'))

hermes_cli.process_identity._append_entry(hermes_cli.process_identity.LedgerEntry(pid=1944, create_time=1798118016.34, purpose='long-lived environment process', install='334e2b9a5221', spawner_pid=29832, spawner_create=1798117698.63, registered_at=1798118016.5678444, argv='cat', host='', port=None, profile='', hermes_home='', isolated=False, boot_start=995.34, spawner_boot=677.63, boot_id='870e46df-bbf5-4314-b1f7-e4d110e04d0e'))

hermes_cli.process_identity._cancel_idle_release_locked()

hermes_cli.process_identity._desktop_spawner_identity()

hermes_cli.process_identity._entry_boot({'pid': 1, 'create_time': 1.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': 500, 'spawner_create': 5.0, 'registered_at': 0.0, 'argv': ''}, 'spawner_boot')

hermes_cli.process_identity._entry_boot({'pid': 1943, 'create_time': 1798118016.33, 'purpose': 'long-lived environment process', 'install': '334e2b9a5221', 'spawner_pid': 29832, 'spawner_create': 1798117698.63, 'registered_at': 1798118016.5516763, 'argv': 'cat', 'host': '', 'port': None, 'profile': '', 'hermes_home': '', 'isolated': False, 'boot_start': 995.33, 'spawner_boot': 677.63, 'boot_id': '870e46df-bbf5-4314-b1f7-e4d110e04d0e'}, 'boot_start')

hermes_cli.process_identity._entry_boot({'pid': 1, 'create_time': 1.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': 600, 'spawner_create': 6.0, 'registered_at': 0.0, 'argv': ''}, 'spawner_boot')

hermes_cli.process_identity._entry_boot({'pid': 555, 'create_time': 55.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': 700, 'spawner_create': 7.0, 'registered_at': 0.0, 'argv': ''}, 'boot_start')

hermes_cli.process_identity._entry_boot({'pid': 300, 'create_time': 1.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': None, 'spawner_create': None, 'registered_at': 0.0, 'argv': ''}, 'boot_start')

hermes_cli.process_identity._ledger_path()

hermes_cli.process_identity._live_boot_id()

hermes_cli.process_identity._new_entry(26700, 1798117670.85, 'serve', None, None, None)

hermes_cli.process_identity._new_entry(26700, 1798117670.85, 'gateway', None, None, None)

hermes_cli.process_identity._new_entry(999, 50.0, 'serve', pathlib.Path('/x/install'), None, None)

hermes_cli.process_identity._new_entry(999, 50.0, 'serve', pathlib.Path('/x/install'), 777, 123.0)

hermes_cli.process_identity._new_entry(14051, 1798118111.25, 'code-kernel', None, 6329, 1798118048.9)

hermes_cli.process_identity._new_entry(14069, 1798118111.33, 'code-kernel', None, 6329, 1798118048.9)

hermes_cli.process_identity._new_entry(25355, 1798117955.67, 'mcp-helper', None, 21054, 1798117912.44)

hermes_cli.process_identity._new_entry(25367, 1798117955.71, 'mcp-helper', None, 21054, 1798117912.44)

hermes_cli.process_identity._pid_alive_matches(300, 1.0, strict=False, boot=None)

hermes_cli.process_identity._pid_alive_matches(400, 2.0, strict=False, boot=None)

hermes_cli.process_identity._pid_alive_matches(600, 6.0, strict=False, boot=None)

hermes_cli.process_identity._pid_alive_matches(700, 7.0, strict=False, boot=None)

hermes_cli.process_identity._pid_alive_matches(200, 20.0, strict=False, boot=None)

hermes_cli.process_identity._process_create_time(100)

hermes_cli.process_identity._process_create_time(826)

hermes_cli.process_identity._process_create_time(2822)

hermes_cli.process_identity._process_create_time(1883)

hermes_cli.process_identity._process_create_time(1906)

hermes_cli.process_identity._process_create_time(1943)

hermes_cli.process_identity._process_create_time(1944)

hermes_cli.process_identity._process_create_time(2008)

hermes_cli.process_identity._reparented_orphan(555)

hermes_cli.process_identity._start_supervisor_locked()

hermes_cli.process_identity._update_supervised_pgids('register', [])

hermes_cli.process_identity._update_supervised_pgids('unregister', [])

hermes_cli.process_identity._update_supervised_pgids('register', [405])

hermes_cli.process_identity._update_supervised_pgids('register', [426])

hermes_cli.process_identity._verified_boot_start(999, 50.0)

hermes_cli.process_identity._verified_boot_start(6329, 1798118048.9)

hermes_cli.process_identity._verified_boot_start(826, 1798118279.38)

hermes_cli.process_identity._verified_boot_start(2822, 1798118022.03)

hermes_cli.process_identity._verified_boot_start(1883, 1798118015.84)

hermes_cli.process_identity._verified_boot_start(1906, 1798118016.07)

hermes_cli.process_identity._verified_boot_start(1943, 1798118016.33)

hermes_cli.process_identity._verified_boot_start(1944, 1798118016.34)

hermes_cli.process_identity.attach_self_to_kill_on_close_job()

hermes_cli.process_identity.build_spawn_tag('browser-harness-daemon', project_root=None)

hermes_cli.process_identity.build_spawn_tag('serve', project_root=pathlib.Path('/x/install'))

hermes_cli.process_identity.entry_still_running({'pid': 300, 'create_time': 1.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': None, 'spawner_create': None, 'registered_at': 0.0, 'argv': ''})

hermes_cli.process_identity.entry_still_running({'pid': 400, 'create_time': 2.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': None, 'spawner_create': None, 'registered_at': 0.0, 'argv': ''})

hermes_cli.process_identity.entry_still_running({'pid': 1943, 'create_time': 1798118016.33, 'purpose': 'long-lived environment process', 'install': '334e2b9a5221', 'spawner_pid': 29832, 'spawner_create': 1798117698.63, 'registered_at': 1798118016.5516763, 'argv': 'cat', 'host': '', 'port': None, 'profile': '', 'hermes_home': '', 'isolated': False, 'boot_start': 995.33, 'spawner_boot': 677.63, 'boot_id': '870e46df-bbf5-4314-b1f7-e4d110e04d0e'})

hermes_cli.process_identity.install_id(None)

hermes_cli.process_identity.install_id(pathlib.Path('/x/install'))

hermes_cli.process_identity.install_id(pathlib.Path('/opt/other'))

hermes_cli.process_identity.install_id(pathlib.Path('/opt/hermes'))

hermes_cli.process_identity.install_id(pathlib.Path('/opt/relocated-hermes'))

hermes_cli.process_identity.install_id(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

hermes_cli.process_identity.is_desktop_owned_backend(None)

hermes_cli.process_identity.is_desktop_owned_backend(['serve', '--isolated', '--host', '127.0.0.1', '--port', '0', '--ssh-session-token-file', '/home/u/.hermes/desktop-ssh/abc.token'])

hermes_cli.process_identity.is_desktop_owned_backend(['serve', '--host', '127.0.0.1', '--port', '0'])

hermes_cli.process_identity.is_owner_death_supervisor(['/home/user/ferrmes/test-kit/venv/bin/python', '-c', 'import time; time.sleep(300)'])

hermes_cli.process_identity.ledger_entries(project_root=None, all_installs=True, verified_only=True)

hermes_cli.process_identity.ledger_entries(project_root=pathlib.Path('/x/install'), all_installs=False, verified_only=False)

hermes_cli.process_identity.ledger_entries(project_root=None, all_installs=False, verified_only=False)

hermes_cli.process_identity.own_process_groups([])

hermes_cli.process_identity.own_process_groups([405])

hermes_cli.process_identity.own_process_groups([426])

hermes_cli.process_identity.own_process_groups([436])

hermes_cli.process_identity.parse_spawn_tag('')

hermes_cli.process_identity.parse_spawn_tag('v1:abcdef:serve:42:-')

hermes_cli.process_identity.parse_spawn_tag('v1:-:serve:777:123.000')

hermes_cli.process_identity.parse_spawn_tag('v1:-:serve:5100:1755689000.123')

hermes_cli.process_identity.parse_spawn_tag('v1:78a225b08a96:serve:999:1234.500')

hermes_cli.process_identity.parse_spawn_tag(None)

hermes_cli.process_identity.reap_orphaned_backend_owner(555, 55.0, kill_fn=None)

hermes_cli.process_identity.register_child(25355, 'mcp-helper', project_root=None)

hermes_cli.process_identity.register_child(25367, 'mcp-helper', project_root=None)

hermes_cli.process_identity.register_child(25629, 'mcp-helper', project_root=None)

hermes_cli.process_identity.register_child(14051, 'code-kernel', project_root=None)

hermes_cli.process_identity.register_self('gateway', project_root=None, detail=None)

hermes_cli.process_identity.register_self('serve', project_root=pathlib.Path('/x/install'), detail=None)

hermes_cli.process_identity.register_self('serve', project_root=None, detail={'host': '127.0.0.1', 'port': 9119, 'isolated': True})

hermes_cli.process_identity.register_self('serve', project_root=None, detail={'host': '100.94.65.93', 'port': 9119, 'profile': 'work'})

hermes_cli.process_identity.release_process_groups([])

hermes_cli.process_identity.release_process_groups([405])

hermes_cli.process_identity.release_process_groups([426])

hermes_cli.process_identity.release_process_groups([436])

hermes_cli.process_identity.serves_local_desktop_now()

hermes_cli.process_identity.spawn_env('browser-harness-daemon', project_root=None)

hermes_cli.process_identity.spawned_by_this_process(4242)

hermes_cli.process_identity.spawner_is_dead({'pid': 1, 'create_time': 1.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': 500, 'spawner_create': 5.0, 'registered_at': 0.0, 'argv': ''})

hermes_cli.process_identity.spawner_is_dead({'pid': 1, 'create_time': 1.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': 600, 'spawner_create': 6.0, 'registered_at': 0.0, 'argv': ''})

hermes_cli.process_identity.spawner_is_dead({'pid': 1, 'create_time': 1.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': None, 'spawner_create': None, 'registered_at': 0.0, 'argv': ''})

hermes_cli.process_identity.spawner_is_dead({'pid': 201, 'create_time': 2.1, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': 500, 'spawner_create': 5.0, 'registered_at': 0.0, 'argv': ''})

hermes_cli.process_identity.spawner_is_dead({'pid': 555, 'create_time': 55.0, 'purpose': 'serve', 'install': '78a225b08a96', 'spawner_pid': 500, 'spawner_create': 5.0, 'registered_at': 0.0, 'argv': ''})

hermes_cli.profile_channels._channel_config_paths({'discord': {'require_mention': False}, 'gateway': {'multiplex_profiles': True, 'profile_routes': [{'profile': 'x'}]}, 'model': {'default': 'gpt-5'}, 'platforms': {'telegram': {'enabled': True}}, 'telegram': {'reactions': True}}, ('telegram', 'discord'))

hermes_cli.profile_channels._channel_config_paths({'model': 'test'}, ['a2a', 'api_server', 'bluebubbles', 'buzz', 'dingtalk', 'discord', 'email', 'feishu', 'google_chat', 'homeassistant', 'irc', 'line', 'matrix', 'mattermost', 'msgraph_webhook', 'ntfy', 'photon', 'qqbot', 'raft', 'relay', 'signal', 'simplex', 'slack', 'sms', 'teams', 'telegram', 'webhook', 'wecom', 'wecom_callback', 'weixin', 'whatsapp', 'whatsapp_cloud', 'yuanbao'])

hermes_cli.profile_channels._channel_config_paths({'model': {'default': 'gpt-5', 'provider': 'openai'}, 'platforms': {'sms': {'enabled': False}}}, ['a2a', 'api_server', 'bluebubbles', 'buzz', 'dingtalk', 'discord', 'email', 'feishu', 'google_chat', 'homeassistant', 'irc', 'line', 'matrix', 'mattermost', 'msgraph_webhook', 'ntfy', 'photon', 'qqbot', 'raft', 'relay', 'signal', 'simplex', 'slack', 'sms', 'teams', 'telegram', 'webhook', 'wecom', 'wecom_callback', 'weixin', 'whatsapp', 'whatsapp_cloud', 'workchat', 'yuanbao'])

hermes_cli.profile_channels._channel_config_paths({'gateway': {'homeassistant': {'enabled': True, 'token': 'ha-short-token'}}, 'model': {'default': 'gpt-5', 'provider': 'openai'}}, ['a2a', 'api_server', 'bluebubbles', 'buzz', 'dingtalk', 'discord', 'email', 'feishu', 'google_chat', 'homeassistant', 'irc', 'line', 'matrix', 'mattermost', 'msgraph_webhook', 'ntfy', 'photon', 'qqbot', 'raft', 'relay', 'signal', 'simplex', 'slack', 'sms', 'teams', 'telegram', 'webhook', 'wecom', 'wecom_callback', 'weixin', 'whatsapp', 'whatsapp_cloud', 'workchat', 'yuanbao'])

hermes_cli.profile_channels._channel_config_paths({'model': 'cloned'}, ['a2a', 'api_server', 'bluebubbles', 'buzz', 'dingtalk', 'discord', 'email', 'feishu', 'google_chat', 'homeassistant', 'irc', 'line', 'matrix', 'mattermost', 'msgraph_webhook', 'ntfy', 'photon', 'qqbot', 'raft', 'relay', 'signal', 'simplex', 'slack', 'sms', 'teams', 'telegram', 'webhook', 'wecom', 'wecom_callback', 'weixin', 'whatsapp', 'whatsapp_cloud', 'yuanbao'])

hermes_cli.profile_channels._channel_config_paths({'memory': {'provider': '..'}}, ['a2a', 'api_server', 'bluebubbles', 'buzz', 'dingtalk', 'discord', 'email', 'feishu', 'google_chat', 'homeassistant', 'irc', 'line', 'matrix', 'mattermost', 'msgraph_webhook', 'ntfy', 'photon', 'qqbot', 'raft', 'relay', 'signal', 'simplex', 'slack', 'sms', 'teams', 'telegram', 'webhook', 'wecom', 'wecom_callback', 'weixin', 'whatsapp', 'whatsapp_cloud', 'yuanbao'])

hermes_cli.profile_channels._cred_row_envs(gateway.platform_env.EnvCred(platform=gateway.config.Platform.SLACK, creds=('SLACK_BOT_TOKEN',), token='SLACK_BOT_TOKEN', fixed=(), optional=(), optional_stripped=(), warn_missing=None, then=None, home=None, home_strip=False))

hermes_cli.profile_channels._cred_row_envs(gateway.platform_env.EnvCred(platform=gateway.config.Platform.DISCORD, creds=('DISCORD_BOT_TOKEN',), token='DISCORD_BOT_TOKEN', fixed=(), optional=(), optional_stripped=(), warn_missing=None, then=None, home=None, home_strip=False))

hermes_cli.profile_channels._cred_row_envs(gateway.platform_env.EnvCred(platform=gateway.config.Platform.TELEGRAM, creds=('TELEGRAM_BOT_TOKEN',), token='TELEGRAM_BOT_TOKEN', fixed=(), optional=(), optional_stripped=(), warn_missing=None, then=None, home=None, home_strip=False))

hermes_cli.profile_channels._cred_row_envs(gateway.platform_env.EnvCred(platform=gateway.config.Platform.SMS, creds=('TWILIO_ACCOUNT_SID',), token=None, fixed=(), optional=(), optional_stripped=(), warn_missing=None, then=hermes_plugins.platforms__sms.gateway_env._api_key, home=None, home_strip=False))

hermes_cli.profile_channels._cred_row_envs(gateway.platform_env.EnvCred(platform=gateway.config.Platform.MATTERMOST, creds=('MATTERMOST_TOKEN',), token='MATTERMOST_TOKEN', fixed=(('url', 'MATTERMOST_URL'),), optional=(), optional_stripped=(), warn_missing=('MATTERMOST_URL', 'MATTERMOST_TOKEN set but MATTERMOST_URL is missing'), then=None, home=None, home_strip=False))

hermes_cli.profile_channels._cred_row_envs(gateway.platform_env.EnvCred(platform=gateway.config.Platform.EMAIL, creds=('EMAIL_ADDRESS', 'EMAIL_PASSWORD', 'EMAIL_IMAP_HOST', 'EMAIL_SMTP_HOST'), token=None, fixed=(('address', 'EMAIL_ADDRESS'), ('imap_host', 'EMAIL_IMAP_HOST'), ('smtp_host', 'EMAIL_SMTP_HOST')), optional=(), optional_stripped=(), warn_missing=None, then=None, home=None, home_strip=False))

hermes_cli.profile_channels._cred_row_envs(gateway.platform_env.EnvCred(platform=gateway.config.Platform.SIGNAL, creds=('SIGNAL_HTTP_URL', 'SIGNAL_ACCOUNT'), token=None, fixed=(('http_url', 'SIGNAL_HTTP_URL'), ('account', 'SIGNAL_ACCOUNT'), ('ignore_stories', 'SIGNAL_IGNORE_STORIES', 'true', utils.env.is_truthy_value)), optional=(), optional_stripped=(), warn_missing=None, then=None, home=None, home_strip=False))

hermes_cli.profile_channels._cred_row_envs(gateway.platform_env.EnvCred(platform=gateway.config.Platform.MATRIX, creds=(('MATRIX_ACCESS_TOKEN', 'MATRIX_PASSWORD'),), token='MATRIX_ACCESS_TOKEN', fixed=(('homeserver', 'MATRIX_HOMESERVER'),), optional=(('user_id', 'MATRIX_USER_ID'), ('password', 'MATRIX_PASSWORD')), optional_stripped=(), warn_missing=('MATRIX_HOMESERVER', 'MATRIX_ACCESS_TOKEN/MATRIX_PASSWORD set but MATRIX_HOMESERVER is missing'), then=hermes_plugins.platforms__matrix.gateway_env._e2ee, home=None, home_strip=False))

hermes_cli.profile_channels._env_key_of_line('')

hermes_cli.profile_channels._env_key_of_line('KEY=val')

hermes_cli.profile_channels._env_key_of_line('SECRET=yes')

hermes_cli.profile_channels._env_key_of_line('EMAIL_PASSWORD=p')

hermes_cli.profile_channels._env_key_of_line('SHP_URL=http://x')

hermes_cli.profile_channels._env_key_of_line('MY_CUSTOM_THING=1')

hermes_cli.profile_channels._env_key_of_line('OPENAI_API_KEY=sk')

hermes_cli.profile_channels._env_key_of_line('EMAIL_ADDRESS=a@b')

hermes_cli.profile_channels._env_override_steps([])

hermes_cli.profile_channels._explicit_enabled({}, 'sms')

hermes_cli.profile_channels._explicit_enabled({'model': {'default': 'gpt-5', 'provider': 'openai'}, 'platforms': {'sms': {'enabled': False}}}, 'sms')

hermes_cli.profile_channels._explicit_enabled({'model': {'default': 'gpt-5', 'provider': 'openai'}, 'platforms': {'sharedplat': {'enabled': True}}, 'plugins': {'enabled': ['sharedplat']}}, 'sharedplat')

hermes_cli.profile_channels._explicit_enabled({}, 'email')

hermes_cli.profile_channels._explicit_enabled({}, 'homeassistant')

hermes_cli.profile_channels._left_core_platforms()

list(hermes_cli.profile_channels._plugin_scope(None))

hermes_cli.profile_channels._policy_env_keys(None)

hermes_cli.profile_channels._registry_entries()

hermes_cli.profile_channels._shared_adapters_active(None, {'sms': ('TWILIO_',), 'email': ('EMAIL_',), 'homeassistant': ('HASS_',)})

hermes_cli.profile_channels._shared_with_tools(None)

hermes_cli.profile_channels.config_env_table_keys(())

hermes_cli.profile_channels.config_env_table_keys([])

hermes_cli.profile_channels.credential_env_keys()

hermes_cli.profile_channels.declared_channel_env_keys(None)

hermes_cli.profile_channels.non_exclusive_platforms(None, ['pushlane'])

hermes_cli.profile_channels.platform_env_prefixes('a2a')

hermes_cli.profile_channels.platform_env_prefixes('irc')

hermes_cli.profile_channels.platform_env_prefixes('sms')

hermes_cli.profile_channels.platform_env_prefixes('buzz')

hermes_cli.profile_channels.platform_env_prefixes('line')

hermes_cli.profile_channels.platform_env_prefixes('ntfy')

hermes_cli.profile_channels.platform_env_prefixes('raft')

hermes_cli.profile_channels.platform_env_prefixes('email')

hermes_cli.profile_channels.platform_ids(None)

list(hermes_cli.profiles._argv_profile_selectors(['python', '-m', 'hermes_cli.main', '--profile', 'other', 'serve']))

list(hermes_cli.profiles._argv_profile_selectors(['/usr/bin/python3', '/Users/x/.local/bin/hermes-acp', '--profile', 'coder', 'serve']))

list(hermes_cli.profiles._argv_profile_selectors(['/usr/bin/python3', '/Users/x/.local/bin/hermes', '--profile', 'other', 'serve']))

hermes_cli.profiles._canon_valid('b')

hermes_cli.profiles._canon_valid('x')

hermes_cli.profiles._canon_valid('w2')

hermes_cli.profiles._canon_valid('w3')

hermes_cli.profiles._canon_valid('kid')

hermes_cli.profiles._canon_valid('old')

hermes_cli.profiles._canon_valid('new')

hermes_cli.profiles._canon_valid('src')

hermes_cli.profiles._clean_previous_names(None)

hermes_cli.profiles._clean_previous_names(['work'])

hermes_cli.profiles._clean_previous_names(['coder'])

hermes_cli.profiles._clean_previous_names(['first'])

hermes_cli.profiles._clean_previous_names(['worker'])

hermes_cli.profiles._clean_previous_names(['before'])

hermes_cli.profiles._clean_previous_names(['oldname'])

hermes_cli.profiles._clean_previous_names(['firstname'])

hermes_cli.profiles._existing_profile_dir('gone')

hermes_cli.profiles._existing_profile_dir('beta')

hermes_cli.profiles._existing_profile_dir('after')

hermes_cli.profiles._existing_profile_dir('coder')

hermes_cli.profiles._existing_profile_dir('alpha')

hermes_cli.profiles._existing_profile_dir('writer')

hermes_cli.profiles._existing_profile_dir('worker')

hermes_cli.profiles._existing_profile_dir('before')

hermes_cli.profiles._find_our_wrapper('w')

hermes_cli.profiles._find_our_wrapper('dev')

hermes_cli.profiles._find_our_wrapper('old')

hermes_cli.profiles._find_our_wrapper('work')

hermes_cli.profiles._find_our_wrapper('writer')

hermes_cli.profiles._find_our_wrapper('qiaobusi')

hermes_cli.profiles._find_our_wrapper('gone')

hermes_cli.profiles._fold(('.env',))

hermes_cli.profiles._fold(('cron',))

hermes_cli.profiles._fold(('logs',))

hermes_cli.profiles._fold(('home',))

hermes_cli.profiles._fold(('plans',))

hermes_cli.profiles._fold(('skins',))

hermes_cli.profiles._fold(('hooks',))

hermes_cli.profiles._fold(('cache',))

hermes_cli.profiles._get_active_profile_path()

hermes_cli.profiles._get_default_hermes_home()

hermes_cli.profiles._get_profiles_root()

hermes_cli.profiles._get_wrapper_dir()

hermes_cli.profiles._invalid_profile_name_error('..')

hermes_cli.profiles._invalid_profile_name_error('a/b')

hermes_cli.profiles._invalid_profile_name_error('../x')

hermes_cli.profiles._invalid_profile_name_error('a\\b')

hermes_cli.profiles._invalid_profile_name_error('UPPER')

hermes_cli.profiles._invalid_profile_name_error('../work')

hermes_cli.profiles._invalid_profile_name_error('.hidden')

hermes_cli.profiles._invalid_profile_name_error('bad name')

hermes_cli.profiles._is_hermes_argv(['sleep', '60'])

hermes_cli.profiles._is_hermes_argv(['python', '-m', 'hermes_cli.main', '--profile', 'coder', 'chat'])

hermes_cli.profiles._is_hermes_argv(['sleep', '100'])

hermes_cli.profiles._is_hermes_argv(['sleep', '110'])

hermes_cli.profiles._is_hermes_argv(['/usr/bin/python3', '/Users/x/some_script.py', '--profile', 'coder', 'serve'])

hermes_cli.profiles._is_wrapper_dir_in_path()

hermes_cli.profiles._iter_named_profile_dirs(incomplete_only=True)

hermes_cli.profiles._iter_named_profile_dirs(incomplete_only=False)

hermes_cli.profiles._live_default_multiplexer()

hermes_cli.profiles._maybe_register_gateway_service('w2')

hermes_cli.profiles._maybe_register_gateway_service('w3')

hermes_cli.profiles._maybe_register_gateway_service('kid')

hermes_cli.profiles._maybe_register_gateway_service('work')

hermes_cli.profiles._maybe_unregister_gateway_service('work')

hermes_cli.profiles._maybe_unregister_gateway_service('gone')

hermes_cli.profiles._maybe_unregister_gateway_service('beta')

hermes_cli.profiles._maybe_unregister_gateway_service('after')

hermes_cli.profiles._notify_multiplexer('kid')

hermes_cli.profiles._notify_multiplexer('work')

hermes_cli.profiles._notify_multiplexer('bot2')

hermes_cli.profiles._notify_multiplexer('twin')

hermes_cli.profiles._profile_exists_error('racer', None)

hermes_cli.profiles._purge_identity('gone')

hermes_cli.profiles._purge_identity('beta')

hermes_cli.profiles._purge_identity('after')

hermes_cli.profiles._purge_identity('coder')

hermes_cli.profiles._purge_identity('worker')

hermes_cli.profiles._refuse_rename_without_file_tooling('old')

hermes_cli.profiles._refuse_rename_without_file_tooling('work')

hermes_cli.profiles._refuse_rename_without_file_tooling('coder')

hermes_cli.profiles._refuse_rename_without_file_tooling('first')

hermes_cli.profiles._refuse_rename_without_file_tooling('worker')

hermes_cli.profiles._resolve_clone_source(None)

hermes_cli.profiles._resolve_clone_source('src')

hermes_cli.profiles._resolve_clone_source('empty')

hermes_cli.profiles._resolve_clone_source('source')

hermes_cli.profiles._resolve_clone_source('default')

hermes_cli.profiles._resolve_clone_source('original')

hermes_cli.profiles._retarget_active_profile('work', 'play', '✓ Active profile updated: play')

hermes_cli.profiles._retarget_active_profile('before', 'after', '✓ Active profile updated: after')

hermes_cli.profiles._retarget_active_profile('coder', 'hacker', '✓ Active profile updated: hacker')

hermes_cli.profiles._retarget_active_profile('gone', 'default', '✓ Active profile reset to default')

hermes_cli.profiles._s6_runtime_manager()

hermes_cli.profiles._served_by_running_multiplexer('w')

hermes_cli.profiles._served_by_running_multiplexer('x')

hermes_cli.profiles._served_by_running_multiplexer('ops')

hermes_cli.profiles._served_by_running_multiplexer('dev')

hermes_cli.profiles._standalone_truthy(None)

hermes_cli.profiles._standalone_truthy(True)

hermes_cli.profiles._standalone_truthy(False)

hermes_cli.profiles._standalone_truthy('off')

hermes_cli.profiles._standalone_truthy('invalid')

hermes_cli.profiles._suggest_profile_name('..')

hermes_cli.profiles._suggest_profile_name('a/b')

hermes_cli.profiles._suggest_profile_name('../x')

hermes_cli.profiles._suggest_profile_name('UPPER')

hermes_cli.profiles._suggest_profile_name('../work')

hermes_cli.profiles._suggest_profile_name('.hidden')

hermes_cli.profiles._suggest_profile_name('bad name')

hermes_cli.profiles._suggest_profile_name('-leading')

hermes_cli.profiles._wrapper_path('w')

hermes_cli.profiles._wrapper_path('dev')

hermes_cli.profiles._wrapper_path('old')

hermes_cli.profiles._wrapper_path('work')

hermes_cli.profiles._wrapper_path('gone')

hermes_cli.profiles._wrapper_path('beta')

hermes_cli.profiles._wrapper_path('after')

hermes_cli.profiles._wrapper_path('coder')

hermes_cli.profiles.backfill_profile_envs(True)

hermes_cli.profiles.build_alias_map()

hermes_cli.profiles.check_alias_collision('work')

hermes_cli.profiles.check_alias_collision('somemem')

hermes_cli.profiles.check_alias_collision('../../.bashrc')

hermes_cli.profiles.check_alias_collision('gone')

hermes_cli.profiles.check_alias_collision('writer')

hermes_cli.profiles.create_wrapper_script('dev', None)

hermes_cli.profiles.create_wrapper_script('w', 'work')

hermes_cli.profiles.create_wrapper_script('work', None)

hermes_cli.profiles.create_wrapper_script('gone', None)

hermes_cli.profiles.create_wrapper_script('mybot', None)

hermes_cli.profiles.create_wrapper_script('steve', None)

hermes_cli.profiles.create_wrapper_script('writer', None)

hermes_cli.profiles.create_wrapper_script('worker', None)

hermes_cli.profiles.current_profile_name('default')

hermes_cli.profiles.delete_profile('gone', True)

hermes_cli.profiles.delete_profile('after', True)

hermes_cli.profiles.delete_profile('coder', True)

hermes_cli.profiles.delete_profile('worker', True)

hermes_cli.profiles.delete_profile('before', True)

hermes_cli.profiles.find_alias_for_profile('steve')

hermes_cli.profiles.format_profile_label('milo', '')

hermes_cli.profiles.format_profile_label('worker', '')

hermes_cli.profiles.format_profile_label('default', '')

hermes_cli.profiles.get_active_profile(None)

hermes_cli.profiles.get_active_profile(pathlib.Path('/tmp/hko.ywimp_9f/home'))

hermes_cli.profiles.get_active_profile_name()

hermes_cli.profiles.get_profile_dir('x')

hermes_cli.profiles.get_profile_dir('y')

hermes_cli.profiles.get_profile_dir('w2')

hermes_cli.profiles.get_profile_dir('w3')

hermes_cli.profiles.get_profile_dir('..')

hermes_cli.profiles.get_profile_dir('sat')

hermes_cli.profiles.get_profile_dir('kid')

hermes_cli.profiles.get_profile_dir('ops')

hermes_cli.profiles.list_profile_names()

hermes_cli.profiles.list_profiles(lazy_skill_count=True)

hermes_cli.profiles.list_profiles(lazy_skill_count=False)

hermes_cli.profiles.normalize_profile_name('b')

hermes_cli.profiles.normalize_profile_name('x')

hermes_cli.profiles.normalize_profile_name('y')

hermes_cli.profiles.normalize_profile_name('w')

hermes_cli.profiles.normalize_profile_name('0')

hermes_cli.profiles.normalize_profile_name('qa')

hermes_cli.profiles.normalize_profile_name('w2')

hermes_cli.profiles.normalize_profile_name('w3')

hermes_cli.profiles.profile_exists('..')

hermes_cli.profiles.profile_exists('ops')

hermes_cli.profiles.profile_exists('a/b')

hermes_cli.profiles.profile_exists('gone')

hermes_cli.profiles.profile_exists('beta')

hermes_cli.profiles.profile_path_contains_private_store(('config.yaml',))

hermes_cli.profiles.profile_path_contains_private_store(('distribution.yaml',))

hermes_cli.profiles.profile_path_is_private(('.env',))

hermes_cli.profiles.profile_path_is_private(('cron',))

hermes_cli.profiles.profile_path_is_private(('home',))

hermes_cli.profiles.profile_path_is_private(('backups',))

hermes_cli.profiles.profile_path_is_private(('pairing',))

hermes_cli.profiles.profile_root_for_env_home('/tmp/hko.ywimp_9f/home', pathlib.Path('/tmp/hko.ywimp_9f/.hermes'))

hermes_cli.profiles.profiles_to_serve(True, include_standalone=True, include_parked=True, include_run_elsewhere=True)

hermes_cli.profiles.profiles_to_serve(True, include_standalone=False, include_parked=True, include_run_elsewhere=True)

hermes_cli.profiles.profiles_to_serve(True, include_standalone=True, include_parked=True, include_run_elsewhere=False)

hermes_cli.profiles.profiles_to_serve(True, include_standalone=False, include_parked=False, include_run_elsewhere=True)

hermes_cli.profiles.profiles_to_serve(False, include_standalone=False, include_parked=False, include_run_elsewhere=False)

hermes_cli.profiles.profiles_to_serve(True, include_standalone=False, include_parked=True, include_run_elsewhere=False)

hermes_cli.profiles.rename_profile('work', 'play')

hermes_cli.profiles.rename_profile('before', 'after')

hermes_cli.profiles.rename_profile('coder', 'hacker')

hermes_cli.profiles.rename_profile('first', 'original')

hermes_cli.profiles.rename_profile('oldname', 'newname')

hermes_cli.profiles.rename_profile('ssi_health', 'heimdall')

hermes_cli.profiles.rename_profile('firstname', 'secondname')

hermes_cli.profiles.rename_profile('secondname', 'thirdname')

hermes_cli.profiles.resolve_profile_env('b')

hermes_cli.profiles.resolve_profile_env('x')

hermes_cli.profiles.resolve_profile_env('ops')

hermes_cli.profiles.resolve_profile_env('beta')

hermes_cli.profiles.resolve_profile_env('coder')

hermes_cli.profiles.resolve_profile_env('legacy')

hermes_cli.profiles.resolve_profile_env('worker')

hermes_cli.profiles.resolve_profile_env('default')

hermes_cli.profiles.validate_alias_name('w')

hermes_cli.profiles.validate_alias_name('../../.bashrc')

hermes_cli.profiles.validate_alias_name('dev')

hermes_cli.profiles.validate_alias_name('work')

hermes_cli.profiles.validate_alias_name('gone')

hermes_cli.profiles.validate_profile_name('b')

hermes_cli.profiles.validate_profile_name('../work')

hermes_cli.profiles.validate_profile_name('Bad Name')

hermes_cli.profiles.validate_profile_name('x')

hermes_cli.profiles.validate_profile_name('w2')

hermes_cli.profiles_run_elsewhere._entry_in(hermes_cli.profiles_run_elsewhere._MarkerFolder(names=frozenset([]), error=None), pathlib.Path('/profiles_run_elsewhere'), 'work')

hermes_cli.profiles_run_elsewhere._entry_in(hermes_cli.profiles_run_elsewhere._MarkerFolder(names=frozenset([]), error=None), pathlib.Path('ops/profiles_run_elsewhere'), 'default')

hermes_cli.profiles_run_elsewhere._entry_in(hermes_cli.profiles_run_elsewhere._MarkerFolder(names=frozenset([]), error=None), pathlib.Path('dev/profiles_run_elsewhere'), 'default')

hermes_cli.profiles_run_elsewhere._entry_in(hermes_cli.profiles_run_elsewhere._MarkerFolder(names=frozenset([]), error=None), pathlib.Path('default/profiles_run_elsewhere'), 'default')

hermes_cli.profiles_run_elsewhere._home_readings(pathlib.Path('ops'))

hermes_cli.profiles_run_elsewhere._home_readings(pathlib.Path('dev'))

hermes_cli.profiles_run_elsewhere._home_readings(pathlib.Path('default'))

hermes_cli.profiles_run_elsewhere._home_readings(pathlib.Path('/srv/hermes'))

hermes_cli.profiles_run_elsewhere._home_readings(pathlib.Path('/other/home'))

hermes_cli.profiles_run_elsewhere._home_readings(pathlib.Path('/root/.hermes'))

hermes_cli.profiles_run_elsewhere._home_readings(pathlib.Path('/profiles/work'))

hermes_cli.profiles_run_elsewhere._home_readings(pathlib.Path('/home/user/.hermes'))

hermes_cli.profiles_run_elsewhere._home_target('dev')

hermes_cli.profiles_run_elsewhere._home_target('default')

hermes_cli.profiles_run_elsewhere._is_directory((7, 0))

hermes_cli.profiles_run_elsewhere._is_directory((65024, 927355))

hermes_cli.profiles_run_elsewhere._is_directory((FileNotFoundError, 2))

hermes_cli.profiles_run_elsewhere._is_directory((65024, 927350))

hermes_cli.profiles_run_elsewhere._is_directory((65024, 927369))

hermes_cli.profiles_run_elsewhere._is_profile_id('b')

hermes_cli.profiles_run_elsewhere._is_profile_id('../evil')

hermes_cli.profiles_run_elsewhere._is_profile_id('e')

hermes_cli.profiles_run_elsewhere._is_profile_id('f')

hermes_cli.profiles_run_elsewhere._is_profile_id('p')

hermes_cli.profiles_run_elsewhere._marker_over('/profiles/work', [('work', pathlib.Path('/'))], None)

hermes_cli.profiles_run_elsewhere._marker_over('/srv/hermes', [('default', pathlib.Path('/srv/hermes'))], None)

hermes_cli.profiles_run_elsewhere._marker_over('/other/home', [('default', pathlib.Path('/other/home'))], None)

hermes_cli.profiles_run_elsewhere._marker_over('/root/.hermes', [('default', pathlib.Path('/root/.hermes'))], None)

hermes_cli.profiles_run_elsewhere._marker_stamp((('default/profiles_run_elsewhere', 'default/profiles_run_elsewhere/default.json'), ('/home/user/ferrmes/test-kit/hermes/default/profiles_run_elsewhere', '/home/user/ferrmes/test-kit/hermes/default/profiles_run_elsewhere/default.json')), ())

hermes_cli.profiles_run_elsewhere._read_folder(pathlib.Path('/profiles_run_elsewhere'))

hermes_cli.profiles_run_elsewhere._read_folder(pathlib.Path('ops/profiles_run_elsewhere'))

hermes_cli.profiles_run_elsewhere._read_folder(pathlib.Path('dev/profiles_run_elsewhere'))

hermes_cli.profiles_run_elsewhere._read_folder(pathlib.Path('default/profiles_run_elsewhere'))

hermes_cli.profiles_run_elsewhere._require_plugin('other')

hermes_cli.profiles_run_elsewhere._require_plugin('sandbox-plugin')

hermes_cli.profiles_run_elsewhere._require_plugin('elsewhere-plugin')

hermes_cli.profiles_run_elsewhere._require_plugin('plugin-that-is-gone')

hermes_cli.profiles_run_elsewhere._require_profile('qa')

hermes_cli.profiles_run_elsewhere._require_profile('Ops')

hermes_cli.profiles_run_elsewhere._require_profile('dev')

hermes_cli.profiles_run_elsewhere._require_profile('p007')

hermes_cli.profiles_run_elsewhere._require_profile('gone')

hermes_cli.profiles_run_elsewhere._require_profile('work')

hermes_cli.profiles_run_elsewhere._require_profile('ops2')

hermes_cli.profiles_run_elsewhere._require_profile('linked')

hermes_cli.profiles_run_elsewhere.mark_profile_run_elsewhere('ops', None, root=None)

hermes_cli.profiles_run_elsewhere.mark_profile_run_elsewhere('ops', 'other', root=None)

hermes_cli.profiles_run_elsewhere.mark_profile_run_elsewhere('qa', 'sandbox-plugin', root=None)

hermes_cli.profiles_run_elsewhere.mark_profile_run_elsewhere('Ops', 'sandbox-plugin', root=None)

hermes_cli.profiles_run_elsewhere.mark_profile_run_elsewhere('ops', 'sandbox-plugin', root=None)

hermes_cli.profiles_run_elsewhere.mark_profile_run_elsewhere('dev', 'sandbox-plugin', root=None)

hermes_cli.profiles_run_elsewhere.mark_profile_run_elsewhere('p007', 'sandbox-plugin', root=None)

hermes_cli.profiles_run_elsewhere.mark_profile_run_elsewhere('gone', 'sandbox-plugin', root=None)

hermes_cli.reasoning_persistent.filter_persistent(('high', 'persistent'), None, None, None, None)

hermes_cli.reasoning_persistent.filter_persistent(('high', 'persistent'), 'openai-codex', 'gpt-6.3-astra', None, None)

hermes_cli.reasoning_persistent.filter_persistent(('minimal', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra', 'persistent'), None, None, None, None)

hermes_cli.reasoning_persistent.filter_persistent(('minimal', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra', 'persistent'), 'openai-codex', 'gpt-6.3-astra', '', '')

hermes_cli.reasoning_persistent.filter_persistent(('high', 'persistent'), 'openai-codex', 'gpt-6.2', None, None)

hermes_cli.reasoning_persistent.filter_persistent(('high', 'persistent'), 'anthropic', 'claude-opus-5-5', None, None)

hermes_cli.reasoning_persistent.is_persistent('high')

hermes_cli.reasoning_persistent.is_persistent('persistent')

hermes_cli.reasoning_persistent.persistent_available(None, None, None, None)

hermes_cli.reasoning_persistent.persistent_available('openai-codex', 'gpt-6.3-astra', '', '')

hermes_cli.reasoning_persistent.persistent_available('openai-codex', 'gpt-6.2', None, None)

hermes_cli.reasoning_persistent.persistent_available('anthropic', 'claude-opus-5-5', '', '')

hermes_cli.reasoning_persistent.persistent_available('anthropic', 'claude-opus-5-5', None, None)

hermes_cli.reasoning_persistent.persistent_rejection('persistent', None, None, None, None)

hermes_cli.reasoning_persistent.persistent_rejection('high', 'anthropic', 'claude-opus-5-5', None, None)

hermes_cli.reasoning_persistent.persistent_rejection('persistent', 'openai-codex', 'gpt-6.2', None, None)

hermes_cli.reasoning_persistent.persistent_rejection('persistent', 'anthropic', 'claude-opus-5-5', None, None)

hermes_cli.reasoning_persistent.persistent_rejection('persistent', 'openai-codex', 'gpt-6.3-astra', None, 'chat_completions')

hermes_cli.reasoning_persistent.persistent_rejection('persistent', 'openrouter', 'openai/gpt-6.3-astra', 'https://openrouter.ai/api/v1', None)

hermes_cli.reasoning_persistent.persistent_rejection('persistent', 'openai-codex', 'gpt-6.3-astra', None, None)

hermes_cli.resource_limits._runtime_int({}, 'disk_reserve_mb', 16)

hermes_cli.resource_limits._runtime_int({}, 'nofile_soft_limit', 4096)

hermes_cli.resource_limits._runtime_int({'runtime': {'disk_reserve_mb': 1}}, 'disk_reserve_mb', 16)

hermes_cli.resource_limits._runtime_int({'runtime': {'disk_reserve_mb': 0}}, 'disk_reserve_mb', 16)

hermes_cli.resource_limits._runtime_int({'runtime': {'nofile_soft_limit': 2048}}, 'nofile_soft_limit', 4096)

hermes_cli.resource_limits._runtime_int(None, 'nofile_soft_limit', 4096)

hermes_cli.resource_limits.apply_nofile_soft_limit({})

hermes_cli.resource_limits.apply_nofile_soft_limit(None)

hermes_cli.resource_limits.apply_nofile_soft_limit({'runtime': {'nofile_soft_limit': 0}})

hermes_cli.resource_limits.apply_nofile_soft_limit({'runtime': {'nofile_soft_limit': -1}})

hermes_cli.resource_limits.apply_nofile_soft_limit({'runtime': {'nofile_soft_limit': 4096}})

hermes_cli.resource_limits.configured_disk_reserve_mb()

hermes_cli.resource_limits.configured_nofile_soft_limit({})

hermes_cli.resource_limits.configured_nofile_soft_limit({'runtime': {'nofile_soft_limit': 0}})

hermes_cli.resource_limits.configured_nofile_soft_limit({'runtime': {'nofile_soft_limit': 2048}})

hermes_cli.resource_limits.configured_nofile_soft_limit(None)

hermes_cli.resource_limits.configured_nofile_soft_limit({'runtime': {'nofile_soft_limit': 4096}})

hermes_cli.resource_limits.glibc_malloc()

hermes_cli.runtime_readiness.check_runtime_readiness(None, strict_profile_scope=False, resolve=None)

hermes_cli.runtime_readiness.missing_credentials_suffix('zai')

hermes_cli.runtime_readiness.missing_credentials_suffix('fake-hinted')

hermes_cli.runtime_readiness.runtime_has_credentials({'provider': 'openrouter', 'api_key': '', 'source': 'pool'})

hermes_cli.runtime_readiness.runtime_has_credentials({'provider': 'nous', 'base_url': 'https://welcome-api.nousresearch.com/v1', 'api_key': 'no-key-required', 'model': 'nous/welcome'})

hermes_cli.runtime_readiness.runtime_has_credentials({'provider': 'fake-hinted', 'api_key': '', 'source': 'none'})

hermes_cli.runtime_readiness.runtime_has_credentials({'provider': 'nous', 'base_url': 'https://inference-api.nousresearch.com/v1', 'api_key': 'no-key-required', 'model': 'nous/welcome'})

hermes_cli.runtime_readiness.runtime_has_credentials({'provider': 'custom', 'base_url': 'https://welcome-api.nousresearch.com/v1', 'api_key': 'no-key-required', 'model': 'nous/welcome'})

hermes_cli.secret_snapshot._expand_winning_templates(pathlib.Path('default'), {}, {}, layers={hermes_cli.secret_snapshot.Layer.LAUNCH_ENV: {}, hermes_cli.secret_snapshot.Layer.ALLOW_ALL_BRIDGE: {}, hermes_cli.secret_snapshot.Layer.SOURCE_FILL: {}, hermes_cli.secret_snapshot.Layer.PROFILE_DOTENV: {}, hermes_cli.secret_snapshot.Layer.SECRET_SOURCES: {}, hermes_cli.secret_snapshot.Layer.MANAGED_DOTENV: {}}, process_home=None, template_env=None)

hermes_cli.security_advisories._banner_cache_path()

hermes_cli.security_advisories._installed_version('mistralai')

hermes_cli.security_advisories._read_banner_cache()

hermes_cli.security_advisories._write_banner_cache({'test-advisory-2026-99': 1798117745.6934645})

hermes_cli.security_advisories._write_banner_cache({'test-advisory-2026-99': 1798117745.7015452})

hermes_cli.security_advisories._write_banner_cache({'test-advisory-2026-99': 1798117745.7022178})

hermes_cli.security_advisories.ack_advisory('test-advisory-2026-99')

hermes_cli.security_advisories.detect_compromised([hermes_cli.security_advisories.Advisory(id='wildcard', title='Whole namespace owned', summary='x', url='x', compromised=(('evil-namespace', frozenset([])),), remediation=('uninstall it',), published='', severity='high')])

hermes_cli.security_advisories.detect_compromised([hermes_cli.security_advisories.Advisory(id='test-advisory-2026-99', title='Test advisory', summary='Pretend this package has been compromised.', url='https://example.com/advisory', compromised=(('fake-malicious-pkg', frozenset(['6.6.6'])),), remediation=('pip uninstall -y fake-malicious-pkg', 'Rotate any credentials that may have been exposed.'), published='2026-01-01', severity='critical')])

hermes_cli.security_advisories.filter_unacked([])

hermes_cli.security_advisories.filter_unacked([hermes_cli.security_advisories.AdvisoryHit(advisory=hermes_cli.security_advisories.Advisory(id='test-advisory-2026-99', title='Test advisory', summary='Pretend this package has been compromised.', url='https://example.com/advisory', compromised=(('fake-malicious-pkg', frozenset(['6.6.6'])),), remediation=('pip uninstall -y fake-malicious-pkg', 'Rotate any credentials that may have been exposed.'), published='2026-01-01', severity='critical'), package='fake-malicious-pkg', installed_version='6.6.6')])

hermes_cli.security_advisories.full_remediation_text(hermes_cli.security_advisories.AdvisoryHit(advisory=hermes_cli.security_advisories.Advisory(id='test-advisory-2026-99', title='Test advisory', summary='Pretend this package has been compromised.', url='https://example.com/advisory', compromised=(('fake-malicious-pkg', frozenset(['6.6.6'])),), remediation=('pip uninstall -y fake-malicious-pkg', 'Rotate any credentials that may have been exposed.'), published='2026-01-01', severity='critical'), package='fake-malicious-pkg', installed_version='6.6.6'))

hermes_cli.security_advisories.gateway_log_message([])

hermes_cli.security_advisories.get_acked_ids()

hermes_cli.security_advisories.hits_due_for_banner([hermes_cli.security_advisories.AdvisoryHit(advisory=hermes_cli.security_advisories.Advisory(id='test-advisory-2026-99', title='Test advisory', summary='Pretend this package has been compromised.', url='https://example.com/advisory', compromised=(('fake-malicious-pkg', frozenset(['6.6.6'])),), remediation=('pip uninstall -y fake-malicious-pkg', 'Rotate any credentials that may have been exposed.'), published='2026-01-01', severity='critical'), package='fake-malicious-pkg', installed_version='6.6.6')], repeat_hours=24)

hermes_cli.security_audit_startup._in_container()

hermes_cli.security_audit_startup._is_root()

hermes_cli.security_audit_startup._iter_sshd_config_lines()

hermes_cli.security_audit_startup._network_listener_without_auth({})

hermes_cli.security_audit_startup._running_as_root()

hermes_cli.security_audit_startup._ssh_password_auth_enabled()

hermes_cli.status_report.account_usage_status_lines('p')

hermes_cli.status_report.account_usage_status_lines('acme-pooled')

hermes_cli.status_report.account_usage_status_lines('xai')

hermes_cli.status_report.account_usage_status_lines('nous')

hermes_cli.status_report.account_usage_status_lines('openai')

hermes_cli.status_report.build_status_fields('s1', None, {}, title=None, model='m', provider='p', created=None, last_activity=None, created_fallback=datetime.datetime(2026, 1, 1, 0, 0), tokens=None, agent_running=False, home=None)

hermes_cli.status_report.build_status_fields('sess-1', None, {}, title=None, model='grok-4', provider='xai', created=datetime.datetime(2026, 12, 24, 13, 6, 38, 596646), last_activity=datetime.datetime(2026, 12, 24, 13, 6, 38, 596649), created_fallback=None, tokens=0, agent_running=False, home=None)

hermes_cli.status_report.build_status_fields('tip', None, {}, title=None, model='local', provider='custom', created=datetime.datetime(2026, 12, 24, 13, 18, 27, 637488), last_activity=datetime.datetime(2026, 12, 24, 13, 18, 27, 637491), created_fallback=None, tokens=0, agent_running=False, home=None)

hermes_cli.status_report.build_status_fields('other', None, {}, title=None, model='local', provider='custom', created=datetime.datetime(2026, 12, 24, 13, 18, 27, 637488), last_activity=datetime.datetime(2026, 12, 24, 13, 18, 27, 637491), created_fallback=None, tokens=0, agent_running=False, home=None)

hermes_cli.status_report.build_status_fields('sess-1', None, {}, title=None, model='kimi-k3', provider='kimi-coding', created=datetime.datetime(2026, 12, 24, 13, 6, 37, 923774), last_activity=datetime.datetime(2026, 12, 24, 13, 6, 37, 923777), created_fallback=None, tokens=0, agent_running=False, home=None)

hermes_cli.status_report.build_status_fields('sess-1', None, {}, title=None, model='my-local-model', provider='custom', created=datetime.datetime(2026, 12, 24, 13, 6, 39, 38071), last_activity=datetime.datetime(2026, 12, 24, 13, 6, 39, 38074), created_fallback=None, tokens=0, agent_running=False, home=None)

hermes_cli.status_report.build_status_fields('sess-1', None, {}, title=None, model='pooled-test', provider='acme-pooled', created=datetime.datetime(2026, 12, 24, 13, 6, 37, 871020), last_activity=datetime.datetime(2026, 12, 24, 13, 6, 37, 871023), created_fallback=None, tokens=0, agent_running=False, home=None)

hermes_cli.status_report.build_status_fields('sess-1', None, {}, title=None, model='proxy-mystery-model', provider='custom:proxy', created=datetime.datetime(2026, 12, 24, 13, 6, 38, 277011), last_activity=datetime.datetime(2026, 12, 24, 13, 6, 38, 277014), created_fallback=None, tokens=0, agent_running=False, home=None)

hermes_cli.status_report.egress_status_lines()

hermes_cli.status_report.session_timestamps({}, datetime.datetime(2026, 1, 1, 0, 0))

hermes_cli.status_report.status_lines({'session_id': 's1', 'path': '~/p/test_status_shows_egress_only_0/hermes_test', 'title': '', 'model': 'm', 'provider': 'p', 'created': '2026-01-01 00:00', 'last_activity': '2026-01-01 00:00', 'tokens': '0', 'agent_running': False}, 'session_id', 'path', 'title', 'model')

hermes_cli.status_report.status_lines({'session_id': 's1', 'path': '~/p/test_status_shows_egress_only_0/hermes_test', 'title': '', 'model': 'm', 'provider': 'p', 'created': '2026-01-01 00:00', 'last_activity': '2026-01-01 00:00', 'tokens': '0', 'agent_running': False}, 'created', 'last_activity', 'tokens', 'agent_running')

hermes_cli.status_report.status_sections('p')

hermes_cli.status_report.status_sections('acme-pooled')

hermes_cli.status_report.timestamp_or(None, None)

hermes_cli.status_report.timestamp_or(None, datetime.datetime(2026, 1, 1, 0, 0))

hermes_cli.update_lock.UpdateLock._is_partner(0)

hermes_cli.update_lock.UpdateLock._is_partner(2757)

hermes_cli.update_lock.UpdateLock._is_partner(9929)

hermes_cli.update_lock.UpdateLock._is_partner(9946)

hermes_cli.update_lock.UpdateLock._is_partner(2711)

hermes_cli.update_lock._Marker(raw=b'0\n0\n', pid=0, started_at=0, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).age(None)

hermes_cli.update_lock._Marker(raw=b'9929\n1798118085\n', pid=9929, started_at=1798118085, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).age(None)

hermes_cli.update_lock._Marker(raw=b'9946\n1798118085\n', pid=9946, started_at=1798118085, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).age(None)

hermes_cli.update_lock._Marker(raw=b'2711\n1798117745\n', pid=2711, started_at=1798117745, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).age(None)

hermes_cli.update_lock._Marker(raw=b'2714\n1798117745\n', pid=2714, started_at=1798117745, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).age(None)

hermes_cli.update_lock._Marker(raw=b'2724\n1798117745\n', pid=2724, started_at=1798117745, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).age(None)

hermes_cli.update_lock._Marker(raw=b'7727\n1798116550\n', pid=7727, started_at=1798116550, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).age(None)

hermes_cli.update_lock._Marker(raw=b'7727\n1798117745\n', pid=7727, started_at=1798117745, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).age(None)

hermes_cli.update_lock._Marker(raw=b'2757\n1798117745\nct:1798117745.750\n', pid=2757, started_at=1798117745, create_time=1798117745.75, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text='1798117745.750', delegate_ct_text=None, runs=()).base

hermes_cli.update_lock._Marker(raw=b'2757\n1798117745\nct:1798117745.750\ndelegate:7727 ct:1798117538.000\n', pid=2757, started_at=1798117745, create_time=1798117745.75, delegate_pid=7727, delegate_create_time=1798117538.0, in_flight=False, ct_text='1798117745.750', delegate_ct_text='1798117538.000', runs=()).canonical(2757, '1798117745.750')

hermes_cli.update_lock._Marker(raw=b'29832\n1798117973\nct:1798117698.630\ndelegate:29104 ct:1798117973.500\nrun:desk-1\n', pid=29832, started_at=1798117973, create_time=1798117698.63, delegate_pid=29104, delegate_create_time=1798117973.5, in_flight=False, ct_text='1798117698.630', delegate_ct_text='1798117973.500', runs=('desk-1',)).canonical(29104, '1798117973.500')

hermes_cli.update_lock._Marker(raw=b'', pid=-1, started_at=None, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).delegate_live(None)

hermes_cli.update_lock._Marker(raw=b'4294967294\n1798117745\nct:1.000\ndelegate:7727 ct:1798117538.000\n', pid=4294967294, started_at=1798117745, create_time=1.0, delegate_pid=7727, delegate_create_time=1798117538.0, in_flight=False, ct_text='1.000', delegate_ct_text='1798117538.000', runs=()).delegate_live(None)

hermes_cli.update_lock._Marker(raw=b'0\n0\n', pid=0, started_at=0, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).delegate_live(None)

hermes_cli.update_lock._Marker(raw=b'\n\n', pid=-1, started_at=None, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).delegate_live(None)

hermes_cli.update_lock._Marker(raw=b'12345', pid=12345, started_at=None, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).delegate_live(None)

hermes_cli.update_lock._Marker(raw=b'', pid=-1, started_at=None, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=True, ct_text=None, delegate_ct_text=None, runs=()).live_pid(None)

hermes_cli.update_lock._Marker(raw=b'', pid=-1, started_at=None, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).live_pid(None)

hermes_cli.update_lock._Marker(raw=b'3631\n1798117753\n', pid=3631, started_at=1798117753, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).live_pid(None)

hermes_cli.update_lock._Marker(raw=b'30241\n1798117983\n', pid=30241, started_at=1798117983, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).live_pid(None)

hermes_cli.update_lock._Marker(raw=b'2786\n1798117746\nct:abc\n', pid=2786, started_at=1798117746, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).live_pid(None)

hermes_cli.update_lock._Marker(raw=b'7727\n1798117745\nct:1798117538.000\n', pid=7727, started_at=1798117745, create_time=1798117538.0, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text='1798117538.000', delegate_ct_text=None, runs=()).live_pid(None)

hermes_cli.update_lock._Marker(raw=b'2810\n1798117746\nct:1798117746.000\n', pid=2810, started_at=1798117746, create_time=1798117746.0, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text='1798117746.000', delegate_ct_text=None, runs=()).live_pid(None)

hermes_cli.update_lock._Marker(raw=b'2753\n1798116245\nct:1798117745.710\n', pid=2753, started_at=1798116245, create_time=1798117745.71, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text='1798117745.710', delegate_ct_text=None, runs=()).live_pid(None)

hermes_cli.update_lock._Marker(raw=b'', pid=-1, started_at=None, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).owner_live(None)

hermes_cli.update_lock._Marker(raw=b'9929\n1798118085\n', pid=9929, started_at=1798118085, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).owner_live(None)

hermes_cli.update_lock._Marker(raw=b'0\n0\n', pid=0, started_at=0, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).owner_live(None)

hermes_cli.update_lock._Marker(raw=b'\n\n', pid=-1, started_at=None, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).owner_live(None)

hermes_cli.update_lock._Marker(raw=b'12345', pid=12345, started_at=None, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).owner_live(None)

hermes_cli.update_lock._Marker(raw=b'15804\n1798117798\n', pid=15804, started_at=1798117798, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).run

hermes_cli.update_lock._Marker(raw=b'15804\n1798117798\nct:1798117758.280\nrun:abc\ndelegate:15804 ct:1798117858.280\n', pid=15804, started_at=1798117798, create_time=1798117758.28, delegate_pid=15804, delegate_create_time=1798117858.28, in_flight=False, ct_text='1798117758.280', delegate_ct_text='1798117858.280', runs=('abc',)).run

hermes_cli.update_lock._Marker(raw=b'15804\n1798116598\n', pid=15804, started_at=1798116598, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()).run

hermes_cli.update_lock._Marker(raw=b'0\n1798117819\nct:1.000\n', pid=0, started_at=1798117819, create_time=1.0, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text='1.000', delegate_ct_text=None, runs=()).run

hermes_cli.update_lock._Marker(raw=b'27878\n1798118228\nct:1798118227.800\n', pid=27878, started_at=1798118228, create_time=1798118227.8, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text='1798118227.800', delegate_ct_text=None, runs=()).run

hermes_cli.update_lock._as_ct(None)

hermes_cli.update_lock._as_ct(1798117744.0)

hermes_cli.update_lock._as_ct(1798117538.0)

hermes_cli.update_lock._as_ct(1798117537.0)

hermes_cli.update_lock._as_ct(1798117609.26)

hermes_cli.update_lock._as_ct(1798117973.53)

hermes_cli.update_lock._as_ct(1798117976.81)

hermes_cli.update_lock._as_ct(1798117979.96)

hermes_cli.update_lock._bounded_int('', 4294967295)

hermes_cli.update_lock._bounded_int('0', 4294967295)

hermes_cli.update_lock._bounded_int('826', 4294967295)

hermes_cli.update_lock._bounded_int('9929', 4294967295)

hermes_cli.update_lock._bounded_int('9946', 4294967295)

hermes_cli.update_lock._bounded_int('4242', 4294967295)

hermes_cli.update_lock._bounded_int('7727', 4294967295)

hermes_cli.update_lock._bounded_int('2711', 4294967295)

hermes_cli.update_lock._default_install_root()

hermes_cli.update_lock._git_common_dir(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

hermes_cli.update_lock._handoff_pid()

hermes_cli.update_lock._identity_line(None)

hermes_cli.update_lock._identity_live(0, None, 1798117973.4980717, None)

hermes_cli.update_lock._identity_live(30241, None, 0.2694091796875, None)

hermes_cli.update_lock._identity_live(4242, 1.5, 1798117989.615186, None)

hermes_cli.update_lock._identity_live(9946, None, 2.380213737487793, None)

hermes_cli.update_lock._identity_live(4242, 1.5, 1798117989.6154783, None)

hermes_cli.update_lock._incarnation(7727, None, hermes_cli.update_lock._World(pid=7727, ct=None, now=1798117745.886788, alive=hermes_cli.update_lock._pid_alive, ct_of=hermes_cli.update_lock.process_create_time))

hermes_cli.update_lock._incarnation(0, 1.0, hermes_cli.update_lock._World(pid=26700, ct=1798117670.85, now=1798117819.629454, alive=hermes_cli.update_lock._pid_alive, ct_of=hermes_cli.update_lock.process_create_time))

hermes_cli.update_lock._incarnation(2714, None, hermes_cli.update_lock._World(pid=7727, ct=1798117538.0, now=1798117745.774055, alive=hermes_cli.update_lock._pid_alive, ct_of=hermes_cli.update_lock.process_create_time))

hermes_cli.update_lock._incarnation(7727, None, hermes_cli.update_lock._World(pid=7727, ct=None, now=1798117745.8866022, alive=hermes_cli.update_lock._pid_alive, ct_of=hermes_cli.update_lock.process_create_time))

hermes_cli.update_lock._incarnation(7727, None, hermes_cli.update_lock._World(pid=7727, ct=None, now=1798117745.8866622, alive=hermes_cli.update_lock._pid_alive, ct_of=hermes_cli.update_lock.process_create_time))

hermes_cli.update_lock._is_ancestor_pid(9929)

hermes_cli.update_lock._is_ancestor_pid(2000)

hermes_cli.update_lock._is_ancestor_pid(9946)

hermes_cli.update_lock._is_ancestor_pid(2711)

hermes_cli.update_lock._is_ancestor_pid(2714)

hermes_cli.update_lock._live_partners(hermes_cli.update_lock._Marker(raw=b'', pid=-1, started_at=None, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=True, ct_text=None, delegate_ct_text=None, runs=()))

hermes_cli.update_lock._live_partners(hermes_cli.update_lock._Marker(raw=b'0\n0\n', pid=0, started_at=0, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()))

hermes_cli.update_lock._live_partners(hermes_cli.update_lock._Marker(raw=b'9929\n1798118085\n', pid=9929, started_at=1798118085, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()))

hermes_cli.update_lock._live_partners(hermes_cli.update_lock._Marker(raw=b'9946\n1798118085\n', pid=9946, started_at=1798118085, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()))

hermes_cli.update_lock._live_partners(hermes_cli.update_lock._Marker(raw=b'2711\n1798117745\n', pid=2711, started_at=1798117745, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()))

hermes_cli.update_lock._live_partners(hermes_cli.update_lock._Marker(raw=b'2714\n1798117745\n', pid=2714, started_at=1798117745, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()))

hermes_cli.update_lock._live_partners(hermes_cli.update_lock._Marker(raw=b'3553\n1798117752\n', pid=3553, started_at=1798117752, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()))

hermes_cli.update_lock._live_partners(hermes_cli.update_lock._Marker(raw=b'3558\n1798117752\n', pid=3558, started_at=1798117752, create_time=None, delegate_pid=None, delegate_create_time=None, in_flight=False, ct_text=None, delegate_ct_text=None, runs=()))

hermes_cli.update_lock._own_create_time()

hermes_cli.update_lock._parse_marker(b'\n\n', mtime=None)

hermes_cli.update_lock._parse_marker(b'12345', mtime=None)

hermes_cli.update_lock._parse_marker(b'0\n0\n', mtime=None)

hermes_cli.update_lock._parse_marker(b'not a marker', mtime=None)

hermes_cli.update_lock._parse_marker(b'', mtime=1798117686.00303)

hermes_cli.update_lock._parse_marker(b'2778\nsoon\n', mtime=None)

hermes_cli.update_lock._parse_marker(b'', mtime=1798117746.1463223)

hermes_cli.update_lock._parse_marker(b'not-a-pid\n123\n', mtime=None)

hermes_cli.update_lock._pid_alive(9929)

hermes_cli.update_lock._pid_alive(4242)

hermes_cli.update_lock._pid_alive(9946)

hermes_cli.update_lock._pid_alive(2711)

hermes_cli.update_lock._pid_alive(2714)

hermes_cli.update_lock._real_world()

hermes_cli.update_lock._release_checkout()

hermes_cli.update_lock._release_decision(b'3553\n1798117752\n', None)

hermes_cli.update_lock._release_decision(b'826\n1798118366\nct:1798118279.380\n', None)

hermes_cli.update_lock._release_decision(b'2757\n1798117745\nct:1798117745.750\ndelegate:7727 ct:1798117538.000\n', None)

hermes_cli.update_lock._release_decision(b'29832\n1798117973\nct:1798117698.630\ndelegate:29104 ct:1798117973.500\nrun:desk-1\n', None)

hermes_cli.update_lock._release_decision(b'2000\n1798117753\n', None)

hermes_cli.update_lock._release_decision(b'27481\n1798117752\n', None)

hermes_cli.update_lock._runtime_host_below(2757)

hermes_cli.update_lock._runtime_host_below(3558)

hermes_cli.update_lock._runtime_host_below(3553)

hermes_cli.update_lock._runtime_host_below(2000)

hermes_cli.update_lock._runtime_host_below(27481)

hermes_cli.update_lock._stdlib_create_time(4242)

hermes_cli.update_lock._stdlib_create_time(7727)

hermes_cli.update_lock._stdlib_create_time(20965)

hermes_cli.update_lock._try_lock(16)

hermes_cli.update_lock._try_lock(29)

hermes_cli.update_lock._try_lock(18)

hermes_cli.update_lock._try_lock(26)

hermes_cli.update_lock._try_lock(27)

hermes_cli.update_lock._try_shared_lock(25)

hermes_cli.update_lock._try_shared_lock(88)

hermes_cli.update_lock._try_shared_lock(18)

hermes_cli.update_lock._try_shared_lock(53)

hermes_cli.update_lock._try_shared_lock(87)

hermes_cli.update_lock._unlock(16, 1048576, 1)

hermes_cli.update_lock._unlock(18, 1048576, 1)

hermes_cli.update_lock._unlock(26, 1048576, 1)

hermes_cli.update_lock._unlock(27, 1048576, 1)

hermes_cli.update_lock.checkout_lock_held(None)

hermes_cli.update_lock.checkout_lock_path(None)

hermes_cli.update_lock.custody_spawn_kwargs()

hermes_cli.update_lock.describe_holder(hermes_cli.update_lock.UpdateHolder(pid=0, age_seconds=3.5666792392730713, reason=None, held=True))

hermes_cli.update_lock.describe_holder(hermes_cli.update_lock.UpdateHolder(pid=10268, age_seconds=0.932999849319458, reason=None, held=False))

hermes_cli.update_lock.describe_holder(hermes_cli.update_lock.UpdateHolder(pid=7727, age_seconds=0.2686426639556885, reason=None, held=False))

hermes_cli.update_lock.describe_holder(hermes_cli.update_lock.UpdateHolder(pid=9929, age_seconds=0.34485602378845215, reason=None, held=False))

hermes_cli.update_lock.describe_holder(hermes_cli.update_lock.UpdateHolder(pid=29834, age_seconds=3.2567999362945557, reason=None, held=False))

hermes_cli.update_lock.holds_checkout_lock(None)

hermes_cli.update_lock.incarnation_live(0, None)

hermes_cli.update_lock.incarnation_live(7727, None)

hermes_cli.update_lock.incarnation_live(20965, None)

hermes_cli.update_lock.incarnation_live(7727, 1798117744.0)

hermes_cli.update_lock.incarnation_live(7727, 1798117537.0)

hermes_cli.update_lock.judge_marker(b'not a marker', None)

hermes_cli.update_lock.judge_marker(b'15804\n1798117798\n', None)

hermes_cli.update_lock.judge_marker(b'15804\n1798116598\n', None)

hermes_cli.update_lock.judge_marker(b'12607\n1798118228\nct:1798118097.040\n', None)

hermes_cli.update_lock.judge_marker(b'27481\n1798117753\nct:1798117324.000\ndelegate:7727 ct:1798117538.000\n', None)

hermes_cli.update_lock.judge_marker(b'15804\n1798117798\nct:1798117758.280\nrun:abc\ndelegate:15804 ct:1798117858.280\n', None)

hermes_cli.update_lock.judge_marker(b'15804\n1798117798.5\nct:1798117858.280\n', None)

hermes_cli.update_lock.process_create_time(826)

hermes_cli.update_lock.process_create_time(4242)

hermes_cli.update_lock.process_create_time(2822)

hermes_cli.update_lock.process_create_time(7727)

hermes_cli.update_lock.process_create_time(2753)

hermes_cli.update_lock.process_create_time(2755)

hermes_cli.update_lock.process_create_time(2757)

hermes_cli.update_lock.process_create_time(2786)

hermes_cli.update_lock.read_live_update(path=None, install_root=None)

hermes_cli.update_lock.update_in_progress(None)

hermes_cli.update_lock.update_marker_path()

hermes_cli.update_proxy_env.prefer_dotenv_proxy_env(None)

hermes_cli.update_proxy_env.restore_user_proxy_env(None)

hermes_cli.update_proxy_env.restore_user_proxy_env({'HTTPS_PROXY': 'http://mine:3128', 'NO_PROXY': 'lan'})

hermes_cli.update_proxy_env.restore_user_proxy_env({'PATH': '/usr/bin', 'no_proxy': 'corp.internal,localhost,10.0.0.0/8', 'ALL_PROXY': 'socks5h://user:1080', 'HTTPS_PROXY': 'http://10.0.0.7:7890', 'https_proxy': 'http://10.0.0.7:7890', 'NO_PROXY': 'corp.internal,localhost,10.0.0.0/8', 'HERMES_UPDATE_SYSTEM_PROXY': 'HTTPS_PROXY,https_proxy,NO_PROXY,PATH', 'HERMES_UPDATE_USER_no_proxy': 'corp.internal'})

hermes_cli.version_info.VersionInfo(base_version='0.21.5', derived_version='0.21.5', distance=0, commit=None, branch=None, source='git', dirty=False, commit_date=None, distribution=None).display_version

hermes_cli.version_info.VersionInfo(base_version='unknown', derived_version='unknown', distance=None, commit=None, branch=None, source='unknown', dirty=False, commit_date=None, distribution=None).display_version

hermes_cli.version_info.VersionInfo(base_version='1.1.0', derived_version='1.1.0', distance=0, commit='060db89297066f8b6f69b7ef83bfe2420fa8f285', branch=None, source='git', dirty=False, commit_date=1798118152, distribution=None).display_version

hermes_cli.version_info.VersionInfo(base_version='unknown', derived_version='git.aaaaaaa', distance=None, commit='aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', branch=None, source='git', dirty=False, commit_date=None, distribution=None).display_version

hermes_cli.version_info.VersionInfo(base_version='0.21.5', derived_version='0.21.5+1913.gf83a9e9', distance=1913, commit='f83a9e9000000000000000000000000000000000', branch='main', source='git', dirty=False, commit_date=None, distribution=None).display_version

hermes_cli.version_info._derived_version('0.19.0', 5, True, None)

hermes_cli.version_info._derived_version('0.19.0', 0, True, None)

hermes_cli.version_info._derived_version('1.1.0', 0, False, None)

hermes_cli.version_info._derived_version('0.21.5', 0, False, None)

hermes_cli.version_info._derived_version('0.19.0', None, True, None)

hermes_cli.version_info._derived_version('0.21.5', 1913, False, None)

hermes_cli.version_info._derived_version('1.0.8', 0, False, 'a6a7059')

hermes_cli.version_info._derived_version('1.0.0', 2, False, 'b200fa2')

hermes_cli.version_info._git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'rev-parse', 'HEAD')

hermes_cli.version_info._git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'tag', '--list', 'v[0-9]*')

hermes_cli.version_info._git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'branch', '--show-current')

hermes_cli.version_info._git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'rev-list', '--count', 'v1.0.8..HEAD')

hermes_cli.version_info._git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'merge-base', '--is-ancestor', 'refs/tags/v1.0.8', 'HEAD')

hermes_cli.version_info._git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'log', '--no-show-signature', '-1', '--abbrev=7', '--format=%H%n%h%n%ct', 'HEAD')

hermes_cli.version_info._git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'describe', '--tags', '--long', '--match', 'v[0-9]*.[0-9]*.[0-9]*', '--exclude', 'v*[!0-9.]*', '--exclude', 'v[0-9][0-9][0-9][0-9]*', 'HEAD')

hermes_cli.version_info._git_unusable(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

hermes_cli.version_info._git_version_info(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), include_untracked=False)

hermes_cli.version_info._merged_release(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'v1.0.8', 'v1.0.8-0-ga6a70598')

hermes_cli.version_info._parse_describe(None)

hermes_cli.version_info._parse_describe('v2.0.0-0-g060db89')

hermes_cli.version_info._parse_describe('v1.0.0-1-gdeadbee')

hermes_cli.version_info._parse_describe('v1.0.0-3-gb200fa2')

hermes_cli.version_info._parse_describe('v1.1.0-1-g4a7022b')

hermes_cli.version_info._parse_describe('v1.0.6-0-g4560245')

hermes_cli.version_info._parse_describe('v1.1.0-0-g842cdba')

hermes_cli.version_info._parse_describe('v1.0.0-0-g67c88f7')

hermes_cli.version_info._parse_nonnegative('0')

hermes_cli.version_info._parse_nonnegative('1')

hermes_cli.version_info._parse_nonnegative('3')

hermes_cli.version_info._parse_nonnegative('2')

hermes_cli.version_info._release_key('1.0.8')

hermes_cli.version_info._release_key('1.1.0')

hermes_cli.version_info._release_key('2.0.0')

hermes_cli.version_info._release_key('1.0.0')

hermes_cli.version_info._release_key('1.0.1')

hermes_cli.version_info._release_key('1.0.6')

hermes_cli.version_info._release_key('0.21.4')

hermes_cli.version_info._release_key('0.21.5')

hermes_cli.version_info._release_with_distance(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), '1.0.8')

hermes_cli.version_info._reset_version_info_cache()

hermes_cli.version_info._resolve_repo_dir()

hermes_cli.version_info._resolve_stamp_file()

hermes_cli.version_info._run_git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'rev-parse', 'HEAD')

hermes_cli.version_info._run_git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'tag', '--list', 'v[0-9]*')

hermes_cli.version_info._run_git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'branch', '--show-current')

hermes_cli.version_info._run_git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'rev-list', '--count', 'v1.0.8..HEAD')

hermes_cli.version_info._run_git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'log', '--no-show-signature', '-1', '--abbrev=7', '--format=%H%n%h%n%ct', 'HEAD')

hermes_cli.version_info._run_git(pathlib.Path('/home/user/ferrmes/test-kit/hermes'), 'describe', '--tags', '--long', '--match', 'v[0-9]*.[0-9]*.[0-9]*', '--exclude', 'v*[!0-9.]*', '--exclude', 'v[0-9][0-9][0-9][0-9]*', 'HEAD')

hermes_cli.version_info._stable_releases(None)

hermes_cli.version_info._stable_releases('v1.0.8')

hermes_cli.version_info._stable_releases('v1.1.0')

hermes_cli.version_info._stable_releases('v1.0.0')

hermes_cli.version_info._stable_releases('v0.21.5')

hermes_cli.version_info._stable_releases('v0.21.4')

hermes_cli.version_info._stable_releases('v1.1.0\nv2.0.0')

hermes_cli.version_info._stable_releases('v1.0.0\nv1.0.1')

hermes_cli.version_info._stamp_or_none()

hermes_cli.version_info._stamp_version_info()

hermes_cli.version_info.get_code_identity(True)

hermes_cli.version_info.get_code_identity(False)

hermes_cli.version_info.get_version_info()

hermes_cli.version_info.hermes_user_agent('hermes-cli')

hermes_cli.version_info.hermes_user_agent('HermesAgent')

hermes_cli.version_info.installed_commit_sha()

hermes_cli.version_info.prefetch_version_info()

hermes_cli.version_info.read_checkout_sha()

hermes_constants._account_home()

hermes_constants._bound_terminal_home_mode()

hermes_constants._candidate_node_command_names('npm')

hermes_constants._candidate_node_command_names('npx')

hermes_constants._candidate_node_command_names('node')

hermes_constants._canonical_model_variants('gpt-5')

hermes_constants._canonical_model_variants('my-lan')

hermes_constants._canonical_model_variants('real-model')

hermes_constants._canonical_model_variants('llama3.2:3b')

hermes_constants._canonical_model_variants('qwen3.6:27b')

hermes_constants._canonical_model_variants('openai/gpt-5')

hermes_constants._canonical_model_variants('primary-model')

hermes_constants._canonical_model_variants('glm-5.3-flash')

hermes_constants._env_get({}, 'HOME', '')

hermes_constants._env_get({}, 'HOMEPATH', '')

hermes_constants._env_get({}, 'TERMINAL_HOME_MODE', 'auto')

hermes_constants._env_get({'PATH': '/usr/bin:/opt/hermes/bin'}, 'HOME', '')

hermes_constants._env_get({'PATH': '/opt/hermes/bin:/usr/bin:/bin'}, 'HOME', '')

hermes_constants._env_get({'UNRELATED_VAR': 'keep', 'PYTHONUTF8': '1'}, 'HOME', '')

hermes_constants._env_get({'HOME': '/root', 'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin'}, 'HOME', '')

hermes_constants._env_get({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin', 'HOME': '/home/user'}, 'HOME', '')

hermes_constants._expand_hermes_home('p')

hermes_constants._expand_hermes_home('ops')

hermes_constants._expand_hermes_home('.hermes')

hermes_constants._expand_hermes_home('default')

hermes_constants._expand_hermes_home('~/.hermes')

hermes_constants._expand_hermes_home('$HOME/.hermes')

hermes_constants._expand_hermes_home('~/process-home')

hermes_constants._expand_hermes_home('~/other-profile')

list(hermes_constants._given_then_resolved(pathlib.Path('/h')))

list(hermes_constants._given_then_resolved(pathlib.Path('/srv/hermes/profiles/work')))

hermes_constants._hermes_root_of(pathlib.Path('/root/.hermes'), None)

hermes_constants._hermes_root_of(pathlib.Path('/home/user/.hermes'), None)

hermes_constants._is_hermes_profiles_root(pathlib.Path('profiles'))

hermes_constants._is_hermes_profiles_root(pathlib.Path('/srv/hermes/profiles'))

hermes_constants._is_profile_home('/root', None)

hermes_constants._is_profile_home('/home/user', None)

hermes_constants._iter_real_home_candidates({})

hermes_constants._iter_real_home_candidates(None)

hermes_constants._iter_real_home_candidates({'PATH': '/usr/bin:/opt/hermes/bin'})

hermes_constants._iter_real_home_candidates({'PATH': '/opt/hermes/bin:/usr/bin:/bin'})

hermes_constants._iter_real_home_candidates({'UNRELATED_VAR': 'keep', 'PYTHONUTF8': '1'})

hermes_constants._iter_real_home_candidates({'HOME': '/root', 'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin'})

hermes_constants._iter_real_home_candidates({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin', 'HOME': '/home/user'})

hermes_constants._iter_real_home_candidates({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin', 'FOO': 'x', 'LANG': 'C'})

hermes_constants._mkdir_below_home(pathlib.Path('profiles/worker'), pathlib.Path('profiles/worker/rel'))

hermes_constants._mkdir_below_home(pathlib.Path('profiles/worker'), pathlib.Path('profiles/worker/rel/d'))

hermes_constants._norm_home_path('')

hermes_constants._norm_home_path('/root')

hermes_constants._norm_home_path('/home/user')

hermes_constants._packaged_dir('HERMES_BUNDLED_SKILLS', pathlib.Path('/home/user/ferrmes/test-kit/hermes/skills'), 'skills')

hermes_constants._packaged_dir('HERMES_OPTIONAL_SKILLS', pathlib.Path('/home/user/ferrmes/test-kit/hermes/optional-skills'), 'optional-skills')

hermes_constants._profile_home_path({})

hermes_constants._profile_home_path(None)

hermes_constants._profile_home_path({'PATH': '/usr/bin:/opt/hermes/bin'})

hermes_constants._profile_home_path({'PATH': '/opt/hermes/bin:/usr/bin:/bin'})

hermes_constants._profile_layout_home(pathlib.Path('/tmp/hko.ywimp_9f/home'))

hermes_constants._profile_layout_home(pathlib.Path('/nonexistent-host-home'))

hermes_constants._prune_scratch_dir_once(pathlib.Path('default/cache/scratch'))

hermes_constants._prune_scratch_dir_once(pathlib.Path('/root/.hermes/cache/scratch'))

hermes_constants._prune_scratch_dir_once(pathlib.Path('/home/user/.hermes/cache/scratch'))

hermes_constants._resolve_hermes_uid_gid()

hermes_constants._venv_installs_checkout(pathlib.Path('/home/user/ferrmes/test-kit/venv'), pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

hermes_constants._warn_profile_fallback_once()

hermes_constants.archived_tombstone_name(('.env',))

hermes_constants.archived_tombstone_name(('profiles', '.deleted', 'gone'))

hermes_constants.archived_tombstone_name(('profiles', '.deleted', 'worker'))

hermes_constants.archived_tombstone_name(('SOUL.md',))

hermes_constants.archived_tombstone_name(('state.db',))

hermes_constants.export_scratch_tmp_env()

hermes_constants.find_node_executable('node')

hermes_constants.hermes_managed_node_tree_present(None)

hermes_constants.hermes_managed_node_tree_present(pathlib.Path('/home/alice/.hermes'))

hermes_constants.iter_hermes_node_dirs(None)

hermes_constants.iter_hermes_node_dirs(pathlib.Path('/home/alice/.hermes'))

hermes_constants.node_tool_runnable('')

hermes_constants.node_tool_runnable(None)

hermes_constants.openrouter_variant_base('test/model')

hermes_constants.openrouter_variant_base('openai/gpt-4o')

hermes_constants.openrouter_variant_base('openai/gpt-4.1')

hermes_constants.openrouter_variant_base('moonshotai/kimi-k3')

hermes_constants.project_venv_dir(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

hermes_constants.resolve_per_model_provider_routing('', None)

hermes_constants.resolve_per_model_provider_routing('glm-4-9b', None)

hermes_constants.resolve_per_model_provider_routing('kimi-k2.5', None)

hermes_constants.resolve_per_model_provider_routing('test-model', None)

list(hermes_constants.restoring_profile_homes())

hermes_constants.secure_parent_dir(pathlib.Path('/foo'))

hermes_constants.secure_parent_dir(pathlib.Path('/home/user/ferrmes/test-kit/hermes/auth.json'))

hermes_constants.secure_parent_dir(pathlib.Path('/home/user/ferrmes/test-kit/hermes-data/auth.json'))

hermes_constants.secure_parent_dir(pathlib.Path('/home/user/ferrmes/test-kit/hermes/subdir/auth.json'))

hermes_constants.socket_safe_tmpdir()

hermes_constants.venv_bin_dir(pathlib.Path('/opt/proj/venv'), windows=True)

hermes_constants.venv_bin_dir(pathlib.Path('/opt/proj/venv'), windows=False)

hermes_constants.venv_python_path('/opt/x/venv', windows=None)

hermes_constants.venv_python_path(pathlib.Path('/opt/proj/venv'), windows=True)

hermes_constants.venv_python_path(pathlib.Path('/opt/proj/venv'), windows=False)

hermes_constants.venv_python_path(pathlib.Path('/home/user/ferrmes/test-kit/venv'), windows=None)

hermes_constants.venv_python_path(pathlib.Path('/opt/x/venv'), windows=None)

hermes_constants.with_hermes_node_path(None)

hermes_dir_acl._bounded_timeout(60)

hermes_dir_acl._elevated(None)

hermes_dir_acl._elevated(True)

hermes_dir_acl._elevated(False)

hermes_dir_acl._past(None)

hermes_dir_acl.process_is_elevated()

hermes_logging._install_session_record_factory()

hermes_logging._known_log_homes()

hermes_logging._line_buffer_piped_stdout()

hermes_logging._note_dropped_log_record()

hermes_logging._quiet_noisy_loggers()

hermes_logging._read_logging_config()

hermes_logging._reset_queued_handlers()

hermes_logging._safe_stderr()

hermes_logging._start_queue_listener_locked()

hermes_logging._stop_queue_listener()

hermes_logging._warn_windows_lock_timeout_once()

hermes_logging.canonical_logger_name('t')

hermes_logging.canonical_logger_name('cli')

hermes_logging.canonical_logger_name('test')

hermes_logging.canonical_logger_name('root')

hermes_logging.canonical_logger_name('gateway')

hermes_logging.canonical_logger_name('asyncio')

hermes_logging.canonical_logger_name('run_agent')

hermes_logging.canonical_logger_name('providers')

hermes_logging.clear_session_context()

hermes_logging.dropped_log_record_count()

hermes_logging.flush_log_queue()

hermes_logging.set_session_context('routing-session')

hermes_logging.set_session_context('20261224_131622_905336')

hermes_logging.set_session_context('20261224_131623_ac7e49')

hermes_logging.set_session_context('20261224_131623_36a744')

hermes_logging.setup_logging(hermes_home=None, log_level=None, max_size_mb=None, backup_count=None, mode='cli', force=False)

hermes_logging.setup_logging(hermes_home=None, log_level=None, max_size_mb=None, backup_count=None, mode='gui', force=False)

hermes_logging.setup_verbose_logging()

hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}).for_os('darwin')

hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='uninstall_registry', version_arg='Thing', liveness_kind='server_json', liveness_path='%LOCALAPPDATA%/Thing/server.json', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}).for_os('win32')

hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='uninstall_registry', version_arg='Thing', liveness_kind='server_json', liveness_path='%LOCALAPPDATA%/Thing/server.json', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/rpc/v1')}).for_os('win32')

hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='uninstall_registry', version_arg='Thing', liveness_kind='server_json', liveness_path='%LOCALAPPDATA%/Thing/server.json', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/a/b-c_d.e~f')}).for_os('win32')

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), requires=hermes_platform.declaration.RequiresSpec(app=True, min_version=None, gpu=None)).app_for('darwin')

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='uninstall_registry', version_arg='Thing', liveness_kind='server_json', liveness_path='%LOCALAPPDATA%/Thing/server.json', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu=None)).app_for('win32')

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), requires=hermes_platform.declaration.RequiresSpec(app=True, min_version=None, gpu='nvidia')).app_for('darwin')

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='uninstall_registry', version_arg='Thing', liveness_kind='server_json', liveness_path='%LOCALAPPDATA%/Thing/server.json', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/rpc/v1')}), requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu=None)).app_for('win32')

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='uninstall_registry', version_arg='Thing', liveness_kind='server_json', liveness_path='%LOCALAPPDATA%/Thing/server.json', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/a/b-c_d.e~f')}), requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu=None)).app_for('win32')

hermes_platform.declaration.Declaration(name='thing-mcp', app=None, requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu='nvidia')).min_version

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), requires=hermes_platform.declaration.RequiresSpec(app=True, min_version=None, gpu=None)).min_version

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), requires=hermes_platform.declaration.RequiresSpec(app=True, min_version=None, gpu='nvidia')).min_version

hermes_platform.declaration.Declaration(name='thing-mcp', app=None, requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu=None)).required_gpu

hermes_platform.declaration.Declaration(name='thing-mcp', app=None, requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu='nvidia')).required_gpu

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), requires=hermes_platform.declaration.RequiresSpec(app=True, min_version=None, gpu=None)).required_gpu

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), requires=hermes_platform.declaration.RequiresSpec(app=True, min_version=None, gpu='nvidia')).required_gpu

hermes_platform.declaration.Declaration(name='thing-mcp', app=None, requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu=None)).requires_app

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), requires=hermes_platform.declaration.RequiresSpec(app=True, min_version=None, gpu=None)).requires_app

hermes_platform.declaration.Declaration(name='thing-mcp', app=None, requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu='nvidia')).requires_app

hermes_platform.declaration.Declaration(name='thing-mcp', app=hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), requires=hermes_platform.declaration.RequiresSpec(app=True, min_version=None, gpu='nvidia')).requires_app

hermes_platform.declaration._changed()

hermes_platform.declaration._is_relative_name('', allow_dirs=True)

hermes_platform.declaration._is_relative_name('Thing', allow_dirs=False)

hermes_platform.declaration._is_relative_name('../thing', allow_dirs=False)

hermes_platform.declaration._is_relative_name('thing', allow_dirs=False)

hermes_platform.declaration._is_relative_name('bin/thing.exe', allow_dirs=True)

hermes_platform.declaration._parse_app_os('test-plugin/plugin.yaml', 'thing-mcp', 'win32', {'presence': 'executable', 'location': 'C:/x/y.exe'})

hermes_platform.declaration._parse_app_os('test-plugin/plugin.yaml', 'thing-mcp', 'linux', {'presence': 'executable', 'location': '/usr/bin/thing'})

hermes_platform.declaration._parse_app_os("plugin.json extension server 'srv'", 'srv', 'linux', {'presence': 'executable', 'location': '/nonexistent/fx-app'})

hermes_platform.declaration._parse_app_os("plugin.json extension server 'srv'", 'srv', 'darwin', {'presence': 'executable', 'location': '/nonexistent/fx-app'})

hermes_platform.declaration._parse_app_os("plugin.json extension server 'srv'", 'srv', 'win32', {'presence': 'executable', 'location': 'C:/nonexistent/fx-app.exe'})

hermes_platform.declaration._parse_app_os('test-plugin/plugin.yaml', 'thing-mcp', 'linux', {'presence': 'executable', 'location': [{'kind': 'command', 'name': 'thing'}]})

hermes_platform.declaration._parse_app_os('test-plugin/plugin.yaml', 'thing-mcp', 'darwin', {'presence': 'bundle', 'location': '/Applications/Thing.app', 'version': {'kind': 'plist'}})

hermes_platform.declaration._parse_app_os('test-plugin/plugin.yaml', 'thing-mcp', 'linux', {'presence': 'executable', 'location': [{'kind': 'command', 'name': 'thing'}, {'kind': 'flatpak', 'app_id': 'org.thing.Thing'}]})

hermes_platform.declaration._parse_location('test-plugin/plugin.yaml', 'linux', 'executable', 'app.linux.location', '/x/y')

hermes_platform.declaration._parse_location('test-plugin/plugin.yaml', 'win32', 'executable', 'app.win32.location', 'C:/x/y.exe')

hermes_platform.declaration._parse_location('test-plugin/plugin.yaml', 'linux', 'executable', 'app.linux.location', '/usr/bin/thing')

hermes_platform.declaration._parse_location('test-plugin/plugin.yaml', 'darwin', 'bundle', 'app.darwin.location', '/Applications/Thing.app')

hermes_platform.declaration._parse_location('test-plugin/plugin.yaml', 'win32', 'executable', 'app.win32.location', '%ProgramFiles%/Thing/thing.exe')

hermes_platform.declaration._parse_location("plugin.json extension server 'srv'", 'linux', 'executable', 'app.linux.location', '/nonexistent/fx-app')

hermes_platform.declaration._parse_location('test-plugin/plugin.yaml', 'win32', 'executable', 'app.win32.location[1]', '%ProgramFiles%/Thing */thing.exe')

hermes_platform.declaration._parse_location("plugin.json extension server 'srv'", 'win32', 'executable', 'app.win32.location', 'C:/nonexistent/fx-app.exe')

hermes_platform.declaration._require_mapping('test', 'requires', {'app': True})

hermes_platform.declaration._require_mapping('test', 'app.linux.version', {'kind': 'none'})

hermes_platform.declaration._require_mapping('test-plugin/plugin.yaml', 'requires', {'gpu': 'amd'})

hermes_platform.declaration._require_mapping('test-plugin/plugin.yaml', 'requires', {'gpu': 'nvidia'})

hermes_platform.declaration._require_mapping('test-plugin/plugin.yaml', 'requires', {'min_version': '1.0'})

hermes_platform.declaration._require_mapping('test-plugin/plugin.yaml', 'requires', {'min_version': '1.0\n'})

hermes_platform.declaration._require_mapping('test-plugin/plugin.yaml', 'app.linux.version', {'kind': 'plist'})

hermes_platform.declaration._require_mapping('test-plugin/plugin.yaml', 'requires', {'app': True, 'gpu': 'nvidia'})

hermes_platform.declaration.clear()

hermes_platform.declaration.gpu_label(None)

hermes_platform.declaration.location_is_rooted('/x/y', 'linux')

hermes_platform.declaration.location_is_rooted('Thing/thing.exe', 'win32')

hermes_platform.declaration.location_is_rooted('C:/x/y.exe', 'win32')

hermes_platform.declaration.location_is_rooted('/usr/bin/thing', 'linux')

hermes_platform.declaration.location_is_rooted('/nonexistent/fx-app', 'linux')

hermes_platform.declaration.lookup('fake')

hermes_platform.declaration.lookup('thing')

hermes_platform.declaration.lookup('worker')

hermes_platform.declaration.lookup('thing-mcp')

hermes_platform.declaration.lookup('example-hidden')

hermes_platform.declaration.lookup('other')

hermes_platform.declaration.parse_app(None, name='thing-mcp', where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_app({'win32': {'presence': 'executable', 'location': 'C:/x/y.exe'}}, name='thing-mcp', where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_app({'linux': {'presence': 'executable', 'location': '/usr/bin/thing'}}, name='thing-mcp', where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_app({'darwin': {'presence': 'bundle', 'location': '/Applications/Thing.app', 'version': {'kind': 'plist'}}, 'linux': {'presence': 'executable', 'location': [{'kind': 'command', 'name': 'thing'}]}}, name='thing-mcp', where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_app({'darwin': {'presence': 'executable', 'location': '/nonexistent/fx-app'}, 'linux': {'presence': 'executable', 'location': '/nonexistent/fx-app'}, 'win32': {'presence': 'executable', 'location': 'C:/nonexistent/fx-app.exe'}}, name='srv', where="plugin.json extension server 'srv'")

hermes_platform.declaration.parse_app({'win32': {'presence': 'executable', 'location': 'C:/x/y.exe', 'version': {'kind': 'uninstall_registry', 'display_name_prefix': 'Thing'}, 'liveness': {'kind': 'server_json', 'path': '%LOCALAPPDATA%/Thing/server.json', 'endpoint_path': ''}}}, name='thing-mcp', where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_app({'win32': {'presence': 'executable', 'location': [{'kind': 'uninstall_registry', 'display_name_prefix': 'Thing', 'file': 'bin/thing.exe'}, '%ProgramFiles%/Thing */thing.exe']}, 'linux': {'presence': 'executable', 'location': [{'kind': 'command', 'name': 'thing'}, {'kind': 'flatpak', 'app_id': 'org.thing.Thing'}]}}, name='thing-mcp', where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_declaration('thing-mcp', None, None, where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_declaration('thing-mcp', None, {'gpu': 'nvidia'}, where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_declaration('thing-mcp', {'win32': {'presence': 'executable', 'location': 'C:/x/y.exe'}}, {'app': True}, where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_declaration('thing-mcp', {'darwin': {'presence': 'bundle', 'location': '/Applications/Thing.app', 'version': {'kind': 'plist'}}, 'linux': {'presence': 'executable', 'location': [{'kind': 'command', 'name': 'thing'}]}}, {'app': True, 'min_version': '2.0'}, where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_declaration('srv', {'darwin': {'presence': 'executable', 'location': '/nonexistent/fx-app'}, 'linux': {'presence': 'executable', 'location': '/nonexistent/fx-app'}, 'win32': {'presence': 'executable', 'location': 'C:/nonexistent/fx-app.exe'}}, {'app': True}, where="plugin.json extension server 'srv'")

hermes_platform.declaration.parse_declaration('thing-mcp', {'win32': {'presence': 'executable', 'location': 'C:/x/y.exe', 'version': {'kind': 'uninstall_registry', 'display_name_prefix': 'Thing'}, 'liveness': {'kind': 'server_json', 'path': '%LOCALAPPDATA%/Thing/server.json', 'endpoint_path': ''}}}, None, where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_declaration('thing-mcp', {'win32': {'presence': 'executable', 'location': [{'kind': 'uninstall_registry', 'display_name_prefix': 'Thing', 'file': 'bin/thing.exe'}, '%ProgramFiles%/Thing */thing.exe']}, 'linux': {'presence': 'executable', 'location': [{'kind': 'command', 'name': 'thing'}, {'kind': 'flatpak', 'app_id': 'org.thing.Thing'}]}}, None, where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_requires(None, None, where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_requires({'gpu': 'nvidia'}, None, where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_requires({'app': True}, hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_requires({'app': True, 'gpu': 'nvidia'}, hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='none', version_arg='', liveness_kind='none', liveness_path='', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_requires(None, hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='uninstall_registry', version_arg='Thing', liveness_kind='server_json', liveness_path='%LOCALAPPDATA%/Thing/server.json', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/mcp')}), where='test-plugin/plugin.yaml')

hermes_platform.declaration.parse_requires(None, hermes_platform.declaration.AppSpec(per_os={'win32': hermes_platform.resolver.app.AppDef(app_id='thing-mcp', os_family='win32', presence='executable', locations=(hermes_platform.resolver.app.AppLocation(kind='path', value='C:/x/y.exe', file=''),), version_kind='uninstall_registry', version_arg='Thing', liveness_kind='server_json', liveness_path='%LOCALAPPDATA%/Thing/server.json', liveness_pid_key='pid', liveness_url_key='http', liveness_token_key='token', endpoint_path='/rpc/v1')}), where='test-plugin/plugin.yaml')

hermes_platform.declaration.register('other', hermes_platform.declaration.Declaration(name='thing-mcp', app=None, requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu=None)))

hermes_platform.declaration.register('thing-mcp', hermes_platform.declaration.Declaration(name='thing-mcp', app=None, requires=hermes_platform.declaration.RequiresSpec(app=False, min_version=None, gpu=None)))

hermes_platform.declaration.unregister('worker')

hermes_platform.declaration.unregister('thing-mcp')

hermes_platform.declaration.unregister('example-hidden')

hermes_platform.host.facts._hex_after('ACPI\\VEN_NVDA&DEV_200A&REV_0034', 'VEN_')

hermes_platform.host.facts._hex_after('ACPI\\VEN_NVDA&DEV_200A&REV_0034', 'DEV_')

hermes_platform.host.facts._hex_after('PCI\\VEN_10DE&DEV_2E03&SUBSYS_33091043', 'VEN_')

hermes_platform.host.facts._hex_after('PCI\\VEN_10DE&DEV_2E03&SUBSYS_33091043', 'DEV_')

hermes_platform.host.facts._hex_after('PCI\\VEN_10DE&DEV_2E06&SUBSYS_33091043', 'DEV_')

hermes_platform.host.facts._hex_after('PCI\\VEN_10DE&DEV_2E06&SUBSYS_33091043', 'VEN_')

hermes_platform.host.facts._linux_gpu_vendor_ids()

hermes_platform.host.facts._linux_nvidia_gpus()

hermes_platform.host.facts._pci_id('')

hermes_platform.host.facts._pci_id('2E03')

hermes_platform.host.facts._pci_id('2E06')

hermes_platform.host.facts._pci_id('2e12')

hermes_platform.host.facts._read_text('/proc/meminfo', 4096)

hermes_platform.host.facts._read_text('/proc/cpuinfo', 65536)

hermes_platform.host.facts._read_text('/proc/device-tree/model', 512)

hermes_platform.host.facts.classify_gpu_vendors([])

hermes_platform.host.facts.classify_gpu_vendors([''])

hermes_platform.host.facts.classify_gpu_vendors(['10DE', 'NVDA', '10DE'])

hermes_platform.host.facts.clear_caches()

hermes_platform.host.facts.cpu_model()

hermes_platform.host.facts.cpu_vendor()

hermes_platform.host.facts.gpu_class()

hermes_platform.host.facts.has_interface_address('192.0.2.1')

hermes_platform.host.facts.has_interface_address('192.0.2.2')

hermes_platform.host.facts.has_interface_address('198.51.100.7')

hermes_platform.host.facts.has_interface_address('2001:db8:5e1f::7')

hermes_platform.host.facts.machine_name()

hermes_platform.host.facts.native_arch()

hermes_platform.host.facts.normalize_arch('i386')

hermes_platform.host.facts.normalize_arch('AMD64')

hermes_platform.host.facts.normalize_arch('ARM64')

hermes_platform.host.facts.normalize_arch('weird')

hermes_platform.host.facts.normalize_arch('x86_64')

hermes_platform.host.facts.normalize_arch('aarch64')

hermes_platform.host.facts.nvidia_gpus()

hermes_platform.host.facts.nvidia_gpus_from_adapters([('10DE', '2E03', 'NVIDIA RTX Spark N1X (6144-core Blackwell RTX GPU)'), ('NVDA', '200A', 'NVIDIA NPU'), ('10DE', '2E06', 'NVIDIA RTX Spark N1X (5120-core Blackwell RTX GPU)')])

hermes_platform.host.facts.os_family()

hermes_platform.host.facts.parse_cpuinfo('processor : 0\n', device_tree_model='Vendor_Board_Name\x00')

hermes_platform.host.facts.parse_cpuinfo('processor : 0\nHardware : ARM Board\n', device_tree_model='Ignored_Model\x00')

hermes_platform.host.facts.parse_cpuinfo('Hardware : Fallback board\nmodel name : Primary CPU\n', device_tree_model='Ignored_Model\x00')

hermes_platform.host.facts.parse_cpuinfo_vendor('processor : 0\n')

hermes_platform.host.facts.parse_cpuinfo_vendor('processor : 0\nCPU implementer : 0x61\n')

hermes_platform.host.facts.parse_cpuinfo_vendor('processor : 0\nCPU implementer : 0x41\nCPU part : 0xd87\n')

hermes_platform.host.facts.parse_cpuinfo_vendor('processor : 0\nvendor_id : GenuineIntel\nmodel name : Intel Xeon\n')

hermes_platform.host.facts.parse_cpuinfo_vendor('processor : 0\nCPU implementer : 0xee\n')

hermes_platform.host.facts.parse_nvidia_gpu_model('')

hermes_platform.host.facts.parse_nvidia_gpu_model('Model: \t\t NVIDIA GB10\nIRQ:   \t\t 196\nGPU UUID: \t GPU-0\n')

hermes_platform.host.facts.parse_windows_display_adapters([('0000', '', '')])

hermes_platform.host.facts.parse_windows_display_adapters([('0000', 'RdpIdd_IndirectDisplay', 'Microsoft Remote Display Adapter')])

hermes_platform.host.facts.parse_windows_display_adapters([('0000', 'pci\\ven_10de&dev_2e03&subsys_33091043', 'NVIDIA RTX Spark N1X (6144-core Blackwell RTX GPU)'), ('0001', 'acpi\\ven_nvda&dev_200a&rev_0034', 'NVIDIA NPU'), ('0002', 'pci\\ven_10de&dev_2e06&subsys_33091043', 'NVIDIA RTX Spark N1X (5120-core Blackwell RTX GPU)'), ('0003', 'RdpIdd_IndirectDisplay', 'Microsoft Remote Display Adapter')])

hermes_platform.host.facts.parse_windows_display_adapters([('0000', 'pci\\ven_10de&dev_2e03&subsys_33091043', 'NVIDIA RTX Spark N1X (6144-core Blackwell RTX GPU)'), ('0001', 'acpi\\ven_nvda&dev_200a&rev_0034', 'NVIDIA NPU'), ('0002', 'pci\\ven_10de&dev_2e06&subsys_33091043', 'NVIDIA RTX Spark N1X (5120-core Blackwell RTX GPU)'), ('0003', 'RdpIdd_IndirectDisplay', 'Microsoft Remote Display Adapter'), ('Configuration', '', '')])

hermes_platform.host.facts.process_arch()

hermes_platform.host.facts.ram_total_bytes()

hermes_platform.host.facts.windows_native_arch(wow64_native=43620, machine='AMD64')

hermes_platform.host.facts.windows_native_arch(wow64_native=None, machine='x86_64')

hermes_platform.host.facts.windows_native_arch(wow64_native=None, machine='unknown')

hermes_platform.host.facts.windows_native_arch(wow64_native=43620, machine='ARM64')

hermes_platform.host.facts.windows_session_id()

hermes_platform.resolver.core.LookupContext(path='', pathext=None).effective_path()

hermes_platform.resolver.core.LookupContext(path='/bin:/usr/bin', pathext=None).effective_path()

hermes_platform.resolver.core.LookupContext(path='/home/user/ferrmes/test-kit/venv/bin', pathext=None).effective_path()

hermes_platform.resolver.core.LookupContext(path='/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin', pathext=None).effective_path()

hermes_platform.resolver.core.LookupContext(path='/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin:/sbin:/usr/sbin', pathext=None).effective_path()

hermes_platform.resolver.core.Resolution(kind='missing', candidates=(hermes_platform.resolver.core.Candidate(value='python3.40', source='PATH', present=False),)).command

hermes_platform.resolver.core.Resolution(kind='path_executable', candidates=(hermes_platform.resolver.core.Candidate(value='/bin/git', source='PATH', present=True),)).command

hermes_platform.resolver.core.Resolution(kind='path_executable', candidates=(hermes_platform.resolver.core.Candidate(value='/usr/bin/git', source='PATH', present=True),)).command

hermes_platform.resolver.core.Resolution(kind='path_executable', candidates=(hermes_platform.resolver.core.Candidate(value='/usr/bin/bash', source='PATH', present=True),)).command

hermes_platform.resolver.core.Resolution(kind='path_executable', candidates=(hermes_platform.resolver.core.Candidate(value='/usr/bin/ffmpeg', source='PATH', present=True),)).command

hermes_platform.resolver.core.Resolution(kind='path_executable', candidates=(hermes_platform.resolver.core.Candidate(value='/home/user/ferrmes/test-kit/venv/bin/hermes', source='PATH', present=True),)).command

hermes_platform.resolver.core.Resolution(kind='missing', candidates=(hermes_platform.resolver.core.Candidate(value='python3.39', source='PATH', present=False),)).command

hermes_platform.resolver.core.Resolution(kind='missing', candidates=(hermes_platform.resolver.core.Candidate(value='git', source='PATH', present=False),)).found

hermes_platform.resolver.core.Resolution(kind='path_executable', candidates=(hermes_platform.resolver.core.Candidate(value='/bin/git', source='PATH', present=True),)).found

hermes_platform.resolver.core.Resolution(kind='missing', candidates=(hermes_platform.resolver.core.Candidate(value='/nonexistent/fx-app', source='app:srv', present=False),)).found

hermes_platform.resolver.core.Resolution(kind='path_executable', candidates=(hermes_platform.resolver.core.Candidate(value='/usr/bin/git', source='PATH', present=True),)).found

hermes_platform.resolver.core.Resolution(kind='path_executable', candidates=(hermes_platform.resolver.core.Candidate(value='/usr/bin/bash', source='PATH', present=True),)).found

hermes_platform.resolver.core._which('git', hermes_platform.resolver.core.LookupContext(path='', pathext=None))

hermes_platform.resolver.core._which('git', hermes_platform.resolver.core.LookupContext(path='/bin:/usr/bin', pathext=None))

hermes_platform.resolver.core._which('python', hermes_platform.resolver.core.LookupContext(path='/home/user/ferrmes/test-kit/venv/bin', pathext=None))

hermes_platform.resolver.core._which('python3', hermes_platform.resolver.core.LookupContext(path='/home/user/ferrmes/test-kit/venv/bin', pathext=None))

hermes_platform.resolver.core._which('git', hermes_platform.resolver.core.LookupContext(path='/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin', pathext=None))

hermes_platform.resolver.core._which('hermes', hermes_platform.resolver.core.LookupContext(path='/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin:/sbin:/usr/sbin', pathext=None))

hermes_platform.resolver.core._which('git', hermes_platform.resolver.core.LookupContext(path='/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin:/sbin:/usr/sbin', pathext=None))

hermes_platform.resolver.core.locate_command('git', None, known_dirs=())

hermes_platform.resolver.core.locate_command('bash', None, known_dirs=())

hermes_platform.resolver.core.locate_command('ffmpeg', None, known_dirs=())

hermes_platform.resolver.core.locate_command('python3.40', None, known_dirs=())

hermes_platform.resolver.core.locate_command('python3.39', None, known_dirs=())

hermes_platform.resolver.core.locate_command('python3.38', None, known_dirs=())

hermes_platform.resolver.core.locate_command('python3.37', None, known_dirs=())

hermes_platform.resolver.core.locate_command('python3.36', None, known_dirs=())

hermes_platform.resolver.git.GitResolution(executable='/usr/bin/git', status='usable', raw_path='/usr/bin/git').usable

hermes_platform.resolver.git._effective_developer_dir({})

hermes_platform.resolver.git._effective_developer_dir(None)

hermes_platform.resolver.git._env_lookup({}, 'PATH', case_insensitive=False)

hermes_platform.resolver.git._env_lookup({'PATH': ''}, 'PATH', case_insensitive=False)

hermes_platform.resolver.git._env_lookup({}, 'PATHEXT', case_insensitive=False)

hermes_platform.resolver.git._env_lookup({'PATH': ''}, 'PATHEXT', case_insensitive=False)

hermes_platform.resolver.git._has_developer_git('')

hermes_platform.resolver.git._locate_git({}, None)

hermes_platform.resolver.git._locate_git(None, None)

hermes_platform.resolver.git._locate_git({'PATH': ''}, None)

hermes_platform.resolver.git._locate_git(None, pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

hermes_platform.resolver.git._lookup_context_for_env({})

hermes_platform.resolver.git._lookup_context_for_env(None)

hermes_platform.resolver.git._lookup_context_for_env({'PATH': ''})

hermes_platform.resolver.git._resolve_argv0_for_cwd('/usr/bin/git', None)

hermes_platform.resolver.git.clear_git_usability_cache()

hermes_platform.resolver.git.is_git_command('', cwd=None)

hermes_platform.resolver.git.is_git_command('git', cwd=None)

hermes_platform.resolver.git.is_git_command(None, cwd=None)

hermes_platform.resolver.git.is_git_command('python3', cwd=None)

hermes_platform.resolver.git.is_git_command('/usr/bin/rg', cwd=None)

hermes_platform.resolver.git.is_usable_git_command('git', None, cwd=None, cached=True)

hermes_platform.resolver.git.is_usable_git_command('git', {'PATH': ''}, cwd=None, cached=True)

hermes_platform.resolver.git.is_usable_git_command('git', None, cwd=pathlib.Path('/home/user/ferrmes/test-kit/hermes'), cached=True)

hermes_startup_watchdog.StartupWatchdogHandle._process_cpu_seconds()

hermes_startup_watchdog._reset_for_tests()

hermes_startup_watchdog._with_armed_handle('lease', 'Failed to report startup progress', 600.0, 'state_db_init_schema')

hermes_startup_watchdog._with_armed_handle('lease', 'Failed to report startup progress', 900.0, 'state_db_auto_archive')

hermes_startup_watchdog._with_armed_handle('lease', 'Failed to report startup progress', 600.0, 'state_db_data_migrations')

hermes_startup_watchdog.arm_startup_watchdog(3600, exit_code=75)

hermes_startup_watchdog.disarm_startup_watchdog()

hermes_startup_watchdog.report_startup_progress(600.0, 'state_db_init_schema')

hermes_startup_watchdog.report_startup_progress(900.0, 'state_db_auto_archive')

hermes_startup_watchdog.report_startup_progress(600.0, 'state_db_data_migrations')

hermes_startup_watchdog.startup_watchdog_disabled()

hermes_state_loop_guard.install_from_config({})

hermes_yaml._load('', pure=False)

hermes_yaml._load('{}', pure=False)

hermes_yaml._load('cfg', pure=False)

hermes_yaml._load('[]\n', pure=False)

hermes_yaml._load('a: 1\n', pure=False)

hermes_yaml._load('[a, b]', pure=False)

hermes_yaml._load('gateway: [', pure=True)

hermes_yaml._load('agent: [\n', pure=True)

hermes_yaml._move_comments_above_empty_values(2)

hermes_yaml._move_comments_above_empty_values(8)

hermes_yaml._move_comments_above_empty_values(0)

hermes_yaml._move_comments_above_empty_values(1)

hermes_yaml.roundtrip_yaml()

hermes_yaml.safe_dump({}, None, default_flow_style=False, sort_keys=True, allow_unicode=True, width=80)

hermes_yaml.safe_dump({'cron': {}}, None, default_flow_style=False, sort_keys=True, allow_unicode=True, width=80)

hermes_yaml.safe_dump({'memory': {}}, None, default_flow_style=False, sort_keys=True, allow_unicode=True, width=80)

hermes_yaml.safe_dump({'name': 'mycron'}, None, default_flow_style=False, sort_keys=True, allow_unicode=True, width=80)

hermes_yaml.safe_dump({'model': 'gpt-4o'}, None, default_flow_style=False, sort_keys=True, allow_unicode=True, width=80)

hermes_yaml.safe_dump({'name': 'chronos'}, None, default_flow_style=False, sort_keys=True, allow_unicode=True, width=80)

hermes_yaml.safe_dump({'display': 'broken'}, None, default_flow_style=False, sort_keys=True, allow_unicode=True, width=80)

hermes_yaml.safe_dump({'name': 'mempalace'}, None, default_flow_style=False, sort_keys=True, allow_unicode=True, width=80)

hermes_yaml.text_load('name: keep\n')

hermes_yaml.text_load('name: mycron\n')

hermes_yaml.text_load('name: mempalace\n')

hermes_yaml.text_load('name: vis_plugin\n')

hermes_yaml.text_load('name: test-plugin\n')

hermes_yaml.text_load('name: example-plugin\n')

hermes_yaml.text_load("name: one\nversion: '1.0'\n")

hermes_yaml.text_load("name: two\nversion: '1.0'\n")

pm.environments_adopt.note_restart_pending('anthropic installed')

pm.environments_adopt.note_restart_pending('anthropic installed (dependency generation g2 was published)')

pm.environments_adopt.note_restart_pending("edge-tts installed (this process does not run from the install's dependency environment)")

pm.environments_adopt.restart_pending()

pm.extras._anchors('web')

pm.extras._anchors('exa')

pm.extras._anchors('fal')

pm.extras._anchors('acp')

pm.extras._anchors('all')

pm.extras._anchors('ddgs')

pm.extras._anchors('otlp')

pm.extras._anchors('silk')

pm.extras._canonical('exa')

pm.extras._canonical('fal')

pm.extras._canonical('acp')

pm.extras._canonical('web')

pm.extras._canonical('all')

pm.extras._canonical('ddgs')

pm.extras._canonical('otlp')

pm.extras._canonical('silk')

pm.extras._platform_gates()

pm.extras.available('fal')

pm.extras.available('google')

pm.extras.available('teams')

pm.extras.available('matrix')

pm.extras.available('anthropic')

pm.extras.committed_generation_extras(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.declined_extras(None)

pm.extras.declined_extras(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.declined_extras_path(None)

pm.extras.declined_extras_path(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.declined_reasons(None)

pm.extras.declined_reasons(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.droppable_extras(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.ensure_and_bind('matrix-e2ee', dict, {})

pm.extras.ensure_import('fal')

pm.extras.ensure_import('anthropic')

pm.extras.extra_supported('fal', environment=None, importable=None)

pm.extras.extra_supported('gated-extra', environment=None, importable=None)

pm.extras.extra_supported('teams', environment=None, importable=None)

pm.extras.extra_supported('matrix', environment=None, importable=None)

pm.extras.extra_supported('google', environment=None, importable=None)

pm.extras.install_hint('matrix')

pm.extras.install_hint('audio-io')

pm.extras.install_hint('edge-tts')

pm.extras.install_hint('tts-premium')

pm.extras.install_hint('matrix-e2ee')

pm.extras.install_hint('azure-identity')

pm.extras.install_hint('wake-openwakeword')

pm.extras.interactive_install_prompts_suppressed()

pm.extras.pre_pm_baseline(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.record_declined_extras(add=['matrix'], remove=(), reasons=None, project_root=None)

pm.extras.record_declined_extras(add=(), remove=['all'], reasons=None, project_root=pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.record_declined_extras(add=['matrix'], remove=(), reasons=None, project_root=pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.record_declined_extras(add=(), remove=['matrix'], reasons=None, project_root=pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.record_declined_extras(add=(), remove=['all', 'matrix'], reasons=None, project_root=pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.extras.suppress_interactive_install_prompts()

pm.extras.venv_selection_recorded(pathlib.Path('/home/user/ferrmes/test-kit/hermes'))

pm.filesystem.lock_fd(57, wait=True, timeout=2)

pm.filesystem.lock_fd(125, wait=True, timeout=2)

pm.filesystem.lock_fd(37, wait=True, timeout=2)

pm.filesystem.lock_fd(38, wait=True, timeout=2)

pm.filesystem.lock_fd(40, wait=True, timeout=2)

pm.filesystem.long_root(pathlib.Path('/root/.hermes/tools'))

pm.filesystem.long_root(pathlib.Path('/home/user/.hermes/tools'))

pm.filesystem.native('1')

pm.filesystem.native('-c')

pm.filesystem.native('dep')

pm.filesystem.native('dependent')

pm.filesystem.native('{store}/npm-1')

pm.filesystem.native('{store}/node-1')

pm.filesystem.native(pathlib.Path('/home/user/ferrmes/test-kit/venv/bin/python'))

pm.filesystem.native("import os, time; print('before-eof', flush=True); time.sleep(3); os.close(1); os.close(2); time.sleep(10)")

pm.filesystem.unlock_fd(18)

pm.filesystem.unlock_fd(19)

pm.filesystem.unlock_fd(53)

pm.filesystem.unlock_fd(27)

pm.paths.facts_path()

pm.paths.install_root()

pm.paths.install_stamp_path(pathlib.Path('/'))

pm.paths.install_stamp_path(pathlib.Path('/tmp'))

pm.paths.install_stamp_path(pathlib.Path('/home'))

pm.paths.install_stamp_path(pathlib.Path('/home/user'))

pm.paths.install_stamp_path(pathlib.Path('/home/alice'))

pm.paths.install_stamp_path(pathlib.Path('/home/user/ferrmes'))

pm.paths.install_stamp_path(pathlib.Path('/home/alice/.hermes'))

pm.paths.install_stamp_path(pathlib.Path('/home/user/ferrmes/test-kit'))

pm.paths.lockfile_path()

pm.paths.partials_root()

pm.paths.repo_root()

pm.paths.runtime_facts_path()

pm.paths.store_root()

pm.paths.writable_store_root()

process_identity._local_pid_namespace()

process_identity._qualify(None, unstamped_checkable=True)

process_identity._qualify('4026531836', unstamped_checkable=True)

process_identity._resolve_local_pid_namespace()

process_identity.holder_namespace_token()

process_identity.persistent_record_pidns_checkable(None)

process_identity.persistent_record_pidns_checkable('4026531836')

process_identity.pid_namespace_id()

session_keys.profile_from_session_key('agent:main:telegram:dm:42')

storage_errors._sqlite_primary_code('locking protocol')

storage_errors._sqlite_primary_code('utf-8 decode failure')

storage_errors._typed_cause('locking protocol')

storage_errors._typed_cause('utf-8 decode failure')

storage_errors.classify_persistence_error('locking protocol')

storage_errors.classify_persistence_error('utf-8 decode failure')

storage_errors.is_disk_full_error('locking protocol')

storage_errors.is_disk_full_error('utf-8 decode failure')

storage_errors.is_disk_full_error("The local model server isn't running. It may still be starting — try again in a moment, or switch to another model with /model.")

storage_errors.is_disk_full_error('The local model server is turned off. Start it from the Hermes desktop app or `hermes model` → Local models, or switch to another model with /model.')

storage_errors.is_fts_scoped_corruption_error('locking protocol')

storage_errors.is_fts_scoped_corruption_error('utf-8 decode failure')

storage_limits._configured_transcript_limit('max_resume_messages', 20000)

storage_limits.resolved_max_resume_messages()

storage_space._reserve()

storage_space.ensure_reserve(2)

storage_space.ensure_reserve(1)

storage_space.ensure_reserve(0)

storage_space.ensure_reserve(16)

storage_space.release_reserve_if_full()

storage_user_copy.describe_storage_failure('locking protocol')

storage_user_copy.describe_storage_failure('utf-8 decode failure')

storage_user_copy.disk_full_notice('Hermes deleted its emergency reserve so it can keep working for now.', path=None)

storage_user_copy.format_session_db_unavailable("Hermes can't open its session history right now", details=False)

storage_user_copy.get_last_init_error()

storage_user_copy.out_of_space('locking protocol')

storage_user_copy.out_of_space('utf-8 decode failure')

storage_user_copy.reserve_release_notice()

storage_user_copy.says_disk_full('locking protocol')

storage_user_copy.says_disk_full('utf-8 decode failure')

storage_user_copy.set_last_init_error('OperationalError: no such column: source')

storage_user_copy.storage_failure_details('locking protocol', 200)

storage_user_copy.storage_failure_details('utf-8 decode failure', 200)

terminal_backends.config._get_plugin_env_provider('recording_sandbox')

terminal_backends.config._host_path_key('/Users/alice/proj')

terminal_backends.config._host_path_key('/Users/alice/proj/src/a.py')

terminal_backends.config._is_container_backend('')

terminal_backends.config._is_container_backend('modal')

terminal_backends.config._is_container_backend('ssh')

terminal_backends.config._is_container_backend('local')

terminal_backends.config._is_container_backend('docker')

terminal_backends.config._is_container_launch_dir('/srv/p')

terminal_backends.config._is_container_launch_dir('/home/user/ferrmes/test-kit/hermes')

terminal_backends.config._is_container_launch_dir('/srv/work')

terminal_backends.config._is_container_launch_dir('/srv/repos')

terminal_backends.config._is_container_launch_dir('/home/ubuntu')

terminal_backends.config._is_host_cwd('C')

terminal_backends.config._is_host_cwd('Z:\\')

terminal_backends.config._is_host_cwd('C:')

terminal_backends.config._is_host_cwd('src')

terminal_backends.config._is_host_cwd('/root')

terminal_backends.config._is_mounted_host_cwd('src', None)

terminal_backends.config._is_mounted_host_cwd('/root', None)

terminal_backends.config._is_mounted_host_cwd('/work', None)

terminal_backends.config._is_mounted_host_cwd('/srv/app', None)

terminal_backends.config._is_unusable_container_cwd('src', mounted_host=None)

terminal_backends.config._is_unusable_container_cwd('/root', mounted_host=None)

terminal_backends.config._is_unusable_container_cwd('C:/Users/me', mounted_host=None)

terminal_backends.config._is_unusable_container_cwd('/home/me/proj', mounted_host=None)

terminal_backends.config._is_unusable_container_cwd('C:\\Users\\me', mounted_host=None)

terminal_backends.config._is_windows_drive_path('')

terminal_backends.config._is_windows_drive_path('/root')

terminal_backends.config._is_windows_drive_path('/home')

terminal_backends.config._is_windows_drive_path('/work')

terminal_backends.config._parse_env_var('TERMINAL_TIMEOUT', '180', int, 'integer')

terminal_backends.config._parse_env_var('TERMINAL_SSH_PORT', '22', int, 'integer')

terminal_backends.config._parse_env_var('TERMINAL_CONTAINER_CPU', '1', float, 'number')

terminal_backends.config._parse_env_var('TERMINAL_LIFETIME_SECONDS', '300', int, 'integer')

terminal_backends.config._parse_env_var('TERMINAL_CONTAINER_DISK', '51200', int, 'integer')

terminal_backends.config._parse_env_var('TERMINAL_CONTAINER_MEMORY', '5120', int, 'integer')

terminal_backends.config._parse_env_var('TERMINAL_DOCKER_ENV', '{}', json.loads, 'valid JSON')

terminal_backends.config._parse_env_var('TERMINAL_DOCKER_VOLUMES', '[]', json.loads, 'valid JSON')

terminal_backends.config._plugin_env_flag('', 'is_container', False)

terminal_backends.config._plugin_env_flag('modal', 'default_cwd', None)

terminal_backends.config._plugin_env_flag('recording_sandbox', 'is_container', False)

terminal_backends.config._plugin_env_flag('ssh', 'is_container', False)

terminal_backends.config._plugin_env_flag('local', 'is_container', False)

terminal_backends.config._plugin_registry_lookup('recording_sandbox', 'get_provider', None)

terminal_backends.config._plugin_registry_lookup('', 'provider_flag', False, 'is_container', False)

terminal_backends.config._plugin_registry_lookup('modal', 'provider_flag', None, 'default_cwd', None)

terminal_backends.config._plugin_registry_lookup('recording_sandbox', 'provider_flag', False, 'is_container', False)

terminal_backends.config._plugin_registry_lookup('ssh', 'provider_flag', False, 'is_container', False)

terminal_backends.config._plugin_registry_lookup('local', 'provider_flag', False, 'is_container', False)

list(terminal_backends.config._quiet('Error in cleanup thread', exc=Exception, level=30))

list(terminal_backends.config._quiet('Docker orphan reaper raised', exc=Exception, level=10))

list(terminal_backends.config._quiet('terminal config → env fallback bridge failed', exc=Exception, level=10))

list(terminal_backends.config._quiet('settling processes of a closed environment failed', exc=Exception, level=30))

terminal_backends.config._safe_getcwd()

terminal_backends.config._tenv('TERMINAL_CWD', '')

terminal_backends.config._tenv('TERMINAL_CWD', '~')

terminal_backends.config._tenv('TERMINAL_SSH_KEY', '')

terminal_backends.config._tenv('TERMINAL_ENV', 'local')

terminal_backends.config._tenv('TERMINAL_CWD', '/root')

terminal_backends.config._tenv('TERMINAL_TIMEOUT', '180')

terminal_backends.config._tenv('TERMINAL_SSH_PORT', '22')

terminal_backends.config._tenv('TERMINAL_VERCEL_IMAGE', '')

terminal_backends.config._tenv_bool('TERMINAL_SSH_SYNC_FILES', 'true')

terminal_backends.config._tenv_bool('TERMINAL_SSH_PERSISTENT', 'false')

terminal_backends.config._tenv_bool('TERMINAL_SSH_PERSISTENT', 'True')

terminal_backends.config._tenv_bool('TERMINAL_DOCKER_NETWORK', 'true')

terminal_backends.config._tenv_bool('TERMINAL_SSH_PERSISTENT', 'true')

terminal_backends.config.coerce_ssh_remote_cwd('.', 'ssh')

terminal_backends.config.coerce_ssh_remote_cwd('~', 'ssh')

terminal_backends.config.coerce_ssh_remote_cwd(None, 'ssh')

terminal_backends.config.coerce_ssh_remote_cwd('~/q', 'ssh')

terminal_backends.config.coerce_ssh_remote_cwd('~/p', 'ssh')

terminal_backends.config.coerce_ssh_remote_cwd('home', 'ssh')

terminal_backends.config.coerce_ssh_remote_cwd('~/proj', 'ssh')

terminal_backends.config.coerce_ssh_remote_cwd('/srv/p', 'ssh')

terminal_backends.config.cwd_follows_host_mount('/workspace', '/workspace')

terminal_backends.config.home_profile_name()

terminal_backends.config.profile_container_key('b')

terminal_backends.config.profile_container_key('bee')

terminal_backends.config.profile_container_key('bad')

terminal_backends.config.profile_container_key('work')

terminal_backends.config.profile_container_key('wasp')

terminal_backends.config.profile_container_key('beta')

terminal_backends.config.profile_container_key('grace')

terminal_backends.config.profile_container_key('custom')

terminal_backends.config.translate_mounted_host_path('.', '', '/workspace')

terminal_backends.config.translate_mounted_host_path('/Users/alice/proj/src/a.py', '/Users/alice/proj', '/workspace')

terminal_backends.config.translate_mounted_host_path('~', '', '/workspace')

terminal_backends.config.translate_mounted_host_path('f.txt', '', '/workspace')

terminal_backends.config.translate_mounted_host_path('a.txt', '', '/workspace')

list(terminal_backends.credential_files._cache_dir_roots('~/.hermes', create_missing=True))

list(terminal_backends.credential_files._cache_dir_roots('~/.hermes', create_missing=False))

list(terminal_backends.credential_files._cache_dir_roots('/root/.hermes', create_missing=True))

list(terminal_backends.credential_files._cache_dir_roots('/root/.hermes', create_missing=False))

terminal_backends.credential_files._get_registered()

terminal_backends.credential_files._is_agent_state(('SOUL.md',))

terminal_backends.credential_files._is_agent_state(('real.json',))

terminal_backends.credential_files._is_agent_state(('state.db',))

terminal_backends.credential_files._is_agent_state(('config.yaml',))

terminal_backends.credential_files._is_agent_state(('CONFIG.YAML',))

terminal_backends.credential_files._load_config_files()

list(terminal_backends.credential_files._skill_dir_roots('~/.hermes'))

list(terminal_backends.credential_files._skill_dir_roots('/root/.hermes'))

list(terminal_backends.credential_files._skill_dir_roots('/home/user/.hermes'))

list(terminal_backends.credential_files._skill_dir_roots('/home/agent/.hermes'))

terminal_backends.credential_files._terminal_backend()

terminal_backends.credential_files.clear_credential_files()

terminal_backends.credential_files.from_agent_visible_cache_path('/root/.hermes/cache/documents/doc_0123456789ab_report.pdf', '/root/.hermes')

terminal_backends.credential_files.get_cache_directory_mounts('~/.hermes')

terminal_backends.credential_files.get_cache_directory_mounts('/root/.hermes')

terminal_backends.credential_files.get_credential_file_mounts()

terminal_backends.credential_files.get_skills_directory_mount('/root/.hermes')

terminal_backends.credential_files.get_skills_directory_mount('/home/user/.hermes')

terminal_backends.credential_files.iter_cache_files('~/.hermes')

terminal_backends.credential_files.iter_cache_files('/root/.hermes')

terminal_backends.credential_files.iter_cache_files('/home/agent/.hermes')

terminal_backends.credential_files.iter_cache_files('/home/testuser/.hermes')

terminal_backends.credential_files.iter_skills_files('~/.hermes')

terminal_backends.credential_files.iter_skills_files('/root/.hermes')

terminal_backends.credential_files.iter_skills_files('/home/agent/.hermes')

terminal_backends.credential_files.map_cache_path_to_container('/etc/hosts', '/root/.hermes')

terminal_backends.credential_files.map_cache_path_to_container('/host/.hermes/x.png', '/root/.hermes')

terminal_backends.credential_files.register_credential_file('.env', '/root/.hermes')

terminal_backends.credential_files.register_credential_file('real.json', '/root/.hermes')

terminal_backends.credential_files.register_credential_file('SOUL.md', '/root/.hermes')

terminal_backends.credential_files.register_credential_file('state.db', '/root/.hermes')

terminal_backends.credential_files.register_credential_file('auth.json', '/root/.hermes')

terminal_backends.credential_files.register_credential_files(['creds/plain.json'], '/root/.hermes')

terminal_backends.credential_files.register_credential_files(['.env', 'google_token.json'], '/root/.hermes')

terminal_backends.credential_files.register_credential_files(['creds/token.json', 'creds/../state.db'], '/root/.hermes')

terminal_backends.credential_files.register_credential_files(['config.yaml', 'memories/MEMORY.md', '../.hermes/config.yaml'], '/root/.hermes')

terminal_backends.credential_files.register_credential_files(['cron-token.json', 'skills-api-key.json', 'logs-x.json', 'memories-key', 'profiles/work/cron-token.json', 'profiles/work/skills-api-key.json', 'state.db-wal', 'state.db-shm', 'profiles/work/state.db-journal'], '/root/.hermes')

terminal_backends.credential_files.register_credential_files(['config.yaml', 'state.db', 'state.db-wal', 'SOUL.md', 'memories/MEMORY.md', 'logs/agent.log', 'sessions/s.json', 'cron/jobs.json', 'CONFIG.YAML', 'profiles/work/config.yaml', {'path': 'google_token.json', 'description': 'Google OAuth2 token (created by setup script)'}, {'path': 'google_client_secret.json', 'description': 'Google OAuth2 client credentials (downloaded from Google Cloud Console)'}], '/root/.hermes')

terminal_backends.credential_files.register_credential_files([{'path': 'token.json'}], '/root/.hermes')

terminal_backends.credential_files.to_agent_visible_cache_path('/etc/hosts', '/root/.hermes', task_id=None, host_spill=False)

terminal_backends.credential_files.to_agent_visible_cache_path('/host/.hermes/x.png', '/root/.hermes', task_id=None, host_spill=False)

list(terminal_backends.env_passthrough._accepted([], 'tts/stt command provider: refusing env_passthrough of Hermes provider credential %r into command children (GHSA-rhgp-j443-p4rf policy).'))

list(terminal_backends.env_passthrough._accepted(['MY_TTS_TOKEN'], 'tts/stt command provider: refusing env_passthrough of Hermes provider credential %r into command children (GHSA-rhgp-j443-p4rf policy).'))

list(terminal_backends.env_passthrough._accepted(['SKILL_KEY'], "env passthrough: refusing to register Hermes provider credential %r (blocked by _HERMES_PROVIDER_ENV_BLOCKLIST). Skills must not override the execute_code sandbox's credential scrubbing; see GHSA-rhgp-j443-p4rf."))

list(terminal_backends.env_passthrough._accepted(['SERVICE_TOKEN'], "env passthrough: refusing to register Hermes provider credential %r (blocked by _HERMES_PROVIDER_ENV_BLOCKLIST). Skills must not override the execute_code sandbox's credential scrubbing; see GHSA-rhgp-j443-p4rf."))

terminal_backends.env_passthrough._get_allowed()

terminal_backends.env_passthrough._is_hermes_provider_credential('FOO_B2')

terminal_backends.env_passthrough._is_hermes_provider_credential('GH_TOKEN')

terminal_backends.env_passthrough._is_hermes_provider_credential('VALID_KEY')

terminal_backends.env_passthrough._is_hermes_provider_credential('SKILL_KEY')

terminal_backends.env_passthrough._is_hermes_provider_credential('CONFIG_KEY')

terminal_backends.env_passthrough._load_config_passthrough()

terminal_backends.env_passthrough.clear_env_passthrough()

terminal_backends.env_passthrough.get_all_passthrough()

terminal_backends.env_passthrough.is_env_passthrough('')

terminal_backends.env_passthrough.is_env_passthrough('VALID_KEY')

terminal_backends.env_passthrough.is_env_passthrough('TZ')

terminal_backends.env_passthrough.is_env_passthrough('BAD')

terminal_backends.env_passthrough.is_env_passthrough('FOO')

terminal_backends.env_passthrough.register_env_passthrough(['SKILL_KEY'])

terminal_backends.env_passthrough.register_env_passthrough(['BUZZ_AUTH_TAG'])

terminal_backends.env_passthrough.register_env_passthrough(['openai_api_key'])

terminal_backends.env_passthrough.register_env_passthrough(['OpenAi_Api_Key'])

terminal_backends.env_passthrough.register_env_passthrough(['BUZZ_RELAY_URL'])

terminal_backends.env_passthrough.register_env_passthrough(['BUZZ_PRIVATE_KEY'])

terminal_backends.env_passthrough.register_env_passthrough(['anthropic_api_key'])

terminal_backends.env_passthrough.register_env_passthrough(['LINE_ALLOWED_USERS'])

terminal_backends.env_passthrough.resolve_passthrough_value('LANG', 'C.UTF-8')

terminal_backends.env_passthrough.resolve_passthrough_value('USER', 'env-test')

terminal_backends.env_passthrough.resolve_passthrough_value('MY_TTS_TOKEN', None)

terminal_backends.env_passthrough.resolve_passthrough_value('TERMINAL_ENV', 'local')

terminal_backends.env_passthrough.resolve_passthrough_value('OPERATOR_APP_KEY', None)

terminal_backends.env_passthrough.resolve_passthrough_value('MY_APP_KEY', 'operator')

terminal_backends.env_passthrough.resolve_passthrough_value('MY_OWN_KEY', 'own-value')

terminal_backends.env_passthrough.resolve_passthrough_value('MY_KEY', 'dynamic_value')

terminal_backends.env_passthrough.scoped_passthrough_additions({})

terminal_backends.env_passthrough.scoped_passthrough_additions({'PATH': '/usr/bin'})

terminal_backends.env_passthrough.scoped_passthrough_additions({'UNRELATED_VAR': 'keep'})

terminal_backends.env_passthrough.scoped_passthrough_additions({'PATH': '/usr/bin:/bin'})

terminal_backends.hosted_scope.SandboxIdentity(tenant='a/b', agent='c').key

terminal_backends.hosted_scope.SandboxIdentity(tenant='a', agent='b/c').key

terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-a').key

terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-b').key

terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-0').key

terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-1').key

terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-2').key

terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-3').key

terminal_backends.hosted_scope.admit_env(None)

terminal_backends.hosted_scope.create_hosted_environment('local', None, cwd='/home/user/ferrmes/test-kit/hermes', timeout=180, image='', container_config={})

terminal_backends.hosted_scope.current_sandbox_key()

terminal_backends.hosted_scope.event_visible({'type': 'completion', 'session_id': 'proc_unheld'})

terminal_backends.hosted_scope.event_visible({'type': 'completion', 'session_id': 'proc_tui_private', 'session_key': 'shared', 'sandbox_key': 'sandbox:acme/agent-a', 'command': 'echo A-PRIVATE', 'output': 'A-PRIVATE'})

terminal_backends.hosted_scope.event_visible({'type': 'completion', 'session_id': 'proc_turn_owned'})

terminal_backends.hosted_scope.event_visible({'type': 'completion', 'session_id': 'proc_mine', 'command': 'echo mine', 'exit_code': 0, 'output': 'mine', 'session_key': 'session-a'})

terminal_backends.hosted_scope.event_visible({'type': 'completion', 'session_id': 'proc_mine', 'command': 'echo mine', 'exit_code': 0, 'output': 'mine', 'session_key': 'old-parent-key'})

terminal_backends.hosted_scope.hosted_scope()

terminal_backends.hosted_scope.producer_fields('sandbox:acme/agent-a')

terminal_backends.hosted_scope.require_identity(terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-a'), 'poll')

terminal_backends.hosted_scope.require_identity(terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-b'), 'execute')

terminal_backends.hosted_scope.require_identity(terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-0'), 'execute')

terminal_backends.hosted_scope.require_identity(terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-1'), 'execute')

terminal_backends.hosted_scope.require_identity(terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-2'), 'execute')

terminal_backends.hosted_scope.require_identity(terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-3'), 'execute')

terminal_backends.hosted_scope.require_identity(terminal_backends.hosted_scope.SandboxIdentity(tenant='globex', agent='agent-a'), 'execute')

terminal_backends.hosted_scope.require_identity(terminal_backends.hosted_scope.SandboxIdentity(tenant='acme', agent='agent-a'), 'stream closed')

terminal_backends.hosted_scope.sandbox_identity(hermes_scope.Scope(tenant='acme', agent='agent-a', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

terminal_backends.hosted_scope.sandbox_identity(hermes_scope.Scope(tenant='acme', agent='agent-b', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

terminal_backends.hosted_scope.sandbox_identity(hermes_scope.Scope(tenant='acme', agent='agent-0', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

terminal_backends.hosted_scope.sandbox_identity(hermes_scope.Scope(tenant='acme', agent='agent-1', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

terminal_backends.hosted_scope.sandbox_identity(hermes_scope.Scope(tenant='acme', agent='agent-2', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

terminal_backends.hosted_scope.sandbox_identity(hermes_scope.Scope(tenant='acme', agent='agent-3', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

terminal_backends.hosted_scope.sandbox_identity(hermes_scope.Scope(tenant='globex', agent='agent-a', actor=hermes_scope.Principal(id='u1'), owner=hermes_scope.Principal(id='u1'), can_administer=True))

terminal_backends.hosted_scope.sandbox_lexical_path('/root')

terminal_backends.hosted_scope.sandbox_lexical_path('/tmp/x')

terminal_backends.hosted_scope.sandbox_lexical_path('/workspace')

terminal_backends.hosted_scope.sandbox_lexical_path('/root/note.txt')

terminal_backends.hosted_scope.sandbox_lexical_path('/workspace/notes.txt')

terminal_backends.hosted_scope.sandbox_lexical_path('/dev/zero')

terminal_backends.hosted_scope.sandbox_visible('')

terminal_backends.hosted_scope.sandbox_visible('sandbox:acme/agent-a')

terminal_backends.hosted_scope.sandbox_visible('sandbox:acme/agent-b')

terminal_backends.local.LocalEnvironment._quote_cwd_for_cd('/tmp')

terminal_backends.local.LocalEnvironment._quote_cwd_for_cd('/home/user/ferrmes/test-kit/hermes')

terminal_backends.local._append_dropped_path_entries('sleep 30', '')

terminal_backends.local._append_missing_sane_path_entries('/usr/bin:/bin')

terminal_backends.local._append_missing_sane_path_entries('/some/custom/bin')

terminal_backends.local._append_missing_sane_path_entries('/custom/bin:/custom/bin::/usr/bin')

terminal_backends.local._append_missing_sane_path_entries('/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin')

terminal_backends.local._append_missing_sane_path_entries('/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin:/sbin:/usr/sbin')

terminal_backends.local._apply_profile_home({'PATH': '/usr/bin:/opt/hermes/bin'})

terminal_backends.local._apply_profile_home({'PATH': '/opt/hermes/bin:/usr/bin:/bin'})

terminal_backends.local._apply_profile_home({'UNRELATED_VAR': 'keep', 'PYTHONUTF8': '1'})

terminal_backends.local._apply_profile_home({'PATH': '/home/user/ferrmes/test-kit/venv/bin'})

terminal_backends.local._apply_windows_msys_bash_env_defaults({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONUTF8': '1', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local._apply_windows_msys_bash_env_defaults({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin', 'HOME': '/home/user', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local._apply_windows_msys_bash_env_defaults({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/my-lib', 'PYTHONUTF8': '1', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local._apply_windows_msys_bash_env_defaults({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/my-lib', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local._bash_safe_path('.')

terminal_backends.local._bash_safe_path('a.txt')

terminal_backends.local._bash_safe_path('/root')

terminal_backends.local._bash_safe_path('note.txt')

terminal_backends.local._bash_safe_path('/workspace')

terminal_backends.local._bash_safe_path('/root/note.txt')

terminal_backends.local._bash_safe_path('/workspace/nope')

terminal_backends.local._bash_safe_path('.hermes-tmp.XXXXXX')

terminal_backends.local._cwd_usable('/')

terminal_backends.local._cwd_usable('/no')

terminal_backends.local._cwd_usable('/tmp')

terminal_backends.local._cwd_usable('/home/user/ferrmes/test-kit/hermes')

terminal_backends.local._cwd_usable('/no/such')

terminal_backends.local._default_terminal_temp_dir()

terminal_backends.local._filter_secret_env({}, {}, unwrap_force=True, plugin_strip=frozenset([]))

terminal_backends.local._filter_secret_env({}, {'PATH': '/usr/bin'}, unwrap_force=True, plugin_strip=frozenset([]))

terminal_backends.local._filter_secret_env({'PATH': '/usr/bin'}, {}, unwrap_force=False, plugin_strip=frozenset([]))

terminal_backends.local._filter_secret_env({}, {'PATH': '/usr/bin:/bin'}, unwrap_force=True, plugin_strip=frozenset([]))

terminal_backends.local._finalize_child_env({'PATH': '/usr/bin:/opt/hermes/bin'})

terminal_backends.local._finalize_child_env({'PATH': '/opt/hermes/bin:/usr/bin:/bin'})

terminal_backends.local._finalize_child_env({'UNRELATED_VAR': 'keep', 'PYTHONUTF8': '1'})

terminal_backends.local._finalize_child_env({'PATH': '/home/user/ferrmes/test-kit/venv/bin'})

terminal_backends.local._finalize_child_env({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin'})

terminal_backends.local._finalize_child_env({'UNRELATED_VAR': 'keep', 'PATH': '/home/user/ferrmes/test-kit/venv/bin'})

terminal_backends.local._finalize_child_env({'HOME': '/root', 'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin'})

terminal_backends.local._finalize_child_env({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin', 'HOME': '/home/user'})

terminal_backends.local._find_bash()

terminal_backends.local._find_shell()

terminal_backends.local._git_bash_bin_dirs()

terminal_backends.local._inject_session_context_env({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONHOME': '/opt/hermes-venv', 'PYTHONUTF8': '1', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local._inject_session_context_env({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONHOME': '/opt/hermes-venv', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local._inject_session_context_env({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/ferrmes/test-kit/venv/lib/python3.14/site-packages:/home/user/my-lib', 'PYTHONUTF8': '1', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local._inject_session_context_env({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/some/custom/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/root/.local/bin', 'HERMES_REAL_HOME': '/root', 'HOME': '/root', 'TMPDIR': '/root/.hermes/cache/scratch', 'TMP': '/root/.hermes/cache/scratch', 'TEMP': '/root/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/root/.hermes/cache/scratch'})

terminal_backends.local._leader_is_ours(1883, None)

terminal_backends.local._leader_is_ours(1906, None)

terminal_backends.local._leader_is_ours(1943, None)

terminal_backends.local._leader_is_ours(1944, None)

terminal_backends.local._make_run_env({})

terminal_backends.local._make_run_env({'PATH': '/usr/bin:/bin'})

terminal_backends.local._make_run_env({'OPENAI_BASE_URL': 'fake-override', 'MY_CUSTOM_VAR': 'caller-value'})

terminal_backends.local._make_run_env({'PLUGIN_TERMINAL_TOKEN': 'value-PLUGIN_TERMINAL_TOKEN', 'PLUGIN_TERMINAL_TRAIL': 'value-PLUGIN_TERMINAL_TRAIL', 'OPERATOR_APP_KEY': 'value-OPERATOR_APP_KEY'})

terminal_backends.local._make_run_env({'_HERMES_FORCE_OPENAI_BASE_URL': 'extra-forced', '_HERMES_FORCE_AUXILIARY_VISION_API_KEY': 'never-forward', 'AUXILIARY_VISION_API_KEY': 'never-forward', 'MY_CUSTOM_VAR': 'caller-value'})

terminal_backends.local._managed_runtime_path_entries()

terminal_backends.local._msys_to_windows_path('.')

terminal_backends.local._msys_to_windows_path('/tmp')

terminal_backends.local._msys_to_windows_path('a.py')

terminal_backends.local._msys_to_windows_path('/root')

terminal_backends.local._msys_to_windows_path('ok.md')

terminal_backends.local._msys_to_windows_path('link2.txt')

terminal_backends.local._msys_to_windows_path('moved.txt')

terminal_backends.local._msys_to_windows_path('report.md')

terminal_backends.local._path_env_key({})

terminal_backends.local._path_env_key({'PATH': '/usr/bin'})

terminal_backends.local._path_env_key({'UNRELATED_VAR': 'keep'})

terminal_backends.local._path_env_key({'PATH': '/usr/bin:/bin'})

terminal_backends.local._prepend_hermes_bin_dir('')

terminal_backends.local._prepend_hermes_bin_dir('/usr/bin')

terminal_backends.local._prepend_hermes_bin_dir('/usr/bin:/bin')

terminal_backends.local._prepend_hermes_bin_dir('/usr/bin:/opt/hermes/bin')

terminal_backends.local._prepend_hermes_bin_dir('/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin')

terminal_backends.local._prepend_hermes_bin_dir('/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin:/sbin:/usr/sbin')

terminal_backends.local._prepend_hermes_bin_dir('/usr/bin:/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin')

terminal_backends.local._prepend_hermes_bin_dir('/custom/bin:/usr/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/bin')

terminal_backends.local._prepend_missing_path_entries('/usr/bin', [])

terminal_backends.local._prepend_missing_path_entries('/usr/bin:/bin', ['/opt/hermes/bin'])

terminal_backends.local._prepend_missing_path_entries('', ['/home/user/ferrmes/test-kit/venv/bin'])

terminal_backends.local._prepend_missing_path_entries('/usr/bin:/opt/hermes/bin', ['/opt/hermes/bin'])

terminal_backends.local._prepend_missing_path_entries('/usr/bin', ['/home/user/ferrmes/test-kit/venv/bin'])

terminal_backends.local._prepend_missing_path_entries('/usr/bin:/bin', ['/home/user/ferrmes/test-kit/venv/bin'])

terminal_backends.local._prepend_missing_path_entries('/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin', ['/home/user/ferrmes/test-kit/venv/bin'])

terminal_backends.local._prepend_missing_path_entries('/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin:/sbin:/usr/sbin', ['/home/user/ferrmes/test-kit/venv/bin'])

terminal_backends.local._prepend_shell_init('echo hi', [])

terminal_backends.local._prepend_shell_init('echo hi', ["/tmp/o'malley.sh"])

terminal_backends.local._prepend_shell_init('echo hi', ['/tmp/a.sh', '/tmp/b.sh'])

terminal_backends.local._profile_child_env(None, None, False, None, None)

terminal_backends.local._prune_terminal_temp_once()

terminal_backends.local._read_terminal_shell_init_config()

terminal_backends.local._resolve_hermes_bin_dir()

terminal_backends.local._resolve_local_initial_cwd('/tmp')

terminal_backends.local._resolve_local_initial_cwd('/home/user/ferrmes/test-kit/hermes')

terminal_backends.local._resolve_safe_cwd('/tmp')

terminal_backends.local._resolve_safe_cwd('/no/such/deep/dir')

terminal_backends.local._resolve_safe_cwd('/home/user/ferrmes/test-kit/hermes')

terminal_backends.local._resolve_shell_init_files()

terminal_backends.local._sanitize_subprocess_env({'PATH': '/usr/bin'}, None)

terminal_backends.local._sanitize_subprocess_env({'PATH': '/usr/bin:/bin'}, None)

terminal_backends.local._sanitize_subprocess_env({'PATH': '/usr/bin:/opt/hermes/bin'}, None)

terminal_backends.local._sanitize_subprocess_env({'HOME': '/root', 'PATH': '/usr/bin'}, None)

terminal_backends.local._sanitize_subprocess_env({'SERVICE_TOKEN': 'token-for-default'}, None)

terminal_backends.local._sanitize_subprocess_env({'PATH': '/usr/bin', 'HOME': '/home/user'}, None)

terminal_backends.local._sanitize_subprocess_env({'BUZZ_AUTH_TAG': 'value', 'PATH': '/usr/bin'}, None)

terminal_backends.local._sanitize_subprocess_env({'BUZZ_RELAY_URL': 'value', 'PATH': '/usr/bin'}, None)

terminal_backends.local._scrub_credentials({'MY_PLUGIN_SECRET': 's3cret', 'UNRELATED_VAR': 'keep'}, inherit_credentials=True)

terminal_backends.local._scrub_credentials({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONHOME': '/opt/hermes-venv'}, inherit_credentials=False)

terminal_backends.local._scrub_credentials({'GOOGLE_OAUTH_ACCESS_TOKEN': 'user-value', 'USER_OAUTH_ACCESS_TOKEN': 'user-value', 'GOOGLE_OAUTH_CLIENT_SECRET': 'user-value'}, inherit_credentials=True)

terminal_backends.local._scrub_credentials({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/ferrmes/test-kit/venv/lib/python3.14/site-packages:/home/user/my-lib'}, inherit_credentials=False)

terminal_backends.local._sleep_until_earliest(872.073345397)

terminal_backends.local._sleep_until_earliest(995.853803006)

terminal_backends.local._sleep_until_earliest(996.078829185)

terminal_backends.local._sleep_until_earliest(996.355123399)

terminal_backends.local._snapshot_descendants(426)

terminal_backends.local._snapshot_descendants(538)

terminal_backends.local._snapshot_descendants(546)

terminal_backends.local._snapshot_descendants(545)

terminal_backends.local._snapshot_descendants(1883)

terminal_backends.local._snapshot_descendants(31478)

terminal_backends.local._snapshot_descendants(31930)

terminal_backends.local._snapshot_descendants(32275)

terminal_backends.local._user_local_bin_entries()

terminal_backends.local._user_tools_first('/store/git/usr/bin:/store/node:/windows/system32')

terminal_backends.local._user_tools_first('/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin:/sbin:/usr/sbin')

terminal_backends.local._user_tools_first('/usr/bin:/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin')

terminal_backends.local._user_tools_first('/custom/bin:/usr/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/bin')

terminal_backends.local._user_tools_first('/usr/bin:/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/root/.local/bin')

terminal_backends.local._user_tools_first('/some/custom/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/root/.local/bin')

terminal_backends.local._user_tools_first('/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin:/sbin:/usr/sbin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin')

terminal_backends.local._user_tools_first('/home/user/ferrmes/test-kit/venv/bin:/usr/local/bin:/usr/bin:/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/sbin:/sbin')

terminal_backends.local._windows_to_msys_path('/tmp')

terminal_backends.local._windows_to_msys_path('C:\\Users\\NVIDIA')

terminal_backends.local._windows_to_msys_path('/home/user/ferrmes/test-kit/hermes')

terminal_backends.local.build_subprocess_env(None, inherit_profile_home=True, scrub_secrets=True, extra=None, strip_launch_profile=True)

terminal_backends.local.build_subprocess_env(None, inherit_profile_home=True, scrub_secrets=True, extra=None, strip_launch_profile=False)

terminal_backends.local.build_subprocess_env(None, inherit_profile_home=True, scrub_secrets=False, extra=None, strip_launch_profile=False)

terminal_backends.local.build_subprocess_env(None, inherit_profile_home=False, scrub_secrets=False, extra=None, strip_launch_profile=False)

terminal_backends.local.build_subprocess_env(None, inherit_profile_home=False, scrub_secrets=False, extra={'GIT_NO_LAZY_FETCH': '1', 'GIT_ALLOW_PROTOCOL': 'none', 'GIT_TERMINAL_PROMPT': '0'}, strip_launch_profile=False)

terminal_backends.local.build_subprocess_env({'PATH': '/usr/bin', 'FOO': 'bar', 'LANG': 'C', 'OPENAI_API_KEY': 'synthetic-not-secret'}, inherit_profile_home=True, scrub_secrets=True, extra=None, strip_launch_profile=False)

terminal_backends.local.build_subprocess_env({'PATH': '/usr/bin', 'FOO': 'bar', 'LANG': 'C', 'OPENAI_API_KEY': 'synthetic-not-secret'}, inherit_profile_home=True, scrub_secrets=False, extra=None, strip_launch_profile=False)

terminal_backends.local.build_subprocess_env({'PATH': '/usr/bin', 'FOO': 'bar', 'LANG': 'C', 'OPENAI_API_KEY': 'synthetic-not-secret'}, inherit_profile_home=False, scrub_secrets=True, extra={'FOO': 'x'}, strip_launch_profile=False)

terminal_backends.local.drop_deployment_stamps({'NO_PROXY': 'git.internal, 10.0.0.0/8'})

terminal_backends.local.hermes_subprocess_env(inherit_credentials=True, base_env=None)

terminal_backends.local.hermes_subprocess_env(inherit_credentials=False, base_env=None)

terminal_backends.local.hermes_subprocess_env(inherit_credentials=True, base_env={'MY_PLUGIN_SECRET': 's3cret', 'UNRELATED_VAR': 'keep'})

terminal_backends.local.hermes_subprocess_env(inherit_credentials=True, base_env={'GOOGLE_OAUTH_ACCESS_TOKEN': 'user-value', 'USER_OAUTH_ACCESS_TOKEN': 'user-value', 'GOOGLE_OAUTH_CLIENT_SECRET': 'user-value'})

terminal_backends.local.host_gateway_child_env(None)

terminal_backends.local.routed_terminal_base()

terminal_backends.local.served_model_cli_env()

terminal_backends.local.served_profile_child_env(None, target_home=None, inherit_credentials=False, own_profile=None, template_env=None)

terminal_backends.local.stop_foreground_scopes()

terminal_backends.local.strip_launch_profile_env({'PATH': '/some/custom/bin'}, None, routed=None, bridged_terminal=True)

terminal_backends.local.strip_launch_profile_env({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONHOME': '/opt/hermes-venv'}, None, routed=None, bridged_terminal=True)

terminal_backends.local.strip_launch_profile_env({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/ferrmes/test-kit/venv/lib/python3.14/site-packages:/home/user/my-lib'}, None, routed=None, bridged_terminal=True)

terminal_backends.local_env_policy._bootstrap_token_env_now()

terminal_backends.local_env_policy._build_adapter_secret_env()

terminal_backends.local_env_policy._build_provider_env_blocklist()

terminal_backends.local_env_policy._buzz_terminal_context_active()

terminal_backends.local_env_policy._config_credential_env_refs({})

terminal_backends.local_env_policy._config_credential_env_refs({'model': 'x'})

terminal_backends.local_env_policy._config_credential_env_refs({'_config_version': 60})

terminal_backends.local_env_policy._config_credential_env_refs({'model': 'test-model'})

terminal_backends.local_env_policy._config_declared_key_envs({})

terminal_backends.local_env_policy._config_declared_key_envs(60)

terminal_backends.local_env_policy._config_declared_key_envs([])

terminal_backends.local_env_policy._config_declared_key_envs('x')

terminal_backends.local_env_policy._expanded_key_env_pointers(frozenset([]))

terminal_backends.local_env_policy._home_adapter_secret_env()

terminal_backends.local_env_policy._home_declared_key_env()

terminal_backends.local_env_policy._is_always_strip('TZ')

terminal_backends.local_env_policy._is_always_strip('GH_TOKEN')

terminal_backends.local_env_policy._is_always_strip('BAD')

terminal_backends.local_env_policy._is_always_strip('FOO')

terminal_backends.local_env_policy._is_always_strip('BAR')

terminal_backends.local_env_policy._is_hermes_internal_secret('TZ')

terminal_backends.local_env_policy._is_hermes_internal_secret('GATEWAY_RELAY_SECRET')

terminal_backends.local_env_policy._is_hermes_internal_secret('BAD')

terminal_backends.local_env_policy._is_hermes_internal_secret('FOO')

terminal_backends.local_env_policy._is_hermes_internal_secret('BAR')

terminal_backends.local_env_policy._is_op_vault_auth('TZ')

terminal_backends.local_env_policy._is_op_vault_auth('BAD')

terminal_backends.local_env_policy._is_op_vault_auth('FOO')

terminal_backends.local_env_policy._is_op_vault_auth('BAR')

terminal_backends.local_env_policy._is_provider_env_blocklisted('FOO_B2', None)

terminal_backends.local_env_policy._is_provider_env_blocklisted('BUZZ_AUTH_TAG', None)

terminal_backends.local_env_policy._is_provider_env_blocklisted('VALID_KEY', None)

terminal_backends.local_env_policy._is_provider_env_blocklisted('SKILL_KEY', None)

terminal_backends.local_env_policy._is_provider_env_blocklisted('CONFIG_KEY', None)

terminal_backends.local_env_policy._is_terminal_first_party_env('TZ')

terminal_backends.local_env_policy._is_terminal_first_party_env('BAD')

terminal_backends.local_env_policy._is_terminal_first_party_env('FOO')

terminal_backends.local_env_policy._is_terminal_first_party_env('BAR')

terminal_backends.local_env_policy._left_core_env(secrets_only=True)

terminal_backends.local_env_policy._left_core_env(secrets_only=False)

terminal_backends.local_env_policy._matches_terminal_first_party_prefix('TZ')

terminal_backends.local_env_policy._matches_terminal_first_party_prefix('BUZZ_AUTH_TAG')

terminal_backends.local_env_policy._matches_terminal_first_party_prefix('BAD')

terminal_backends.local_env_policy._matches_terminal_first_party_prefix('FOO')

terminal_backends.local_env_policy._matches_terminal_first_party_prefix('BAR')

terminal_backends.local_env_policy._per_call_secret_env()

terminal_backends.local_env_policy._platform_gate_env_prefixes()

terminal_backends.local_env_policy._plugin_terminal_env_strip_folded()

terminal_backends.local_env_policy._plugin_terminal_env_strip_keys()

terminal_backends.local_env_policy._provider_profile_secret_env()

terminal_backends.local_env_policy._raw_config_behind_effective()

terminal_backends.local_env_policy._registered_adapter_secret_env()

terminal_backends.local_env_policy._registry_adapter_secret_env()

terminal_backends.local_env_policy._secret_source_bootstrap_env(None)

terminal_backends.local_env_policy._snake_field('model')

terminal_backends.local_env_policy._snake_field('backend')

terminal_backends.local_env_policy._snake_field('default')

terminal_backends.local_env_policy._snake_field('provider')

terminal_backends.local_env_policy._snake_field('base_url')

terminal_backends.local_env_policy._snake_field('home_mode')

terminal_backends.local_env_policy._snake_field('isolation')

terminal_backends.local_env_policy._snake_field('personality')

terminal_backends.local_env_policy._static_gate_env_prefixes()

terminal_backends.local_env_policy.carry_gateway_profile_pin({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONUTF8': '1', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.carry_gateway_profile_pin({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin', 'HOME': '/home/user', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.carry_gateway_profile_pin({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/my-lib', 'PYTHONUTF8': '1', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.carry_gateway_profile_pin({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/my-lib', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.carry_gateway_profile_pin({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin', 'HOME': '/home/user', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.carry_gateway_profile_pin({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/some/custom/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/root/.local/bin', 'HERMES_REAL_HOME': '/root', 'HOME': '/root', 'TMPDIR': '/root/.hermes/cache/scratch', 'TMP': '/root/.hermes/cache/scratch', 'TEMP': '/root/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/root/.hermes/cache/scratch'})

terminal_backends.local_env_policy.carry_gateway_profile_pin({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/my-lib', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.is_profile_gate_env('QQ_ALLOWED_USERS', None)

terminal_backends.local_env_policy.is_profile_gate_env('TZ', frozenset(['API_SERVER', 'BLUEBUBBLES', 'DINGTALK', 'DISCORD', 'EMAIL', 'FEISHU', 'GATEWAY', 'HOMEASSISTANT', 'LOCAL', 'MATRIX', 'MATTERMOST', 'MSGRAPH_WEBHOOK', 'QQ', 'QQBOT', 'RELAY', 'SIGNAL', 'SLACK', 'SMS', 'TELEGRAM', 'WEBHOOK', 'WECOM', 'WECOM_CALLBACK', 'WEIXIN', 'WHATSAPP', 'WHATSAPP_CLOUD', 'YUANBAO']))

terminal_backends.local_env_policy.is_profile_gate_env('QQ_ALLOW_ALL_USERS', None)

terminal_backends.local_env_policy.is_profile_gate_env('QQBOT_ALLOWED_USERS', None)

terminal_backends.local_env_policy.is_profile_gate_env('DINGTALK_ALLOWED_USERS', None)

terminal_backends.local_env_policy.strip_supervised_process_identity({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONUTF8': '1', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.strip_supervised_process_identity({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin', 'HOME': '/home/user', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.strip_supervised_process_identity({'PATH': '/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/my-lib', 'PYTHONUTF8': '1', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.strip_supervised_process_identity({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/my-lib', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.strip_supervised_process_identity({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin', 'HOME': '/home/user', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.local_env_policy.strip_supervised_process_identity({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/some/custom/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/root/.local/bin', 'HERMES_REAL_HOME': '/root', 'HOME': '/root', 'TMPDIR': '/root/.hermes/cache/scratch', 'TMP': '/root/.hermes/cache/scratch', 'TEMP': '/root/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/root/.hermes/cache/scratch'})

terminal_backends.local_env_policy.strip_supervised_process_identity({'PATH': '/home/user/ferrmes/test-kit/venv/bin:/usr/bin:/bin:/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin', 'HOME': '/home/user', 'PYTHONPATH': '/home/user/my-lib', 'HERMES_REAL_HOME': '/home/user', 'TMPDIR': '/home/user/.hermes/cache/scratch', 'TMP': '/home/user/.hermes/cache/scratch', 'TEMP': '/home/user/.hermes/cache/scratch', 'HERMES_SCRATCH_DIR': '/home/user/.hermes/cache/scratch'})

terminal_backends.path_utils.sanitize_task_id_for_path('')

terminal_backends.path_utils.sanitize_task_id_for_path('.')

terminal_backends.path_utils.sanitize_task_id_for_path('..')

terminal_backends.path_utils.sanitize_task_id_for_path('  ')

terminal_backends.path_utils.sanitize_task_id_for_path('a:b')

terminal_backends.path_utils.sanitize_task_id_for_path('a_b')

terminal_backends.path_utils.sanitize_task_id_for_path('!!!')

terminal_backends.path_utils.sanitize_task_id_for_path('@@@')

terminal_backends.terminal_scope._apply_terminal_mapping({}, {'cwd': '/hermes-bridge-probe'})

terminal_backends.terminal_scope._apply_terminal_mapping({}, {'backend': '/hermes-bridge-probe'})

terminal_backends.terminal_scope._apply_terminal_mapping({}, {'ssh_key': '/hermes-bridge-probe'})

terminal_backends.terminal_scope._apply_terminal_mapping({}, {'timeout': '/hermes-bridge-probe'})

terminal_backends.terminal_scope._code_default_terminal_scope()

list(terminal_backends.terminal_scope.bind_terminal_task('20261224_131203_249b2110'))

list(terminal_backends.terminal_scope.bind_terminal_task('20261224_131204_9026a080'))

list(terminal_backends.terminal_scope.bind_terminal_task('20261224_131205_85ee8e5d'))

list(terminal_backends.terminal_scope.bind_terminal_task('20261224_131206_32ac0f15'))

terminal_backends.terminal_scope.bound_terminal_task()

terminal_backends.terminal_scope.build_profile_terminal_scope(pathlib.Path('default'), env_overlay=None)

terminal_backends.terminal_scope.default_terminal_scope()

terminal_backends.terminal_scope.enforce_no_refusal()

terminal_backends.terminal_scope.get_terminal_scope()

terminal_backends.terminal_scope.prepare_profile_terminal_scope(pathlib.Path('default'), env_overlay=None)

terminal_backends.terminal_scope.set_terminal_scope(None, profile_home=None)

terminal_backends.terminal_scope.set_terminal_scope({'TERMINAL_ENV': 'local'}, profile_home='agent-7')

terminal_backends.terminal_scope.set_terminal_scope({'TERMINAL_ENV': 'local'}, profile_home=None)

terminal_backends.terminal_scope.set_terminal_scope({'TERMINAL_ENV': 'docker', 'TERMINAL_DOCKER_ENV': '{'}, profile_home=None)

terminal_backends.terminal_scope.set_terminal_scope({'TERMINAL_ENV': 'docker', 'TERMINAL_DOCKER_IMAGE_PINNED': '0'}, profile_home=None)

terminal_backends.terminal_scope.terminal_env('TERMINAL_CWD', '')

terminal_backends.terminal_scope.terminal_env('TERMINAL_CWD', '~')

terminal_backends.terminal_scope.terminal_env('TERMINAL_ENV', 'local')

terminal_backends.terminal_scope.terminal_env('TERMINAL_CWD', '/root')

terminal_backends.terminal_scope.terminal_env('TERMINAL_TIMEOUT', '180')

terminal_backends.terminal_scope.terminal_env('TERMINAL_SSH_PORT', '22')

terminal_backends.terminal_scope.terminal_env('TERMINAL_VERCEL_IMAGE', '')

terminal_backends.terminal_scope.terminal_env('TERMINAL_DOCKER_ENV', '{}')

utils.env._bare_ipv6_literal('::1')

utils.env._bare_ipv6_literal('[::1]')

utils.env._bare_ipv6_literal('[2001:db8::1]')

utils.env._bare_ipv6_literal('2001:db8::/32')

utils.env._bare_ipv6_literal('[::ffff:127.0.0.1]')

utils.env._bare_ipv6_literal('10.0.0.5')

utils.env._env_number('HERMES_STREAM_RETRIES', 2, int)

utils.env._env_number('HERMES_API_TIMEOUT', 1800.0, float)

utils.env._env_number('HERMES_CHECKPOINT_TIMEOUT', 30, int)

utils.env._env_number('HERMES_STREAM_STALE_GIVEUP', 5, int)

utils.env._env_number('BROWSER_INACTIVITY_TIMEOUT', 120, int)

utils.env._env_number('WHATSAPP_NPM_INSTALL_TIMEOUT', 300, int)

utils.env._env_number('HERMES_NOUS_TIMEOUT_SECONDS', 15, float)

utils.env._env_number('HERMES_STREAM_READ_TIMEOUT', 120.0, float)

utils.env.env_float('HERMES_API_TIMEOUT', 1800.0)

utils.env.env_float('HERMES_NOUS_TIMEOUT_SECONDS', 15)

utils.env.env_float('HERMES_STREAM_READ_TIMEOUT', 120.0)

utils.env.env_float('HERMES_CODEX_TTFB_MAX_SECONDS', 0.0)

utils.env.env_float('HERMES_STREAM_STALE_TIMEOUT', 180.0)

utils.env.env_float('HERMES_CODEX_TTFB_TIMEOUT_SECONDS', -1.0)

utils.env.env_float('HERMES_LOCAL_STREAM_STALE_TIMEOUT', 900.0)

utils.env.env_float('HERMES_CODEX_HARD_TIMEOUT_SECONDS', 1500.0)

utils.env.normalize_proxy_env_vars()

utils.env.normalize_proxy_url('')

utils.env.normalize_proxy_url('bob:abc@127.0.0.1:1')

utils.env.normalize_proxy_url('socks5://special:1080')

utils.env.normalize_proxy_url('socks://127.0.0.1:7890')

utils.env.normalize_proxy_url('bob:socks5@127.0.0.1:1')

utils.env.normalize_proxy_url('http://proxy.corp:3128')

utils.env.normalize_proxy_url('bob:qzxqzxqzx@127.0.0.1:1')

utils.env.normalize_proxy_url('bob:pässwörd99@127.0.0.1:1')

utils.env.sanitize_no_proxy_entries('')

utils.env.sanitize_no_proxy_entries('*')

utils.env.sanitize_no_proxy_entries('::1:8080')

utils.env.sanitize_no_proxy_entries('[127.0.0.1]')

utils.env.sanitize_no_proxy_entries('[not-an-ip]')

utils.env.sanitize_no_proxy_entries('example.com,[::1]')

utils.env.sanitize_no_proxy_entries('10.0.0.0/8,*.internal')

utils.env.sanitize_no_proxy_entries('example.com,10.0.0.0/8')

utils.files._rt_value(2)

utils.files._rt_value(8)

utils.files._rt_value(5)

utils.files._rt_value(0)

utils.files._rt_value(60)

utils.files._rt_value(42)

utils.files._rt_value(77)

utils.files._rt_value({})

utils.files._same_yaml_data(2, 2)

utils.files._same_yaml_data(True, 1)

utils.files._same_yaml_data(8, 8)

utils.files._same_yaml_data(0, 0)

utils.files._same_yaml_data(1, 1)

utils.files.safe_json_loads('ok', None)

utils.files.safe_json_loads('{"ok":true}', None)

utils.files.safe_json_loads('{"success":true}', None)

utils.files.safe_json_loads('{"result": "beta"}', None)

utils.files.safe_json_loads('{"result": "alpha"}', None)

utils.files.safe_json_loads('{"result": "gamma"}', None)

utils.files.safe_json_loads('{"bytes_written": 4}', None)

utils.files.safe_json_loads('{"bytes_written": 1}', None)

utils.text.sanitize_display_text('')

utils.text.sanitize_display_text('_count_r\x1b[13;2:3uows\tindent\n\x00two\x7f')

utils.text.sanitize_display_text('hello \x1b[2J\x1b]0;pwned\x07 world \x9b31m red\x07')

utils.text.sanitize_display_text("Peer 'mini' has its Bot Chat open, so the message went into that chat (session bot-chat) and is answered there. The reply cannot come back on this call. Do NOT resend.")

utils.text.strip_ansi('')

utils.text.strip_ansi('ls')

utils.text.strip_ansi('hi\n')

utils.text.strip_ansi('halt')

utils.text.strip_ansi(' true')

utils.text.strip_ansi(' echo')

utils.text.strip_ansi('exit 3')

utils.text.strip_ansi('reboot')

utils.text.strip_tool_metadata_text('d')

utils.text.strip_tool_metadata_text('label')

utils.text.strip_tool_metadata_text('Label')

utils.text.strip_tool_metadata_text('object')

utils.text.strip_tool_metadata_text('string')

utils.text.strip_tool_metadata_text('item_id')

utils.text.strip_tool_metadata_text('Item Id')

utils.text.strip_tool_metadata_text('read_itemArguments')

utils.text.strip_unicode_tags('')

utils.text.strip_unicode_tags('d')

utils.text.strip_unicode_tags('label')

utils.text.strip_unicode_tags('Label')

utils.text.strip_unicode_tags('object')

utils.text.strip_unicode_tags('string')

utils.text.strip_unicode_tags('item_id')

utils.text.strip_unicode_tags('Item Id')

utils.urls._hostname_of(None)

utils.urls._hostname_of(urllib.parse.ParseResult('', 'api.z.ai', '', '', '', ''))

utils.urls._hostname_of(urllib.parse.ParseResult('', '127.0.0.1', '', '', '', ''))

utils.urls._hostname_of(urllib.parse.ParseResult('', 'localhost', '', '', '', ''))

utils.urls._hostname_of(urllib.parse.ParseResult('', 'b.example', '', '', '', ''))

utils.urls._hostname_of(urllib.parse.ParseResult('', 'gw.example', '', '', '', ''))

utils.urls._hostname_of(urllib.parse.ParseResult('', 'lab.example', '', '', '', ''))

utils.urls._hostname_of(urllib.parse.ParseResult('', 'opencode.ai', '', '', '', ''))

utils.urls._parse_base_url('')

utils.urls._parse_base_url('api.z.ai')

utils.urls._parse_base_url('127.0.0.1')

utils.urls._parse_base_url('localhost')

utils.urls._parse_base_url('b.example')

utils.urls._parse_base_url('gw.example')

utils.urls._parse_base_url('lab.example')

utils.urls._parse_base_url('opencode.ai')

utils.urls.base_url_host_matches('', 'azure.com')

utils.urls.base_url_host_matches('api.z.ai', 'api.z.ai')

utils.urls.base_url_host_matches('', 'opencode.ai')

utils.urls.base_url_host_matches('', 'moonshot.ai')

utils.urls.base_url_host_matches('', 'moonshot.cn')

utils.urls.base_url_hostname('')

utils.urls.base_url_hostname('api.z.ai')

utils.urls.base_url_hostname('127.0.0.1')

utils.urls.base_url_hostname('localhost')

utils.urls.base_url_hostname('b.example')

utils.urls.base_url_hostname('gw.example')

utils.urls.base_url_hostname('lab.example')

utils.urls.base_url_hostname('opencode.ai')

utils.urls.base_url_origin('')

utils.urls.base_url_origin('https://a.example/v1')

utils.urls.base_url_origin('https://b.example/v1')

utils.urls.base_url_origin('http://127.0.0.1:1/v1')

utils.urls.base_url_origin('https://lab.example/v1')

utils.urls.base_url_origin('https://solo.example/v1')

utils.urls.base_url_origin('http://gw.example.com/v1')

utils.urls.base_url_origin('http://127.0.0.1:8080/v1')

utils.urls.base_url_path('https://a.com/8443')

utils.urls.base_url_path('https://a.com/x_y/v1')

utils.urls.base_url_path('https://a.com/x/y/v1')

utils.urls.base_url_path('https://a.example/v1')

utils.urls.base_url_path('https://gw.example/a/v1')

utils.urls.base_url_path('https://gw.example/b/v1')

utils.urls.base_url_path('https://openrouter.ai/api/v1')

utils.urls.base_url_path("<magicmock name='mock.base_url' id='139971936369504'>")

utils.urls.same_base_url_origin('', 'https://lab.example/v1')

utils.urls.same_base_url_origin('https://a.example/v1', 'https://a.example/v1')

utils.urls.same_base_url_origin('', 'https://gw.example/a/v1')

utils.urls.same_base_url_origin('', 'http://localhost:8000/v1')

utils.urls.same_base_url_origin('', 'https://gw.example:8443/a/v1')
