import agent.display
import agent.i18n_layers
import agent.stream_diag
import hermes_cli.skin_engine
import pathlib

agent.display._CuteRow.__new__(agent.display._CuteRow, '┊ 💻 $         ls', '💻', '$', 'ls')

agent.display._clean_shell_segment('ls')

agent.display._cute_bridge_rows('terminal', {'command': 'ls'})

agent.display._cute_row('💻', 'terminal', 'ls')

agent.display._cute_trunc('ls')

agent.display._get_cute_tool_message('terminal', {'command': 'ls'}, 0.5, None)

agent.display._oneline('ls')

agent.display._preview_bridge_call('tool_call')

agent.display._preview_bridge_call('tool_search')

agent.display._preview_bridge_call('tool_describe')

agent.display._preview_shell('code')

agent.display._preview_shell('command')

list(agent.display._scan_quoted('ls'))

agent.display._split_shell_compound('ls')

agent.display._split_shell_words('ls')

agent.display._strip_shell_pipe_tail('ls')

agent.display._tail_trunc('ls', 0)

agent.display._tool_verb('terminal')

agent.display.bridge_tool_labels('terminal', {'command': 'ls'})

agent.display.get_cute_tool_message('terminal', {'command': 'ls'}, 0.5, None)

agent.display.get_skin_tool_prefix()

agent.display.redact_tool_args_for_display('terminal', {'command': 'ls'})

agent.display.summarize_shell_command('ls')

agent.i18n_layers.clear_cache()

agent.i18n_layers.flatten('⚠️  DANGEROUS COMMAND: {description}', 'approval.dangerous_header', {})

agent.i18n_layers.flatten('      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny', 'approval.choose_long', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}'})

agent.i18n_layers.flatten('      [o]nce  |  [s]ession  |  [d]eny', 'approval.choose_short', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}', 'approval.choose_long': '      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny'})

agent.i18n_layers.flatten('      Choice [o/s/a/D]: ', 'approval.prompt_long', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}', 'approval.choose_long': '      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny', 'approval.choose_short': '      [o]nce  |  [s]ession  |  [d]eny'})

agent.i18n_layers.flatten('      Choice [o/s/D]: ', 'approval.prompt_short', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}', 'approval.choose_long': '      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny', 'approval.choose_short': '      [o]nce  |  [s]ession  |  [d]eny', 'approval.prompt_long': '      Choice [o/s/a/D]: '})

agent.i18n_layers.flatten('      [o]nce  |  [d]eny', 'approval.choose_smart_deny', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}', 'approval.choose_long': '      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny', 'approval.choose_short': '      [o]nce  |  [s]ession  |  [d]eny', 'approval.prompt_long': '      Choice [o/s/a/D]: ', 'approval.prompt_short': '      Choice [o/s/D]: '})

agent.i18n_layers.normalize_language_id('en')

agent.i18n_layers.pack_languages()

agent.i18n_layers.pack_layer('en', 'core')

agent.i18n_layers.pack_surfaces()

agent.i18n_layers.parse_locale_file(pathlib.Path('/home/user/ferrmes/test-kit/hermes/locales/en.yaml'))

agent.stream_diag._best_effort('')

agent.stream_diag._best_effort(None)

hermes_cli.skin_engine._branding('Poseidon', 'Ψ', 'Fair winds! Ψ', '', '')

hermes_cli.skin_engine._branding('Charizard', '✦', 'Flame out! ✦', '', '')

hermes_cli.skin_engine._branding('Ares', '⚔', 'Farewell, warrior! ⚔', '', '')

hermes_cli.skin_engine._branding('Sisyphus', '◉', 'The boulder waits. ◉', '', '')

hermes_cli.skin_engine._branding('Hermes', '☤', 'Goodbye! ☤', '❯', '(^_^)? Available Commands')

hermes_cli.skin_engine._wings('≈', 'Ψ', '∿', '◌')

hermes_cli.skin_engine._wings('◉', '◬', '◌', '⬤')

hermes_cli.skin_engine._wings('✦', '▲', '◌', '◇')

hermes_cli.skin_engine._wings('⚔', '▲', ('╸', '╺'), '⛨')

hermes_cli.skin_engine.get_prompt_toolkit_style_overrides()

hermes_cli.skin_engine.list_skins()
