# What is Rust, and what is still Python

A gateway that works is not a finished port. ferrmes runs together with the Python program of an installed Hermes v1.0.8, and that program still does most of the work. This file says who does what. Update it with each push.

## In Rust

- The process of the gateway: its name, its number, the signals and the exit code.
- The functions of Hermes in the lists of `crates/`. The next table counts them.

## In Python

- All other functions of the gateway. They run in the Python program behind ferrmes, with the original code.
- The agent with its tools and models. It is the next part of the port, and it is not in the table.

<!-- test-kit/pieces.py writes this table -->
| Piece | Hermes files | Lines | Functions | In Rust | A gateway can reach | In Rust |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Delivery and live text | 74 | 23,546 | 1,249 | 1,245 | 1,245 | 1,245 |
| Queue and turns | 94 | 44,066 | 1,969 | 1,789 | 1,793 | 1,782 |
| Who may write, and which chat | 50 | 18,531 | 1,030 | 1,020 | 1,018 | 1,017 |
| Commands and chat control | 177 | 60,150 | 2,401 | 1,668 | 1,728 | 1,662 |
| Chat apps | 183 | 62,909 | 3,318 | 3,187 | 3,290 | 3,184 |
| Profiles and HTTP | 58 | 26,041 | 1,330 | 1,307 | 1,308 | 1,307 |
| Relay | 20 | 6,970 | 320 | 304 | 310 | 304 |
| Life of the gateway | 62 | 18,298 | 880 | 828 | 828 | 828 |
| Rooms, workers and timed jobs | 75 | 25,195 | 1,376 | 1,262 | 1,263 | 1,259 |
| **All** | 793 | 285,706 | 13,873 | 12,610 | 12,783 | 12,588 |
<!-- end of the table -->

The first number counts all functions. The second one leaves out the functions that a running gateway cannot reach, and the ones without code (`...`). `python3 test-kit/pieces.py --write` counts again. `test-kit/lists/pieces.tsv` gives each Hermes module to one piece, and `python3 test-kit/pieces.py --files "Queue and turns"` prints the modules of a piece.

## What it costs today, and how Python goes away

Function by function, the gateway does not get smaller or faster. Python loads the module of a function also when Rust has the function, because other Python code uses the module. And each message between the two programs takes about 0.2 milliseconds, which is more than most of these functions need. `test-kit/measure.py` compares a ferrmes with the Python gateway: the memory, the start, and the time for one answer.

So a small function that Python calls many times for one answer or for the start stays in Python while the gateway runs, also when Rust has it and the tests of Hermes check it there. `crates/base/src/rules/often.rs` has the list. The gain comes in these steps:

1. **A piece is complete.** All its functions are in Rust, and its Rust functions call each other without Python. Its Python code is still loaded.
2. **Rust runs the gateway.** This needs the pieces "Life of the gateway", "Who may write", "Queue and turns", "Delivery" and "Profiles and HTTP", because they are the way of a message through the gateway. Then ferrmes itself starts the gateway, listens on the control socket and on HTTP, keeps the queue and sends the answers. Python does not run `hermes gateway run` any more. It starts with the first message, and has only the agent and the chat apps that are not in Rust. This is the first step that makes the gateway start faster and use less memory while nobody writes. With a chat app in Python, or while an agent works, Python is still there.
3. **The chat apps are in Rust.** Each one leaves the Python program when its adapter is in Rust. A gateway with only such apps needs Python only while an agent works, and can end it after some quiet time.
4. **The agent is in Rust.** It is the next part of the port. Then no Python program is left.

## The gateway without the Python gateway

With `FERRMES_LIVE=1`, `ferrmes gateway run` does not start the Python gateway. The Rust gateway runs alone, and it starts the installed Hermes only as a program for the agent. This mode is the goal. The parts are:

- **The store** (`crates/objects`) holds the live objects of the gateway: the instances of its classes, their fields, tasks and locks. The Rust functions are the same ones as in the mixed gateway. There they ask Python for `self.queue`; here they ask the store.
- **The picture of Hermes** (`crates/objects/src/hermes.json`) has the classes, functions, signatures and constants of the gateway of Hermes, without their code. `test-kit/venv/bin/python test-kit/snapshot.py` writes it. Run it after each merge, and never merge this file by hand. `test-kit/lists/helpers.txt` names the modules outside the gateway that belong to it too.
- **The libraries** (`crates/stdlib`, `crates/web`, `crates/storage` and the clients of the chat apps) give the names that the code of Hermes takes from Python, such as `asyncio:Lock`. `names()` in `src/gateway/live.rs` joins their lists, and a name may be there one time only.
- **The parts that the gateway shares with the agent** (`crates/storage*`, `crates/boards`, `crates/background`, `crates/shared`, `crates/talk`) are functions of Hermes outside the gateway. The store runs a part when `READY` in `src/gateway/live.rs` names it, and else the Python of the agent does. `FERRMES_PARTS=storage,boards`, or `all`, chooses other parts for one run. The store always runs the methods of plain data and errors, and functions that another function made, because Python cannot do these for it.
- **The line to the agent** (`crates/agent`) starts the Python of Hermes with the agent, and carries its calls in both directions. A function of the gateway that is not in Rust stops with the text "is not in Rust yet". It never runs in Python without a word.

`FERRMES_LOG` chooses what the program writes to stderr, in the form of `RUST_LOG`. `FERRMES_LOG=warn,ferrmes_objects=debug` names each rule that ends with an error.

`FERRMES_LIVE=1 python3 test-kit/oracle/report.py FERRMES LIST.tsv` runs all cases of `test-kit/oracle/` this way, and writes the result and the first fault of each.

The Hermes tests that start a real gateway run this way too: `cd test-kit; FERRMES_LIVE=1 ./make_env.sh venv FOLDER hermes FERRMES`, then `./full.sh FOLDER hermes gateway`.

## How a function moves to Rust

The gateway of Hermes stays whole, and Rust takes over one function after the other. `crates/base/src/rules/rules.py` gives each function of the lists a new body that asks Rust. The same code does it in the running gateway and in the original tests of Hermes.

1. Take a whole module, or a whole class with its state. Begin with the modules that call no others.
2. Write normal Rust code with Rust types in the folder of the piece. It knows nothing of Python, so that other Rust code can call it later.
3. Add an entry to the `RULES` of the file, and the list of a new file to the `RULES` of the folder. An entry only changes the format of the values, see `crates/base/src/rules/values.rs`:
   - `Rule::plain` is for a function that needs nothing from Python while it works. `crates/access/src/access/mute.rs` is the example.
   - `Rule::flow` is for a function that waits, or that calls Python, for example the adapter of a chat app. `crates/busy/src/busy/reply.rs` is the example.
   - A generator, or a scope that `contextlib.contextmanager` or `asynccontextmanager` makes, is a `flow!` too. `call.give(value).await?` is `yield value`. Its error is the one that ends the scope, or `GeneratorExit` when the caller stops early, so what `finally` does comes before the `?`. `bound` in `crates/commands/src/commands/step.rs` is the example, and `gateway.session_surface:surface_turn_scope` uses it.
   - A constructor is a rule for `Class.__init__` that sets the fields of `self`.
   - The second argument names what the function reads besides its parameters: a field of `self`, a name of a module, or the value of a call such as `time:time()`. Many tests of Hermes replace these.
   - `None` means that Rust cannot do it for these arguments. Then Python does it, and the check below counts that.
4. Run the tests of Hermes that name the module, with Rust and Python mixed as in the running gateway: `python3 test-kit/rules.py gateway.chat_mute`. Each test must end as on Hermes. The list at the end must show the new functions, with no call that Python had to answer.
5. If Python calls the function many times for one answer or for the start, put it into `crates/base/src/rules/often.rs`. `python3 test-kit/measure.py --calls --telegram target/debug/ferrmes` counts the messages. With the variable `FERRMES_ALL_FUNCTIONS=1`, ferrmes uses these functions too, and `test-kit/oracle/oracle.py check` can check them in the running gateway.
6. When all functions that a test needs are in Rust, the test must also pass with `python3 test-kit/rules.py --strict FILE`. Only such a test counts as ported.
7. When no test of Hermes calls a function, compare it with Hermes in `test-kit/oracle/`.

