"""The cases of `plugins install`, for test-kit/plugin_install_oracle.py. All plugins are invented.

A case has `commits` (the whole tree of each commit of the plugin repository; one small plugin when it is not there),
`home` (the files of the home before the first step), `root` (files beside the home), `git` (lines of a shell script
that stand before the real git) and `steps`. A step changes `home` again, resets the repository to `commit`, leaves the
`journal` of an installation that stopped, and then runs `args`. `stop` ends the program in the middle, after it put a
file in its place for the given time. `fail` refuses that file. `interrupt` presses Ctrl-C when a file of this name is
there. `talk` runs it at a terminal: each pair is a question and the answer to it. `refused` is the text of ferrmes for
something that it cannot install yet: without `refused`, the case compares with Hermes. `differs` has the texts of Hermes
that are another text in ferrmes, each with its reason.
`{url}`, `{root}`, `{rev0}` and `{REV0}` stand for the address, the folder and the commits.
"""

import json

DEMO = {"plugin.yaml": "name: demo\nversion: 1\n"}
CODE = {"plugin.yaml": "name: demo\nversion: 1\n", "__init__.py": "def register(ctx):\n    pass\n"}
CAUTION = {**DEMO, "test.so": "fixture\n"}
MEMORY = {"plugin.yaml": "name: demo\n", "__init__.py": "class DemoProvider(MemoryProvider):\n    pass\n"}
MODEL = {"plugin.yaml": "name: demo\nkind: model-provider\n"}
LACKS = {**CODE, "__init__.py": "from hermes_cli.config import load_config\n\ndef register(ctx):\n    load_config()\n",
         "more.py": "from hermes_cli.config import load_config\n"}
# ferrmes also says what the plugin needs and ferrmes does not have, once, before the plugin is in its place.
NAMES = [("/repo...\n\n", "/repo...\nWarning: __init__.py:1, more.py:1: ferrmes does not have "
          "hermes_cli.config.load_config of Hermes v1.0.8 yet. If this runs while loading and the error escapes, the plugin "
          "will not load.\n\n")]
# ferrmes-7th.19.13: no command of ferrmes warns about a broken settings file and keeps a copy of it yet.
BROKEN = [(start + "Your settings file (<root>/home/config.yaml) has a formatting error at line 2. Hermes is running on default "
           "settings until it is fixed, so none of your saved settings are applied. Open it with `hermes config edit`, fix line "
           "2, then run `hermes config check`. A copy of the broken file was saved to "
           "<root>/home/backups/config/config.yaml.corrupt.<time>." + end, "") for start, end in (
               ("", " Details: expected ',' or ']', but got '<stream end>'\n"),
               ("⚠️  hermes config: ", "\n    Details: expected ',' or ']', but got '<stream end>'\n"))]
# ferrmes has no `hermes pm`. Its texts name what a user of ferrmes can do.
REPAIR = [("Run hermes pm repair, then", "Install the plugin again with `hermes plugins install --force`, then")]
RESOLVE = [("Run `hermes pm install` to resolve dependencies, then retry.", "To try again, install the plugin with --force.")]
WAY_OUT = [("run `hermes pm repair`", "to start without the packages of the plugins, move the folder "
            "<root>/home/installs/<installation> away")]
SCAN = "Only continue if you trust the source. [y/N]: "
ENABLE = "Enable 'demo' now? [y/N]: "
USE = "Use 'demo' as the memory provider now? [y/N]: "
OFF = ["{url}", "--no-enable"]
ON = ["{url}", "--enable"]


def tree(manifest, **files):
    return {"plugin.yaml": manifest, **files}


def package(app=None, system="linux", **files):
    """A package for more than one agent. With `app`, it has a server that needs this program."""
    schemas = "https://agent-plugins.org/schemas/1.0.0/"
    manifest = {"$schema": schemas + "plugin.schema.json", "name": "demo", "version": "1.0"}
    if app:
        manifest["extensions"] = {"com.nousresearch.hermes": {"servers": {"worker": {
            "app": {system: {"presence": "executable", "location": app}}, "requires": {"app": True}}}}}
        files["mcp.json"] = json.dumps({"$schema": schemas + "mcp.schema.json",
                                        "mcpServers": {"worker": {"type": "stdio", "command": "sh"}}})
    return {"plugin.json": json.dumps(manifest), **files}


def one(name, files=None, args=None, **case):
    """One commit and one run."""
    step = {key: case.pop(key) for key in ("talk", "ferrmes_talk", "stdin", "env", "umask", "busy", "gateway", "start", "journal", "before", "fail",
                                          "interrupt") if key in case}
    return {"name": name, "commits": [files or DEMO], "steps": [{"args": args or ["{url}"], **step}], **case}


