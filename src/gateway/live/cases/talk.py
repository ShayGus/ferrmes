"""The calls that tests of Hermes do. `test-kit/record_cases.py` writes this file."""

import agent.display
agent.display._CuteRow.__new__(agent.display._CuteRow, '┊ 💻 $         ls', '💻', '$', 'ls')

import agent.display
agent.display._clean_shell_segment('ls')

import agent.display
agent.display._cute_bridge_rows('terminal', {'command': 'ls'})

import agent.display
agent.display._cute_row('💻', 'terminal', 'ls')

import agent.display
agent.display._cute_trunc('ls')

import agent.display
agent.display._detect_tool_failure('terminal', None)

import agent.display
agent.display._get_cute_tool_message('terminal', {'command': 'ls'}, 0.5, None)

import agent.display
agent.display._get_skin()

import agent.display
agent.display._oneline('ls')

import agent.display
agent.display._preview_bridge_call('tool_call')

import agent.display
agent.display._preview_bridge_call('tool_search')

import agent.display
agent.display._preview_bridge_call('tool_describe')

import agent.display
agent.display._preview_shell('code')

import agent.display
agent.display._preview_shell('command')

import agent.display
list(agent.display._scan_quoted('ls'))

import agent.display
agent.display._split_shell_compound('ls')

import agent.display
agent.display._split_shell_words('ls')

import agent.display
agent.display._strip_shell_pipe_tail('ls')

import agent.display
agent.display._tail_trunc('ls', 0)

import agent.display
agent.display._tool_verb('terminal')

import agent.display
agent.display.bridge_tool_labels('terminal', {'command': 'ls'})

import agent.display
agent.display.build_tool_preview('terminal', {'command': 'ls'}, None)

import agent.display
agent.display.get_cute_tool_message('terminal', {'command': 'ls'}, 0.5, None)

import agent.display
agent.display.get_skin_tool_prefix()

import agent.display
agent.display.get_tool_verb('terminal')

import agent.display
agent.display.redact_tool_args_for_display('terminal', {'command': 'ls'})

import agent.display
agent.display.summarize_shell_command('ls')

import agent.display
agent.display.tool_labels_for_call('terminal', {'command': 'ls'})

import agent.i18n_layers
agent.i18n_layers.clear_cache()

import agent.i18n_layers
agent.i18n_layers.flatten('⚠️  DANGEROUS COMMAND: {description}', 'approval.dangerous_header', {})

import agent.i18n_layers
agent.i18n_layers.flatten('      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny', 'approval.choose_long', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}'})

import agent.i18n_layers
agent.i18n_layers.flatten('      [o]nce  |  [s]ession  |  [d]eny', 'approval.choose_short', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}', 'approval.choose_long': '      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny'})

import agent.i18n_layers
agent.i18n_layers.flatten('      Choice [o/s/a/D]: ', 'approval.prompt_long', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}', 'approval.choose_long': '      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny', 'approval.choose_short': '      [o]nce  |  [s]ession  |  [d]eny'})

import agent.i18n_layers
agent.i18n_layers.flatten('      Choice [o/s/D]: ', 'approval.prompt_short', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}', 'approval.choose_long': '      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny', 'approval.choose_short': '      [o]nce  |  [s]ession  |  [d]eny', 'approval.prompt_long': '      Choice [o/s/a/D]: '})

import agent.i18n_layers
agent.i18n_layers.flatten('      [o]nce  |  [d]eny', 'approval.choose_smart_deny', {'approval.dangerous_header': '⚠️  DANGEROUS COMMAND: {description}', 'approval.choose_long': '      [o]nce  |  [s]ession  |  [a]lways  |  [d]eny', 'approval.choose_short': '      [o]nce  |  [s]ession  |  [d]eny', 'approval.prompt_long': '      Choice [o/s/a/D]: ', 'approval.prompt_short': '      Choice [o/s/D]: '})

import agent.i18n_layers
agent.i18n_layers.normalize_language_id('en')

import agent.i18n_layers
agent.i18n_layers.pack_languages()

import agent.i18n_layers
agent.i18n_layers.pack_layer('en', 'core')

import agent.i18n_layers
agent.i18n_layers.pack_surfaces()

import agent.i18n_layers, pathlib
agent.i18n_layers.parse_locale_file(pathlib.Path('/home/user/ferrmes/test-kit/hermes/locales/en.yaml'))

import agent.stream_diag
agent.stream_diag._best_effort('')

import agent.stream_diag
agent.stream_diag._best_effort(None)