A module outside the gateway stays in Python for now, for example `agent.i18n:t` for a text in the language of the person. Name it as something that the function needs, and call it. Shared helpers are in `files.rs` (files) and `python.rs` (JSON as Python writes it).

Rust code for some more parts was in the repository until 23 December 2026, for a gateway that had its own connections, queue and database: the control socket, the WebSocket, `session.*` and `prompt.*`, the queue in `state.db`, stop and restart, the health files and the lock of a home. It served only the chats of the `hermes` command, and not the chat apps. It comes back as functions of the lists, where the tests of Hermes check it. Look into the history of Git before you write one of these: `git show c8b3294:src/gateway/session.rs`.

## The pieces

Each piece is a package in `crates/`, such as `crates/access`, so that several people can work at the same time. What people use every day comes first.

| Piece | Folder | First |
| --- | --- | --- |
| Who may write, and which chat | `access/` | `session.py`, `pairing.py`, `authz_mixin.py`, `slash_access.py`, `config*.py`, `platforms/helpers.py`, `run_inbound*.py` |
| Commands and chat control | `commands/` | `slash_commands*.py`, `session_commands.py`, `session_listing.py`, `session_mutations.py`, `session_transcript*.py` |
| Delivery and live text | `delivery/` | `response_filters.py`, `stream_consumer*.py`, `delivery*.py`, `run_turn_progress.py`, `platforms/base*.py`, the cards for a permission and for a question, `run_voice.py` |
| Profiles and HTTP | `profiles/` | `platforms/webhook*.py`, `platforms/api_server*.py`, `session_authorities.py`, `run_profile_*.py` |
| Queue and turns | `busy/` | `run_busy.py`, `session_queue*.py`, `session_ingress*.py`, `session_authority.py` |
| Life of the gateway | `life/` | `run_shutdown.py`, `run_startup.py`, `run_bootstrap.py` |
| Chat apps | `apps/` | Telegram, Slack, Discord |
| Rooms, workers and timed jobs | `automation/` | `session_automation.py`, `cron*.py`, `kanban*.py` |
| Relay | none yet | |

## Libraries

Python has these parts itself, and Rust takes them from a library. These came with the port of the gateway:

| Library | For what |
| --- | --- |
| `base64`, `percent-encoding` | Files, signatures and web addresses as text |
| `reqwest`, `hyper-util`, `hyper-rustls`, `tokio-rustls`, `url`, `idna` | All web requests of the gateway (`aiohttp`, `httpx`, `urllib`), and IRC with TLS |
| `tokio-tungstenite` | All web sockets (`websockets`, and those of `aiohttp`) |
| `flate2` with `zlib-rs` | The compression of web sockets (`permessage-deflate`). The part `zlib-rs` can limit the window as Hermes does, the usual part cannot. With it, all users of `flate2` in the program use `zlib-rs` |
| `axum`, `hyper`, `matchit`, `tower-http` | The HTTP server for the API, the web hooks and the `hermes` program (`aiohttp.web`, `uvicorn`). `matchit` finds the function for an address, `tower-http` gives out files |
| `async-compression`, `encoding_rs` | Compressed answers, and texts that are not UTF-8 |
| `ipnet`, `dns-lookup`, `libc`, `socket2` | Private networks, the names of computers, and the options of a connection |
| `rust-netrc` | The logins in the file `.netrc` |
| `blake2`, `sha2` | The names of folders and locks that Hermes makes from a longer text, and the stamp of a set of secrets |
| `fancy-regex`, `regex` | The search patterns of Hermes. `fancy-regex` also knows those that look ahead or back |
| `hmac`, `subtle` | To check the signature of a webhook, and to compare secrets without a hint about their letters |
| `k256` | The login of Buzz. The server wants a Schnorr signature (BIP 340) from the key of the bot. Hermes has its own code for that. This library is the usual one in Rust, from the makers of `sha2` |
| `libyaml-safer` | Reads the settings files (YAML). It is libyaml, which Hermes uses too, in Rust |
| `nix` | The rights and the owner of files |
| `procfs` | What Linux says about a program: its start, its parent, its memory and its connections (`psutil`) |
| `rusqlite` | The databases of Hermes. SQLite is inside, so the computer does not need it |
| `nix`, `rustix` | The rights and the owner of files, and to put a new file in place in one step |
| `procfs` | What Linux says about a program: its start, its parent, its memory |
| `rusqlite` | The databases of Hermes. SQLite is inside, so the computer does not need it |
| `image`, `jpeg-encoder` | To make pictures smaller for Telegram and SimpleX. Hermes uses Pillow |
| `sha1` | To check the signature of an SMS |
| `bstr` | Methods of `bytes`, such as `find`, `split` and `strip` |
| `encoding_rs` | `encode` and `decode` for all texts that are not UTF-8, ASCII or Latin-1 |
| `form_urlencoded` | `parse_qs` and `parse_qsl` |
| `glob` | `fnmatch`, and the names in `Path.glob` |
| `fallible-iterator` | The rows of `sqlite3`, as `rusqlite` gives them |
| `html-escape` | `html.escape` |
| `ipnet` | The networks of `ipaddress` |
| `jiff` | `datetime`, `zoneinfo` and `time`: time zones, `strftime` and `strptime` |
| `path-clean`, `pathdiff` | `os.path.normpath` and `os.path.relpath` |
| `process-wrap` | `subprocess`: a program with a session of its own |
| `rustpython-format`, `num-bigint` | `text % values` |
| `sha1`, `sha2`, `md-5` | `hashlib`, and the signature of an SMS |
| `tempfile`, `which`, `uzers` | Files and folders for a short time, `shutil.which`, and the names of users |
| `caseless` | `casefold` for the names of secrets |
| `shlex` | `shlex.split`, to find secrets in a command |
| `signal-hook` | The signals that stop or restart the gateway |
| `matrix-sdk`, `matrix-sdk-base`, `matrix-sdk-sqlite` | The connection to Matrix, its encryption, and the store of the keys. Hermes uses mautrix |
| `html5gum` | Reads HTML for the filter of Matrix messages. Hermes uses `html.parser` |
| `azure_core`, `azure_identity` | The login of the Teams bot, from Microsoft. Hermes uses MSAL |
| `google-cloud-auth`, `google-cloud-pubsub` | The logins at Google, and the list with the messages for the bot, from Google |
| `hyper-rustls`, `hyper-util`, `rustls`, `tower` | The way to Pub/Sub through a web proxy |
| `jsonwebtoken` | To check who calls the Teams bot and the Google Chat bot, and to sign the login of the Google bot |
| `unicode-normalization`, `unicode-width` | To compare names in two spellings, and the width of a text on the screen |

`crates/slack` is own code, because no ready crate can take the place of `slack_bolt` and `slack_sdk`. The live connection of `slack-morphism` 2.35.0 has no proxy, its events lose the fields that it does not know, it writes the secret address into the log, and it does not give the headers of an answer. `slack-web-api` and `slack-volt` have no live connection.
These parts are our own code, although a library has something like it:

| Own code | Why |
| --- | --- |
| `helpers/yaml`: what a text such as `yes`, `010` or `1:30` means in YAML | The crates for YAML follow version 1.2 of YAML, and Hermes version 1.1, where these texts have another meaning |
| `secrets/dotenv.rs`: the file with the secrets (`.env`) | `dotenvy` stops at the first wrong line and puts in the values of other names. Hermes keeps the other lines and the text as it is |
| `helpers/paths.rs`: `$NAME` and `~` in a path | `shellexpand` also takes `${NAME:-other}`, which Hermes leaves as it is |
| `delivery/voice/alike.rs`: how alike two texts are | `similar` counts in another way, and `difflib` keeps the frequent letters of long texts where Python drops them. The bot must hear its own voice at the same number as Hermes |
| `delivery/media/kinds.rs`: file endings for kinds of files | Hermes has a short list of its own, and the result is the name of a file that people see |
`crates/slack` is own code, because no ready crate can take the place of `slack_bolt` and `slack_sdk`. The live connection of `slack-morphism` 2.35.0 has no proxy, its events lose the fields that it does not know, it writes the secret address into the log, and it does not give the headers of an answer. `slack-web-api` and `slack-volt` have no live connection.
## Own code where a library exists

A library does the work wherever one can. Each library here was tried with a small test, and then with a way around the fault. The code is ours only where the way around fails too, or where the library would replace nothing.