RIGHTS = "name: demo\ncapabilities: [llm.model_override, tools.override, an-invented-right]\n"
RIGHTS_QUESTION = "Grant these capabilities?  "
SETTINGS = """\
name: demo
config_schema:
  message: {type: string, default: sample, description: A line that the plugin prints}
  count: {type: integer, default: 3}
  ratio: {type: number}
  mode: {type: string, enum: [calm, loud], default: calm}
  shout: {type: boolean, default: false, label: Shout it}
  words: {type: list, default: [one]}
  key: {type: string, secret: true, description: An invented key}
"""
ENVIRONMENT = """\
name: demo
requires_env:
  - DEMO_FIRST
  - {name: DEMO_SECOND, description: The second value, url: "https://example.invalid/key"}
  - {name: DEMO_SECRET, description: An invented key, secret: true}
  - {description: An entry without a name}
"""
OAUTH = """\
oauth:
  - {id: mail, client_id_env: DEMO_CLIENT, authorize_url: "https://id.example.invalid/a", hosts: [api.example.invalid],
     token_url: "https://id.example.invalid/t", scopes: [read]}
"""
STUB = {
    "refuses": 'case " $* " in *" clone "*) echo "fatal: repository not found" >&2; exit 128;; esac\n',
    "repeats the address": 'for last; do case "$last" in https:*) echo "fatal: unable to access $last: 404" >&2; exit 128;; '
                           'esac; done\n',
    "slow clone": 'case " $* " in *" clone "*) exec sleep 60;; esac\n',
    "says when it clones": 'case " $* " in *" clone "*) : > "$HOME/clones"; exec sleep 60;; esac\n',
    "slow fetch": 'case " $* " in *" fetch "*) exec sleep 60;; esac\n',
    "slow checkout": 'case " $* " in *" checkout HEAD "*) exec sleep 60;; esac\n',
    "no fetch": 'case " $* " in *" fetch "*) echo "fatal: no such commit" >&2; exit 128;; esac\n',
    # The clone of the second installation ends after the first installation.
    "takes turns": 'case " $* " in *" clone "*) mkdir "$HOME/first" 2>/dev/null || until [ -e '
                   '"$HERMES_HOME/plugins/.install-metadata.json" ] && ! ls "$HERMES_HOME"/installs/*/publication.json '
                   '>/dev/null 2>&1 && flock -n "$HERMES_HOME/cache/plugin-update-locks/demo.lock" true; do sleep 0.02; '
                   'done;; esac\n',
    # The clone has a file that nobody may read. The second one gives that right to nobody again.
    "hides": 'case " $* " in *" clone "*) /usr/bin/git "$@" || exit; for last; do :; done; chmod 000 "$last/note.txt"; '
             'chmod 000 "$last/data"; exit;; esac\n',
    # A private repository, and a list of what it saw.
    "private": r"""
seen() { mkdir -p "$HERMES_HOME/outside"; echo "$1" >> "$HERMES_HOME/outside/requests"; }
for argument; do address=$last; last=$argument; done
case " $* " in
*" credential "*)
    seen "asks for $(tr '\n' ' ')"
    printf 'username=test\npassword=fixture-key\n\n'
    exit;;
*" clone "*|*" fetch "*)
    key=$(env | sed -n 's/^GIT_CONFIG_VALUE_[0-9]*=Authorization: //p')
    seen "$address ${key:-no key}"
    case "$address $key" in *test:fixture-key@*|*"basic dGVzdDpmaXh0dXJlLWtleQ==") ;;
    *) echo "HTTP 401: requires a credential" >&2; exit 128;; esac
    case " $* " in *" fetch "*) exec /usr/bin/git fetch -q --depth 1 "file://$HOME/repo" "$last";; esac
    /usr/bin/git clone -q --depth 1 "file://$HOME/repo" "$last" || exit
    exec /usr/bin/git -C "$last" remote set-url origin "$address";;
esac
""",
}
PRIVATE = ["https://github.com/invented/demo", "--no-enable"]
PACKAGES = {"python": ("pyproject.toml", '[project]\nname = "demo"\nversion = "1"\ndependencies = ["invented-package"]\n'),
            "node": ("package.json", '{"name": "demo", "version": "1.0.0", "dependencies": {"invented-package": "1.0.0"}}\n')}
BLOCKED_CONFIG = "plugins:\n  enabled: [other]\n  disabled: [demo, memory/demo]\n"

