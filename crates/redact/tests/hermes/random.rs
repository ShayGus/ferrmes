//! Random texts for the real Hermes and for Rust. A difference becomes a case of `cases.json`, so that the usual test has
//! it without Hermes.

use std::{
    cell::RefCell,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use proptest::{
    collection::vec,
    prelude::*,
    sample::select,
    test_runner::{TestError, TestRunner},
};

use super::*;

/// Parts of the forms that the rules of Hermes look for. Most of them are the start of one form and the end of another.
const PARTS: &[&str] = &[
    " ",
    " ",
    " ",
    "  ",
    "\t",
    "\n",
    "\n",
    "\r\n",
    "\\n",
    "\\",
    "\"",
    "\"",
    "'",
    "'",
    "\\\"",
    "`",
    ":",
    ":",
    ": ",
    "=",
    "=",
    " = ",
    "=\"",
    "==",
    ",",
    ";",
    "; ",
    "&",
    "?",
    "#",
    "/",
    "//",
    "://",
    "@",
    ".",
    "..",
    "-",
    "--",
    "_",
    "|",
    "<",
    ">",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "{{",
    "}}",
    "$",
    "${",
    "%",
    "%0A",
    "+",
    "*",
    "***",
    "«redacted:ghp_…»",
    "[REDACTED]",
    "[REDACTED PRIVATE KEY]",
    "!",
    "~",
    "\u{1b}[31m",
    "\u{1b}",
    "\u{200b}",
    "\u{9b}",
    "\u{0}",
    "\u{85}",
    "\u{2028}",
    "\u{1c}",
    "\u{a0}",
    "é",
    "漢",
    "İ",
    "ı",
    "ſ",
    "K",
    "ß",
    "٣",
    "💥",
    "\u{301}",
    "a",
    "b1",
    "x",
    "0",
    "7",
    "42",
    "12345678",
    "918273645546372819",
    "true",
    "null",
    "none",
    "None",
    "os.getenv('X')",
    "process.env.X",
    "$HOME/x",
    "${TOKEN}",
    "<your-key>",
    "<password>",
    "changeme",
    "/home/u/.config/x",
    "~/x",
    "self.token",
    "getpass()",
    "hunter2",
    "Passw0rd!",
    "correcthorsebattery",
    "Zq7mW2xV9rT4",
    "Zq7mW2xV9rT4kL8vB3nH6pD1",
    "deadbeefdeadbeefdeadbeefdeadbeef",
    "0123456789abcdef0123456789abcdef.Zq7mW2xV9rT4kL8v",
    "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVo=",
    "key",
    "KEY",
    "api_key",
    "API_KEY",
    "apiKey",
    "api key",
    "api.key",
    "apikey",
    "x-api-key",
    "X-Api-Key",
    "token",
    "TOKEN",
    "access_token",
    "sessionToken",
    "max_tokens",
    "TOKENS",
    "secret",
    "SECRET",
    "client_secret",
    "password",
    "Password",
    "PASSWORD",
    "dbpassword",
    "passwd",
    "pwd",
    "Pwd",
    "PW",
    "passphrase",
    "credentials",
    "auth",
    "AUTH",
    "author",
    "signing_key",
    "privateKey",
    "key_material",
    "KEYBOARD",
    "secretary",
    "db.password",
    "spring.datasource.password",
    "export ",
    "field ",
    "db field ",
    "TYPE = ",
    "12:",
    "12|\t",
    "Authorization",
    "authorization: ",
    "Proxy-Authorization: ",
    "Bearer ",
    "bearer",
    "Basic ",
    "Digest ",
    "Bot ",
    "Cookie: ",
    "cookie=",
    "Set-Cookie: ",
    "SESSION_COOKIE=",
    "sid=",
    "-H ",
    "--header ",
    "curl ",
    "--token ",
    "--password=",
    "-p ",
    "--api-key ",
    "docker login ",
    "\"docker\", \"login\", ",
    "\"--token\", ",
    "AccountKey=",
    "SharedAccessKey",
    "SharedAccessSignature=",
    "sig=",
    "se=",
    "Host=",
    "Server=",
    "host=db ",
    "user=me ",
    "User Id=",
    "Database=",
    "https",
    "https://",
    "http://",
    "ws://",
    "ssh://",
    "postgresql://",
    "mysql+pymysql://",
    "redis://",
    "jdbc:",
    "user:",
    "example.com",
    "me@example.com",
    "?password=",
    "&token=",
    "?code=",
    "#access_token=",
    "%74oken=",
    "x-amz-signature=",
    "https://hooks.slack.com/services/T0A/B0A/",
    "https://hooks.slack.com/",
    "workflows/T0A/A0A/123/",
    "https://discord.com/api/webhooks/123/",
    "https://x.webhook.office.com/webhookb2/",
    "https://x.logic.azure.com/workflows/a?sig=",
    "/webapp/launch#ticket=",
    "hermes-session=",
    "bot123456789:",
    "123456789:",
    "-----BEGIN PRIVATE KEY-----",
    "-----BEGIN RSA PRIVATE KEY-----",
    "-----END PRIVATE KEY-----",
    "-----BEGIN",
    "-----END",
    "-----",
    "PRIVATE KEY-----",
    "-----BEGIN PGP PRIVATE KEY BLOCK-----",
    "-----END PGP PRIVATE KEY BLOCK-----",
    "Private-Lines: 1",
    "Private-Lines:",
    "AGE-SECRET-KEY-1",
    "LS0tLS1CRUdJTi",
    "LS0tLS1CRUdJTiBQUklWQVRFIEtFWS0tLS0tCk1JSUV2UUlCQURBTkJna3Foa2lHOXcwQkFRRUZBQVNDQktjd2dnU2pBZ0VBQW9JQg==",
    "eyJ",
    "eyJhbGciOiJIUzI1NiJ9",
    "mfa.",
    "machine ",
    "machine h login u password ",
    "login ",
    "password ",
    "default ",
    "localhost:5432:db:me:",
    "*:*:*:*:",
    "//registry.example.com/:_authToken=",
    ":_password = ",
    "[default]\n",
    "\n[profile dev]\n",
    "\ncredential_process = ",
    "\npassword = ",
    "\npassword: ",
    "aws_secret_access_key = ",
    "{password}",
    "{0}",
    "+972541234567",
    "+1202555",
    "sha256:",
    "nginx:stable",
    "v1.2.3-alpine",
];
/// The starts of keys, for services with different rules for what can follow.
const STARTS: &[&str] = &[
    "sk-",
    "sk-proj-",
    "sk-ant-api03-",
    "ghp_",
    "github_pat_",
    "xoxb-",
    "xapp-1-",
    "AKIA",
    "ASIA",
    "AIza",
    "ya29.",
    "1//0",
    "GOCSPX-",
    "hf_",
    "glpat-",
    "npm_",
    "pypi-",
    "dop_v1_",
    "am_",
    "SG.",
    "tvly-",
    "gsk_",
    "xai-",
    "gAAAA",
    "rk_live_",
    "sk_live_",
    "whsec_",
    "fc-",
    "pplx-",
    "r8_",
    "ntn_",
    "lin_api_",
    "glc_",
    "dckr_pat_",
    "AGE-",
];

/// Parts of the files where programs keep keys, and of the lines where pytest and Python explain an error.
const PARTS_OF_OUTPUTS: &[&str] = &[
    "machine ",
    "login ",
    "password ",
    "default ",
    "port ",
    "\n[default]\n",
    "[ -f x ]",
    "credential_process = ",
    "aws_secret_access_key = ",
    "//registry.npmjs.org/:_authToken=",
    ":_password=",
    "${NPM_TOKEN}",
    "db:5432:app:me:",
    "\nE   ",
    "\nValueError: ",
    "{'api_key': '",
    "'token': 12345678",
    "'}",
    "Password={0};Host=db",
    "host=db password=${PW}",
    "PWD={Zq7x;LmP2};",
    "{pw}",
    "{pw!r}",
    "postgresql://me:{pw}@db",
];
/// Commands whose output has keys, others, and some that only look like them.
const COMMANDS: &[&str] = &[
    "env",
    "env | sort",
    "'env'",
    "FOO=1 env",
    "echo 'a; env'",
    "set 'a",
    "cat .env",
    "cat ~/.netrc",
    "type C:\\Users\\me\\.env",
    "Get-Content -Path:~\\_netrc",
    "grep -n key ~/.hermes/config.yaml",
    "grep .bashrc app.py",
    "cat ~/.aws/credentials",
    "cat credentials",
    "cat config.yaml",
    "cat /homes/one/config.yaml",
    "cat $HERMES_HOME/config.yaml.good.1",
    "cat $X/.env",
    "python app.py",
];

/// Letters, and others that are the same for Python in some of its functions: `lower`, `casefold`, `isdigit`, `isspace`,
/// or a search for which the case does not count.
const OTHER_FORMS: &[(&str, &str)] = &[
    ("s", "ſ"),
    ("ss", "ß"),
    ("ss", "ẞ"),
    ("st", "\u{fb06}"),
    ("k", "\u{212a}"),
    ("K", "\u{212a}"),
    ("i", "ı"),
    ("I", "İ"),
    ("a", "\u{ff41}"),
    ("e", "é"),
    ("E", "É"),
    ("1", "\u{b9}"),
    ("2", "\u{ff12}"),
    (" ", "\u{a0}"),
    (" ", "\u{1c}"),
    ("\n", "\u{2028}"),
    ("-", "\u{2010}"),
    ("e_", "E_"),
    ("te", "TE"),
    ("key=", "key_value%0A="),
];
/// Patterns of plugins, and parts of the texts that they find.
const PLUGINS: &[&str] = &[
    "foo-foo-[A-Za-z0-9]{8,}",
    "a_a_[a-z]{4}",
    "aab[a-z]{4,}",
    "zz[A-Z_]+",
    "x-x-(?:\\.?[A-Za-z0-9_-]){6,}",
    "zz[a-z.]{5,}",
    "one_(?i:[a-z]{4,})(?:-[0-9]+)?",
    "sk-x[0-9]{3,}",
    "\u{662}\u{b2}k_[a-z]{4,}",
];
const PARTS_OF_PLUGINS: &[&str] = &[
    "foo-", "foo-foo-", "fo", "a_", "a_a_", "aa", "b", "zz", "ZZ_A", "x-", "x-x-", "one_", "sk-x",
    "abcd", "ABCD", "12345", "Zq7mW2xV", "-", "_", ".", " ", " ", "é", "\u{200b}", "\u{662}",
    "\u{b2}", "k_",
];

fn text() -> impl Strategy<Value = String> {
    let text = prop_oneof![new_text(), changed_text()];
    (text, prop::option::weighted(0.2, select(OTHER_FORMS))).prop_map(|(text, form)| match form {
        Some((letter, other)) => text.replace(letter, other),
        None => text,
    })
}

/// What two plugins add, and a text with parts of their keys.
fn text_of_plugins() -> impl Strategy<Value = ([Value; 2], String)> {
    let patterns = || vec(select(PLUGINS), 0..3).prop_map(|patterns| json!([["p", patterns]]));
    let part = prop_oneof![8 => select(PARTS_OF_PLUGINS), 1 => select(PARTS)];
    let text = vec(part, 1..12).prop_map(|parts| parts.concat());
    ([patterns(), patterns()], text)
}

/// A text of parts. Every eighth part or so is a key.
fn new_text() -> impl Strategy<Value = String> {
    let key = (select(STARTS), "[A-Za-z0-9]{0,8}[A-Za-z0-9_-]{0,40}")
        .prop_map(|(start, rest)| start.to_owned() + &rest);
    let part = prop_oneof![
        12 => select(PARTS).prop_map(str::to_owned),
        2 => key,
        1 => "[A-Za-z0-9+/=_.-]{1,40}",
        1 => any::<char>().prop_map(String::from),
    ];
    vec(part, 1..14).prop_map(|parts| parts.concat())
}

/// The output of a command.
fn output() -> impl Strategy<Value = Value> {
    let part = prop_oneof![3 => select(PARTS_OF_OUTPUTS), 2 => select(PARTS)];
    let text = prop_oneof![
        1 => text(),
        2 => vec(part, 1..12).prop_map(|parts| parts.concat()),
    ];
    let command = prop::option::weighted(0.95, select(COMMANDS));
    (text, command).prop_map(|(text, command)| json!({"output": text, "of": command}))
}

/// An output in parts, with values that start like each other.
fn stream() -> impl Strategy<Value = Value> {
    const VALUES: &[&str] = &[
        "1234123412",
        "12341234",
        "aabaabaaab",
        "aabaab-é",
        "é-aabaabaaab",
    ];
    let part = "(1234|12|a|aab|aabaab|-|é|x){0,6}";
    (vec(select(VALUES), 0..4), any::<bool>(), vec(part, 1..6)).prop_map(
        |(values, in_vault, parts)| {
            let steps = values.iter().enumerate().map(|(number, value)| {
                if in_vault && number % 2 == 0 {
                    json!({"vault": value})
                } else {
                    json!({"origin": number.to_string(), "values": [["PASSWORD", value]]})
                }
            });
            json!({"known": steps.collect::<Vec<_>>(), "stream": parts})
        },
    )
}

/// A text of the usual test with other parts at some places.
fn changed_text() -> impl Strategy<Value = String> {
    let texts = cases().into_iter().filter_map(|case| {
        let text = case.as_object()?.values().find_map(Value::as_str)?;
        // A Rust text cannot have half of a sign, which `"\ud800"` in JSON is.
        (text.len() < 500 && !text.contains(r"\ud")).then(|| text.to_owned())
    });
    let change = (any::<prop::sample::Index>(), 0..4_usize, select(PARTS));
    (select(texts.collect::<Vec<_>>()), vec(change, 0..4)).prop_map(|(text, changes)| {
        let mut letters: Vec<char> = text.chars().collect();
        for (place, count, part) in changes {
            let start = place.index(letters.len() + 1);
            let end = letters.len().min(start + count);
            letters.splice(start..end, part.chars());
        }
        letters.into_iter().collect()
    })
}

fn case() -> impl Strategy<Value = Value> {
    let options = (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop::bool::weighted(0.05),
    );
    let texts = (text(), text_of_plugins(), output(), stream());
    let kinds_of_file = select(
        &[
            [false; 3],
            [true, false, false],
            [false, true, false],
            [false, true, true],
            [false, false, true],
        ][..],
    );
    (0..24, texts, options, vec(1..9_usize, 1..4), kinds_of_file).prop_map(|(kind, texts, options, steps, kind_of_file)| {
        let (text, ([first, later], text_of_plugins), output, stream) = texts;
        let (always, in_addresses, keeps_phone_numbers, off) = options;
        let mut case = match kind {
            0 => json!({"outgoing": text}),
            1 => json!({"until_stable": text}),
            2 => json!({"command": text}),
            3 => json!({"question": text}),
            4 => json!({"log": text, "head": "INFO [chat] gateway.run: ", "logger": "gateway.run"}),
            5 => json!({"growing": text, "steps": steps}),
            6 => json!({"growing": text_of_plugins, "steps": steps, "plugins": [first, later]}),
            7 => json!({"plugins": first, "texts": [text_of_plugins, text]}),
            8..12 => output,
            12..14 => stream,
            _ => {
                let [code_file, file_read, secret_file] = kind_of_file;
                json!({
                    "redact": text,
                    "in_addresses": in_addresses,
                    "code_file": code_file,
                    "file_read": file_read,
                    "secret_file": secret_file,
                })
            }
        };
        case["always"] = always.into();
        case["keeps_phone_numbers"] = keeps_phone_numbers.into();
        case["off"] = off.into();
        case
    })
}

#[test]
#[ignore = "needs Hermes, see test-kit/README.md"]
fn random_texts_are_the_same_as_in_hermes() {
    let hermes = RefCell::new(Hermes::start());
    let config = ProptestConfig {
        // An earlier difference is a case of the usual test, so a second list of them has no use.
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    let result = TestRunner::new(config).run(&case(), |case| {
        prop_assert_eq!(answer(&case), hermes.borrow_mut().answer(&case));
        Ok(())
    });
    if let Err(TestError::Fail(difference, case)) = &result {
        eprintln!("left: Rust, right: Hermes\n{difference}\n\n{case}");
    }
    assert!(result.is_ok());
}

/// A Hermes that answers one case after the other.
struct Hermes {
    program: Child,
    cases: ChildStdin,
    answers: BufReader<ChildStdout>,
    _home: tempfile::TempDir,
}

impl Hermes {
    fn start() -> Self {
        let test_kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-kit");
        let home = tempfile::tempdir().unwrap();
        let mut program = Command::new(test_kit.join("venv/bin/python"))
            .arg(test_kit.join("redact_oracle.py"))
            .arg(test_kit.join("hermes"))
            .arg("serve")
            .env("HERMES_HOME", home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            cases: program.stdin.take().unwrap(),
            answers: BufReader::new(program.stdout.take().unwrap()),
            program,
            _home: home,
        }
    }

    fn answer(&mut self, case: &Value) -> Value {
        writeln!(self.cases, "{case}").unwrap();
        let mut answer = String::new();
        self.answers.read_line(&mut answer).unwrap();
        serde_json::from_str(&answer).unwrap()
    }
}

impl Drop for Hermes {
    fn drop(&mut self) {
        self.program.kill().unwrap();
        self.program.wait().unwrap();
    }
}