| App | Library | What the test shows |
| --- | --- | --- |
| `crates/telegram` | `teloxide-core` 0.13 | It knows Telegram up to version 9. `sendMessageDraft` and the rich messages, which Hermes uses, are not there |
| `crates/telegram` | `frankenstein` 0.54 | One unknown kind of update makes it refuse the whole batch, it drops new fields that Hermes reads, and it has one time limit and no spare addresses. Hermes has four limits, two connection pools and spare addresses |
| Files to Telegram as `multipart/form-data` | `form-data-builder` 1.0 | It does not protect a quote in the name of a file |
| `crates/base/src/mimes.rs` | `mime_guess` 2.0 | It gives another kind than Python for about 60 of 198 endings, such as `audio/m4a` for `.m4a`. Hermes chooses voice, music or file with the kind |
| Web requests of `crates/discord` | `twilight-http` 0.18, `serenity` 0.12 | `twilight-http` has no proxy and repeats without an end after a ban of Cloudflare. The errors of `serenity` lose the text of a page that is not JSON, and Hermes shows it. The limits come from `twilight-http-ratelimiting` |
| Objects of `discord.py` that Hermes uses, such as buttons and forms | `twilight-model`, `serenity` | They have the data of Discord, and Hermes also needs the methods and the errors of `discord.py` |
| `crates/discord/src/bridge.rs` | `twilight-gateway` 0.18, `songbird` 0.6 | They do the live connection and the voice, but they open their own web socket without a proxy. So it goes through an address in our program |
| `vendor/songbird` | `songbird` 0.6.1 | It is this crate with two small changes, see `CHANGES.md` there: it takes the address of our bridge, and it tells us about sound of a person without a name |
| Mixer and listening part for voice in `crates/discord` | `songbird` 0.6 | Its mixer has no loop that gets quiet during speech. It says who speaks only after Discord named them, and Hermes also finds them in another way |
| IRC | `irc` 1.1 | It sends other lines at the login, and its own pings and answers |
| LINE | `line-bot-sdk-rust` 3.0 | It has no proxy, and Hermes has one |
| SMS | `twilio` 1.1 | It has no proxy |
| Mattermost | `mattermost_api` 0.8 | It has no proxy, and its own rules for a new connection |
| SimpleX | `simploxide-client` 0.14 | Its own rules for a new connection |
| ntfy | `ntfy` 0.9 | Its own rules for a new connection |
| `crates/helpers/src/yaml`: what a text such as `yes`, `010` or `1:30` means | the crates for YAML | They follow version 1.2 of YAML, and Hermes version 1.1, where these texts have another meaning. `libyaml-safer` reads the file |
| `crates/helpers/src/start/memory.rs`: `malloc_trim` | none found | No crate calls it, and `unsafe` is forbidden here. So the call stays a name of Python |
| `crates/helpers/src/helpers/paths.rs`: `$NAME` and `~` in a path | `shellexpand` | It also takes `${NAME:-other}`, which Hermes leaves as it is |
| `crates/delivery/src/delivery/voice/alike.rs`: how alike two texts are | `similar`, `difflib` | `similar` counts in another way, and `difflib` keeps the frequent letters of long texts where Python drops them. The bot must hear its own voice at the same number as Hermes |
| `crates/delivery/src/delivery/media/kinds.rs`: file endings for kinds of files | `mime_guess` 2.0 | Hermes has a short list of its own, and the result is the name of a file that people see |
| All web requests | `reqwest` 0.13 | It fits, with a small addition in `crates/net` for the four time limits of `httpx`. So it does the work |
| Compression of web sockets | `tokio-tungstenite` 0.30, `yawc` 0.5, `ferrum-anvil-tungstenite` 0.30, `ws-pmd` 0.1 | `tungstenite` has none. `yawc` ends a broken connection with other codes and texts than Hermes. The other two are a few weeks or months old, and almost nobody uses them. So `crates/net/src/deflate.rs` is an addition to `tungstenite`, and `flate2` compresses |
| Redirects and `no_proxy` in `crates/net` | `reqwest` 0.13 | Hermes checks each redirect before the gateway follows it, and `reqwest` takes only a function that cannot wait for that. `reqwest` also reads `no_proxy` in another way than Python. So `reqwest` sends each request, and these two rules are ours |
| The door to the dashboard in `crates/web-objects/src/asgi` | `claviron-asgi`, `gufi-asgi`, `parviocula`, `vetis-asgi` | The dashboard is an application of Python (ASGI). These crates put Python into the process of the gateway (`pyo3`), and here Python is a program of its own. `axum` takes the requests, and this code hands them on. `uvicorn-rs` is for applications in Rust |
| Which addresses a link may lead to, in `crates/web-objects/src/url_safety.rs` | `ipnet` 2.12 | `IpAddr::is_global` of Rust is not stable yet. `ipnet` does the calculation, and the list of networks is the one of Python 3.14 |
| Names of `aiohttp`, `httpx`, `websockets` and `starlette` in `crates/web-objects` | none found | The code of Hermes reads the fields and the errors of these Python libraries. The Rust libraries above do the work behind the names |
| Telegram | `frankenstein` 0.54 | Its types refuse 3 of 41 updates. As plain JSON it gives all of them, but an answer without JSON loses its status, and a file loses its kind (`Content-Type`). There is no way around these two |
| Telegram | `teloxide-core` 0.13 | As plain JSON it knows new methods too. After each fault of the server it waits 10 seconds, and nothing can switch that off |
| Telegram | `rust-tg-bot-raw` 1.0 | The nearest one, a port of python-telegram-bot. It drops new fields, and 6 of 11 error texts differ, which Hermes reads. Its license is LGPL 3 |
| Telegram | `telers-types` 10.5 | Only types. The gateway asks for a field by its name while it runs, and types do not have names then |
| Marks of a Telegram text as HTML | `teloxide` 0.17 | It writes other tags for a spoiler and for a program with the name of its language, and it leaves quotes as they are |
| LINE | `line-bot-sdk-rust` 3.0 | It drops the fields of a message that it does not know, and it takes no plain JSON |
| Mattermost | `mattermost_api` 0.8 | It drops each message with the word `seq_reply` in it, and each event with a shorter `broadcast`. The function is private |
| ntfy | `ntfy` 0.9 | It does not give the id of a message that it sent, and Hermes gives this id to the agent |
| SimpleX | `simploxide-ws-core` 0.4 | It sends no ping, so it does not notice a silent program. It drops an event with an empty `corrId` |
| SMS | `twilio-openapi` 1.2 | It works. It needs a second and old copy of `reqwest` (0.11) for one request, and that request is one call of `reqwest` |
| IRC | `irc` 1.1 | It works when we do its login ourselves and give it a list of 1,000 names. The answers to the server are then inside the library, and the Hermes tests check them one by one, so the lines are ours |
| Web requests of `crates/discord` | `twilight-http` 0.18, `serenity` 0.12 | `twilight-http` has no proxy and repeats without an end after a ban of Cloudflare. The errors of `serenity` lose the text of a page that is not JSON, and Hermes shows it. The limits come from `twilight-http-ratelimiting` |
| Objects of `discord.py` that Hermes uses, such as buttons and forms | `twilight-model`, `serenity` | They have the data of Discord, and Hermes also needs the methods and the errors of `discord.py` |
| `crates/discord/src/bridge.rs` | `twilight-gateway` 0.18, `songbird` 0.6 | They do the live connection and the voice, but they open their own web socket without a proxy. So it goes through an address in our program |
| `vendor/songbird` | `songbird` 0.6.1 | It is this crate with two small changes, see `CHANGES.md` there: it takes the address of our bridge, and it tells us about sound of a person without a name |
| Mixer and listening part for voice in `crates/discord` | `songbird` 0.6 | Its mixer has no loop that gets quiet during speech. It says who speaks only after Discord named them, and Hermes also finds them in another way |
| Kinds of files | `mime_guess` 2.0 | 39 of 154 endings have another kind than in Python, and it knows kinds that Python does not have. Hermes chooses voice, music or file with the kind |
| Requests of `crates/teams` | `muss-teams` 0.3 | The name of the sender and the address of the keys are fixed in it, so the clouds of China and of the US government cannot sign in. Hermes supports them |
| Login check of `crates/teams` | `autumn-plugin-teams` 0.4 | It refuses a token without `serviceurl` and a token of an Entra tenant. Hermes accepts both. The check is `jsonwebtoken` with the rules of Hermes |
| Requests to Google Chat in `crates/google_chat` | none of Google | Google has Rust crates for its logins and for Pub/Sub, not for Chat. `reqwest` sends the requests |
| `crates/email/src/python`: the reader of mails, written by `port.py` from `email` of Python | `mail-parser` 1.0 | For about each fourth broken mail it gives another text, another sender or another file than Python. It still reads the rare charsets |
| `crates/email/src/charset.rs`: texts in HZ, an old way to write Chinese | `encoding_rs`, `mail-parser` | They give one sign for the whole text, because the browsers dropped HZ |
| `crates/email/src/charset.rs`: the letters that Python adds to Big5 | `encoding_rs`, `mail-parser` | They have the table of the browsers with the letters of Hong Kong in the same places |
| `crates/stdlib`: `binascii.a2b_uu`, `quopri` | `uuencoding`, `quoted_printable` | The first reads only whole files, and the second reads broken text in another way than Python |
| `crates/boards/src/python`: `argparse`, `textwrap`, `_colorize`, written by `port.py` from Python (PSF license) | `clap`, `textwrap` | The help and the errors of `/kanban` are texts that people see in the chat, and these crates write other ones |
| `crates/stdlib/tests/hermes`: runs the tests of Hermes on the functions that `port.py` wrote | `pyo3`, pytest | These functions run only on the objects of the store, and Python cannot call them there |
| Way through a proxy in `crates/google_chat/src/tunnel.rs` | `google-cloud-pubsub` 1.9 | It has no proxy, and Hermes has one |
| Names of `mautrix` in `crates/matrix` | `matrix-sdk` 0.21 | It does the work. The rules of Hermes read the raw answers of the server, so they come from `send_raw`. Without encryption no keys may go to the server, so the client gets its own `BaseClient` with `ClientBuilder::base_client`. The SDK hides this function in its documents: look at it before each update |
| Keys of an older Hermes in `crates/matrix/src/old_store.rs` | `matrix-sdk-sqlite` 0.21 | It does not know the file `crypto.db` of mautrix. We read it one time and give the keys to the library |