import hermes_cli.commands
hermes_cli.commands.normalize_command_name('q')

import hermes_cli.commands
hermes_cli.commands.normalize_command_name('s')

import hermes_cli.commands
hermes_cli.commands.normalize_command_name('v')

import hermes_cli.commands
hermes_cli.commands.normalize_command_name('bg')

import hermes_cli.commands
hermes_cli.commands.normalize_command_name('sb')

import hermes_cli.commands
hermes_cli.commands.normalize_command_name('ts')

import hermes_cli.commands
hermes_cli.commands.normalize_command_name('bp')

import hermes_cli.commands
hermes_cli.commands.normalize_command_name('new')

import hermes_cli.skin_engine
hermes_cli.skin_engine._branding('Poseidon', 'Ψ', 'Fair winds! Ψ', '', '')

import hermes_cli.skin_engine
hermes_cli.skin_engine._branding('Charizard', '✦', 'Flame out! ✦', '', '')

import hermes_cli.skin_engine
hermes_cli.skin_engine._branding('Ares', '⚔', 'Farewell, warrior! ⚔', '', '')

import hermes_cli.skin_engine
hermes_cli.skin_engine._branding('Sisyphus', '◉', 'The boulder waits. ◉', '', '')

import hermes_cli.skin_engine
hermes_cli.skin_engine._branding('Hermes', '☤', 'Goodbye! ☤', '❯', '(^_^)? Available Commands')

import hermes_cli.skin_engine
hermes_cli.skin_engine._build_skin_config({'colors': {'background': '#101010'}, 'name': 'styled'})

import hermes_cli.skin_engine
hermes_cli.skin_engine._build_skin_config({'branding': ['also', 'invalid'], 'colors': ['not', 'a', 'mapping'], 'name': 'broken', 'spinner': 'invalid', 'tool_emojis': ['invalid'], 'tool_prefix': '!'})

import hermes_cli.skin_engine
hermes_cli.skin_engine._build_skin_config({'branding': {'agent_name': 'Custom Agent'}, 'colors': {'banner_title': '#FF0000'}, 'description': 'A custom test skin', 'name': 'custom', 'tool_prefix': '▸'})

import hermes_cli.skin_engine
hermes_cli.skin_engine._build_skin_config({'colors': {'background': '#101010'}, 'customCSS': '.chat-input { font-size: 16px; }', 'name': 'styled'})

import hermes_cli.skin_engine
hermes_cli.skin_engine._build_skin_config({'colors': {'background': '#101010'}, 'customCSS': '\n  .status-bar { background: black; }  \n', 'name': 'styled'})

import hermes_cli.skin_engine
hermes_cli.skin_engine._routed_home_key()

import hermes_cli.skin_engine
hermes_cli.skin_engine._skins_dir()

import hermes_cli.skin_engine
hermes_cli.skin_engine._wings('≈', 'Ψ', '∿', '◌')

import hermes_cli.skin_engine
hermes_cli.skin_engine._wings('◉', '◬', '◌', '⬤')

import hermes_cli.skin_engine
hermes_cli.skin_engine._wings('✦', '▲', '◌', '◇')

import hermes_cli.skin_engine
hermes_cli.skin_engine._wings('⚔', '▲', ('╸', '╺'), '⛨')

import hermes_cli.skin_engine
hermes_cli.skin_engine.get_active_skin()

import hermes_cli.skin_engine
hermes_cli.skin_engine.get_active_skin_name()

import hermes_cli.skin_engine
hermes_cli.skin_engine.get_prompt_toolkit_style_overrides()

import hermes_cli.skin_engine
hermes_cli.skin_engine.list_skins()

import hermes_cli.skin_engine
hermes_cli.skin_engine.load_skin('ares')

import hermes_cli.skin_engine
hermes_cli.skin_engine.load_skin('mono')

import hermes_cli.skin_engine
hermes_cli.skin_engine.load_skin('custom')

import hermes_cli.skin_engine
hermes_cli.skin_engine.load_skin('broken')

import hermes_cli.skin_engine
hermes_cli.skin_engine.load_skin('styled')

import hermes_cli.skin_engine
hermes_cli.skin_engine.load_skin('default')

import hermes_cli.skin_engine
hermes_cli.skin_engine.load_skin('daylight')

import hermes_cli.skin_engine
hermes_cli.skin_engine.set_active_skin('ares')

import hermes_cli.skin_engine
hermes_cli.skin_engine.set_active_skin('daylight')