CASES = [
    # The options. ferrmes has the help of Hermes for 80 columns. `start` is the whole program, with all its options.
    *({"name": f"options-{label}", "steps": [{"args": options, "env": {"COLUMNS": "80"}, "start": True}]} for label, options in {
        "none": [], "help": ["--help"], "two-sources": ["{url}", "{url}"], "unknown": ["{url}", "--invented"],
        "yes-and-no": [*ON, "--no-enable"], "no-value": ["{url}", "--ref"], "both-deps": ["{url}", "--no-deps", "--yes-deps"],
        "empty-source": [""], "short-form": ["{url}", "-f", "--no-en"]}.items()),

    # The source.
    one("ref-is-a-branch", args=["{url}", "--ref", "main"]),
    one("not-a-source", args=["not a source"]),
    one("owner-only", args=["owner/"]),
    one("name-in-the-catalog", args=["weather"], refused="Installing by catalog name is not available in ferrmes yet."),
    # The output of ferrmes never shows a key.
    one("key-in-the-address", args=["https://user:invented-key@example.invalid/demo.git"],
        differs=[("user:invented-key@", "")]),
    one("key-in-a-refused-address", args=["https://user:invented-key@example.invalid/demo.git#../outside"],
        differs=[("user:invented-key@", "")]),
    one("key-in-an-address-with-capitals", args=["https://user:invented-key@Example.invalid/Demo.git?token=invented-word#tools"],
        git=STUB["refuses"], differs=[("user:invented-key@", ""), ("?token=invented-word", "")]),
    one("key-in-an-error-of-git", args=["https://user:invented-key@example.invalid/demo.git"],
        git=STUB["repeats the address"], differs=[
            ("Cloning https://user:invented-key@", "Cloning https://"), ("from https://user:invented-key@", "from https://")]),
    # A person copied the line end too. The output repeats the address as it is.
    *(one(f"line-end-{label}", args=[source, "--no-enable"], git=STUB["refuses"]) for label, source in {
        "after-a-short-name": "invented/demo\n", "after-an-address": "https://example.invalid/invented/demo.git\n",
        "before-a-short-name": "\ninvented/demo"}.items()),
    one("source-is-refused", args=["{url}"], git=STUB["refuses"]),
    one("private-repository", args=["https://example.invalid/invented/demo", "--no-enable"], git=STUB["private"]),
    {"name": "private-repository-at-a-commit", "commits": [DEMO, tree("name: demo\nversion: 2\n")], "git": STUB["private"],
     "steps": [{"args": [*PRIVATE, "--ref", "{rev0}"]}]},
    one("private-repository-with-its-key-in-the-address", git=STUB["private"],
        args=["https://test:fixture-key@github.com/invented/demo.git", "--no-enable"],
        differs=[("Cloning https://test:fixture-key@", "Cloning https://"),
                 ("installed: https://test:fixture-key@", "installed: https://")]),
    one("private-repository-by-short-name", args=["invented/demo", "--no-enable"], git=STUB["private"]),
    one("private-repository-with-a-wrong-key", args=PRIVATE, git=STUB["private"], env={"GITHUB_TOKEN": "invented-token"}),
    one("private-repository-without-the-right-key", args=PRIVATE, env={"GITHUB_TOKEN": "invented-token"},
        git=STUB["private"].replace("password=fixture-key", "password=wrong-key")),
    one("git-is-not-in-the-path", env={"PATH": "/nowhere"}),
    one("clone-timeout", args=["{url}"], git=STUB["slow clone"], home={"config.yaml": "plugins: {clone_timeout_seconds: 1}\n"}),
    one("ctrl-c-in-the-download", args=[*OFF, "--force"], git=STUB["says when it clones"], interrupt="clones",
        home={"plugins/demo/plugin.yaml": "name: demo\nversion: 0\n"}),
    one("fetch-timeout", args=["{url}", "--ref", "{rev0}"], git=STUB["slow fetch"],
        home={"config.yaml": "plugins: {clone_timeout_seconds: 1}\n"}),
    one("checkout-timeout", {"tools/demo/plugin.yaml": "name: demo\n"}, ["{url}#tools/demo"], git=STUB["slow checkout"],
        home={"config.yaml": "plugins: {clone_timeout_seconds: 1}\n"}),
    one("commit-is-not-there", args=["{url}", "--ref", "{rev0}"], git=STUB["no fetch"]),
    one("another-commit", args=["{url}", "--ref", "{rev0}"],
        git=f'case " $* " in *" rev-parse HEAD "*|*" rev-parse --verify HEAD"*) echo {"2" * 40}; exit;; esac\n'),
    {"name": "subfolder", "commits": [{"tools/demo/plugin.yaml": "version: 2\n", "tools/demo/a [b]*.txt": "kept\n",
                                       "other/large.txt": "not a part of the plugin\n", "top.txt": "nor this\n"},
                                      {"tools/demo/plugin.yaml": "version: 3\n", "other/large.txt": "changed\n"}],
     "steps": [{"args": ["{url}#tools/demo", "--no-enable"], "commit": 0},
               {"args": ["{url}#tools/demo", "--no-enable", "--force", "--ref", "{rev1}"], "commit": 1}]},
    one("subfolder-is-not-there", args=["{url}#tools/missing"]),
    one("subfolder-is-outside", args=["{url}#../outside"]),
    one("subfolder-is-a-link", {"plugin.yaml": "name: demo\n", "way": {"link": "../../.."}}, ["{url}#way"]),
    {"name": "pin", "commits": [DEMO, tree("name: demo\nversion: 2\n")],
     "steps": [{"args": ["{url}", "--ref", "{REV0}", "--no-enable"]},
               {"args": OFF},
               {"args": [*OFF, "--force"]},  # the pin stays
               {"args": ["{url}", "--ref", "{rev1}", "--no-enable"]},
               {"args": ["{url}", "--ref", "{rev1}", "--no-enable", "--force"]}]},
    {"name": "pin-stays-without-the-folder", "commits": [DEMO, tree("name: demo\nversion: 2\n")],
     "steps": [{"args": ["{url}", "--ref", "{rev0}", "--no-enable"]},
               {"home": {"plugins/demo": None}, "args": OFF}]},
    {"name": "head-moves-without-a-pin", "commits": [DEMO, tree("name: demo\nversion: 2\n")],
     "steps": [{"args": OFF, "commit": 0}, {"args": [*OFF, "--force"], "commit": 1}]},
    {"name": "pinned-from-another-source", "commits": [DEMO, {"new/plugin.yaml": "name: demo\nversion: 2\n"}],
     "steps": [{"args": ["{url}", "--ref", "{rev0}", "--no-enable"]},
               {"args": ["{url}#new", "--no-enable", "--force"], "commit": 1}]},
    one("ref-is-a-tag", args=["{url}", "--ref", "{rev1}"], tag=True),
    # The first start of a profile of Hermes gets its default plugins. ferrmes has none yet.
    {"name": "another-profile", "commits": [CODE], "differs": [("Waiting for the default plugin install to finish\u2026\n", "")],
     "home": {"profiles/work/config.yaml": "other: 1\n", "config.yaml": "other: 2\n"},
     "steps": [{"before": ["-p", "work"], "args": ON, "start": True}, {"args": OFF}]},
    one("allow-removed", tree("name: or-picker\n"), [*OFF, "--allow-removed"]),
    one("removed", tree("name: or-picker\n")),
    one("removed-is-enabled", tree("name: or-picker\n"), [*ON, "--allow-removed"]),
    one("removed-in-the-saved-catalog", args=["{url}"], home={"cache/plugin-catalog.json":
        '{"removed": [{"name": "demo", "reason": "An invented reason", "date": "2026-02-03"}]}'}),

    # The manifest and the name.
    *(one(f"manifest-{label}", tree(text)) for label, text in {
        "version-1": "name: demo\nmanifest_version: 1\n", "version-2": "name: demo\nmanifest_version: 2\n",
        "version-99": "name: demo\nmanifest_version: 99\n", "version-text": "name: demo\nmanifest_version: new\n",
        "needs-a-newer-hermes": "name: demo\nrequires_hermes: '>=99'\n", "broken": "name: [demo\n",
        "list": "- demo\n", "empty": "", "update-url": "name: demo\nupdate_url: https://example.invalid/feed.yml\n",
        "update-url-http": "name: demo\nupdate_url: http://example.invalid/feed.yml\n"}.items()),
    *(one(f"name-{label}", tree(f"name: {text}\n")) for label, text in {
        "parent": "../demo", "dot": "'.'", "reserved": "Model-Providers", "hidden": ".demo",
        "folder": "tools/demo", "spaces": "'my demo'"}.items()),
    one("name-reserved-with-force", tree("name: model-providers\n"), ["{url}", "--force"],
        home={"plugins/model-providers/mine/plugin.yaml": "name: mine\nkind: model-provider\n"}),
    one("no-manifest", {"readme.txt": "nothing\n"}, OFF),
    one("only-code", {"__init__.py": "def register(ctx):\n    pass\n"}, OFF),
    one("slot-is-a-link", home={"outside/plugin.yaml": "name: demo\n", "plugins/demo": {"link": "../outside"}}),
    one("slot-is-a-link-with-force", args=["{url}", "--force"],
        home={"outside/plugin.yaml": "name: demo\n", "plugins/demo": {"link": "../outside"}}),
    one("slot-is-a-file", args=OFF, home={"plugins/demo": "a file\n"}),
    one("records-are-broken", args=OFF, home={"plugins/.install-metadata.json": "{broken"}),
    one("files-nobody-may-read", {**DEMO, "note.txt": "text\n", "data/more.txt": "text\n"}, OFF, git=STUB["hides"]),
    one("strict-umask", {**DEMO, "note.txt": "text\n", "run.sh": {"text": "#!/bin/sh\n", "mode": 0o755}}, OFF, umask=0o077),

    # A portable package.
    one("portable", package(**{"skills/one/SKILL.md": "---\nname: one\ndescription: Says one\n---\nSay one.\n"}), OFF),
    one("portable-broken", {"plugin.json": "{broken\n"}),
    one("portable-without-a-schema", {"plugin.json": '{"name": "demo", "version": "1.0"}\n'}),
    one("portable-app-is-there", package("/bin/sh"), OFF),
    one("portable-app-is-missing", package("/usr/bin/an-invented-app"), OFF),
    one("portable-on-another-system", package("/bin/sh", "darwin"), OFF),

    # The safety check.
    one("caution", CAUTION, OFF),
    one("caution-yes", CAUTION, OFF, talk=[(SCAN, "y\n")]),
    one("caution-no", CAUTION, OFF, talk=[(SCAN, "\n")]),
    one("caution-end-of-input", CAUTION, OFF, talk=[(SCAN, "\x04")]),
    one("caution-force", CAUTION, [*OFF, "--force"]),
    one("danger", {**DEMO, "way": {"link": "../../../../outside.txt"}}, [*OFF, "--force"], root={"outside.txt": "outside\n"}),
    one("danger-at-a-terminal", {**DEMO, "way": {"link": "../../../../outside.txt"}}, OFF, root={"outside.txt": "outside\n"},
        talk=[]),
    one("names-like-markup", {**DEMO, "[bold]x[/bold] :smile:.so": "fixture\n"}, OFF),
    one("names-like-markup-at-a-terminal", {**DEMO, "[bold]x[/bold] :smile:.so": "fixture\n"}, OFF, talk=[(SCAN, "n\n")]),
    {"name": "danger-in-a-replacement", "commits": [DEMO, {**DEMO, "way": {"link": "../../../../outside.txt"}}],
     "root": {"outside.txt": "outside\n"}, "steps": [{"args": ON, "commit": 0}, {"args": [*OFF, "--force"], "commit": 1}]},
    one("check-is-off", CAUTION, OFF, home={"config.yaml": "plugins: {scan_on_install: false}\n"}),
    # An installation that would not see the settings of the user does not begin. `start` is the whole program.
    *(one(f"settings-are-ignored-{label}", CAUTION, ON, start=True, **{
          **case, "home": {"config.yaml": "plugins: {scan_on_install: false}\n", **case.get("home", {})}})
      for label, case in {
          "by-the-environment": {"env": {"HERMES_IGNORE_USER_CONFIG": "1"}},
          "by-the-home": {"home": {".env": "HERMES_IGNORE_USER_CONFIG=1\n"}}}.items()),

    # What comes after.
    one("examples", {**DEMO, "config.ini.example": "sample\n", "kept.txt": "from the plugin\n", "kept.txt.example": "sample\n"},
        OFF),
    one("example-is-a-link", {**DEMO, "other.example": {"link": "plugin.yaml"}}, OFF),
    one("example-is-a-folder", {**DEMO, "all.example/one.txt": "sample\n"}, OFF),
    one("after-install", {**DEMO, "after-install.md": "# Next\n\nAn *invented* note with `code`.\n\n- one\n- two\n"}, OFF),
    one("environment", tree(ENVIRONMENT), OFF, stdin="first value\n\nsecret value\n"),
    one("environment-at-a-terminal", tree(ENVIRONMENT), OFF,
        home={".env": {"text": "# mine\nDEMO_SECOND=\nOTHER=1", "mode": 0o640}},
        talk=[("DEMO_FIRST: ", "hidden:first 'value' #1\r"), ("DEMO_SECOND: ", "hidden:\r"),
              ("DEMO_SECRET: ", "hidden:secret\r")]),
    one("environment-with-strange-values", tree("name: demo\nrequires_env: [DEMO_API_KEY, DEMO_PATH, FAL_KEY]\n"), OFF,
        stdin="k\u00e9y\tof mine\x07\n/h\u00f6me\tof mine\x07\nf\u00e4l\n"),
    one("environment-with-a-mask", tree("name: demo\nrequires_env: [DEMO_API_KEY]\n"), OFF, stdin="sk-1...wxyz\n"),
    one("environment-stops", tree(ENVIRONMENT), OFF, talk=[("DEMO_FIRST: ", "hidden:\x03")]),
    one("environment-is-set", tree(ENVIRONMENT), OFF, env={"DEMO_FIRST": "a", "DEMO_SECRET": "c"},
        home={".env": "DEMO_SECOND=b\n"}),
    one("environment-is-managed", tree(ENVIRONMENT), OFF, stdin="first value\n\n\n", env={"HERMES_MANAGED": "nix"}),
    one("sign-in", tree("name: demo\nrequires_auth: [openai-codex]\n" + OAUTH), OFF),
    one("oauth", tree("name: demo\n" + OAUTH), OFF),
    *(one(f"oauth-with-a-variable-of-{label}", tree("name: demo\n" + OAUTH.replace("DEMO_CLIENT", name)), OFF)
      for label, name in {"hermes": "OPENAI_API_KEY", "a-channel": "DEMO_HOME_CHANNEL"}.items()),
    one("rights", tree(RIGHTS), ON),
    one("rights-of-a-plugin-that-is-off", tree(RIGHTS), OFF),
    # ferrmes cannot give rights yet, so it does not ask, and goes on as after a "no".
    one("rights-at-a-terminal", tree(RIGHTS), ON, talk=[(RIGHTS_QUESTION, "n\n")], ferrmes_talk=[],
        differs=[(f"  {RIGHTS_QUESTION}n\n", "")]),
    one("no-deps", CODE, ["{url}", "--no-deps"]),
    *(one(f"{label}-packages-{option}", {**CODE, name: text}, ["{url}", f"--{option}"])
      for option in ("no-deps", "no-enable", "enable") for label, (name, text) in PACKAGES.items()),
    {"name": "packages-without-a-yes-over-an-active-plugin", "commits": [CODE, {**CODE, "pyproject.toml": PACKAGES["python"][1]}],
     "steps": [{"args": ON, "commit": 0}, {"args": [*ON, "--force"], "commit": 1}]},
    {"name": "no-deps-over-an-active-plugin", "commits": [CODE],
     "steps": [{"args": ON}, {"args": ["{url}", "--no-deps", "--force"]}]},

    # The choice.
    one("enable", CODE, ON),
    one("enable-yes", CODE, talk=[(ENABLE, "y\n")]),
    one("enable-no", CODE, talk=[(ENABLE, "n\n")]),
    one("enable-end-of-input", CODE, talk=[(ENABLE, "\x04")]),
    one("enable-without-a-terminal", CODE),
    one("enable-keeps-the-file", CODE, ON, home={"config.yaml": {"text": (
        "# mine\nmodel: invented # why\nplugins:\n  # chosen\n  enabled: [zoo, bird]\n  disabled:\n  - demo\n  - other\n"
        "  disabled_by_update: {demo: 1, other: 2}\n  entries: {demo: {settings: {x: 1}}}\nempty:\n"), "mode": 0o640}}),
    one("enable-in-a-broken-file", CODE, ON, home={"config.yaml": "plugins: [broken\n"}, differs=BROKEN),
    one("enable-in-a-list", CODE, ON, home={"config.yaml": "plugins: [a, b]\n"}),
    one("enable-is-managed", CODE, ON, env={"HERMES_MANAGED": "nix"}),
    one("enabled-before", CODE, home={"config.yaml": "plugins: {enabled: [demo]}\n"}),
    one("enabled-and-disabled", CODE, home={"config.yaml": "plugins: {enabled: [demo], disabled: [demo]}\n"},
        talk=[(ENABLE, "y\n")]),
    {"name": "replace-an-active-plugin", "commits": [CODE, {**CODE, "new.txt": "new\n"}],
     "steps": [{"args": ON, "commit": 0}, {"args": ["{url}", "--force"], "commit": 1},
               {"args": ["{url}", "--force", "--enable"]}, {"args": ["{url}", "--force", "--no-enable"]}]},
    one("memory", MEMORY, ON),
    one("memory-yes", MEMORY, talk=[(USE, "y\n")], home={"config.yaml": "memory: {provider: old, other: 1}\n" + BLOCKED_CONFIG}),
    one("memory-no", MEMORY, talk=[(USE, "n\n")]),
    one("memory-without-a-terminal", MEMORY),
    one("memory-in-enabled", MEMORY, ON, home={"config.yaml": "plugins: {enabled: [demo]}\n"}),
    {"name": "memory-again", "commits": [MEMORY], "steps": [{"args": ON}, {"args": ["{url}", "--force"]},
                                                           {"args": ["{url}", "--force", "--enable"]}]},
    one("memory-is-managed", MEMORY, ON, env={"HERMES_MANAGED": "nix"}),
    one("memory-in-words-only", {"plugin.yaml": "name: demo\n", "__init__.py": '"""Uses a MemoryProvider."""\n'}, ON),
    one("model", MODEL),
    one("model-enable", MODEL, ON),
    one("model-disabled", MODEL, home={"config.yaml": "plugins: {disabled: [demo]}\n"}, talk=[(ENABLE, "y\n")]),
    one("model-disabled-by-folder", MODEL, home={"config.yaml": "plugins: {disabled: [model-providers/demo]}\n"}),
    one("model-no-deps", MODEL, ["{url}", "--no-deps"]),
    {"name": "model-again", "commits": [MODEL], "steps": [{"args": ["{url}"]}, {"args": ["{url}", "--force"]}]},

    # The settings.
    one("settings", tree(SETTINGS), OFF),
    one("settings-no", tree(SETTINGS), OFF, talk=[("Edit these now? [y/N]: ", "\n")]),
    one("settings-not-for-a-program", tree(SETTINGS), OFF, talk=[], env={"HERMES_NONINTERACTIVE": "1"}),
    one("settings-edit", tree(SETTINGS), OFF, home={"config.yaml": "plugins: {entries: {demo: {settings: {count: 7}}}}\n"},
        talk=[("Edit these now? [y/N]: ", "y\n"),
              ("Choice", "1\n"), ("New value", "hidden:new words\r"),
              ("Choice", "2\n"), ("New number", "hidden:many\r"),
              ("Choice", "2\n"), ("New number", "hidden:8\r"),
              ("Choice", "3\n"), ("New number", "hidden:0.5\r"),
              ("Choice", "4\n"), ("Choice", "2\n"),
              ("Choice", "5\n"), ("Choice", "1\n"),
              ("Choice", "6\n"), ("New value", "hidden:[a, 2]\r"),
              ("Choice", "7\n"), ("New value", "hidden:invented-key\r"),
              ("Choice", "1\n"), ("New value", "hidden:\r"),
              ("Choice", "8\n")]),
    one("settings-are-managed", tree(SETTINGS), OFF, env={"HERMES_MANAGED": "nix"},
        home={f"{name}/kept": "" for name in ("cron", "sessions", "logs", "memories")},
        talk=[("Edit these now? [y/N]: ", "y\n"), ("Choice", "1\n"), ("New value", "hidden:new words\r"),
              ("Choice", "7\n"), ("New value", "hidden:invented-key\r"), ("Choice", "8\n")]),
    one("settings-change-a-key", tree(SETTINGS), OFF, talk=[
        ("Edit these now? [y/N]: ", "y\n"), ("Choice", "7\n"), ("New value", "hidden:sk-1...wxyz\r"),
        ("Choice", "7\n"), ("New value", "hidden:new-key\r"), ("Choice", "8\n")],
        home={".env": "DEMO_KEY=old-key\n", "config.yaml": "model: {api_key: old-key, name: x}\nother: old-key\n"}),
    one("settings-required", tree("name: demo\nconfig_schema:\n  place: {type: string, required: true}\n"), OFF,
        talk=[("Edit these now? [Y/n]: ", "\n"), ("Choice", "1\n"), ("New value", "hidden:here\r"), ("Choice", "2\n")]),
    one("settings-required-later", tree("name: demo\nconfig_schema:\n  place: {type: string, required: true}\n"), OFF,
        talk=[("Edit these now? [Y/n]: ", "\x04")]),

    # A second installation, and two at once.
    {"name": "there-already", "commits": [DEMO], "steps": [{"args": OFF}, {"args": OFF}]},
    one("a-folder-of-the-user", args=[*OFF, "--force"], home={"plugins/demo/plugin.yaml": "name: demo\n",
                                                             "plugins/demo/mine.txt": "mine\n"}),
    {"name": "force-keeps-the-files-of-the-user",
     "commits": [{**DEMO, "guide.md": "one\n", "same.txt": "same\n", "gone.txt": "old\n", "data/seed.txt": "seed\n"},
                 {**DEMO, "guide.md": "two\n", "same.txt": "same\n", "data/seed.txt": "seed\n", "new.txt": "new\n"}],
     "steps": [{"args": OFF, "commit": 0},
               {"home": {"plugins/demo/guide.md": "mine\n", "plugins/demo/data/mine.txt": {"text": "mine\n", "mode": 0o600},
                         "plugins/demo/new.txt": "mine too\n", "plugins/demo/__pycache__/x.pyc": "x",
                         "plugins/demo/way": {"link": "guide.md"}},
                "args": [*OFF, "--force"], "commit": 1},
               {"args": [*OFF, "--force"]}]},
    one("names-are-missing", LACKS, ON, differs=NAMES),
    {"name": "names-are-missing-in-both-versions", "commits": [LACKS, {**LACKS, "new.txt": "new\n"}], "differs": NAMES,
     "steps": [{"args": ON, "commit": 0}, {"args": ["{url}", "--force"], "commit": 1}]},
    {"name": "two-plugins-at-once",
     "commits": [{"a/plugin.yaml": "name: first\n", "b/plugin.yaml": "name: second\n"}],
     "steps": [{"together": [{"args": ["{url}#a", "--no-enable"]}, {"args": ["{url}#b", "--no-enable"]}]}]},
    {"name": "one-plugin-twice-at-once", "commits": [DEMO], "git": STUB["takes turns"],
     "steps": [{"together": [{"args": OFF}, {"args": OFF}]}]},

    one("another-process-changes-it", args=OFF, busy="cache/plugin-update-locks/demo.lock"),

    # The running gateway.
    one("gateway-does-not-answer", CODE, ON, gateway=None),
    one("gateway-nothing-to-do", CODE, OFF, gateway=None),
    *(one(f"gateway-{label}", CODE, ON, gateway=answer, differs=REPAIR if label == "misses-packages" else [])
      for label, answer in {
        "loads": {"reloaded": True, "activations": [{"name": "demo", "key": "demo", "activated_now": {"hooks": 1, "commands": 2},
                                                     "deferred": {"tools": 1, "prompt": 1}}]},
        "loads-nothing": {"reloaded": True, "activations": []},
        "restarts-a-channel": {"reloaded": True, "activations": [{"name": "demo", "key": "demo"}],
                               "platforms_restarted": ["invented"]},
        "misses-packages": {"reloaded": True, "activations": [{"name": "demo", "key": "demo",
                                                               "missing_dependencies": ["invented-package"]}]},
        "keeps-the-old-provider": {"reloaded": True, "activations": [{"name": "demo", "key": "demo", "load_error": "invented"}]},
        "refuses": {"reloaded": False}}.items()),

    one("gateway-loads-after-a-yes", CODE, gateway={"reloaded": True, "activations": [{"name": "demo", "key": "demo"}]},
        talk=[(ENABLE, "y\n")]),

    # The disk refuses a file. All is as it was before.
    *({"name": f"disk-refuses-{file}", "commits": [CODE], "home": {"config.yaml": "other: 1\n"},
       "steps": [{"args": ON, "fail": file}], "differs": RESOLVE if file == "config.yaml 1" else []}
      for file in ("publication.json 1", "demo 1", ".install-metadata.json 1", "publication.json 2", "config.yaml 1")),
    *({"name": f"disk-refuses-a-replacement-{file}", "commits": [CODE, {**CODE, "new.txt": "new\n"}],
       "steps": [{"args": OFF, "commit": 0},
                 {"home": {"plugins/demo/mine.txt": "mine\n"}, "args": [*OFF, "--force"], "commit": 1, "fail": file}]}
      for file in (".previous- 1", "demo 1", ".install-metadata.json 1")),

    # A stopped installation. The next start repairs. `start` is the whole program, because Hermes repairs at its start.
    *({"name": f"stopped-first-after-{stop}", "commits": [CODE, tree("name: other\n")], "home": {"config.yaml": "other: 1\n"},
       "steps": [{"args": ON, "commit": 0, "stop": stop}, {"args": OFF, "commit": 1, "start": True}]}
      for stop in ("publication.json 1", "demo 1", ".install-metadata.json 1", "publication.json 2", "config.yaml 1")),
    *({"name": f"stopped-replacement-after-{stop}", "commits": [CODE, {**CODE, "new.txt": "new\n"}, tree("name: other\n")],
       "steps": [{"args": OFF, "commit": 0},
                 {"home": {"plugins/demo/mine.txt": "mine\n"}, "args": [*OFF, "--force"], "commit": 1, "stop": stop},
                 {"args": OFF, "commit": 2, "start": True}]}
      for stop in ("publication.json 1", ".previous- 1", "demo 1", ".install-metadata.json 1", "publication.json 2")),
    *(one(f"stopped-{label}", tree("name: other\n"), OFF, start=True, journal=changes,
          differs=[] if label == "facts-changed" else WAY_OUT,
          home={"plugins/demo/plugin.yaml": "name: demo\nversion: 0\n", "outside/keep.txt": "keep\n"})
      for label, changes in {
          "target-is-outside": {"target": "{root}/home/outside"}, "backup-is-outside": {"backup": "{root}/home/outside"},
          "records-are-outside": {"metadata": "{root}/home/outside/keep.txt"}, "facts-changed": {"facts_before": "0" * 64},
          "records-changed": {"metadata_after": "e30K"}}.items()),

    # Another program folder has its own records in the same home. Only that program finishes what it left there.
    *(one(f"another-program-{label}", args=OFF, start=True,
          home={"plugins/other/plugin.yaml": "name: other\n", f"installs/{'f' * 16}/publication.json": json.dumps(row)})
      for label, row in {
          "stopped": {"kind": "plugin", "target": "{root}/home/plugins/other",
                      "backup": "{root}/home/plugins/.previous-" + "0" * 32,
                      "metadata": "{root}/home/plugins/.install-metadata.json", "target_existed": False,
                      "facts_before": None, "metadata_before": None, "metadata_after": None},
          "has-a-damaged-record": {"kind": "plugin"}}.items()),
]