`crates/slack` is own code, because no ready crate can take the place of `slack_bolt` and `slack_sdk`. The live connection of `slack-morphism` 2.35.0 has no proxy, its events lose the fields that it does not know, it writes the secret address into the log, and it does not give the headers of an answer. `slack-web-api` and `slack-volt` have no live connection.
`crates/slack` is own code, because no ready crate can take the place of `slack_bolt` and `slack_sdk`. The live connection of `slack-morphism` 2.35.0 has no proxy, its events lose the fields that it does not know, it writes the secret address into the log, and it does not give the headers of an answer. `slack-web-api` and `slack-volt` have no live connection.
`crates/slack` is own code, on `ferrmes-net`. `slack-morphism` 2.35.0 did 52 of the 55 saved cases of the live connection. In the other three a function answers a click or a command late: the library reads nothing else until then. Its live connection also goes past the proxy, and it writes the secret address into the log when Slack refuses it. The ways round both need a second server and a web client of our own around it. No other crate with a live connection takes a proxy.

`crates/pm` reads the store and the environments that the package tool of Hermes (`pm/`) makes. The format of these files is from Hermes, so no crate reads them. `object` reads the head of a program (its loader and its processor), `configparser` reads `pip.conf`, and `shlex` writes a command for a person. The glibc version comes from the system program `getconf`, because Rust has no safe call for it. The downloads and the new environments stay in the worker program of Hermes, `pm/worker.py`, as in Hermes itself: the gateway starts it and talks JSON lines with it.

These parts are our own code, although a library has something like it:

| Own code | Why |
| --- | --- |
| `helpers/yaml`: what a text such as `yes`, `010` or `1:30` means in YAML | The crates for YAML follow version 1.2 of YAML, and Hermes version 1.1, where these texts have another meaning |
| `secrets/dotenv.rs`: the file with the secrets (`.env`) | `dotenvy` stops at the first wrong line and puts in the values of other names. Hermes keeps the other lines and the text as it is |
| `helpers/paths.rs`: `$NAME` and `~` in a path | `shellexpand` also takes `${NAME:-other}`, which Hermes leaves as it is |
| `delivery/voice/alike.rs`: how alike two texts are | `similar` counts in another way, and `difflib` keeps the frequent letters of long texts where Python drops them. The bot must hear its own voice at the same number as Hermes |
| `delivery/media/kinds.rs`: file endings for kinds of files | Hermes has a short list of its own, and the result is the name of a file that people see |

`crates/stdlib` has the functions of the Python library under their Python names. Each part uses a ready crate where one gives the results of Python 3.14. `test-kit/stdlib.py` compares them. These parts are own code, and this is why (tried on 2026-12-24):

- `urlsplit`, `urljoin`: `url` changes the address (20 of 30 results differ), and `fluent-uri` refuses spaces (8 of 30).
- `realpath`: `soft-canonicalize` differs for links that lead nowhere or in a circle (5 of 12).
- `expandvars`: `shellexpand` differs for `$$` and `${A:-b}` (4 of 20).
- Reading JSON: `jiter` has other error texts and places (33 of 44 results differ), and Hermes shows them (`tui_gateway/compute_host.py`: `invalid json: {exc}`). `serde_json` has its own texts too, and refuses `NaN`.
- `Path.glob`: `glob` follows links into other folders in `**`, Python does not. It compares the names.
- `copytree`: `dircpy` and `fs_extra` cannot call the `ignore` function of Hermes.
- `difflib`: `difflib` keeps the letters that Python leaves out in texts of 200 letters and more (0.945 in place of 0.055).
- `shlex`: `shlex` and `shell-words` read `#` as the start of a comment, and differ for `\r` and `\$`.
- `base64` in its loose mode: `base64` refuses the letters that Python leaves out. The strict mode uses the crate.
- `queue`: `flume` and `async-channel` have no `task_done` and no `join`.
- `weakref`: `weak-table` keeps no order, and Hermes needs the order of a dictionary.
- Errors of `re`: `fancy-regex` and `regex` have other texts and places. They do the search.
`crates/slack` is own code, because no ready crate can take the place of `slack_bolt` and `slack_sdk`. The live connection of `slack-morphism` 2.35.0 has no proxy, its events lose the fields that it does not know, it writes the secret address into the log, and it does not give the headers of an answer. `slack-web-api` and `slack-volt` have no live connection.
`crates/pm` reads the store and the environments that the package tool of Hermes (`pm/`) makes. The format of these files is from Hermes, so no crate reads them. `object` reads the head of a program (its loader and its processor), `configparser` reads `pip.conf`, and `shlex` writes a command for a person. The glibc version comes from the system program `getconf`, because Rust has no safe call for it. The downloads and the new environments stay in the worker program of Hermes, `pm/worker.py`, as in Hermes itself: the gateway starts it and talks JSON lines with it.

## Functions that stay in Python until the whole module is in Rust

The table counts each of these as not in Rust. Their pieces have no other work left for most of them, and they move together with the state that they hold.

- **Functions that Python must enter or continue step by step**: generators and `with` blocks, for example `policy_scope`, `profile_read_scope` and `keyed_turn`. A function of Rust has one answer, and these have a part before and a part after the work of their caller.
- **Functions that only tell Python about other functions**: `register(server)` and `server.method` of the older terminal server, `method_ctx`, and the decorators. They run while Python loads a module, and they give Python functions to Python.
- **The signal handlers of `tui_gateway.entry`**: Python calls them between two steps of any other function. A message to Rust can wait there forever.
- **Empty bodies of interfaces**, for example `Transport.write` and `RoutingLock.acquire`. The classes that implement them have the code.
- **The connection of a chat app that a Python library holds**: `connect`, `disconnect`, the loops that listen, the watchdogs, and the functions that the library calls. The libraries are for example `mautrix` and `google-cloud-pubsub`. What a message means, who may send it, and what the bot answers is Rust. Discord is done, with its voice: `crates/discord` does the work of `discord.py`, and `ferrmes_discord::objects` gives it to the store. Slack is done: `crates/slack` does the work of `slack_bolt` and `slack_sdk`, and `ferrmes_slack::objects` gives it to the store.
- **Most functions that only read, make or check a token, a password or a secret for signatures.** When a function of Rust sends such a value, it only names the object, and Python puts the value in.
- **Constructors and tables that hold Python objects**, for example `platform_registry` and `session_context`. The agent and the adapters use the same objects.
- **What runs once, before the gateway starts or outside of it**: `register`, the checks of the settings and of the installed packages, and the setup questions.
- **Requests that only the Desktop app sends.** The Desktop app is not a goal of this port.

