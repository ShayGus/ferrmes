# ferrmes

A Rust port of [Hermes Agent](https://github.com/NousResearch/hermes-agent) by Nous Research.

**Status: early work. ferrmes cannot replace Hermes yet.** The first part of the gateway works: the real `hermes` command sends it a question, the model can read and change files and run commands with your permission, and the gateway returns the answer and saves the chat. A person can do the same through a Telegram bot, in WhatsApp, in WhatsApp Business, by email, by SMS and through Relay, see [Telegram in the gateway](#telegram-in-the-gateway), [WhatsApp in the gateway](#whatsapp-in-the-gateway), [WhatsApp Business in the gateway](#whatsapp-business-in-the-gateway), [Email in the gateway](#email-in-the-gateway), [SMS in the gateway](#sms-in-the-gateway) and [Relay in the gateway](#relay-in-the-gateway). Another program can start a turn with a web request, see [Webhooks in the gateway](#webhooks-in-the-gateway), and another AI agent can send a task over Agent2Agent, see [Agent2Agent in the gateway](#agent2agent-in-the-gateway). It has no other tools, no skills and no long-term memory across chats. For storage support, see [the database today](#the-database-today). For chat apps, see [the channels today](#the-channels-today). This repository also holds the test kit that judges the port. ferrmes is not an official Nous Research project.

## Goal

The goal is a program that does what the Hermes command line program does, with less memory and more speed. The reference is Hermes v1.0.8. The first part to port is the gateway. The desktop app is not in scope.

## Contents

| Path | What it is |
| --- | --- |
| `src/`, `tests/` | The `ferrmes` library, a thin program, and their tests |
| `crates/types/` | The `ferrmes-types` library: chats and messages, with one type for each role |
| `crates/storage/` | The `ferrmes-storage` library: the database of a Hermes home |
| `crates/channels/` | The `ferrmes-channels` library and its recorded comparisons with Hermes |
| `crates/tools/` | The `ferrmes-tools` library: the list of tools for the model, the rounds of tool calls, their limits and their saved results |
| `crates/approval/` | The `ferrmes-approval` library: decides which commands and files need a permission, and asks the person |
| `crates/file-tools/` | The `ferrmes-file-tools` library: the tools that read, write, change and search files, and the files that a message names with `@file:` |
| `crates/plugin-library/` | The `ferrmes-plugin-library` library: the Python modules that plugins of Hermes import |
| `crates/python-sys/` | The `ferrmes-python-sys` library: starts the Python inside ferrmes, with the SQLite of ferrmes |
| `crates/plugins/` | The `ferrmes-plugins` library: finds and loads the plugins and the hooks of the gateway |
| `crates/program-folder/` | The program `ferrmes-program-folder`, which makes [the folder in which ferrmes runs](#the-folder-of-the-program) |
| `crates/yaml/` | The `ferrmes-yaml` library: reads `config.yaml` with the values of Hermes |
| `crates/settings/` | The `ferrmes-settings` library: reads `config.yaml` and `.env` for the gateway and chat apps with the rules of Hermes |
| `crates/redact/` | The `ferrmes-redact` library: hides keys and passwords in the log and in texts for people |
| `crates/terminal-tool/` | The `ferrmes-terminal-tool` library: the tool `terminal`, which runs shell commands on this computer |
| `crates/prompt/` | The `ferrmes-prompt` library: the system text, the rules of a project, and the answers of `/context` and `/personality` |
| [`test-kit/`](test-kit/README.md) | Runs the original Hermes tests and recorded sessions against another gateway or store |
| [`AGENTS.md`](AGENTS.md) | Rules for work on the code, for people and AI agents |

## The gateway today

The gateway is the background program behind the `hermes` command. `ferrmes gateway run` takes its place for one Hermes home. When no gateway runs, `hermes` starts the Python one, so start ferrmes first.

These things work with the `hermes` command of Hermes v1.0.8:

- `hermes -z "question"`, `hermes chat -q "question"` and a typed `hermes chat`, with the answer as it comes and Ctrl-C to stop it.
- The tools `read_file`, `write_file`, `patch`, `search_files` and `terminal`. The model gets the results and goes on until it has an answer. The command shows each call as it runs. See [the tools and their permissions](#the-tools-and-their-permissions).
- The system text of ferrmes (ported from Hermes with ferrmes identity in the default `SOUL.md` and system prompt, and the Forged Rust gateway skin in `runtime.describe.skin`), with `SOUL.md`, the rules of the project such as `AGENTS.md`, facts about the folder and the computer, and `agent.system_prompt`. It stays the same for a chat, also after a restart. Built-in skins (`ares`, `mono`, `slate`, `daylight`, `warm-lightmode`, `poseidon`, `sisyphus`, `charizard`) and user skins in `skins/<name>.yaml` work through `display.skin`, falling back to the ferrmes Forged Rust skin and banner art when unset or missing art. Approved brand replacements for oracle tests live in [`brand_decisions.json`](brand_decisions.json).
- The rules in the folders below, also as in Hermes. The first call of a tool that touches such a folder brings its `AGENTS.md`, `CLAUDE.md` or `.cursorrules` with the result. The person does not see this text.
- `--toolsets`, `agent.disabled_toolsets` and `platform_toolsets`, for the tools that ferrmes has.
- The commands `/approve`, `/deny`, `/yolo`, `/approvals`, `/personality` and `/context` in a chat, also in a typed `hermes chat`. The gateway refuses the other commands that Hermes runs in the gateway.
- `ferrmes pairing list`, `approve`, `revoke` and `clear-pending` decide who may write to a bot, like `hermes pairing`. The two programs share the files in `platforms/pairing` and the allowlists in `.env`.
- `ferrmes prompt-size` prints the bytes and characters of the start of each request, like `hermes prompt-size`.
- More than one chat at the same time, and messages that wait for the running one.
- `hermes --resume` continues a saved local chat even after the gateway restarts. It also works with compatible local chats from the Hermes v1.0.8 gateway. A chat with tools goes on too. When the gateway crashed in the middle of a turn, nobody knows what the tools of this turn did. So the gateway does not run the turn again, and the chat takes no new turn until a person discards it, with `/discard` in the chat or with `hermes sessions discard`. The model then reads that this turn was lost. A local chat that an earlier build of this program saved has no open record: it stays in the file and no longer opens. The model gets the active history again. If the gateway cannot read the chat, it returns an error instead of starting an empty chat.
- When the model reaches its output limit, the gateway can ask it to continue up to three times. It discards repetitive cut answers. It also stops an answer, or the thoughts of the model, when they only repeat themselves, and discards a complete answer of that kind from 16,000 characters on. If the connection breaks mid-answer, the gateway asks the model to continue from the text a client could show. With no visible text it retries the request instead. `hermes -z` and `hermes chat -q` show only the final answer, so they also discard the unfinished part on interruption.
- When the model refuses to answer, the person sees the reason. The gateway hides the refused question from the model on later turns. If it cannot save that change, it logs a warning and the model may see the question again.
- The numbers of tokens after each step of an answer, which the command reads for its status bar. Individual counts and totals are capped at 18,446,744,073,709,551,615.
- `hermes gateway status` and `hermes gateway stop`. Hermes knows a gateway by the name of its program, and in [its folder](#the-folder-of-the-program) ferrmes has the name `hermes`.
- `hermes logs`, with the lines about the parts that ferrmes has.
- The same exit codes as Hermes for an answer, an error and a stop.

These things are not ported:

- The other tools of Hermes, such as `process_manage`, web search and the browser. Skills, MCP, memory, images, [connections](#the-channels-today) other than Telegram, WhatsApp, WhatsApp Business, email, SMS, webhooks, the API server, Relay and Agent2Agent, and timed jobs.
- Commands in Docker, over SSH or in another place than this computer.
- Hooks in `config.yaml`. The gateway does not run them. A `pre_tool_call` hook that stops a tool in Hermes stops nothing here. With `--accept-hooks`, the gateway refuses a chat that has hooks. Without it, the chat starts and the hooks do not run.
- Most of what a plugin can add. The gateway [loads plugins](#the-loader-for-plugins), but nothing calls their hooks yet, and they cannot add tools. A plugin can add [a command for Telegram](#telegram-in-the-gateway).
- Chats from before the gateway of Hermes, and going back to Hermes with a chat that ferrmes made. Migration is one-way: ferrmes opens compatible local chats from Hermes v1.0.8, and does not save Hermes settings for Hermes to continue chats that ferrmes created. The messages are in `state.db`.
- Some parts of a saved chat: the title of a local chat and the numbers for each model. A local message that waits while the gateway stops is lost. ferrmes cannot make a chat shorter. A chat that Hermes made shorter goes on, but not if Hermes went on in a new chat.
- Model providers other than custom endpoints that speak the "chat completions" format. See the [supported settings](#contract-of-the-program-today) below.
- Named profiles. ferrmes serves only the default one, or the home in `HERMES_HOME`.
- Backup providers (`hermes fallback add`). Some texts of ferrmes name this command, because they are those of Hermes.
- Shortening a chat to fit the model before trying again. See [how the gateway handles status 413](#when-the-server-returns-status-413).
- Most of the text of a refusal. Hermes also reads there that no money is left, or that a firewall refused the request. ferrmes looks at the status. It reads the text only for the end of a limit, a model that does not exist, and the reason of status 413.
- A separate view of the model’s thoughts as they arrive.
- The [log filter](#keys-in-the-log) does not apply to the questions and answers in a chat. The results of tools have a filter of their own. The gateway separately hides its own API key in model server errors.
- The start of a question, and of a message that is not JSON, in the log.
- Options such as `--yolo` and `--reasoning`. The gateway refuses them with a clear message.
- Windows, where ferrmes does not compile. ferrmes is tested on Linux. On macOS only the storage is tested, and the gateway does not start there, because nobody made [its folder](#the-folder-of-the-program).

In the short check of the test kit, 52 of 101 gateway tests pass and 0 of 4 recorded sessions are the same. The sessions were recorded with all tools, skills and the memory of Hermes. The 12 sessions in [`golden_local_agent`](test-kit/sessions/golden_local_agent/) were recorded with only the tools for files and commands, and all 12 are the same.

The [gateway and storage test tool](test-kit/README.md#parity-of-the-gateway-and-the-storage) runs unchanged Hermes tests against Rust. Its saved results and limitations are documented there; the tool does not establish parity with Hermes.

### The tools and their permissions

Each call of a tool goes through the rules of Hermes v1.0.8 before it runs. Most commands and changes of files run at once. A dangerous command, such as `rm -r`, and a change of a sensitive file, such as `~/.bashrc` or `AGENTS.md`, need a permission. Some commands, and changes of files such as a private key or `config.yaml`, are never allowed.

- `approvals.mode` says who gives the permission. With `smart`, the default, a model looks at a dangerous command first. When it does not approve the command, the person decides. With `manual`, the person decides each time. With `off`, nobody is asked.
- The person allows a call one time, for this chat or always, or refuses it. "Always" goes into `command_allowlist` in `config.yaml`.
- Without an answer in `approvals.timeout` seconds, the call does not run. The same is true when nobody can answer, as with `hermes -z`, unless `approvals.single_query_mode` is `approve`.
- When a command in a typed chat runs `sudo` without `SUDO_PASSWORD`, the gateway sends a masked `sudo` password question to connected clients, replays it to a client that joins while it waits, and sends `request.cancel` when it is answered, interrupted, or times out after 120 seconds.
- `/yolo` turns the questions off for one chat, also after a restart. The commands in `approvals.deny` and those that are never allowed do not run even then.
- When `config.yaml` has a mistake, the gateway uses the last good settings. Without any, and when the file can have rules in `approvals.deny`, no command runs.
- A command with half of a surrogate pair (a broken Unicode character) does not run, and the model gets the error of Python. A question about such a command shows the half as `\ud83d`. The log files do not have a line with it: an error on stderr takes its place.

Each call and its result are in `state.db`. Long results go into a file, and the model gets the start of it and the path. ferrmes takes keys out of the results, as `security.redact_secrets` says. The result of a whole turn, which `prompt.receipt` returns, has no keys either: not in the answer, the calls or the results. The live events show the text as the model wrote it.

## The channels today

A channel connects a chat app or another program with the gateway. The gateway starts [Telegram](#telegram-in-the-gateway), [WhatsApp](#whatsapp-in-the-gateway), [WhatsApp Business](#whatsapp-business-in-the-gateway), [email](#email-in-the-gateway), [SMS](#sms-in-the-gateway), [webhooks](#webhooks-in-the-gateway), the [API server](#api-server-in-the-gateway), [Relay](#relay-in-the-gateway) and [Agent2Agent](#agent2agent-in-the-gateway), also at the same time, and runs agent turns for them. **It does not yet start the other connections.** The library exposes them separately. The `whatsapp` and `whatsapp-cloud` setup commands, the `webhook` subscription commands and `pairing` can run without the gateway.

| Connection | What the library handles |
| --- | --- |
| Telegram | Bot setup, long polling, webhooks, private and group messages, topics, media, formatted replies and buttons. A gateway that replaces a disconnected adapter supplies the active channel for its profile through `Gateway::replacement`. |
| WhatsApp | A personal account through `whatsapp-rust`, the local bridge HTTP interface, account files and delivery. The bridge is compiled into ferrmes without Node.js (ferrmes-h03), so setup checks the native transport and SQLite store before pairing and has no npm packages to refresh. Migrating an existing Hermes account requires scanning a new QR code once. The owner tried it with a real account on 2027-01-02: pairing, text, a photo in both directions, a file, a permission for a command, a reply to a message, a restart and the end of the link. Groups and messages from another person are tested only with a local program in the place of the bridge. |
| WhatsApp Business | Meta's hosted Cloud API (Graph API + HTTP webhook with HMAC-SHA256 verification), interactive buttons for command approvals, clarify questions and slash confirmations, media uploads and two-step downloads, read receipts and typing indicators, live allowlists (phone numbers and BSUIDs) and the `ferrmes whatsapp-cloud` setup wizard. |
| Email | IMAP, SMTP, message parsing, attachments, sender checks and replies. The gateway keeps the list of the letters that it saw when a new connection replaces the old one. |
| SMS | Twilio, with the same variables as Hermes: a web hook that checks the signatures, and plain text in parts of at most 1,600 characters. If the client cannot decompress an answer of Twilio, the error names the encoding, such as `gzip`. |
| Webhooks | Signed requests, subscriptions, duplicate delivery, admission and the HTTP response to the sender. The CLI follows redirects to FTP when testing a webhook or sending a batch, as Hermes does. Plugin destinations require a registration lookup through `run_with_plugins`. The standalone CLI does not yet load the Python plugin registry. It rejects plugin targets on subscribe and marks them invalid on list. The integration is tracked in ferrmes-e9y.6.3. |
| Relay | WebSocket setup, provisioning, platform policies, incoming events, media, delivery and reconnects. The default Nous login needs a login in ferrmes, which does not exist yet. Slack parent commands use the built-in command table and query the gateway for plugin commands through `Gateway::has_slack_plugin_command`. Connecting that lookup to the Python registry is pending (ferrmes-e9y.7.3). |
| Agent2Agent | Agent cards, JSON-RPC, streaming updates, task records and push callbacks |
| API server | The routes of Hermes for programs: chats and runs of the agent, in the form of the OpenAI API and in that of Hermes, with the key and profile checks, request limits, health, readiness and metrics |

- The shared part has the form of a message, the splitting of long texts, the removal of Markdown, retries for failed sends, the list of messages that were already seen, [translated notices](crates/channels/src/notices.json), and the folder for files that came in.
- Saved [comparisons with Hermes](test-kit/README.md#answers-for-the-channels-in-rust) check requests, replies, state files, command output, selected notices and log lines.

The shared HTTP clients keep a successful response when its JSON contains a lone surrogate, a non-finite number or an integer outside the supported 64-bit range. A channel sees U+FFFD for each lone surrogate, the strings `"nan"`, `"inf"` or `"-inf"` for non-finite numbers, and decimal text for an oversized integer. This avoids retrying a successful send. The httpx recordings retain the original body and Python's parsed result separately.

Email uses the [six approved replacements](crates/channels/hermes/email_decisions.json) for damaged filenames and body text. The Hermes recordings retain the original values. A malformed boundary that hides all text parts still gives the agent the raw mail. User-facing brand replacements across oracle suites live in [`brand_decisions.json`](brand_decisions.json), while saved Hermes recordings remain untouched and log lines keep Hermes parity (`ferrmes-3fk`).

The library can send SMS without starting the web hook. Sending SMS from timed jobs and tools without a running gateway is still unported, and so is sharing one port across profiles.

## Telegram in the gateway

`ferrmes gateway run` connects a Telegram bot when the Hermes home has a token for it, and a message to the bot starts a turn. The rules, texts and settings are those of Hermes v1.0.8, with the name ferrmes in the texts.

- `TELEGRAM_BOT_TOKEN` in `.env` is enough. A token in `config.yaml` counts only in a `platforms` or `gateway` block with `enabled: true`. `enabled: false` turns the bot off. Without a token, and with `--sessions-only`, the gateway calls nothing at Telegram.
- When the connection fails, the gateway tries again, with longer and longer pauses. A wrong token, or a second gateway with the same token, ends the bot until its settings change or the gateway starts again. While a bot is set up, `--idle-exit` does not stop the gateway.
- A running gateway follows its settings. It looks at `.env` and `config.yaml` every 30 seconds, and at once when a program sends [`reconcile-platforms`](#contract-of-the-program-today), as the dashboard of Hermes does after it saves. A new token starts the bot. `enabled: false`, or a token that goes away, stops it. Another token, or another setting of Telegram, connects it again. The allowlists in `.env` and the home channel need no new connection. The settings of the whole gateway, such as `group_sessions_per_user` and `quick_commands`, count after its next start. Before the bot goes down, a turn has the time of `agent.restart_drain_timeout` to send its answer. After that time the turn still ends, but the chat does not get the answer.
- A message that waits for its turn stays saved with the token that it came with. When the gateway has another token by then, or the sender may not write to the bot any more, the chat gets the answer that it is paused. `/new` starts a new chat.
- Nobody can use a new bot. A stranger who writes to it in private gets a code, and `ferrmes pairing approve telegram <code>` lets them in. `TELEGRAM_ALLOWED_USERS` and the other allowlists of Hermes work too, and with one of them a stranger gets no answer. `unauthorized_dm_behavior` can be `pair`, `ignore` or `decline`. The bot does not answer in an unknown group.
- Each private chat, group, topic and person has its own chat, as `group_sessions_per_user` and `thread_sessions_per_user` say. It goes on after a restart.
- These commands work: `/start`, `/help`, `/new`, `/topic`, `/retry`, `/undo`, `/title`, `/stop`, `/pause`, `/approve`, `/deny`, `/queue`, `/steer`, `/status`, `/context`, `/whoami`, `/profile`, `/sethome`, `/model`, `/reasoning`, `/personality`, `/verbose`, `/footer`, `/mute`, `/yolo`, `/approvals`, `/busy` and `/usage`. The menu of Telegram lists them. The bot says so when a command of Hermes is not in ferrmes yet.
- `/model` shows buttons with the servers of `config.yaml` and the models of each one. When a server of `custom_providers` gives a list of its models, ferrmes writes the list into `config.yaml`, as Hermes does. `/model NAME` checks the name against the list of the server first. `/model SERVER/NAME` takes the model of another server. `--once` is for the next turn, and `--global` is for all chats and changes `config.yaml`. A model with a warning about its price or about the use of your data needs a yes, and so does a new model for a large chat.
- `/reasoning` shows buttons for how much the model thinks. `/reasoning show` and `/reasoning hide` say whether the chat shows the thoughts, and `--global` saves the choice in `config.yaml`.
- `quick_commands` in `config.yaml` adds commands that run in a shell or stand for another command. A plugin adds a command with `ctx.register_command`. The settings of Hermes for admins and users say who may use them, and the menu of Telegram has those of the plugins.
- `@file:PATH`, `@file:PATH:10-20` and `@folder:PATH` in a message give the model that file, those lines or the list of that folder. The path must be in the folder of the chat, and files with secrets are refused. When the files need more than half of the context of the model, the bot refuses the message.
- A chat gets a title from its first message. After the answer, the model finds a better one, and a private topic gets that name. `auxiliary.title_generation.enabled: false` turns this off.
- When a command needs a permission, the bot asks with buttons. `/approve` and `/deny` do the same as text.
- A message during a turn stops it, waits for its end or goes into it, as `display.busy_input_mode` says. A message that comes before the turn has begun only waits. Waiting messages and their retained files survive a stop or crash and run in order after restart. A message that still waits for more text of the same person is lost at a stop, as in Hermes v1.0.8.
- A turn that a stop of the gateway interrupted does not run again by itself. The model reads about it with the next message of the chat, as in Hermes v1.0.8. Only the turn of a chat from before the queue of messages continues after a restart. Crash-left replies are delivered once, and flood-refused or uncertain replies are tracked and completed.
- `streaming.enabled` makes an answer grow in the chat. It is off by default. The `display` settings, for all apps and below `display.platforms.telegram`, say what else the chat shows: the calls of tools, the thoughts, the line below the answer and the warnings. With `display.thinking_progress`, the chat also shows what the model thinks before it calls a tool.
- `channel_overrides` can give a chat a model, a server with a name from [`providers`](#contract-of-the-program-today) and a system text of its own. ferrmes ignores `idle_compact_after_seconds` there, because it cannot shorten a chat yet.
- `/model` can choose a server from `providers` for one chat. If that server is not in the settings any more, the turn goes to the usual server and the bot says so. The choice stays.
- With `gateway.message_timestamps`, the model reads the time of each message of a person. `state.db` keeps the text without it.
- `max_concurrent_sessions` limits how many chats can have a turn at the same time. The chats of the app on the same computer count too.
- The model gets the path of a file that the person sends. A line `MEDIA:<path>` in an answer, also in the answer of a command, sends that file, except for the paths that Hermes refuses. A path without `MEDIA:` sends the file too, but not again after an earlier answer sent it.
- Each text passes the [search for keys](#keys-in-the-log) before it goes to Telegram. The raw error of a model server does not go there.

These parts of Hermes are missing for Telegram: skills, memory, voice, timed jobs, and `@diff`, `@staged`, `@git:` and `@url:` in a message. A model that you choose on a card during a turn starts with the next turn, and `/stop` does not end the background programs of the chat. A `/steer` or a new message does not move a running terminal command to the background.

## WhatsApp in the gateway

`ferrmes whatsapp` links a personal account: it asks a few questions, shows a QR code for the phone, and writes `WHATSAPP_ENABLED=true` into `.env`. Then `ferrmes gateway run` connects the account, and a message to it starts a turn. The rules, texts and settings are those of Hermes v1.0.8, with the name ferrmes in the texts. The commands, permissions, files, waiting messages and saved chats work as in [Telegram](#telegram-in-the-gateway). This is different:

- With `WHATSAPP_MODE=self-chat`, you talk to the agent in the chat with yourself, and its answers begin with a line with its name. With `WHATSAPP_MODE=bot`, other people write to the account. The setup command asks for the mode.
- `ferrmes whatsapp` keeps the link in `whatsapp/session`, so a restart needs no new QR code. `bridge.pid` there names the gateway itself, because the connection runs inside it. When the phone removes the link, `ferrmes whatsapp` makes a new one.
- A stranger who writes in private gets a code for `ferrmes pairing approve whatsapp <code>`. `WHATSAPP_ALLOWED_USERS` and `WHATSAPP_DM_POLICY` work too. ferrmes knows a person by their phone number and by the hidden number (LID) that WhatsApp uses in its place.
- A group gets no answer until `WHATSAPP_GROUP_POLICY` and `WHATSAPP_GROUP_ALLOWED_USERS` allow it. With `WHATSAPP_REQUIRE_MENTION=true`, the agent answers there only to a mention of its number, a reply to its message, a command, or a word of `WHATSAPP_MENTION_PATTERNS`.
- WhatsApp has no buttons and no menu. A person answers a question about a permission with `/approve` or `/deny`, and `/model` shows a list as text.
- Short messages that come right after each other become one message. The first answer quotes the message that it belongs to. `reply_to_mode: off` turns this off.
- The list of tool calls shows each new tool. `display.platforms.whatsapp` changes what the chat shows.

These parts of Hermes are missing for WhatsApp, in addition to those for Telegram: a word in a voice message that calls the agent in a group, profiles that share one gateway, and messages from timed jobs.

## WhatsApp Business in the gateway

`ferrmes whatsapp-cloud` sets up a Meta Cloud API account: it asks for the phone number ID, access token, app secret, WABA ID, verify token and allowlist, and saves them into `.env`. Then `ferrmes gateway run` starts the webhook listener and talks to Meta's Graph API. A business account can run at the same time as a personal WhatsApp account. The rules, texts and settings are those of Hermes v1.0.8, with the name ferrmes in the texts. The commands, permissions, files, waiting messages, saved chats and live setting reloads work as in [Telegram](#telegram-in-the-gateway). This is different:

- `WHATSAPP_CLOUD_PHONE_NUMBER_ID` and `WHATSAPP_CLOUD_ACCESS_TOKEN` enable the channel unless `platforms.whatsapp_cloud.enabled` in `config.yaml` is `false`.
- Meta brings each message to a webhook at `/whatsapp/webhook` on port 8090 (with a `/health` endpoint). `WHATSAPP_CLOUD_WEBHOOK_HOST`, `WHATSAPP_CLOUD_WEBHOOK_PORT` and `WHATSAPP_CLOUD_WEBHOOK_PATH` change that. `WHATSAPP_CLOUD_VERIFY_TOKEN` answers Meta's GET handshake, and `WHATSAPP_CLOUD_APP_SECRET` checks the `X-Hub-Signature-256` signature on every POST (bodies over 3 MB get 413, missing secret gets 503). When `WHATSAPP_CLOUD_WABA_ID` is set, webhooks for another WABA or phone number are ignored. Up to 5,000 seen message IDs are kept in memory to drop Meta retries.
- Only direct messages are handled; group-shaped payloads are dropped, as in Hermes.
- A stranger gets a code for `ferrmes pairing approve whatsapp_cloud <code>` unless an allowlist is set or `unauthorized_dm_behavior` says `ignore` or `decline`. `WHATSAPP_CLOUD_ALLOW_FROM`, `WHATSAPP_CLOUD_ALLOWED_USERS`, `WHATSAPP_CLOUD_ALLOW_ALL_USERS` and `WHATSAPP_CLOUD_DM_POLICY` work as in Hermes, matching both phone numbers and case-sensitive Meta BSUIDs.
- Command approvals use two buttons (Approve and Deny), dropping Approve when a long command cannot be shown in full. Slash confirmations use three buttons (Approve Once, Always Approve, Cancel). Messages cannot be edited after send, so streaming stays off and timeout notices arrive as a new message.
- Files in both directions go through the Graph API `/media` endpoint, and a line `MEDIA:<path>` in an answer sends photos, videos, audio or documents. Local MP3 voice messages are transcoded to Ogg/Opus when `ffmpeg` is on `PATH`, while plain audio files (`is_voice=false`) stay MP3. Text documents up to 100 KB are inlined into the message unless the caption is a slash command. Quoted replies resolve earlier text and media from the local index. `WHATSAPP_CLOUD_HOME_CHANNEL` is the home channel, and `/sethome` sets it.

These parts of Hermes are missing for WhatsApp Business, in addition to those for Telegram: profiles sharing one webhook listener under `/p/<profile>/...`, the `clarify` tool itself (the channel card and button tap handler are built and tested), vision and audio transcription pipelines, and messages from timed jobs.

## Email in the gateway

`ferrmes gateway run` connects to a mailbox when `.env` has `EMAIL_ADDRESS`, `EMAIL_PASSWORD`, `EMAIL_IMAP_HOST` and `EMAIL_SMTP_HOST`. A letter to the mailbox starts a turn, and the answer is a letter. The rules, texts and settings are those of Hermes v1.0.8, with the name ferrmes in the texts.

- The gateway looks for new letters each 15 seconds, or as `EMAIL_POLL_INTERVAL` says. It does not answer a letter that was in the mailbox before the gateway started. After a lost connection it tries again, and then it answers the letters that came in the meantime.
- `EMAIL_ALLOWED_USERS` says who may write, with full addresses. `EMAIL_ALLOW_ALL_USERS=true` allows each person. Without one of them, nobody can use the mailbox. A stranger gets no answer, unless `unauthorized_dm_behavior` of email in `config.yaml` is `pair` or `decline`. With `pair` the stranger gets a code for `ferrmes pairing approve email <code>`.
- A sender address is easy to forge. The gateway takes a letter only when the mail server of the mailbox says in `Authentication-Results` that the sender is real. `EMAIL_AUTHSERV_ID` is the name of that server. `EMAIL_TRUST_FROM_HEADER=true`, or `require_authenticated_sender: false` for email in `config.yaml`, turns this check off. Letters from machines, such as newsletters and automatic replies, start no turn.
- The answer goes into the thread of the letter that started the turn. Each sender address has one chat, also for a letter with another subject. `/new` starts a new chat.
- A file that comes with a letter goes to the model as a path. The model cannot see what a picture shows: it reads that a picture came and where the file is. It can work on the file with commands. Hermes shows the picture to a model that can see it, or gives the model a description. `skip_attachments: true` for email leaves the files out. A line `MEDIA:<path>` in an answer sends that file as an attachment.
- A letter cannot change after it is sent. Thus the answer comes as a whole, also with `streaming.enabled`, and the chat does not show the calls of tools. When a command needs a permission, the gateway asks in a letter, and the person answers with `/approve` or `/deny`.
- The commands, the waiting messages, the settings of a chat and the changes of settings in a running gateway work as for [Telegram](#telegram-in-the-gateway), without the buttons and the menu. `EMAIL_HOME_ADDRESS` is the home channel, and `/sethome` sets it.

The parts that are missing for Telegram are missing for email too. Before it stops, Hermes also writes to each chat with an open turn and to the home channel. ferrmes does not do this yet, for any chat app.

## SMS in the gateway

`ferrmes gateway run` takes SMS through Twilio when `.env` has `TWILIO_ACCOUNT_SID`, `TWILIO_AUTH_TOKEN`, `TWILIO_PHONE_NUMBER` and `SMS_WEBHOOK_URL`. A message to that number starts a turn, and the answer is an SMS. SMS works at the same time as Telegram and email. The rules, texts and settings are those of Hermes v1.0.8, with the name ferrmes in the texts.

- Twilio brings each message to a web hook. ferrmes listens for it at `/webhooks/twilio`, on port 8080 of this computer only. `SMS_WEBHOOK_PORT` and `SMS_WEBHOOK_HOST` change that. `SMS_WEBHOOK_URL` is the public address of the web hook, as in the settings of the number at Twilio.
- ferrmes checks with that address that a message comes from Twilio, and refuses it otherwise. Without the address, `SMS_INSECURE_NO_SIGNATURE=true` turns the check off. Use this only for a test. A message that Twilio brings again within a day starts no second turn, also after a new connection.
- `SMS_ALLOWED_USERS` says who may write, with full numbers such as `+15550111`. `SMS_ALLOW_ALL_USERS=true` allows each person. With `SMS_ALLOWED_USERS`, a stranger gets no answer. Without one of them, a stranger gets a code for `ferrmes pairing approve sms <code>`. `unauthorized_dm_behavior` of SMS in `config.yaml` can be `pair`, `ignore` or `decline`.
- The answer is plain text without Markdown. A long answer goes out in parts with numbers, such as `(1/3)`. Each phone number has one chat.
- An SMS cannot change after it is sent. Thus the chat never shows the calls of tools, also when `display.tool_progress` asks for them. The answer comes as a whole, also with `streaming.enabled`. Only when `display.platforms.sms.streaming` is on too, the start of an answer goes out early, and the rest follows in new messages.
- When a command needs a permission, the gateway asks in an SMS. The person answers with `/approve` or `/deny`, or with "yes" or "no".
- An SMS has no files. For a line `MEDIA:<path>` in an answer, the person reads that the file did not arrive. A picture from the web goes out as its address. ferrmes ignores the files of a message that comes in, as Hermes does.
- The commands, the waiting messages, the settings of a chat and the changes of settings in a running gateway work as for [Telegram](#telegram-in-the-gateway), without the buttons and the menu. `SMS_HOME_CHANNEL` is the home channel, and `/sethome` sets it.

The parts that are missing for Telegram and email are missing for SMS too.

## API server in the gateway

`ferrmes gateway run` opens an HTTP server for programs when the Hermes home has a key for it. A program that can talk with the API of OpenAI can use ferrmes as its model: the base URL is `http://127.0.0.1:8642/v1`. The requests, answers, errors and limits are those of Hermes v1.0.8.

- `API_SERVER_ENABLED=true` and `API_SERVER_KEY` in `.env` turn it on. The key needs at least 16 characters. `API_SERVER_HOST` and `API_SERVER_PORT` change the address. Each request has the header `Authorization: Bearer <key>`. A web page can use the server only when its address is in `API_SERVER_CORS_ORIGINS`.
- Everybody with the key can run commands on this computer through the agent. Thus keep it secret, and use another address than `127.0.0.1` only in a network that you trust.

| Routes | What they do |
| --- | --- |
| `POST /v1/chat/completions` | An answer to a list of messages, as a whole or as a stream. `X-Hermes-Session-Id` continues a chat that ferrmes keeps |
| `/v1/responses` | The same in the form of the Responses API. `previous_response_id` or `conversation` continues a talk. ferrmes keeps the last 100 responses |
| `/v1/runs` | Starts a turn and answers at once. The program asks for its state, follows its events, sends it a message, answers its questions about permissions, or stops it |
| `/api/sessions` | The chats: list, make, read, change, branch and delete them, lock a model for one, and talk in it |
| `/v1/models`, `/api/model/options`, `/v1/capabilities`, `/v1/toolsets` | What the server can do |
| `/health`, `/health/detailed`, `/v1/health` | If the server works |

- Each chat is in `state.db` with the chats of the other channels. `X-Hermes-Session-Key` gives a chat a name that a program chooses, and the same name finds the same chat again.
- With the header `Idempotency-Key`, a program can send a request again after a lost connection. The agent does the work one time, and the program gets the same answer.
- A turn takes the model of `config.yaml`. `gateway.api_server.model_routes` gives names to other models, and `direct_model_requests: true` lets a program ask for a model by its own name.
- At most 10 requests run at the same time, or as many as `gateway.api_server.max_concurrent_runs` says. More get the error 429.
- A request that the gateway accepted is saved. When the gateway stops, the running turn gets time to end, and a request that waits runs after the next start. After a crash in the middle of a turn, `POST /v1/runs/{run_id}/resolve-unknown` says that the work is lost and lets the chat go on. While another program keeps `state.db` busy, a request waits.

These parts of Hermes are missing: pictures, sounds and files in a request, the lists of skills, timed jobs (`/api/jobs`), rooms and the agents of other gateways, Bot Chats, profiles below `/p/<profile>/`, memory, and the questions of the clarify tool. `/v1/toolsets` lists only the tools that ferrmes has. A local program, such as the desktop app, cannot open a chat of the API server yet.

## Webhooks in the gateway

`ferrmes gateway run` takes web requests of other programs, such as GitHub, when `.env` has `WEBHOOK_ENABLED=true` or `platforms.webhook.enabled` in `config.yaml` is `true`. A request starts a turn, and the answer goes where the subscription says. The rules, texts and settings are those of Hermes v1.0.8, with the name ferrmes in the texts.

- A subscription has an address of its own, `/webhooks/<name>`, on port 8644 of each network of this computer. `WEBHOOK_PORT`, or `port` and `host` below `platforms.webhook.extra`, change that. Subscriptions stand below `platforms.webhook.extra.routes` in `config.yaml`, or `ferrmes webhook subscribe` makes them. A running gateway sees those of the command with the next request.
- Each subscription needs a secret: its own `secret`, or `WEBHOOK_SECRET` for all. ferrmes refuses a request without the right signature. It knows the signatures of GitHub, GitLab, Linear, Svix, Standard Webhooks and its own one.
- `prompt` is the text for the model, with parts of the request such as `{issue.title}`. `events`, `filters` and `script` say which requests count and can change them. A text such as `/new` is no command.
- `deliver` says where the answer goes: `log`, `github_comment`, or the name of a chat app with `deliver_extra.chat_id`, and with `message_thread_id` for a topic of Telegram. Without the `chat_id` it goes to the home channel. Today the chat apps are Telegram, WhatsApp, WhatsApp Business, email and SMS. Without a home channel, the sender gets status 503. An answer for an app that is not connected reaches nobody, and so does one for an app that only Relay connects.
- `deliver_only: true` sends the text without a turn. With `mirror_to_session: true`, the agent of that chat knows what the person was told. `coalesce` makes one turn of requests that come soon after each other.
- Each request has a chat of its own, and it ends with the answer. A request that comes again starts no second turn, also after a restart. A turn that a restart stopped goes on.
- `toolsets` gives one subscription its own tools. `platform_toolsets.webhook` says it for all. Nobody can give a permission in such a chat, so a command that needs one does not run. With `approvals.unattended_mode: approve` it runs.

These parts of Hermes are missing for webhooks: `skills` of a subscription, which ferrmes reports in the log, `cron_job` with its `batch`, because there are no timed jobs, other profiles below `/p/<profile>/`, the chat apps that ferrmes does not connect yet, and the hooks of plugins.

## Relay in the gateway

Relay is a program, the connector, that has the bots of several chat apps, such as Telegram, Discord, Slack and WhatsApp. `ferrmes gateway run` connects to it when `.env` has `GATEWAY_RELAY_URL`, or `gateway.relay_url` in `config.yaml` has the address. Then a person talks to ferrmes in each of these apps, and ferrmes needs no bot of its own. The rules, texts and settings are those of Hermes v1.0.8, with the name ferrmes in the texts.

- `GATEWAY_RELAY_PLATFORMS` names the chat apps, such as `telegram,discord`, and `GATEWAY_RELAY_BOT_IDS` their bots. `GATEWAY_RELAY_ID`, `GATEWAY_RELAY_SECRET` and `GATEWAY_RELAY_DELIVERY_KEY` are the credentials. Without them, ferrmes asks the connector for credentials with a login from `gateway.idp`, or from the `GATEWAY_RELAY_IDP_` variables. Hermes can also use its login at Nous Portal for that. ferrmes has no such login yet.
- The connector says who may write. The allowlists of ferrmes and the codes for pairing do not count for its messages.
- With `GATEWAY_RELAY_URL` all messages come through the connector. ferrmes then turns off its own bots, such as the one of `TELEGRAM_BOT_TOKEN`, also when `config.yaml` turns them on, and says so in its log. `GATEWAY_RELAY_ALLOW_DIRECT_PLATFORMS=true` keeps them on beside Relay. Webhooks stay on. With the address only in `config.yaml`, they stay on.
- `enabled: false` for `relay` in `config.yaml` turns the connection off. The bots of ferrmes itself then work as without Relay.
- ferrmes saves a message before it tells the connector that it has it. A message that comes twice starts one turn. After a stop or a lost connection, the waiting messages run and the open answers go out.
- Each chat has the settings of its own app. `display.platforms.discord`, `channel_overrides` and the home channel of Discord are those for a Discord chat, also through Relay. `/sethome` sets the home channel of the app in which a person writes it.
- What a chat shows depends on what the connector can do in that app: an answer that grows, signs on a message, buttons, threads, files, and a card with the steps of the work in Slack. Without buttons, a person answers with `/approve` or `/deny`. One difference from Hermes is open: when the agent writes a text and then uses a tool, Slack can show the card first and the text after it. In Hermes, the text comes first.
- The commands, the waiting messages, the settings of a chat and the changes of settings in a running gateway work as for [Telegram](#telegram-in-the-gateway).

The parts that are missing for the other chat apps are missing for Relay too. Hermes can also end a gateway on a hosted computer while nobody writes, and prepare one before it has an owner. ferrmes does not do this.

## Agent2Agent in the gateway

`ferrmes gateway run` opens an Agent2Agent (A2A) HTTP server when `.env` has `A2A_PORT` or `platforms.a2a.enabled` in `config.yaml` is `true`. Another AI agent can read the Agent Card at `/.well-known/agent-card.json` (and the older `/.well-known/agent.json`), send a task with JSON-RPC (`SendMessage` or `SendStreamingMessage`, plus the older `message/send` and `message/stream` names), watch or cancel a task (`GetTask`, `ListTasks`, `SubscribeToTask`, `CancelTask`), and register a push callback. The requests, answers, events, logs and saved files are those of Hermes v1.0.8, with the name ferrmes in the texts.

- Without a token, the server listens on `127.0.0.1` only (port 9900 by default) and rejects browser-originated requests and non-loopback `Host` headers. With `A2A_PEER_TOKENS` (per-peer `name:token` pairs) or `A2A_BEARER_TOKEN`, it requires `Authorization: Bearer <token>`, can listen on `A2A_HOST`, and checks `A2A_TRUSTED_PEERS` (or `A2A_ALLOW_ALL_USERS=true` for a non-loopback bind). The gateway's own `A2A_ALLOWED_USERS` list does not block authenticated A2A peers.
- Each `contextId` maps to a chat in `state.db` (`agent:main:a2a:dm:<contextId>`) and keeps an audit entry in `a2a_audit.jsonl` and a transcript in `a2a_conversations/<contextId>.jsonl`. Inbound task text is framed as untrusted input from the peer, slash commands in it are plain text, and an answer starting with `[INPUT_REQUIRED]` sets the task state to `TASK_STATE_INPUT_REQUIRED`.
- Outbound replies pass secret and email redaction before leaving the server, even when `security.redact_secrets` is `false`. Push callback URLs follow `security.allow_private_urls` and `HERMES_ALLOW_PRIVATE_URLS`.
- A peer cannot approve a dangerous command in an A2A task; the approval times out and the command does not run unless approvals allow it. Waiting messages survive a stop or crash as in the other channels.

These parts of Hermes are missing for Agent2Agent: forwarding a routed agent to another profile's gateway (`a2a.forward`), the outbound A2A client tools (`a2a_discover`, `a2a_call`, `a2a_list`, `a2a_history`, `a2a_orchestrate`), and the toolsets that ferrmes does not have yet (which are omitted from the Agent Card).

## The database today

`crates/storage` reads and writes `state.db`, the database of Hermes v1.0.8. Python Hermes and ferrmes can each read a database created by the other. [Gateway compatibility](#the-gateway-today) also depends on the settings saved for each chat. The library makes a new file, saves a chat, adds messages to it one by one or as a group, and reads back the chat and its active messages in the order of the stored `messages.id` column. For the gateway it also counts the turns, saves the tokens they used, and starts a chat new. It also saves small values, each under its own key, and tells a person why the file does not open. In older files that store IDs as text, `11022` comes before `5078`.

- Saving a chat again fills missing details and can replace an unknown source. A deleted chat does not come back.
- Messages and assistant tool calls with a provider ID get stable IDs. Within a batch, the store links tool results to matching earlier calls since the last user message. It does not look up calls from earlier writes.
- In the one batch mode ferrmes supports, a group is saved completely or not at all.
- When a value returned by Hermes does not fit its Rust field, look under the column name in the chat or message's `unusual` map. Invalid UTF-8 in a SQLite text column stops the read.
- JSON supports lone surrogate halves, `NaN` and thousands of nested levels. An integer with more than 4,300 digits stops the read when decoding JSON in model settings, message content, tool calls or display metadata. An integer used as the entire message content must fit in a signed 64-bit SQLite integer.
- The [storage comparison](test-kit/README.md#answers-for-the-database-in-rust) checks log messages, levels and logger names against Hermes.

`BackupAdmin` in `ferrmes_storage::backup` copies `state.db`, including committed pages in its write-ahead log. It checks archived copies, reports failed captures, and keeps two checked emergency copies. Restore refuses while the gateway owns the profile or when the snapshot or destination epoch cannot be checked. It keeps the destination's last gateway epoch if the snapshot is older. `ferrmes sessions repair-profiles` uses it. It does not add the full `hermes backup` command.

The other functions of the Hermes storage are not ported: lists of chats, the search commands and screens, general message repair and removal, shorter copies of long chats, routes (except for their repair), tasks and most locks. These parts of the functions above are not ported yet either:

- No command shows `Store::last_open_error` yet. Hermes shows it in chats and in the terminal.
- Hermes can lease a turn. ferrmes does not expose this storage operation yet.
- ferrmes searches for other programs with the open file on Linux, including systems without IPv6, and on macOS. On another system it does not repair a damaged table list or a damaged search index, because it cannot know if somebody uses the file.

### One open file for all parts of a program

`Store::open` gives each part of a program its own `Store`, but all of them use one open file. The rules, limits and log lines are those of Hermes.

- The file closes with its last user. If this close cannot save a deleted log, `Store::close` gives the last user the store back for another try. Until then, a new `Store::open` shares it.
- `Store::close_all` closes all files at the end of the program, and `Store::close_all_in` closes those in a folder that somebody deletes or replaces. A store that works after that opens the file again. After `close_all`, the log gets one warning for each closed file. After `close_all_in`, it gets none.
- Work that still runs on the closed file itself opens it again with a warning, after both calls. If somebody replaced the file in the meantime, this work gets an error.
- A store for a file that somebody replaced gives an error at the next write. A new `Store::open` works with the new file.
- With a write-ahead log, a read does not wait for the writes. Up to 8 connections read one file, and up to 24 in the whole program. When none is free, a read waits half a second, and then it uses the connection that writes.
- `Store::reader_with_wait` gives a read its own wait time for other programs. `Store::long_reader` gives a long read its own connection, for up to four of them at a time.
- `Reader::open` reads a file without a store. It never makes or upgrades a file. `ReadOptions::needs_all_parts` refuses a file that lacks a table or a column, and names it. The first such check of a program can save its list of columns in `cache/schema_columns.json` of that home.
- The log gets the numbers of the readers each minute, a warning when all of them are busy, and a warning when more than four stores with their own connection use one file. The warning names the functions that opened them, from `StoreOptions::opened_by`.

### Saving chats and messages

A new chat keeps an explicit chat profile. Otherwise, `Store::store_owner` finds the database's profile by its path in the Hermes profile tree. An unrelated database has no path-derived owner. A child chat keeps its own values and takes only missing values from its parent. A branch or delegate does not take over the parent's route.

New steer and summary messages carry a display identity. This value matches copies in the transcript and uses the live request when the message carries a summary.

`Store::append_batch` saves a group in one transaction. Its result gives the stored row, ownership version, and whether each message was appended, repaired, or adopted. `Store::append_batch_with` can limit transaction size. On failure it reports the committed rows and message and tool call IDs needed for a retry. A write to a chat that compression closed reports the continuation. Read-only message IDs from old databases can be larger than a SQLite write ID.

### How the file stays safe

The caller passes the profile, Hermes home and database settings to `Store::open` in `StoreOptions`. `DatabaseSettings::from_config` reads the `database` section of `config.yaml`, including `journal_mode`, `cache_size`, `mmap_size`, `temp_store`, `wal_autocheckpoint`, `journal_size_limit` and `synchronous`. With `DatabaseSettings::following`, each new connection reads this file again, so a change counts without a new start. The first store of a file and each `Reader::open` also look at `persistence.provider` again. While nobody can read the file, or the variables that it names, the last settings stay.

- On local disks the store normally uses a write-ahead log (WAL) for recent changes. On network disks it keeps the current mode by default, but `journal_mode: wal` can enable WAL. On disks shared between a virtual machine and its host, such as a Windows disk in WSL, it refuses to enable WAL. Both kinds of shared storage can lack the shared memory WAL needs to prevent corruption. The store keeps an existing WAL even with `journal_mode: delete` because switching modes could lose another writer's changes.
- An open makes the folder, but never the home of a deleted profile. The store can restore the owner's write access inside the supplied Hermes home. It refuses read-only files elsewhere. An empty file or a file that is no database moves aside to a name ending in `.bak`.
- When the store detects a test run, it rejects database paths directly inside `~/.hermes` or `~/.hermes/profiles/<profile>` with `StoreError::TestRun`. It checks for a nonempty `PYTEST_CURRENT_TEST`, `PYTEST_VERSION` or `HERMES_TEST_ISOLATION`. On Linux and macOS it also checks ancestor processes for pytest or the Hermes test runner. Any nonempty value of `HERMES_STATE_DB_GUARD_BYPASS` disables this check, including `0`.
- Opening an older database upgrades its schema in place to version 35 and resolves duplicate chat titles. There is no supported downgrade. The store keeps the chat and message rows. When safety refusals still block a chat, the store can exclude the refused turns at the end of the chat from the model's context and mark the user's messages with a notice. Repair can take several opens, especially for busy chats.
- Opening the file removes the retired CJK index but leaves some older search indexes in use. Check `Store::can_renew_search_index` and call `Store::renew_search_index` to convert them to the more compact layout. Call it again to resume after an interruption. Pass `true` to also try to shrink the file once the indexes are ready.
- An open adds missing tables, columns, indexes and triggers. For a malformed schema the store backs up the file before attempting repair. If SQLite still cannot read the schema after the last repair step edits it, the store stops before running `VACUUM` on the copy. It tries once per path per process and stops after three recorded failures for the same file fingerprint.
- The store stops writes if it detects file replacement, a deleted WAL or database damage. A deleted WAL can contain the only copy of recent messages. The store tries to save it beside the database. If that fails on `Store::close`, the caller gets the store back with the error and can retry before dropping it.
- `Store::create_session`, `Store::open_channel_session`, a message, `Store::fill_editor_folders`, `Store::mark_board_chats` and each change of the search index in `Store::renew_search_index` wait up to 60 seconds for a write lock. Other changes, such as `Store::create_local_session`, and an open wait up to 20 seconds. A separate repair lock can take up to two minutes. After a disk error, a write that did not start yet is tried one time again, and a read of chats, messages or a list of small values three times. `Reader::open_local` tries again only for its first look at the chat; its other reads and the looks at the search index in `Store::can_renew_search_index` and `Store::renew_search_index` have no second try of their own. `Store::renew_search_index` tries a whole step up to three times when another program needs the file or SQLite cannot do its work for a moment.
- `StoreError::sqlite_problem()` returns a [`SqliteProblem`](crates/storage/src/error.rs) for SQLite errors and `None` for most other errors. When another user keeps the file or its connection busy, it returns `SqliteProblem::Busy`. When a closed file does not open again, it returns the problem of that open, or `SqliteProblem::Permanent` if the open has none. For example, saving a chat again with model settings returns an error classified as `SqliteProblem::Damaged` if SQLite reports malformed JSON in the stored settings.
- When a read of chats, messages or a list of small values finds damage, such as malformed JSON, every store in the process refuses further writes to that database path until the process exits. A damaged list of tables does not count, because the next open can repair it. `Reader::open_local` reports damage only at its first look at the chat; its other reads, a small value and the looks at the search index only return the error.
- If the store can detach a damaged search index, it retries the write without it. The next open or a call to `Store::retry_search_index` can rebuild the index when no other program holds the file.
- `Store::search_messages` and `Reader::search_messages` find messages by words, `"parts of a text"`, `AND`, `OR`, `NOT` and `start*`. If no message has the words, the search looks for parts of words, and then for messages with one of the words. A search only in tool results reads the messages themselves, because the word index has only the start of a long result. The index for parts of words and Chinese text leaves out tool results, timed jobs and helper chats. While an index is damaged or not complete, the search reads the messages too. Four searches run at a time for each file, and the others wait. The log names each search that takes at least `search_slow_ms` milliseconds; the `sessions` section of `config.yaml` sets it, and the default is 1,000. A query is a Rust string, so it cannot have half of a surrogate pair.
- Every 50 successful writes the store tries to copy WAL pages into the database without waiting for other users. Every 1,000 successful writes it also tries to merge parts of the search index.

Three differences remain:

- Python stops at JSON with too many levels. The number depends on the size of its stack, and it was about 65,000 in a test. ferrmes reads any number of levels.
- In JSON encoded twice, Python can keep the two halves of a surrogate pair as separate characters. ferrmes joins them into one.
- The manifest beside a saved log has `null` in place of the version of Python.

## The library for plugins today

A plugin of Hermes is a Python program that imports modules of Hermes, such as `hermes_constants`. `crates/plugin-library` has a Python library with the same module names, so the package of Hermes does not have to be on the disk. [The loader](#the-loader-for-plugins) in the gateway uses it, and so does [the separate Python](#the-folder-of-the-program) in the folder of ferrmes.

- The crate embeds the library. `unpack` puts it in a folder, and Python finds it when that folder is in `sys.path`. The module `ferrmes_library` has to be the first import. It works in any Python 3.14, also in a process without ferrmes: a `.pth` file with the folder and the line `import ferrmes_library` does both steps at each start of Python. `REQUIREMENTS` names the Python packages that Hermes v1.0.8 always installs and those that the copied code needs, with the versions of Hermes. `PROJECT` has the same packages as a project of `uv`.
- [`copy_library.py`](crates/plugin-library/copy_library.py) copies the code from Hermes v1.0.8. Nobody changes a file in `library/` by hand. A test compares each file with its checksum.
- A name is copied only when all code behind it is copied too. Hermes often answers with a default value after an error, so code above a missing part could give a wrong answer without an error.
- A name without a copy gives the error `MissingName`, a kind of `ImportError`: `ferrmes does not have hermes_cli.config.load_config of Hermes v1.0.8 yet. It waits for ...`. For a name that is live state itself, the end is `It needs a version of its own for ferrmes.` `hasattr` and `getattr` with a default value give this error too. A name that Hermes does not have gives the error that Python always gives. A module that Hermes also starts as a program, such as `python -m pm.cli`, gives `ferrmes does not have the program pm.cli of Hermes v1.0.8 yet.`
- After `import hermes_cli`, a plugin finds `hermes_cli.config` in Hermes, because the gateway has loaded this module before. The library loads such a module when a plugin asks for it. `from hermes_cli import *` loads all of them. [`loaded_modules.txt`](crates/plugin-library/loaded_modules.txt) has the modules that a gateway of Hermes v1.0.8 had loaded 90 seconds after its first answer, and those that come with the import of their package.
- `from module import *` gives the error when one of the names that it imports in Hermes is missing.
- A plugin extends some classes of Hermes, such as `BasePlatformAdapter`, and writes its own version of inner functions. Such a class is here as soon as Python can make it. Each of its functions that needs a missing part gives the error `MissingName`, and so does each function that calls it. A plugin can already write its own version of these functions. `[[split]]` in [`decisions.toml`](crates/plugin-library/decisions.toml) names these classes. All other classes are complete or missing.
- One Python serves all profiles. `ferrmes_library.HOME` holds the home of the profile that a call is for, and the caller sets it before the call. An unset or empty override leaves the process home in effect. Hermes reads it from `HERMES_HOME` when set. A module gets no profile while Python imports it, because Hermes imports its modules when the gateway starts.
- Copied code starts Python again with `sys.executable`. In the gateway this is the separate Python. The library works in both: in a separate process it reads the files of the profile, and asks the running gateway over its control socket.
- The library never writes `auth.json`, `gateway.pid` and `gateway_state.json`. The code of Hermes that writes them is missing.
- The plugins that we know and the public API of Hermes use 3,430 names of Hermes v1.0.8. The library has 2,008 of them. The others wait for the parts of ferrmes that hold their data.

[`names.json`](crates/plugin-library/library/names.json) is the list of all names:

| Key | What it holds |
|---|---|
| `modules` | For each module of Hermes the names that are `copied`, `own` (an own version of ferrmes) and `missing`, with a space between them. An imported module or package is a name too |
| `ferrmes_files` | Python files of ferrmes itself, with no module in Hermes |
| `moved` | Old module names that Hermes still accepts, and the names that they have now. An entry is also good for all modules in that package |
| `modules`: `missing_members` | The functions of a copied class that are missing, such as `Platform._missing_` |
| `modules`: `submodules` | The modules of a package that a plugin finds in it without importing them |
| `waits_for` | For a missing name that plugins use, and for each missing function of a class: a name behind it that is live state or belongs to the installation of Hermes. It can be the name itself |

### Change the library

Get Hermes v1.0.8 as in [the test kit](test-kit/README.md#make-the-test-environment-one-time). Then, from the root of the repository:

```sh
python3.14 crates/plugin-library/copy_library.py test-kit/hermes          # writes library/ and library.sha256
python3.14 crates/plugin-library/copy_library.py test-kit/hermes --check  # changes nothing, and compares
```

- To add an own version of a name, write it in `own/`, in a file with the path of the module, and run the script. It then also copies the names that waited only for this one. An own version can answer without the live state only when that is the answer of Hermes too.
- Never write an own version of a class that plugins extend, such as `BasePlatformAdapter`, `CDPSupervisor` or `LoginBackend`. Plugins override and call its private methods. Write own versions of the names behind the class, and the script then copies the rest of the class.
- The script stops at each place that it cannot judge, such as a value that changes in memory. `decisions.toml` has the answer for each such place, with a reason.
- `program/pyproject.toml` has the packages of the program folder. When copied code imports one more, add it there. Copy `test-kit/hermes/uv.lock` to `program/uv.lock` first, so that the versions stay those of Hermes. Then run these two commands in `crates/plugin-library`: `uv tool run uv@0.13.5 lock --project program`, and `uv tool run uv@0.13.5 export --project program --frozen --extra all --no-hashes --no-emit-project --no-header --no-annotate -o requirements.txt`. A test compares the two lists.
- After changing the generated library, make the [saved answers of Hermes](test-kit/README.md#answers-for-the-library-for-plugins) again.

### Install a plugin

`ferrmes plugins install SOURCE` accepts a Git URL, `owner/repo` with an optional folder, or a `file://` URL. A name from the catalog does not work yet. The command checks the manifest and scans the files before it puts the plugin into `<home>/plugins`. It saves the source and the revision in `.install-metadata.json`.

| Option | What it does |
| --- | --- |
| `--ref SHA` | Checks out and pins a full 40-character commit ID. A reinstall from the same source keeps the pin unless you give another revision |
| `-f`, `--force` | Replaces the plugin. A reinstall from the same source carries local files over and saves copies of edits to tracked files. It cannot bypass a dangerous scan result |
| `--enable`, `--no-enable` | Answers the enable question. A running gateway can load an enabled plugin without a restart |
| `--allow-removed` | Skips the check for a removed plugin |
| `--no-deps`, `--yes-deps` | `--yes-deps` says yes to [the Python packages](#the-python-and-node-packages-of-a-plugin) without a question. `--no-deps` asks nothing and leaves the plugin off, and it cannot replace a plugin that is on |

- The command asks for the Python packages before it puts the plugin into its place and turns it on. When the packages do not fit, an earlier version stays as it was.
- Before the plugin is in its place, the output has one warning for [each name that the plugin needs and ferrmes does not have](#the-loader-for-plugins). A plugin without such a name gets the output of Hermes.
- After the installation, the command copies the `.example` files, asks for the variables in `requires_env` that are not set, shows `after-install.md` and offers the settings of the plugin. A memory provider becomes the memory of the home and needs no entry in `plugins.enabled`.
- A running gateway loads an enabled plugin at once. The output names each part that needs a new session or a restart. The command waits up to 30 seconds for a gateway that starts or that a plugin blocks. After that, it says that the gateway needs a restart.
- A plugin that asks for rights is installed without them, and the output says so. ferrmes cannot give rights yet.
- As in Hermes, the output shows the address as you typed it, also with a key in it. The `.git/config` of the plugin, the saved source and the errors of Git do not have the key.
- With `HERMES_IGNORE_USER_CONFIG=1`, in the environment or in `<home>/.env`, the command installs nothing and ends with an error, because it could not see the settings of the user.
- Ctrl-C during the download changes nothing. The command shows where it was and ends by the signal, so a script that called it stops too.
- An installation that stops in the middle leaves the same `installs/<id>/publication.json` as in Hermes. The next installation and the next start of the gateway complete or undo it. If they cannot, they change nothing and end with an error, which says how to start without the packages of the plugins. Each program folder has its own `<id>`. ferrmes does not touch what another ferrmes or a Hermes left unfinished in the same home, as in Hermes.
- The command writes the lines of Hermes into `agent.log` and `errors.log` of the home, such as the result of the scan.

The other `hermes plugins` commands are not available yet in ferrmes. A test runs 195 installations and compares the output, the exit code, the log and each file with [saved answers of Hermes](test-kit/README.md#answers-for-plugin-installation).

### The loader for plugins

`crates/plugins` finds the plugins of a home, reads what each one says about itself, decides which ones load and in which order, and calls their `register(ctx)`. The gateway does this at each start, at the moment when Hermes does, and [again when a program asks for it](#loading-plugins-again). Its log has the same lines as Hermes, except for the [check for missing names](#the-check-for-missing-names). Tests compare it with saved answers of Hermes: [97 homes, 15 homes whose plugins come and go, a profile whose folder moves, and 29 rows of calls into plugins](test-kit/README.md#answers-for-the-loader-for-plugins), and [64 gateways](test-kit/README.md#answers-for-the-gateway-in-rust).

The loader looks in these places. When two plugins have the same key, the later place wins. Only a Python package never wins over a folder.

| Place | When it counts |
|---|---|
| The built-in plugins: the folder `plugins` of the program, or the one in `HERMES_BUNDLED_PLUGINS` | Always. Seven categories, such as `memory`, have a search of their own, and the loader leaves them out |
| `<home>/plugins` | Always |
| `.hermes/plugins` of the folder where the program runs | Only when `HERMES_ENABLE_PROJECT_PLUGINS` is `1`, `true`, `yes` or `on`, and never in a gateway. `project_plugins_notice` gives the text that a gateway of Hermes shows in place of these plugins. No session shows it yet |
| Python packages with an entry point in the group `hermes_agent.plugins` | Always |

- A plugin in a folder of the home or the project cannot take the key of a built-in plugin with only the name in its file. Its folder needs the same name too.
- A built-in `backend` loads at once. A built-in `platform` is on, but its code waits. All other plugins need an entry in `plugins.enabled`.
- `plugin.yaml` has version 1 or 2. A folder with a `plugin.json` and no `plugin.yaml` is a package without code (Agent Plugins v1).
- One Python starts with the gateway and ends with it. If native code in a plugin holds Python's interpreter lock, chat, HTTP, control requests and stop signals wait until Python can run again. `atexit` functions of a plugin do not run, as in Hermes.
- Signals go to the gateway. During initial plugin loading, Ctrl-C ends the start when the plugin load returns. During a repair of lost packages, Ctrl-C ends the process at once by the signal and leaves `.repair-incomplete`, as in Hermes. A plugin that sets a handler for a signal gets the same error as in Hermes. [A hook](#the-hooks-of-the-gateway) can set one.
- With `HERMES_SAFE_MODE=1` no plugin loads. The gateway reads this variable and `HERMES_BUNDLED_PLUGINS` when it starts.
- Before it loads a Python plugin, ferrmes reads its source without running it. The log gets a warning with the file, the line and the full name for each name that the library does not have. The warning also says whether the plugin cannot load or loads with less. The check never stops a plugin. [This part](#the-check-for-missing-names) says what it can follow.
- A plugin that logs with `logging` writes into the logs of the gateway, under the name of its logger. [Keys](#keys-in-the-log) are hidden there too.
- To find a fault in a plugin, start the gateway with `HERMES_PLUGINS_DEBUG=1`, or put this into `<home>/.env`. All lines of the loader then go to stderr, with `[plugins]` before each one, and the logs show where the code of a plugin failed. With `logging.level: DEBUG`, `agent.log` has all these lines too.
- After its first search, the gateway writes `<home>/cache/plugin_toolset_keys.json`, which only its owner can read. Its lists of tools and MCP servers are empty, because no plugin can add one yet.
- The variables of `<home>/.env` are in `os.environ` before the first plugin loads, as in Hermes. `.op.env` adds those that nothing else sets, and the `.env` of the administrator wins. Programs that a plugin starts get them too. The gateway reads these files for `os.environ` once, at its start. Those of the other profiles are not there, and the function of Hermes that reads them, `get_secret`, gives the error `MissingName`.
- When a plugin changes `os.environ`, it waits for each thread of Rust that reads a variable at that moment. A library in C that calls `getenv` itself does not take part in this, as in Hermes.
- Each plugin runs with its home as its profile. Two homes can have a plugin of the same name. When no name of a profile leads to its folder any more, the next search gives the error of Hermes and loads nothing.
- A plugin can give a text with half of a surrogate pair. The list of plugins, their errors and their hooks keep it. The log does not have such a line, as in Hermes: an error on stderr takes its place.
- Python has a SQLite of its own. Two copies in one process are not safe: when a plugin closes `state.db`, the system drops the locks of Rust on that file, and another process can write in the middle of a write. So `crates/python-sys` builds the module `_sqlite3` of Python 3.14.9 again, with the SQLite of ferrmes. A test repeats the fault with two copies, and shows that one copy keeps the lock in both journal modes.
- `sqlite3` in a plugin is therefore SQLite 3.55.0, and Hermes has 3.53.1. It has each function and each table module of the one in Hermes, such as the mathematical functions, and `soundex` and `sqlite_dbpage` in addition.

#### The check for missing names

- It looks at each import, at names that the code reads from a module (`config.load_config()`), and at names that the code reads from `ctx`. It follows `ctx` from `register` into the other functions, classes and files of the plugin, also in a list, a dictionary, a property, `*args`, `**kwargs` and `functools.partial`.
- It cannot follow `ctx` into the code of another package (`Thread(args=(ctx,))`), a dataclass, a `NamedTuple`, a generator (also with `contextlib.contextmanager`) or a `match`. It also cannot follow a computed name (`getattr(ctx, name)`). Such a name gives the error `MissingName` when the plugin uses it.
- A name inside a `try` that catches the error, or inside `contextlib.suppress`, counts as a loss that the plugin can survive. A handler that always raises or ends the program catches nothing. The check does not look into a function that the handler calls.
- A name that Hermes v1.0.8 does not have either gets another message, and so does a module whose name the plugin computes.
- It does not read imports that are only for type checking, or a test file that the plugin does not import.
- The check runs at each load. It needs less than a second for a plugin of 10,000 lines, and about seven seconds for one of 80,000 lines.
- The log keeps such a name whole, also when it looks like a key (`fal_key_is_configured`).

#### The Python and Node packages of a plugin

ferrmes and its plugins share one set of Python packages, as in Hermes. [`ferrmes plugins install`](#install-a-plugin) gets them. Tests compare this with [saved answers of Hermes](test-kit/README.md#answers-for-the-packages-of-a-plugin).

- A plugin names its packages in `pyproject.toml`, or in `python_dependencies` of `plugin.yaml`. A `requirements.txt` alone does not count. With `python_runtime: external` the plugin takes care of its own packages.
- The user has to say yes to the packages. Without a terminal the answer is no, unless `--yes-deps` is there. A plugin whose packages are there already gets no question.
- One solution has to fit ferrmes and the plugins that are on in all profiles. The packages that ferrmes needs in one version stay at that version. The others can move.
- A plugin that does not fit changes nothing, and the error names the plugin and the reason.
- The new packages go into a new folder below `<home>/installs/<key>/environments/`. Then the folder, `config.yaml` and the files of the plugin change together or not at all, also when the computer stops in the middle. ferrmes writes nothing into [its own folder](#the-folder-of-the-program).
- When no plugin with packages of its own is left, ferrmes uses only the packages of its own folder again. Hermes makes one more environment with the same packages.
- The gateway and the separate Python take the newest packages when they start. A gateway that runs takes them when it loads a plugin again, but only when no package that it uses already changes or goes away. Otherwise the log says that Hermes needs a restart.
- An old set of packages stays while a program uses it. After that, and not before it is a day old, the next start or the next installation removes it. In its container image, Hermes also restarts an idle gateway that holds an old set. ferrmes does not do this yet.
- A plugin with a `package.json` gets a question of its own, also with `--yes-deps`. After a yes, `npm ci` or `npm install` puts the packages into the `node_modules` of the plugin.
- `uv`, Node and npm do not have to be on the computer. As in Hermes, ferrmes gets its own copies in the versions of `pm/lock.json`, checks their SHA-256 and keeps them in `<home>/tools`. It does not use those of the computer. When it cannot get `uv`, the plugin stays off. When it cannot get Node, the plugin goes on without its Node packages, with a warning.
- With `security.allow_lazy_installs: false`, only an installation that the user asked for gets a program or a package. A repair of lost packages is also possible then.
- When the folder with the packages is lost, the next start or installation makes it again from the saved versions and says so on stderr. After three failed repairs, it does not try again.
- When the saved record of the packages is damaged, or a repair fails, ferrmes ends with an error that names the folder `<home>/installs/<key>`. Move that folder away, and ferrmes starts without the packages of the plugins. Then install each plugin that needs packages again with `--force`. Hermes names its command `hermes pm repair` there, and ferrmes does not have it.
- Packages that were made for another version of Python do not load. ferrmes warns and starts with the packages of its own folder. The next installation with packages makes them again.

The loader has a part of what Hermes has:

| Part of Hermes | What happens here |
|---|---|
| The plugins that come with Hermes | The loader finds built-in plugins, but ferrmes has none |
| The skills and MCP servers of a package with a `plugin.json` | The package gets the error `MissingName` and does not load |
| `register(ctx)` of a built-in platform | Nothing calls it. The plugin counts as on. When its `tools.py` registers a tool, the warning of Hermes in the log names the missing `register_tool` |
| `register_hook` and `register_middleware` of `ctx` | They work, and [a turn calls them](#hooks-and-middleware). No part of the gateway begins a turn yet |
| `get_config`, `set_config`, `on_unload`, `has_plugin`, `plugin_id`, `profile_name` and `manifest` of `ctx` | They work |
| `register_command` of `ctx` | It works, and [Telegram has the command](#telegram-in-the-gateway). `argument_mode` changes nothing |
| `ctx.inventory` | It works, but its `tools` give the error `MissingName` |
| `hermes_cli.plugins` in a plugin | `discover_plugins` works, and so do the functions that call hooks and middleware. `get_plugin_manager` gives the error `MissingName` |
| `hermes_cli.middleware` in a plugin | `run_llm_execution_middleware` and `apply_tool_request_middleware` give the error `MissingName`. The other functions work |
| `ctx.has_capability` | It says no, as in Hermes for a plugin without a right, and the log has the same line. When the settings give this plugin a right, the plugin gets the error `MissingName`. The settings are those that `ctx.get_config` reads, with those of the administrator and with the good copy |
| All other names of `ctx`, also the private ones such as `_manager`, and `provides_locales` in `plugin.yaml` | The plugin gets the error `MissingName` |
| `plugins.isolation: host` | A plugin with code loads only when it is built-in. The error of the others says why. For a word that Hermes does not know, the log has the warning of Hermes, and the plugins load as with `in_process` |

#### Loading plugins again

The verb `reload-plugins` on the [control socket](#contract-of-the-program-today) unloads all plugins of the home, and finds and loads them again. The programs of Hermes send it after they change a plugin. The answer names the plugins and what each one brings, as in Hermes. Its parts about channels and MCP servers are those of a gateway that has none from a plugin, because a plugin cannot bring one yet.

- The loader takes back what a plugin registered, the last registration first, and calls the functions that the plugin gave to `ctx.on_unload`. When one of them fails, the log has a warning and the others still run. A callback that waits without holding Python leaves chat and `identify` available. The reload reply and `/api/status` wait for the callback. A stop signal closes the chats, but a second signal does not make a blocked reload finish.
- The folders and `config.yaml` are read again. When `config.yaml` has a mistake, the settings from before the mistake stay, and the log has one warning for each change of the file. When it had the mistake at the start already, the settings of [the newest good copy](#contract-of-the-program-today) count.
- When somebody opened a chat before, the log says `Re-wired plugin handlers on 1 adapter(s)` after a load, one time for new plugins and one time for changed ones. The one channel is that for the chats of this computer.
- The answer comes after the last plugin. The chats go on during that time.
- When the code of a plugin takes longer than `plugins.load_timeout_seconds`, the loader goes on without it. What the plugin registers after that does not count. With `.nan` as this number, each plugin fails, as in Hermes.
- When the system gives no new thread for a plugin, this plugin fails with `can't start new thread`, and the loader goes on with the next one.
- When a plugin raises `KeyboardInterrupt`, the gateway stops without an answer, as in Hermes.
- `manager.py` has one manager for each home, with the ledger of its registrations. A new kind of registration needs one call of `ctx._add` with the function that takes it back. `on_plugin_loaded` and `on_plugins_reloaded` of the manager tell other parts which plugins are new, and which ones changed or went. The gateway listens only for the line about its channels.

#### Hooks and middleware

A hook is a moment at which Hermes calls its plugins. Middleware is a function of a plugin that changes a request or stands around a call. `Loader::turn` begins a turn for one home, and its functions call both with the code of Hermes. The parts of ferrmes that come later use it.

- The functions run in the order in which the plugins registered them. The caller gets each answer that is not `None`, in this order. A name that Hermes does not know gives a warning, and the function still counts.
- A function gets only the values that it asks for. `**kwargs` asks for all of them.
- An error of a function is only in the log, and the next function runs. `pre_tool_call` is the exception: there, an error blocks the tool.
- `plugins.hook_callback_timeout` is the number of seconds that a function has. The default is 30, the highest value is 600, and 0 takes the limit away. It counts for the hooks for which Hermes has a limit. A function that is late gives no answer, and the turn goes on without it.
- An `async` function runs too. `Turn::ainvoke_hook` waits for it without a thread, and `Turn::invoke_hook` blocks until it ends.
- All calls of a turn share the context variables of Python, and an event is the same object for each function. `Turn::copy` gives the variables to another thread.
- Each home calls only its own plugins.
- `has_hook` and `has_middleware` search for the plugins when nobody did before. `hook_unused_nowait` never waits.

#### The settings of a plugin

`ctx.get_config` reads a value below `plugins.entries.<plugin>.settings` in the `config.yaml` of the profile that the call is for. When it is not there, it reads the older place `config` beside `settings`. `ctx.set_config` writes a value into `settings`.

- A key is a name such as `retry.policy`. A key that leads to another part of the file gives a `ValueError` and a warning in the log.
- `${NAME}` gets its value from `.env` or from the environment of the gateway. The settings of the administrator come on top. Both also count for `plugins.enabled` and `plugins.disabled`.
- `set_config` uses the code of Hermes for the file. It keeps comments, the order and each `${NAME}`, and it waits for other processes that write the file.
- It writes nothing when the file has a mistake, when the administrator owns the setting, or when a package manager owns the installation. The plugin gets the error of Hermes.
- While the file has a mistake, `get_config` gives the values from before, or those of the newest good copy.

These differences from Hermes remain:

- After a change in `.env`, a plugin gets the new value at once. In Hermes it gets it after the next message or reload.
- A plugin can save bytes or a set. ferrmes writes them as Hermes does, but [it cannot read such a file again](#contract-of-the-program-today). The values from before stay until somebody removes that setting.
- Hermes writes a warning when a `${env:NAME}` has no value. ferrmes does not.
- `HERMES_CONFIG_BACKEND` with another value than `file` gives the error `MissingName` when a plugin saves a setting.

### The hooks of the gateway

A hook is a folder in `<home>/hooks` with a `HOOK.yaml`, which has its `name` and `events`, and a `handler.py` with a function `handle(event_type, context)`. It can be an `async def`. A hook is no plugin: no setting turns it on or off, and safe mode loads it too. Two tests compare the hooks with saved answers of Hermes: [37 starts of a gateway](test-kit/README.md#answers-for-the-gateway-in-rust), and [events for the profiles of one gateway](test-kit/README.md#answers-for-the-loader-for-plugins).

- The gateway loads the hooks at its start, after the plugins. Then the state file says `running` in place of `starting`, and the hooks get `gateway:startup` with the context `{"platforms": []}`. No chat app runs in the gateway yet, so the list is empty.
- First the handlers for the name of an event run, then those for `gateway:*`. The gateway prints the lines of Hermes, such as `[hooks] Loaded hook 'log' for events: ['gateway:startup']`. An error in a handler is one more line.
- **The gateway sends no other event yet.** `Loader::send_to_hooks` in `crates/plugins` can send each event to the hooks of each profile. A profile loads its hooks with its first event. It does not give the answers of the handlers to its caller, which `command:*` needs.
- All hooks run on one asyncio loop in the main thread of Python. A task that a handler starts goes on after it. At the end, the gateway cancels the tasks and waits up to ten seconds for them.
- As in Hermes, a hook can end the gateway: with `sys.exit(3)`, with `KeyboardInterrupt`, or with `events` that are not a list. A number in `sys.exit` that a C `int` cannot hold ends it with exit code 1 and the traceback of Hermes. A handler that runs when the gateway stops can finish first.
- A handler that never returns holds up all other hooks. After about two minutes [the watchdog of the hooks](#contract-of-the-program-today) ends the gateway with exit code 75, as in Hermes.
- A hook can handle a signal with `signal.signal`. The gateway follows SIGTERM, Ctrl-C and SIGUSR1 then too, as in Hermes.
- Requests wait while the gateway imports hook modules, and whenever a hook handler or a task that a hook started blocks without awaiting, as in Hermes. While `gateway:startup` awaits, control `identify` says `starting`, HTTP returns 503 with `gateway_not_ready`, and the gateway refuses WebSocket upgrades. The runtime says `ready` only after the startup event returns. If `<home>/hooks` is a file, startup exits with code 1.

### The folder of the program

`gateway run` and `plugins install` need a folder with Python and its packages. Both give the same error if the folder is missing. The other commands of ferrmes need no Python. `ferrmes-program-folder FOLDER` makes the folder from the programs of the last `cargo build`, or brings an older one up to date. It needs [uv](https://docs.astral.sh/uv/) and works only on Linux so far.

| Place | What it is |
| --- | --- |
| `.venv/bin/hermes` | The program ferrmes. A link to it can be anywhere |
| `.venv/bin/python` | A Python 3.14.9 with the SQLite of ferrmes, the library and the packages of Hermes. `sys.executable` names it, also in a plugin |
| `plugins/` | The place for the plugins that come with the program. It is empty: those of Hermes need parts that ferrmes does not have yet |
| `pyproject.toml`, `uv.lock` | The packages of ferrmes. [The packages of the plugins](#the-python-and-node-packages-of-a-plugin) have to fit them |
| `library/` | The library for plugins, in a folder with its checksum as the name. The library of an older ferrmes is removed |

- `.venv` and `plugins` are at the places that the container image of Hermes has below `/opt/hermes`. The folder needs about 420 MB. It can move, and ferrmes writes nothing into it.
- The Python version matches the runtime pin in `pm/lock.json` of Hermes v1.0.8.
- On macOS, libpython and each program that uses it have a full path inside. The step that changes this path is missing, and so is a test.

## Contract of the program today

`ferrmes --version` prints the name and the version. `ferrmes [--profile default] gateway run [--quiet] [--verbose] [--replace] [--force]` starts the gateway. The program has to be in [its folder](#the-folder-of-the-program). Ctrl-C and SIGTERM stop it. The startup banner goes to stdout even with `--quiet`. It names messaging platforms and the cron scheduler, which ferrmes does not run. The options `--idle-exit` and `--sessions-only` are those that the `hermes` command adds when it starts a gateway. The test kit starts ferrmes in this way.

These commands check, repair and shrink `state.db`. Their output, questions, exit codes and files are those of Hermes v1.0.8. The texts name the command `hermes`, as in Hermes; the same words work after `ferrmes`.

| Command | What it does |
| --- | --- |
| `sessions repair` | Repairs a damaged table list or search index. First it makes a backup |
| `sessions recover --source FILE --output NEW` | Copies the chats of a damaged file into a new file, and reports what is lost. The source does not change |
| `sessions repair-profiles` | Finds chats and routes in the file of the wrong profile, and moves them with `--apply` |
| `sessions repair-routing` | Finds chats that lost their place in a chat app, and gives it back with `--apply` |
| `sessions clean-markers` | Clears the marks that an older version saved as the text of an answer |
| `sessions optimize` | Makes the search index and the file smaller |
| `sessions optimize-storage` | Changes the search index to its present form, which needs less space |
| `sessions set-journal-mode {delete,wal}` | Changes the journal of a file that nobody uses |
| `doctor [--fix]` | Checks `state.db`, and repairs it with `--fix` |

- `optimize`, `optimize-storage` and `set-journal-mode` refuse while another program uses the file. `--force` starts the first two in spite of that.
- For some damage, `sessions recover` needs a safe `sqlite3` program in the `PATH`, as Hermes does.
- `doctor` checks only `state.db`. The other checks of `hermes doctor`, `--live` and `--ack` are not ported.
- Where Hermes ends with a traceback of Python, ferrmes prints one line with the same error.

The exit codes of the gateway:

| Exit code | Meaning |
| --- | --- |
| 0 | Ctrl-C while the gateway starts writes only `Gateway stopped.` to stdout. A planned stop (Ctrl-C, `hermes gateway stop`, takeover or idle exit) writes `stopped` to `gateway_state.json`. An unsupervised launch also exits successfully if the existing gateway confirms it serves the profile |
| 1 | Startup failed, a stop took too long, or the gateway received an unplanned SIGTERM (such as a plain `kill`). In the last case it writes `running` so a supervisor can restart it |
| 2 | The arguments are wrong, or the command is not ported |
| 75 | The startup watchdog found a hung start, a hook of the gateway never returned, somebody asked for a restart with SIGUSR1, or another gateway holds the lock or could not confirm whether it serves the profile. A supervised launch also returns 75 when the existing gateway already serves the profile. A supervisor can start it again |
| 78 | Another gateway has the place and will not serve this home. A supervisor must not try again |

The gateway finds its home as Hermes does: `HERMES_HOME`, or `~/.hermes`. The path can have a `~` or a `$NAME`. The gateway uses these settings from `config.yaml`, and takes keys from `.env` and the environment:

| Setting | Use |
| --- | --- |
| `model.default`, `model.base_url`, `model.api_key`, `model.key_env` | The model, its server and the key |
| `model.provider` | `custom`, `auto` or omitted, with a server URL, or the name of a server from `providers` or `custom_providers` |
| `providers`, `custom_providers` | Model servers with a name: the address, the key (`api_key` or `key_env`), `extra_headers`, `extra_body`, the usual model and the size of each model. `provider: custom` with the address of such a server sends its `extra_body` too. If the server has a usual model, this is only for that model and those in `models`. Only servers with `chat_completions` work. ferrmes refuses a turn on a server that needs `key_cmd` or another `api_mode` |
| `model.context_length` | How many tokens the model can read. Without it, the size comes from `model_overrides`, the server in `providers`, a table of known models, or it is 256,000. The gateway stops continuations when the server's prompt token count leaves fewer than 512 tokens |
| `max_concurrent_sessions` | How many chats can have a turn at the same time, in all programs with the same home. 0 or omitted: no limit. The gateway reads it when it starts |
| `agent.api_max_retries` | How many times the gateway sends one request before it gives up or starts a round. Default: 3 |
| `agent.auto_recovery_cycles` | How many rounds follow when the server should be back soon. Default: 5 |
| `agent.offline_wait_minutes` | How long the gateway waits for a network. Default: 360 |
| `agent.empty_response_guard.enabled` | `false` lets the gateway ask three times more after an answer without text, also when two answers in a row show that the model wrote nothing. Default: `true` |
| `agent.restart_drain_timeout` | How many seconds a stop, or a Telegram bot that goes down, waits for running turns. If omitted, the gateway uses `HERMES_RESTART_DRAIN_TIMEOUT` or 0 |
| `agent.restart_after_turn_timeout` | Seconds until the first restart warning. Warnings repeat at this interval or every 30 seconds, whichever is longer. `HERMES_RESTART_AFTER_TURN_TIMEOUT` takes precedence. Default 1800 |
| `agent.gateway_timeout` | A restart ignores turns inactive for this many seconds. Set to 0 for no limit. If omitted, the gateway uses `HERMES_AGENT_TIMEOUT` or 1800 |
| `gateway.unmanaged_idle_exit_seconds` | When a gateway that the command started stops by itself. Default: 600 |
| `gateway.standalone` | `true` lets a non-default profile in `HERMES_HOME` run alongside the user’s gateway if no other gateway serves it. The default profile ignores this setting |
| `gateway.loop_watchdog` | `false` turns the watchdog of the hooks off. Default: `true` |
| `gateway.loop_watchdog_probe_interval_s`, `gateway.loop_watchdog_probe_timeout_s`, `gateway.loop_watchdog_max_strikes` | The seconds between two checks of the hooks, the seconds for an answer, and how many missing answers in a row end the gateway. Default: 30, 10 and 3 |
| `database` | How the gateway opens `state.db`, see [how the file stays safe](#how-the-file-stays-safe) |
| `agent.max_turns` | How many requests to the model one question may need. Without it, there is no limit |
| `agent.system_prompt`, `agent.environment_hint`, `agent.coding_context`, `agent.personalities` | Parts of the system text, see [cli-config.yaml.example](https://github.com/NousResearch/hermes-agent/blob/v1.0.8/cli-config.yaml.example) of Hermes |
| `agent.reasoning_effort`, `agent.reasoning_overrides` | How much the model thinks before it answers |
| `model.reasoning_echo` | `true` sends a field for the thoughts with each older answer, for a server that needs it. Default: `false` |
| `context_file_max_chars`, `context_file_read_timeout` | How much of `SOUL.md` and `AGENTS.md` the model gets, and how long the gateway waits for them |
| `platform_toolsets`, `agent.disabled_toolsets` | The groups of tools that a chat has |
| `approvals`, `command_allowlist` | [The permissions](#the-tools-and-their-permissions) |
| `auxiliary.approval` | The model for `approvals.mode: smart`: `model`, and for another server `provider` with a name from `providers` or `base_url` with `api_key`. Without them, the model of the chat |
| `auxiliary.title_generation` | The model for the titles of chats in Telegram, with the same settings as `auxiliary.approval`, and whether chats get one. Without them, the model of the chat |
| `quick_commands` | [Commands of your own in Telegram](#telegram-in-the-gateway) |
| `model.switch_context_confirm_tokens` | From how many tokens in a chat a new model needs a yes. `0` turns the question off. Default: 100,000 |
| `agent.agent_cache.idle_ttl_secs` | After this many seconds without a turn, a new model needs no such yes. Default: 3,600 |
| `terminal` | How commands run. Only `backend: local` works. With another backend, a chat has no tools for commands and files |
| `file_read_max_chars`, `tool_output`, `timeouts.tools` | The limits of the tools |
| `tool_loop_guardrails`, `agent.stall_guards` | What stops a model that repeats itself |
| `security.redact_secrets`, `security.redact_phone_numbers` | Whether the model and `state.db` get keys and phone numbers from tool results, saved answers, and thoughts. The first one counts only after a new start of the gateway |
| `security.protected_instruction_files`, `security.protected_instruction_extra_patterns` | Which files with rules for the model need a permission |
| `security.approval.transport`, `security.approval.transport_fallback` | Another way to ask about a dangerous command. Only a plugin can bring one, and in ferrmes no plugin can yet. So with another name than `builtin`, a command that needs your answer does not run and nobody is asked, unless the fallback is `builtin`. Questions about files stay in the chat |
| `logging.level` | What `agent.log` has: `DEBUG`, `INFO`, `WARNING`, `ERROR` or `CRITICAL`. Default: `INFO` |
| `logging.max_size_mb`, `logging.backup_count` | When `agent.log` is full, and how many full files stay. Default: 5 and 3 |

A mistake in `config.yaml` does not stop the gateway. It writes a warning and starts with its defaults, and refuses each new chat with `internal error` until the file is correct. A saved chat opens, and its next message gets the reason as its answer. The file is read again for each chat that opens. A wrong value of `model.context_length`, `gateway.unmanaged_idle_exit_seconds` or a setting of `agent` counts as no value. The gateway reads the settings for its stop only when it starts. The gateway does not start when it cannot read `.env`.

The plugins do not lose their settings with such a mistake. The gateway sees a new `config.yaml` within 15 seconds. When it has no mistake, the gateway keeps a copy as `config.yaml.good.<time>` in `backups/config`, as Hermes does. Five of these copies stay. When the gateway starts with a mistake in the file, the plugins get the settings of the newest copy, also of one that Hermes made. If that copy is damaged too, `agent.log` has the same number of warnings as in Hermes, where almost each part reads the file for itself: about 40 at a start, about two in each minute after it, and one for each reload of the plugins. A `config.yaml` that is only a list or a text is a mistake too, but as in Hermes it becomes the newest copy. So the gateway goes on with the settings that it has, and at the next start the plugins have none. The size of the `.disk_reserve` file comes from the newest copy too. The model and the other settings in the table above do not use a copy. In Hermes, some of them do.

Hermes stops working in four cases in which ferrmes goes on: a date anywhere in `config.yaml`, a list as the `gateway` section, a list as the name of the model, and a value of `logging` that has the wrong type.

The storage, the gateway and the channels read `config.yaml` with one reader, `crates/yaml`. It has the rules of YAML 1.1, as Hermes does: `1:30` is 90, `1__0` is 10, `010` is 8, `0o10` is a text, `y` is true, `2026-01-02` is a date, and a whole number can have any length.

As in Hermes, a file that starts with `---` can get the rules of YAML 1.2 instead. That happens when a list or map in brackets holds a text with `:` or `?`, such as `[http://localhost]`, when an anchor has the name of an earlier one, or when a key is empty. Then `yes` is a text, `010` is 10 and `0o10` is 8. `%YAML 1.1` before the `---` prevents it.

These differences remain:

- ferrmes refuses `!!set`, `!!omap`, `!!pairs`, `!!binary`, half of a surrogate pair, and `!!int` with digits of another script. Hermes reads them.
- Hermes also ends a line at U+0085, U+2028 and U+2029, and ferrmes does the same. But ferrmes refuses such a line end in a key. It also refuses one outside a text if the file has brackets such as `[a:b]`.
- Hermes refuses a tab at some places before a key, a list item or a comment. ferrmes reads the file. Inside `{ }` it is the other way round.
- In brackets, ferrmes refuses a `-` that stands alone and some texts with two colons in a row. Hermes reads them. Hermes refuses a key on more than one line, and `['k':v]` if the file has the rules of YAML 1.2. ferrmes reads them.
- ferrmes refuses an alias as a key without a space before the colon, such as `*name: 1`.
- ferrmes refuses a file that is only one text block if a line in it starts with `---`, `...`, `#` or a tab.
- ferrmes refuses a file with more than 250,000 values or 255 levels.
- When Hermes saves the id of a Telegram topic, it writes other values in its own form, such as `90` for `1:30`. ferrmes leaves them as they are.

The older ways to write these settings work too. A model name can be `model: my-model`, or the first non-empty name in `model.default`, `model.model`, `model.name` order. Each of those three fields can also hold an object with `model` (or `default`) and `provider`. Nested providers fill an absent or `auto` section provider, in the same field order; the top-level `provider` fills an absent provider after that.

The server URL is the first non-empty value in this order: `model.base_url`, top-level `base_url`, top-level `api_base`, `model.api_base`. For a server without a name, `CUSTOM_BASE_URL` in `.env` or the environment replaces this address. The first `context_length` with a whole number, in the model section or at the top level, supplies the context size. If no setting names a provider, `HERMES_INFERENCE_PROVIDER` does.

The key comes from `model.api_key` or `model.api`, then the variable named by `model.key_env` or `model.api_key_env`, then the variable that belongs to the host of the server. For example, `api.deepseek.com` gets `DEEPSEEK_API_KEY`. The key of the `model` section goes only to the address in that section. If the section has no key and `providers` has a server at the same address, the key and the `extra_headers` of that server count. Without a key, the server gets no real one. `openrouter.ai` is different: it needs `OPENROUTER_API_KEY` or a server in `providers`, and without a key the turn fails.

The gateway saves a new chat in `state.db` at once, a message before it asks the model, each call of a tool before it runs, its result directly after it, and the answer at the end of the turn. When the file does not open at the start, the gateway ends with code 1, and `gateway_state.json` has `unavailable` as the status of `session_store`. One connection writes, and up to four reads run at the same time. With a write-ahead log, one chat can open while another waits for a writer.

The gateway keeps one `.disk_reserve` file in the Hermes root, shared by its profiles. `runtime.disk_reserve_mb` in the root's `config.yaml` sets the size, 16 MiB by default or 0 to turn it off. The administrator's `config.yaml` in `/etc/hermes` or `HERMES_MANAGED_DIR` can override it. The gateway releases the reserve when opening, reading or writing the live store reports a full disk. A message search releases it only if the search returns the disk-full error. It keeps the reserve if the search can still answer. A command or housekeeping tick also releases it when the root refuses a write. A quota refusal counts as a full disk. The reserve is not a backup of `state.db`.

The gateway arms a startup watchdog before it reads its settings. Set `HERMES_STARTUP_WATCHDOG=0` to disable it, or set `HERMES_STARTUP_WATCHDOG_TIMEOUT_S` to change its 300-second deadline (minimum 30 seconds). In `config.yaml`, `gateway.startup_watchdog` and `gateway.startup_watchdog_timeout_seconds` set these values when the environment does not. The administrator's settings override the profile's settings. During startup, schema changes and repairs can report progress, and long integrity checks renew that report. A hung startup exits with code 75, appends a record and native thread stacks to `logs/gateway-startup-watchdog.log`, and records the exit in `state/gateway.lifecycle.json`. The watchdog stands down once the gateway starts serving.

Two more watchdogs are for a gateway that serves. One asks the loop of [the hooks](#the-hooks-of-the-gateway) again and again whether it still runs, and ends the gateway with code 75 when the answers stay away. The other one ends a stop with code 1 when it takes 60 seconds longer than `agent.restart_drain_timeout`. Before that, each one writes the stacks of all Python threads to `logs/gateway-shutdown-watchdog.log` and to stderr, and the reason to `gateway_state.json` and `state/gateway.lifecycle.json`. Both are threads of Python, as in Hermes. They cannot act while C code of a plugin keeps Python for itself. Hermes also watches the loop from other processes, with `state/gateway.heartbeat` and a socket. ferrmes does not have these two.

If the gateway cannot save a reply, it warns the person and keeps the turn in memory for the next question. After the next successfully saved turn, the model gets the history from `state.db` again, without the lost reply.

A single question (`hermes -z`) stops when the last subscribed client disconnects. Each client can queue up to 16,384 events or 4 MiB per chat. Exceeding either limit drops that chat's queued events and subscription. The turn continues even if the client then disconnects. The client can use `session.resume` after `session.replay_gap`.

If sending a frame stalls for 30 seconds, the gateway stops sending data. If a reply to a request is still pending, it drops the connection without a close code. Otherwise it tries to send close code 1011. The turn can continue while that close is blocked.

Each connection has separate queues for ordinary requests (256 waiting) and `session.interrupt` (8 waiting). Within each queue the gateway sends the previous reply before starting the next request. It handles `gateway.ping` as soon as it reads it. If a request cannot enter its queue, the gateway pauses reading and closes the connection with code 1011 after 60 seconds without room.

A gateway that a supervisor started, such as systemd, does not stop by itself when nobody uses it.

A request that gives no answer is sent again as in Hermes:

- A connection that breaks, or an answer with nothing in it, is tried again after 1 and 2 seconds. `HERMES_STREAM_RETRIES` changes the number of these tries.
- After that, and after an error of the server, status 404, 408 or 429, the request gets `agent.api_max_retries` tries with pauses of about 2 to 3 and 4 to 6 seconds.
- A problem of the connection gets all of this one more time. While nothing takes connections at the address of the server or the proxy, the gateway waits for the network.
- When the server had an error or did not answer in time, up to `agent.auto_recovery_cycles` rounds follow, after about 15, 30 and then 60 seconds. All turns of a chat share these rounds for one hour, until the server answers.
- After an error of the server, one request per minute asks for the whole answer at once, because some servers give the reason only then.
- When a server says that it has no streams, or sends an empty part in place of an answer, the chat asks for whole answers from then on.
- A server that sends only signs of life, and no part of the answer, counts as silent after 3 minutes. For a server on this computer it is 15 minutes.
- An answer without text is asked for up to three more times, after about 5, 10 and 20 seconds, or only once when nothing says that the model wrote something. A model that only thought gets up to two reminders first.

The person sees a line for each pause. The list of all tries comes only when the turn fails. A stop also works during a pause.

The gateway reads a requested pause from the `Retry-After` header first, then from a `retry_after` field in the error. Both accept seconds or an HTTP date. A `retry_after` field alongside `error` counts only for status 429.

A server can say when a rate limit ends without asking for a pause. The gateway keeps its own retry schedule. If the turn fails because of the limit, the gateway shows a future reset time in local time and returns the known reset time in `failure_resets_at` as seconds since the Unix epoch, even if it has passed. [The reset rules](src/gateway/limits.rs) cover fields such as `resets_at`, `reset_at` and `resets_in_seconds`, the headers `x-ratelimit-reset`, `x-ratelimit-reset-requests`, `x-ratelimit-reset-tokens` and selected `anthropic-ratelimit-` headers, and phrases such as `try again in 5 minutes`.

The gateway removes thoughts between `<think>` and `</think>` or [nine other pairs of tags](src/gateway/thoughts.rs) from the final answer and from the text in the chat history. During streaming, it hides a block that starts a line even when a tag arrives in pieces. Mid-sentence, it hides a complete pair, but clients can see the opening tag and text if the closing tag arrives later.

The chat keeps the thoughts beside the answer, without the keys in them. A later request sends them back, but each server gets only the fields that it reads. [The list of servers](src/gateway/reasoning.rs) is the one of Hermes. When a server refuses such a field, the chat asks again without it, and does not send it to this server and model again.

Each continuation's token cap follows Hermes's `boosted_output_cap` rule, using the preceding request's cap or 4096 when it had none. Rate-limit and empty-answer retries carry no cap.

At startup the gateway looks for another gateway of the same user. The shared lock and record live in `$HERMES_GATEWAY_LOCK_DIR`, or in `hermes/gateway-locks` under an absolute `$XDG_STATE_HOME` or `~/.local/state`. The lock directory and supervisor variables can also come from `.env`.

A second gateway normally exits with one of the codes above. It can run alongside a gateway of another Hermes installation or one serving only a different profile. A full gateway can replace an idle `--sessions-only` gateway in the same home.

- `--replace` ends the other gateway and takes its place. The other one must serve this profile, or `gateway.pid` in the home must prove that it is the gateway of this home. It gets 10 seconds to stop. The programs that it leaves behind end too.
- `--force` skips the host gateway and running service checks. The same-home check still applies, including replacement with `--replace` or automatic takeover of an idle `--sessions-only` gateway.
- Without `--force`, a gateway does not start from a shell while its service of systemd runs.

A stop takes no more work: the gateway refuses new connections, closes a connection that sends something, and starts no waiting message. After `agent.restart_drain_timeout` it ends the turns that still run. `gateway.signal_interrupt_grace_timeout` of Hermes has no use here, because a turn of ferrmes ends at once.

SIGUSR1 asks for a restart, as `hermes gateway restart` and `systemctl reload` do. The gateway keeps accepting work while it waits for active turns to finish, subject to `agent.gateway_timeout`. It then shuts down with code 75. A supervisor must start it again.

The gateway writes the log files of Hermes in the folder `logs` of the home, and [hides the keys](#keys-in-the-log) in each line:

| File | Lines | Full at |
| --- | --- | --- |
| `agent.log` | All lines from `logging.level` on | `logging.max_size_mb`. `logging.backup_count` full files stay |
| `errors.log` | Warnings and errors | 2 MB. Two full files stay |
| `gateway.log` | Gateway warnings and errors, plus gateway info messages if enabled for `agent.log` or stderr | 5 MB. Three full files stay |

Each full file gets the suffix `.1`, and older copies move up one number. The programs of Hermes write to the same files and can rename them too. When the gateway cannot open the files, it does not start. When a file cannot be written later, the gateway says so one time on stderr and goes on.

Warnings and errors also go to stderr. `-v` adds the usual lines, `-vv` adds all, and `--quiet` writes nothing there. A gateway that finds another one writes only to `agent.log` and `errors.log`.

The gateway updates `gateway_state.json` at startup, shutdown and each turn boundary. After a minute without an update it refreshes `updated_at` so `hermes gateway status` and the dashboard can tell it is still running. `active_agents` counts running turns.

The gateway requests mode 0777 for a new `gateway.pid` and 0666 for a new `gateway_state.json`, subject to the system's file creation rules. Updates preserve the existing state file's permissions.

The control socket is `gateway.sock` in the home. If the path is too long for a socket, or the file system cannot have a private one, the socket is in a private folder with a short path, and `gateway.sock.path` in the home names it. It answers `identify`, `status`, `active-work`, `rescan-profiles`, `session-ticket`, `reconcile-platforms` and [`reload-plugins`](#loading-plugins-again). `reconcile-platforms` makes the gateway read the settings of [Telegram](#telegram-in-the-gateway) at once. The answer says what the bot did since the answer before, and its state. After 10 seconds it says what the gateway still does. The usual fallback folder has a fixed name for each home and remains after shutdown; the socket and pointer file are removed.

At startup the gateway tries to set the home and its folder `logs` to mode 0700. In a container or with `HERMES_SKIP_CHMOD` set, it leaves the mode alone unless you specify an octal `HERMES_HOME_MODE`. It skips permission changes for a package-managed home or a home that is itself a symbolic link. The gateway can start even if another user can still write to the home. It refuses client tickets until the home passes the following check.

The home must belong to the gateway user and must not be writable by others. Read and search permissions for others are allowed. Group write is allowed only for the owner's private group: the owner's primary group, with the same name and no other explicit or primary members, and no POSIX access ACL. On Linux, this exception requires `getent` to query the system account databases; missing, failed or invalid queries reject group write. The ACL check uses the existing `rustix` filesystem feature, with no new crate dependency.

### Keys in the log

The gateway checks each log entry before writing it to a file or stderr. This filter is always on. `HERMES_REDACT_SECRETS`, `security.redact_secrets` and `security.redact_phone_numbers` do not change it: they count for tool results, saved answers, and thoughts. Diagnostics written directly to stderr, such as a warning that a log file cannot be written, bypass the filter.

The filter recognizes service prefixes such as `ghp_`, fields such as `password=`, credentials in headers and URLs, private keys and phone numbers. The usual mask is `***` for short keys. For keys with at least 18 visible characters, it keeps the first six and last four, as in `sk-abc...uvwx`. If a search fails, `[redaction-unavailable]` replaces the affected message or the whole log line.

A saved [comparison with Hermes](test-kit/README.md#answers-for-the-search-for-keys-in-rust) checks the results.

### When the server returns status 413

The gateway reads the error text to distinguish a request size limit, a model context limit and a rate limit. A rate limit follows the same retry rules as status 429.

For a request size limit, the gateway keeps the chat if the last question accounts for at least half the bytes of the serialized messages or reaches the byte limit the gateway reads from the error. Otherwise it treats the whole chat as too large.

When the chat exceeds the size or context limit, the gateway explains the failure. The last event reports the old token counts, then the gateway starts the chat new for the next question. The older messages stay in `state.db`, but neither the person nor the model gets them in this chat any more. If a context error arrives after the client has seen part of the answer, the turn ends and the chat stays.

## Try it

Use a new home, not your real one. You need Linux, uv, Hermes v1.0.8 and a model server.

```sh
cargo build --release --locked --workspace
folder=$(mktemp -d)
target/release/ferrmes-program-folder "$folder"
export HERMES_HOME=$(mktemp -d)
printf 'model:\n  provider: custom\n  base_url: http://127.0.0.1:8080/v1\n  default: my-model\n' > "$HERMES_HOME/config.yaml"
"$folder/.venv/bin/hermes" --profile default gateway run &
hermes -z "What is the capital of France?"
hermes gateway stop
```

## Development commands

`rust-toolchain.toml` pins the Rust version. Install it with `rustup toolchain install`. The build needs a C compiler for the TLS library and the bundled copy of SQLite. Use [uv](https://docs.astral.sh/uv/) 0.13.5 or later to get Python 3.14.9. The tests of the gateway and of the plugin crates run Python with its packages. uv downloads them once.

| Goal | Command |
| --- | --- |
| Check the library | `cargo check --locked --lib` |
| Run one unit test | `cargo test --locked --lib a_ticket_works_one_time` |
| Run one program test | `cargo test --locked --test gateway half_a_surrogate_pair` |
| Test the database and its types | `cargo test --locked -p ferrmes-storage -p ferrmes-types` |
| Test the channels | `cargo test --locked -p ferrmes-channels` |
| Test the tools for files (needs Linux, and downloads ripgrep once) | `cargo test --locked -p ferrmes-file-tools` |
| Test the tool calls, the permissions, the system text and `terminal` (needs Linux) | `cargo test --locked -p ferrmes-tools -p ferrmes-approval -p ferrmes-prompt -p ferrmes-terminal-tool` |
| Test Telegram, with a local program in the place of the Bot API | `cargo test --locked --test gateway telegram::` |
| Test WhatsApp, with a local program in the place of the bridge | `cargo test --locked --test gateway whatsapp::` |
| Test WhatsApp Business, with a local stand-in for the Graph API | `cargo test --locked --test gateway whatsapp_business` |
| Test Relay, with a local program in the place of the connector | `cargo test --locked --test gateway relay::` |
| Test Agent2Agent, with a local peer | `cargo test --locked --test gateway a2a::` |
| Test whole chats with tools (needs Linux) | `cargo test --locked --test gateway agent::` |
| Test the library for plugins (needs Linux, where the saved answers come from) | `cargo test --locked -p ferrmes-plugin-library` |
| Test Python inside ferrmes, the loader for plugins and the hooks of profiles (needs Linux) | `cargo test --locked -p ferrmes-python-sys -p ferrmes-plugins` |
| Test the search for keys | `cargo test --locked -p ferrmes-redact` |
| Build with full debug symbols | `cargo build --profile debug --locked` |

Follow the [verification requirements](AGENTS.md#verification) and [pull request workflow](AGENTS.md#pull-requests).

## License

The recorded sessions in the test kit, some messages in `src/`, the texts and rules in `src/gateway/chat_apps/`, `telegram-botfather-threads-settings.jpg` in `src/gateway/chat_apps/telegram/assets/`, the rules, tables and texts in `active_sessions.rs`, `auxiliary.rs`, `catalog.rs`, `config/`, `message_times.rs`, `rate_limits.rs`, `servers.rs`, `titles.rs` and `windows.rs` of `src/gateway/`, the answers in `tests/gateway/hermes/`, the notices and log texts in `crates/channels/`, the log lines, errors and [notices](crates/storage/src/notices.rs) of `crates/storage`, the log texts, `.env` and overlay rules in `crates/settings/src/`, the patterns and log texts in `crates/redact/src/`, the texts in `crates/redact/tests/hermes/`, the rules, scripts, name lists and texts in `crates/terminal-tool/src/`, the cases and answers in `crates/terminal-tool/tests/hermes/`, the [internal message texts](crates/storage/src/messages/internal_texts.json), the scripts in `crates/storage/src/schema/` and `crates/storage/src/search_index/`, the statements, query rules and log texts in `crates/storage/src/search/`, `create.sql`, `create_local.sql`, `usage.sql` and `task_usage.sql` in `crates/storage/src/sessions/`, the answers in `crates/storage/tests/hermes/`, `crates/yaml/tests/hermes/`, `crates/plugins/tests/hermes/` and `crates/plugin-library/tests/hermes/`, the errors and log texts in `crates/plugins/src/` and parts of its Python files, and the Python code in `crates/plugin-library/library/` are from Hermes Agent, which is under the MIT License, copyright 2025 Nous Research. See [test-kit/HERMES-LICENSE](test-kit/HERMES-LICENSE).

The texts and rules in `src/` of `crates/file-tools/`, `crates/tools/`, `crates/approval/` and `crates/prompt/`, parts of the Python files of `crates/file-tools/`, the cases and answers in `tests/` of these four, `tests/gateway/agent/` and `tests/fixtures/prompt_size.json` are from Hermes Agent too, under the same license.

The C code in `crates/python-sys/cpython/` is from CPython 3.14.9, copyright 2001 Python Software Foundation. See [its license](crates/python-sys/cpython/LICENSE).