## Functions that a gateway cannot reach

The older terminal server of Hermes (`tui_gateway`) can also run as a program of its own, without a gateway. A gateway answers most requests of a client itself, and gives only some of them to this server. So a part of its code runs only without a gateway, and does not need Rust code. `python3 test-kit/not_reached.py --write` finds these functions in the code of Hermes: a function stays in the count if any code that a gateway can reach has its name, also for an error or a rare command. `test-kit/lists/not_reached.tsv` has the exact reason of each one. `test-kit/lists/ran.tsv` has the functions that ran in real gateways, with the number of test cases in which each one ran. `test-kit/ran.py` records it in about 6 minutes. A function that ran is never in the other list.

<!-- test-kit/pieces.py writes this list -->

**It needs an open chat of the older server, and a gateway has none there.**

- `tui_gateway._stdin_recovery`: _stdin_nonblock, _stdin_sockopt, diagnose_stdin_state, handle_spurious_eof
- `tui_gateway.agent_callbacks`: _agent_cbs, _agent_notice_update, _agent_presentation_enabled, _agent_status_update, _agent_thinking_update, _apply_personality_to_session, _apply_project_workspace, _available_personalities, _child_run_active, _emit_reasoning_delta, _load_prefill_messages, _mirror_subagent_to_child, _parse_tui_skills_env, _rebuild_session_agent, _reset_session_agent, _save_login_from, _sync_agent_fallback_with_config, _validate_personality, _vault_answer, _wire_callbacks
- `tui_gateway.agent_factory`: _coerce_statusbar, _config_model_target, _is_routable_provider, _load_approval_mode, _load_memory_notifications, _load_provider_routing, _load_service_tier, _load_show_reasoning, _load_tool_progress_mode, _make_agent, _overrides_have_routable_provider, _persist_live_session_runtime, _rederive_per_model_route, _resolve_agent_model_runtime, _resolve_runtime_with_fallback, _resolve_startup_runtime, _runtime_model_config, _scoped_session_provider, _session_route_view, _session_show_reasoning, _session_tool_progress_mode, _session_verbose, _startup_system_prompt, _tool_lifecycle_required_for_ui, _tool_progress_enabled
- `tui_gateway.checkpoints`: _load_checkpoints_enabled, resolve_checkpoints_enabled, undo_rollback_hint_for
- `tui_gateway.compute_host`: ComputeHost.__init__, ComputeHost._build_server_session, ComputeHost._control_ack, ComputeHost._emit_turn_activity, ComputeHost._ensure_server_session, ComputeHost._guarded, ComputeHost._handle_control, ComputeHost._handle_interrupt, ComputeHost._handle_reload_mcp, ComputeHost._handle_respond, ComputeHost._handle_shutdown, ComputeHost._handle_turn_start, ComputeHost._heartbeat_loop, ComputeHost._live_turns, ComputeHost._parent_guard_loop, ComputeHost._reply, ComputeHost._run_real_turn, ComputeHost._track_turn_future, ComputeHost._untrack_turn_future, ComputeHost.close, ComputeHost.emit, ComputeHost.flush_all_sessions, ComputeHost.handle_frame, ComputeHost.shutdown, _HostTransport.__init__, _HostTransport.close, _HostTransport.write, _default_workers, _history_meta, _rss_mb, now_ns
- `tui_gateway.compute_host_bridge`: _active_session_lease_vouch, _adopt_late_compute_host_compress_ack, _apply_compute_host_metadata_mirror, _compute_host_ack_error, _compute_host_adopt_frame_meta, _compute_host_compress_wait_seconds, _compute_host_session_info, _compute_host_turn_frame, _history_lock, _metadata_mirror, _on_compute_host_turn_done, _open_request_matches, _scrub_preview_vault_reply, _send_claimed_compute_host_control, _send_compute_host_control, _session_uses_compute_host, _submit_prompt_to_compute_host, _turn_isolation_enabled
- `tui_gateway.entry`: _has_configured_mcp_servers, _mcp_startup_call, _spawn_discovery, ensure_mcp_discovery_started, join_mcp_discovery, mcp_discovery_in_flight, wait_for_mcp_discovery
- `tui_gateway.event_replay`: forget_session
- `tui_gateway.free_tier_task_done`: is_clean_task, note_task_done
- `tui_gateway.methods_config_set`: _.config.set, _cfgset_await_agent, _cfgset_model_ok, _emit_all_session_info, _emit_session_info, _kv, _raw_word, _refuse_managed_keys, _refuse_managed_model_pick, _set_approval_mode, _set_busy, _set_cwd, _set_daybreak, _set_details_section, _set_display_toggle, _set_fast, _set_focus, _set_model, _set_personality, _set_prompt, _set_reasoning, _set_skin, _set_toggle, _set_verbose, _set_word, _set_yolo, _stash_pending_model_switch, _toggle_setters, _word, _word_setters, _write_display_sections
- `tui_gateway.methods_connectors`: _connector_owner_matches, _session_connector_gate, _session_connector_rpc
- `tui_gateway.methods_onboarding`: _setup_beat_request, _stage_onboarding_turn_note
- `tui_gateway.methods_prompt`: _attached_image_result, _load_durable_truncation_history, _message_row_id, _pdf_attach_source, _pdf_page_range, _pending_reaction_notes, _reopen_if_finalized
- `tui_gateway.methods_session`: _.session.status, _profile_build_scope, _row_of, _status_row, _title_read, _try_get_session
- `tui_gateway.methods_session_control`: _goal_blocks_loop_tick, _load_goal_state, _load_heartbeat_state, _load_loop_state, _publish_session_control_snapshot, _session_publish_lock, _snapshot_control
- `tui_gateway.methods_session_interrupt`: _apply_correction, _note_user_input, _queue_correction
- `tui_gateway.methods_shared_metrics`: _tui_model_friction
- `tui_gateway.methods_slash`: _compress_live_with_feedback, _compute_host_slash, _format_live_context_output, _format_live_help_output, _format_live_history_output, _format_live_model_output, _format_live_refine_output, _format_live_reload_output, _format_live_review_output, _format_live_status_output, _format_live_tools_output, _format_live_usage_output, _format_live_usage_tokens, _live_session_messages, _live_slash_command_output, _mirror_approvals, _mirror_autoprune, _mirror_fast, _mirror_personality, _mirror_slash_side_effects, _mirror_stop, _usage_account_blocks, _usage_on_nous_route, _usage_route
- `tui_gateway.methods_tools`: _.command.dispatch, _.reload.mcp, _bundle_key_for, _cmd_compress, _cmd_focus, _cmd_goal, _cmd_init, _cmd_loop, _cmd_memory, _cmd_moa, _cmd_queue, _cmd_retry, _cmd_skills, _cmd_snapshot, _cmd_steer, _cmd_undo, _container_checkpoint_refusal, _dispatch_bundle, _dispatch_plugin, _dispatch_quick, _dispatch_skill, _exec_out, _is_registry_command, _is_snapshot_restore, _pending_subcommand_store, _rewind_or_err, _rewind_prelude, _run_pending_review, _session_key_or_err, _user_turn_indices, _write_approval_mode_setter
- `tui_gateway.methods_tools_plugin_commands`: _dispatch_plugin_in_profile_scope, _plugin_command_handler, _run_plugin_command
- `tui_gateway.methods_tools_processes`: _session_process_keys, _session_processes
- `tui_gateway.methods_voice`: _tts_stream_begin
- `tui_gateway.model_switch`: _apply_model_switch, _apply_switch_reasoning, _commit_agent_switch, _current_model_runtime, _expensive_model_confirm, _merge_preflight_warning, _pending_switch_selection_warning, _reset_session_model_override, _restart_completed_failed_agent_build, _restore_agent_model_runtime, _session_default_route, _snapshot_agent_model_runtime, _switch_away_provider, _switch_request, _sync_agent_model_with_config, _sync_bot_capabilities
- `tui_gateway.notification_park`: _admit_locked, _is_progress, _parkable, park
- `tui_gateway.prompt_attachments`: _decode_attach_payload, _queue_attached_image, _session_images_dir
- `tui_gateway.prompt_turn`: _absorb_turn_result, _active_goal_manager, _admit_prompt_turn, _adopt_out_of_band_turns, _adopt_store_tail_without_row_ids, _after_complete_turn, _bot_mode_delivery_text, _commit_turn_history, _complete_turn_payload, _dispatch_followup_turn, _goal_followup_after_turn, _hook_failure, _install_has_prior_sessions, _invoke_agent, _is_bot_mode_session, _is_successful_goal_turn, _pause_mark, _persisted_turn_receipt, _plan_goal_compression_recovery, _post_turn_housekeeping, _prepare_turn_input, _rebuild_for_user_device, _record_turn_marker, _recover_turn_exception, _release_turn_scopes, _reopen_routed_session_row, _result_status, _retain_refused_turn, _routing_provenance_db, _run_post_turn_followups, _run_prompt_submit, _stage_first_contact_onboarding_note, _stamp_turn_display_fields, _start_turn_voice, _sync_agent_daybreak, _turn_outcome, _turn_owned_user_row, _unsaved_marks
- `tui_gateway.render`: make_stream_renderer, render_message
- `tui_gateway.server`: _append_model_switch_marker, _approval_request_payload, _clarify_block, _clarify_timeout_seconds, _clear_pending, _compute_mcp_rev, _emit_approval_request, _emit_session_info_for_session, _fast_tier_applies, _finish_reload, _get_usage, _hydrate_session_cwd, _image_meta, _is_model_switch_marker, _is_pivot_marker, _live_session_agent_db, _load_busy_input_mode, _load_interim_assistant_messages, _open_profile_session_db, _persist_live_session_system_prompt, _preview_action_request, _probe_config_health, _probe_credentials, _resolve_name, _restart_slash_worker, _schedule_mcp_late_refresh, _session_info, _session_usage_snapshot, _start_usage_ticker, _status_update, _tour_request, _transfer_db_to_agent, _turn_started_at, _write_config_key, _write_config_keys
- `tui_gateway.server_requests`: pending_kind, send_async
- `tui_gateway.session_auto_continue`: _ac_batch_text, _ac_claim_batch, _ac_inflight_original, _ac_resolve_batch, _ac_set_queue, _deactivate_accept_time_row, _drain_queued_prompt, _drop_queued_duplicates_of_inflight_user, _emit_terminal_turn_error, _enqueue_prompt, _has_reply_target, _inflight_snapshot, _persist_queued_user_row, _queued_prompt_snapshot, _replace_batch_user_rows, _replace_queued_user_row_for_turn, _resolved_resume_text, _restore_agent_history_after_turn_error, _retire_turn_marker, _sanitize_queued_entry_vs_inflight_user, _session_compression_in_flight, _session_home
- `tui_gateway.session_compression`: CompressionLockHeld.__init__, _apply_live_compression_config, _apply_pending_model_switch, _compress_session_history, _compressor_ctor_default, _default_threshold_tokens_cap, _derived_default_threshold_percent, _manual_compress_turn, _sync_agent_compression_with_config, _sync_session_key_after_compress, _tui_compression_config_signature
- `tui_gateway.session_history`: _append_inflight_delta, _build_persist_message_with_image_refs, _build_persist_user_message, _clear_inflight_turn, _content_display_text, _fail_inflight_turn, _inflight_text, _persist_turn_message, _record_inflight_correction, _start_inflight_turn, _strip_prompt_echo, _turn_failure_detail
- `tui_gateway.session_lifecycle`: _announce_cancelled_gateway_approvals, _announce_session_reclaimed, _attach_lease, _attach_worker, _cancel_ws_orphan_reap, _canonical_ledger_refusal, _claim_active_session_slot, _close_session_by_id, _detached_lease_holder, _end_unless_ledger_busy, _ensure_active_session_slot, _finalize_session, _hold_transcript_claim, _install_borrowed_lease, _interrupt_session_turn, _is_gateway_owned_source, _lease_metadata, _lease_retry, _lifecycle_own_sid, _lock_vault_managers, _notify_session_boundary, _other_runtime_lease_guard, _pop_session_by_id, _rebind_live_transport, _reclaim_idle_released_lease, _release_active_session_slot, _release_deferred_active_session_lease, _release_hosted_room_turn_slot, _require_transcript_owner, _schedule_ws_orphan_reap, _session_has_active_delegations, _session_holds_transcript_claim, _session_turn_admission, _settle_isolated_turn_before_close, _start_session_work, _take_over_detached_runtime_lease, _teardown_popped_session, _teardown_session, _transcript_claim, _transfer_active_session_slot, _ws_orphan_turn_activity_is_fresh, _ws_session_is_detached
- `tui_gateway.session_notifications`: _async_delegation_display_metadata, _background_notifications_off, _collect_kanban_notifications, _format_kanban_event_text, _hud_surface_note, _kb_board_key, _kb_completed, _kb_first_line, _kb_poll_board, _kb_reclaim_stray_subs, _kb_stray_delegate_keys, _kb_timed_out, _loop_route_is_gateway_chat, _maybe_fire_tui_heartbeat_tick, _maybe_fire_tui_loop_tick, _notif_abandon_loop_tick, _notif_claim_turn, _notif_current_keys, _notif_defer_event, _notif_dispatch_completions, _notif_dispatch_event, _notif_gateway_owns_heartbeat, _notif_handle_event, _notif_handle_ready, _notif_live_session_matches, _notif_locked_sessions, _notif_log_failure, _notif_loop_status, _notif_other_profile_session_owns, _notif_poll_kanban, _notif_poll_kanban_scoped, _notif_refusal_backoff, _notif_release_claim, _notif_release_turn, _notif_resolve_event_key, _notif_session_matches, _notif_slash_loop_tick, _notif_submit, _notif_take_for_turn, _notif_unowned_event, _notification_event_belongs_elsewhere, _notification_event_dedup_key, _notification_event_requires_owner, _notification_poller_loop, _notification_poller_scoped_loop, _prepend_note, _session_owns_live_wakeup_schedule, _session_owns_notification_event, _session_owns_pending_process_notification, _session_process_owners, _start_notification_poller, _wire_desktop_sinks
- `tui_gateway.session_reaper`: _cache_expiry_job, _cache_expiry_submit, _cache_expiry_worker, _compact_before_cache_expiry, _compact_then_close, _offload_expired_cache, _session_has_pending_flush, _session_is_evictable, _session_is_lru_evictable, _session_is_reapable, _session_lease_is_idle
- `tui_gateway.session_registry`: _announce_built_agent, _attach_built_agent, _await_resume_history, _deferred_build_agent_kwargs, _find_live_session_by_key, _finish_agent_build, _init_session, _live_profile_matches, _session_live_item, _session_live_status, _session_live_title, _session_lookup_key, _session_pending_kind, _start_agent_build, _start_session_services, _wait_agent, _wire_session_agent, _with_checkpoints
- `tui_gateway.session_transports`: _attach_session_transport, _session_auth_user_id, _session_transport_contains, _transport_auth_user_id, _warn_foreign_login
- `tui_gateway.session_workdir`: _adopt_submit_user_row, _context_cwd_is_launch_artifact, _display_session_cwd, _emit_settled_session_info, _ensure_session_db_row, _heal_dead_cwd, _history_without_ephemeral_scaffolding, _host_cwd_is_terminal_cwd, _is_hermes_owned_cwd, _is_launch_dir, _is_other_profiles_cwd, _is_remote_launch_cwd, _new_message, _persist_branch_seed, _persist_session_cwd_and_schedule_git_meta, _persist_session_git_meta, _persist_submit_user_row, _persisted_session_cwd, _reconcile_session_cwd_from_terminal, _register_session_cwd, _resumable_stored_cwd, _rewind_active_session_history, _schedule_row_git_meta, _session_is_local_backend, _store_error_text, _submit_row_owner_key, _submit_row_target_key, _terminal_task_cwd_with_source, _workdir_reraise_disk_full, _workdir_row_model_config, _workdir_valid_generation, _write_submit_user_row
- `tui_gateway.slash_worker`: SkillSlashRefused.__init__, _prepare_slash_worker_runtime, _refuse_skill_slash, _reply, _run, _slash_base, _start_legacy_parent_watchdog, _sw_log, main
- `tui_gateway.slash_worker_client`: _SlashWorker.__init__, _SlashWorker._drain_stderr, _SlashWorker._drain_stdout, _SlashWorker.close, _SlashWorker.pop_seed, _SlashWorker.run, _prepend_tool_paths, _stop_worker_group
- `tui_gateway.store_handles`: _launch_persistence, _persistence_beside, _release_persistence
- `tui_gateway.synthetic_turn`: SyntheticHeavyAgent.__init__, SyntheticHeavyAgent._has_stream_consumers, SyntheticHeavyAgent._parse_spec, SyntheticHeavyAgent.clear_interrupt, SyntheticHeavyAgent.interrupt, SyntheticHeavyAgent.run_conversation, maybe_build_synthetic_agent, synth_turn_armed
- `tui_gateway.theme_bridge`: theme_request
- `tui_gateway.tool_progress`: _cache_todo_state, _connector_lifecycle_is_stale, _connector_tool_lifecycle, _count_list, _emit_tool_lifecycle, _fmt_tool_duration, _on_tool_complete, _on_tool_progress, _on_tool_start, _prepare_tool_result_metadata, _progress_moa_phase, _progress_moa_progress, _progress_moa_reference, _progress_output_risk, _progress_reasoning, _progress_subagent, _progress_tool_progress, _session_todo_state, _tool_args_text, _tool_labels, _tool_result_needs_user, _tool_summary
- `tui_gateway.turn_marker`: _cross_process_lock, _load, _prune, _started_at, _update, _writer_identity, clear_turn_marker, record_turn_start
- `tui_gateway.user_device_sidecar`: SidecarDeviceRoute.request, _declared, _peers, agent_is_stale, bind, build_scope, declares_device, note, release, sync_agent
- `tui_gateway.user_messages`: agent_init_failed_message, turn_error_hint, turn_error_text, turn_error_title

**Only the older server alone answers the request.**

- `tui_gateway.agent_callbacks`: _background_agent_kwargs, _ephemeral_preview_agent_kwargs, _preview_restart_callbacks, _preview_tool_result_preview, _restart_status_factory, _side_agent_session_db
- `tui_gateway.agent_factory`: _parse_model_config, _row_follows_profile, _stored_session_runtime_overrides
- `tui_gateway.checkpoints`: undo_hint_fields
- `tui_gateway.compute_host_bridge`: _cancel_session_requests, _compress_via_compute_host, _lock_compute_host_clarify
- `tui_gateway.methods_bot_relay`: _.bot_delivery.list, _.bot_relay.deliver, _.bot_relay.outbox.drain, _.bot_relay.reply, _.bot_relay.roster.sync, _relay_root
- `tui_gateway.methods_complete`: _.complete.path, _.complete.slash, _.model.options
- `tui_gateway.methods_config`: _.config.get, _.setup.runtime_check, _.setup.status, _cfg_get_fast, _cfg_get_mtime, _cfg_get_personality, _cfg_get_project, _cfg_get_provider, _cfg_get_reasoning, _cfg_get_thinking_mode, _display_raw, _display_word, _readiness_check, _readiness_cleared, _readiness_share
- `tui_gateway.methods_groups`: _.groups.approve, _.groups.attachment.download, _.groups.attachment.upload, _.groups.capabilities, _.groups.continue, _.groups.create, _.groups.disband, _.groups.discard, _.groups.list, _.groups.list_all, _.groups.members.update, _.groups.peer.invite, _.groups.peer.register, _.groups.peer.revoke, _.groups.retry, _.groups.send, _.groups.state, _.groups.stop, _grant_expiry, _local_catalog, _shared_room_page
- `tui_gateway.methods_onboarding`: _.onboarding.set_run, _.onboarding.skip, _.onboarding.start, _.onboarding.state, _claim_before_run, _delete_unfinished_chat, _discard_unfinished_runs, _has_conversational_runs, _live_session_ids, _retire_conversational_runs, _sessionless_state, _withdraw_setup_cards
- `tui_gateway.methods_profiles`: _.profiles.list, _canonical_session_row, _display_count_field, _latest_message_preview, _latest_profile_session_rows, _profile_session_fields, _profile_ui_meta_fields, _resurrect_recoverable_canonical
- `tui_gateway.methods_prompt`: _.approval.pending, _.approval.received, _.approval.respond, _.clarify.lock, _.file.attach, _.image.attach_bytes, _.media.attach_bytes, _.preview.restart, _.prompt.background, _.prompt.btw, _.prompt.submit, _approval_reply, _approval_respond_session_fallback, _archived_user_turns, _claim_submit_turn, _coerce_truncate_int, _find_user_turn_by_row_id, _history_user_indices, _hosted_submit_error, _legacy_group_fence_error, _lock_in_submit_turn, _mem_db_pair_agrees, _merge_carrier_holds_target_text, _owner_approvals, _parse_truncation_params, _persist_session_row_for_submit, _resolve_truncate_row_id, _resolve_truncation_ordinal, _row_ids_of, _run_after_agent_ready, _side_agent_args, _side_agent_files, _slot_refusal, _spawn_side_agent, _storage_error_data, _submit_to_ledger_owner, _truncate_history_for_submit, _typed_stop_phrase_response, _unstage_refused_images
- `tui_gateway.methods_session`: _.delegation.pause, _.handoff.fail, _.handoff.request, _.handoff.state, _.llm.oneshot, _.message.react, _.session.activate, _.session.active_list, _.session.archive, _.session.branch, _.session.branch_stored, _.session.branch_whole, _.session.close, _.session.compress, _.session.context_breakdown, _.session.create, _.session.cwd.set, _.session.delete, _.session.events.since, _.session.history, _.session.list, _.session.resume, _.session.save, _.session.set_hidden, _.session.title, _.session.undo, _.session.usage, _.session.workspace.move, _.subagent.steer, _Resume.__init__, _Resume.child_history, _Resume.claim, _Resume.info, _Resume.messages, _Resume.mint, _Resume.read_history, _Resume.record, _Resume.restore, _compress_live, _create_session, _cwd_info, _find_live_unpersisted, _flag, _make_agent_in_context, _new_runtime_ids, _resume_adopt_stranded, _resume_cold, _resume_deferred, _resume_eager, _resume_follow_tip, _resume_guard, _resume_lazy, _resume_live_unpersisted, _resume_locate, _resume_materialize_minted, _resume_response, _resume_reuse_live, _resume_reuse_live_locked, _save_via_compute_host, _session_list_by_title, _session_row_summary, _snapshot_sessions, _unarchive_recoverable
- `tui_gateway.methods_session_branch`: _branch_idempotent_hit, _branch_live, _branch_parent_history, _branch_source_history, _branch_title, _branch_title_for, _build_branch_agent, _completed_turn, _completed_turn_prefix, _parent_turn_live, _visible_branch_history
- `tui_gateway.methods_session_control`: _.session.control, _.session.control.read, _dispatch_command, _dispatch_envelope, _execute_heartbeat_action, _execute_manager_action, _execute_subgoal_action, _manager_error_message, _validate_action_args
- `tui_gateway.methods_session_interrupt`: _.session.interrupt, _note_turn_pause, _recover_unreachable_compute_host_turn, _resume_wake_after_interrupt
- `tui_gateway.methods_session_model_guard`: create_overrides, model_override_conflict
- `tui_gateway.methods_session_seed`: _discard_unadmitted, _persist_branch, _seed_branch_row, _seed_row
- `tui_gateway.methods_slash`: _usage_nous_fields
- `tui_gateway.methods_subagents`: _.subagent.interrupt, _.subagent.list, _.subagent.tail, _child_session_id, _failed_delegations, _owned_subagent_record, _visible_subagent_records
- `tui_gateway.methods_tools`: _.commands.catalog, _.process.kill, _.rollback.diff, _.rollback.list, _.rollback.restore, _.shell.exec, _.skills.reload, _.slash.exec, _.tools.show, _cmd_exec_session, _notify_catalog_refreshed, _profile_skill_command, _skill_dispatch_or_refuse, _slash_worker_for, _worker_refused_skill
- `tui_gateway.methods_voice`: _.client.activity, _.client.capabilities, _.ping
- `tui_gateway.model_switch`: _lazy_info_route
- `tui_gateway.owner_forward`: _Relay.__init__, _Relay._pending, _Relay._relay, _Relay._run, _Relay._submit, _Relay.run, _payload_for, discover_owner, forward_prompt, forwardable
- `tui_gateway.profile_roster_cache`: cached_session_fields, cached_ui_meta_fields, profile_yaml_signature
- `tui_gateway.prompt_attachments`: _allowed_image_extensions
- `tui_gateway.rpc_dispatch`: _undo_target_error
- `tui_gateway.server`: _default_session_cwd, _enable_gateway_prompts, _live_session_identity, _open_requests, _pending_approval_request_payload, _pending_connection_request_payload
- `tui_gateway.server_requests`: lock_answer
- `tui_gateway.session_auto_continue`: _ac_try_correction, _auto_continue_config, _auto_continue_note, _handle_busy_submit, _interrupt_busy_session, _maybe_schedule_auto_continue
- `tui_gateway.session_history`: _coerce_seed_history, _expand_skill_invocation_for_replay, _history_text_only_part, _is_text_only_busy_payload
- `tui_gateway.session_lifecycle`: _close_session_rpc, _reattach_refusal
- `tui_gateway.session_reaper`: _schedule_session_cap_enforcement
- `tui_gateway.session_registry`: _agent_build_wait_cap, _any_live_session_claims_key, _carried_text_anchor, _carried_text_key, _claim_or_reuse_live, _claim_parked_runtimes, _deferred_session_record, _durable_ids, _fallback_session_info, _finalize_superseded_runtimes, _history_row_id, _is_server_minted_key, _lazy_resume_info, _legacy_display_anchor, _live_session_payload, _live_visible_history, _load_resume_transcript, _maybe_notify_auto_prune, _new_session_key, _read_resume_transcript, _reconcile_display_with_live, _schedule_agent_build, _schedule_resume_hydration, _wait_agent_for_prompt
- `tui_gateway.session_workdir`: _resolve_create_cwd, _set_session_cwd, _terminal_task_cwd, _workspace_cwd
- `tui_gateway.side_attachments`: check_session_files, parse_side_attachments
- `tui_gateway.store_handles`: _profile_session_db, _release_db
- `tui_gateway.tool_progress`: _attach_todo_state
- `tui_gateway.turn_marker`: read_turn_marker
- `tui_gateway.user_messages`: resume_failed_message

**Only tests of Hermes call it, or a program that is no gateway.**

- `tui_gateway.agent_callbacks`: _prompt_text
- `tui_gateway.change_notice_log`: read_session_fingerprints
- `tui_gateway.change_watcher`: _reset_change_notice_state
- `tui_gateway.command_discovery`: clear_command_catalog_cache
- `tui_gateway.contracts.registry`: assert_complete
- `tui_gateway.entry`: _claim_launch_home, _close_rpc_stdin_on_exec, _install_sidecar_publisher, _log_exit, _private_rpc_stdin_windows, _serve, _write_or_exit
- `tui_gateway.event_publisher`: WsPublisherTransport.__init__, WsPublisherTransport._drain, WsPublisherTransport.close, WsPublisherTransport.write
- `tui_gateway.event_replay`: reset_replay_state
- `tui_gateway.host_supervisor`: append_log_record
- `tui_gateway.hosted_room_peer_transport`: FailoverHostedRoomPeerClient.__init__, FailoverHostedRoomPeerClient._call, FailoverHostedRoomPeerClient.active_link, FailoverHostedRoomPeerClient.bind_room_scope
- `tui_gateway.hosted_room_server_rpc`: HostedRoomSessionError.__init__
- `tui_gateway.methods_bot_relay`: _roster_root
- `tui_gateway.methods_groups`: start_hosted_room_service
- `tui_gateway.methods_profiles`: _live_count_field
- `tui_gateway.plugin_inject`: clear_tui_message_injector, inject_tui_session_message, install_tui_message_injector
- `tui_gateway.project_tree_paging`: clear_snapshots
- `tui_gateway.session_lifecycle`: _ws_session_is_orphaned
- `tui_gateway.transport`: TeeTransport.__init__, TeeTransport.close, TeeTransport.write

**It is the program of the older server alone, and Hermes starts it only in tests.**

- `tui_gateway.entry`: main

**It is for the group chats of the older server, and a gateway has its own.**

- `tui_gateway.hosted_room_server_rpc`: HostedRoomServerRPC.__init__, HostedRoomServerRPC._call, HostedRoomServerRPC._session_record, HostedRoomServerRPC._submit, HostedRoomServerRPC.approve, HostedRoomServerRPC.create, HostedRoomServerRPC.history, HostedRoomServerRPC.info, HostedRoomServerRPC.interrupt, HostedRoomServerRPC.resolve_exact, HostedRoomServerRPC.resume, HostedRoomServerRPC.submit

**It is a program of its own, and systemd starts it when the gateway ends.**

- `gateway.cgroup_cleanup`: _live_gateway_among, _parent_is_systemd, _read_cgroup_pids, main, reap_cgroup, reap_foreground_scopes
- `gateway.systemd_stop_mark`: _resolve_target_pid, main

**It is for Windows only.**

- `gateway.control_socket`: GatewayControlServer._start_windows, _PipeControlProtocol.__init__, _PipeControlProtocol.connection_made, _PipeControlProtocol.data_received, _query_windows_pipe, _query_windows_pipe_with_status, windows_pipe_name
- `gateway.restart_launch`: spawn_windows_restart_watcher, windows_restart_plan
- `gateway.run_shutdown`: GatewayShutdownMixin._spawn_windows_restart_watcher
- `gateway.runtime_bootstrap_windows`: NativeControlServer.__init__, NativeControlServer._create_pipe, NativeControlServer._run, NativeControlServer.close, NativeControlServer.start, RefusedOwner.__init__, _accept, _api, _complete, _disconnect_pipe, _native, _peer_subject, _pipe_client_sid, _pipe_security, _pipe_server_session, _process_sid, _read_line, _remaining_ms, _server_subject, _session_of, _sid_text, _token_sid, _write, classify_refused_owner, judge_pipe_server, probe_refused_owner, query_runtime_control, refused_owner_remedy
- `gateway.status_taskkill`: taskkill_tree
- `gateway.windows_proactor_accept`: GuardedAccept.__call__, GuardedAccept.__init__, GuardedAccept._issue_accept, dropped_peer

**Only tests of Hermes call it.**

- `gateway.runtime_contract`: next_start_action

**It is a program of its own, for a person at a terminal.**

- `plugins.platforms.google_chat.oauth`: main

**Only _sanitize_matrix_html calls it, and in Rust that function does the whole work with html5gum.**

- `plugins.platforms.matrix.adapter_html`: _MatrixHtmlSanitizer.__init__, _MatrixHtmlSanitizer._emit, _MatrixHtmlSanitizer._safe_attrs, _MatrixHtmlSanitizer._safe_url, _MatrixHtmlSanitizer.get_html, _MatrixHtmlSanitizer.handle_charref, _MatrixHtmlSanitizer.handle_data, _MatrixHtmlSanitizer.handle_endtag, _MatrixHtmlSanitizer.handle_entityref, _MatrixHtmlSanitizer.handle_starttag

**Only the command `hermes gateway setup` calls it, and that is no gateway.**

- `plugins.platforms.a2a`: interactive_setup
- `plugins.platforms.bluebubbles.adapter`: interactive_setup
- `plugins.platforms.buzz.adapter`: interactive_setup
- `plugins.platforms.discord.onboarding`: interactive_setup
- `plugins.platforms.google_chat.adapter`: interactive_setup
- `plugins.platforms.irc.adapter`: interactive_setup
- `plugins.platforms.line.adapter`: interactive_setup
- `plugins.platforms.matrix.adapter`: interactive_setup
- `plugins.platforms.mattermost.adapter`: interactive_setup
- `plugins.platforms.raft.adapter`: interactive_setup
- `plugins.platforms.signal.setup`: interactive_setup
- `plugins.platforms.simplex.adapter`: interactive_setup
- `plugins.platforms.slack.adapter`: interactive_setup
- `plugins.platforms.teams.adapter`: interactive_setup
- `plugins.platforms.telegram.adapter`: interactive_setup
- `plugins.platforms.whatsapp.adapter`: interactive_setup
- `plugins.platforms.whatsapp_cloud.adapter`: _interactive_setup

<!-- end of the list -->
